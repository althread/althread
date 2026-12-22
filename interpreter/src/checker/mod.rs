//! Model checking module for Althread programs.
//!
//! [`check`] explores the reachable states in breadth-first order and verifies:
//! - that no reachable state is a deadlock,
//! - the `always` invariants, in every state,
//! - the LTL formulas of `check` blocks, using Büchi automatons.
//!
//! # LTL Verification Algorithm
//!
//! The LTL checker uses the automata-theoretic approach:
//! 1. Negate the LTL formula (to find counter-examples)
//! 2. Build a Büchi automaton from the negated formula
//! 3. Explore the product automaton (program × Büchi automaton)
//! 4. Find strongly connected components covering every acceptance set
//! 5. An accepting cycle means the negated formula is satisfiable → original violated
//!
//! A path that leaves no obligation on the future is already a violation, without
//! looking for a cycle.
//!
//! A violation in a partial graph is a violation of the complete graph, so the
//! formulas are also checked each time the explored graph doubles: violations are
//! found before the exploration ends, for at most twice the cost of the final check.

pub(crate) mod fxhash;
pub mod ltl;
mod product;

#[cfg(test)]
mod ltl_integration_tests;

use std::{
    collections::{hash_map::Entry, VecDeque},
    fmt,
    rc::Rc,
};

use fxhash::FxHashMap;

use ltl::{automaton::BuchiAutomaton, compiled::CompiledLtlExpression};

use crate::{
    compiler::CompiledProject,
    error::{lookup_source, AlthreadError, AlthreadResult, ErrorType, Pos},
    vm::{instruction::Instruction, CheckerState, GlobalAction, ScheduledStep, VM},
};

pub type StateId = usize;

/// Number of expanded states after which the LTL formulas are first checked.
const FIRST_LTL_CHECK: usize = 1024;
/// Number of expanded states between two calls of the progress callback.
const PROGRESS_INTERVAL: usize = 1024;

#[derive(Debug, Clone)]
pub struct StateLink<'a> {
    pub instructions: Vec<&'a Instruction>,
    pub actions: Vec<GlobalAction>,
    pub lines: Vec<usize>,
    pub pid: usize,
    pub name: String,
    pub to: StateId,
    step: Option<ScheduledStep>,
}

/// A transition of the state graph. Its details are recovered on demand by
/// executing `step` again, see [`StateGraph::materialize_edge`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphEdge {
    pub to: StateId,
    pub(crate) step: ScheduledStep,
}

#[derive(Debug)]
pub struct GraphNode {
    pub level: usize,
    pub predecessor: Option<StateId>,
    pub successors: Vec<GraphEdge>,
    pub expanded: bool,
}

#[derive(Debug)]
pub struct StateGraph<'a> {
    pub states: Vec<Rc<VM<'a>>>,
    pub nodes: Vec<GraphNode>,
    pub initial_state: StateId,
    pub exhaustive: bool,
    /// Index of the first loop edge in the returned LTL counterexample path, if
    /// the violation is an infinite execution. Terminal executions use an
    /// explicit `_stutter_` self-loop.
    pub violation_cycle_start: Option<usize>,
}

impl StateLink<'_> {
    /// The path of a violation in the initial state, before any step.
    fn initial_marker(to: StateId, lines: Vec<usize>) -> Self {
        Self {
            to,
            lines,
            instructions: vec![],
            actions: vec![],
            pid: 0,
            name: "_init_".to_string(),
            step: None,
        }
    }

    pub fn is_initial_marker(&self) -> bool {
        self.step.is_none() && self.name == "_init_"
    }
}

impl fmt::Display for StateLink<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "StateLink {{ lines: {:?}, pid: {}, name: {}, to: {} }}",
            self.lines, self.pid, self.name, self.to
        )
    }
}

impl GraphNode {
    pub fn new(predecessor: Option<StateId>, level: usize) -> Self {
        Self {
            level,
            predecessor,
            successors: Vec::new(),
            expanded: false,
        }
    }
}

impl<'a> StateGraph<'a> {
    pub fn new(initial_vm: Rc<VM<'a>>) -> Self {
        Self {
            states: vec![initial_vm],
            nodes: vec![GraphNode::new(None, 0)],
            initial_state: 0,
            exhaustive: true,
            violation_cycle_start: None,
        }
    }

    pub fn push_state(
        &mut self,
        vm: Rc<VM<'a>>,
        predecessor: Option<StateId>,
        level: usize,
    ) -> StateId {
        let id = self.states.len();
        self.states.push(vm);
        self.nodes.push(GraphNode::new(predecessor, level));
        id
    }

    pub fn vm(&self, state_id: StateId) -> &Rc<VM<'a>> {
        &self.states[state_id]
    }

    /// True if no process can run in this state although some did not end.
    pub fn is_deadlock(&self, state_id: StateId) -> bool {
        let node = &self.nodes[state_id];
        node.expanded
            && node.successors.is_empty()
            && self.states[state_id].has_unfinished_process()
    }

    /// Re-execute a single stored graph edge to build its full `StateLink` details
    /// (instructions, actions, lines, process name/id) on demand.
    pub fn materialize_edge(
        &self,
        from: StateId,
        edge: &GraphEdge,
    ) -> AlthreadResult<StateLink<'a>> {
        let mut vm = self.vm(from).as_ref().clone();
        let info = vm.advance(edge.step)?.ok_or_else(|| {
            AlthreadError::new(
                ErrorType::RuntimeError,
                None,
                "Stored graph edge could not be materialized".to_string(),
            )
        })?;
        Ok(StateLink {
            to: edge.to,
            lines: collect_instruction_lines(&info.instructions),
            instructions: info.instructions,
            actions: info.actions,
            pid: info.prog_id,
            name: info.prog_name,
            step: Some(edge.step),
        })
    }

    /// Materialize full `StateLink` details for all outgoing edges of `state_id`.
    pub fn successor_links(&self, state_id: StateId) -> AlthreadResult<Vec<StateLink<'a>>> {
        self.nodes[state_id]
            .successors
            .iter()
            .map(|edge| self.materialize_edge(state_id, edge))
            .collect()
    }

    /// Re-execute the exact scheduled steps to recover path-specific message IDs.
    pub fn replay_path(
        &self,
        path: &[StateLink<'a>],
        mut visit: impl FnMut(&StateLink<'a>, &VM<'a>, &[GlobalAction]),
    ) -> AlthreadResult<()> {
        let mut vm = self.vm(self.initial_state).as_ref().clone();
        for link in path {
            if let Some(step) = link.step {
                let info = vm.advance(step)?.ok_or_else(|| {
                    AlthreadError::new(
                        ErrorType::RuntimeError,
                        None,
                        "Counterexample step could not be replayed".to_string(),
                    )
                })?;
                visit(link, &vm, &info.actions);
            } else {
                visit(link, &vm, &[]);
            }
        }
        Ok(())
    }

    /// The shortest path from the initial state to `target`. A violation of the
    /// initial state itself is a single marker at line `line`.
    fn path_to(&self, target: StateId, property: &Property) -> AlthreadResult<Vec<StateLink<'a>>> {
        let mut path = Vec::new();
        let mut current = target;
        while let Some(predecessor) = self.nodes[current].predecessor {
            let edge = self.nodes[predecessor]
                .successors
                .iter()
                .find(|edge| edge.to == current)
                .expect("every discovered VM state has its predecessor edge");
            path.push(self.materialize_edge(predecessor, edge)?);
            current = predecessor;
        }
        path.reverse();
        if path.is_empty() {
            let lines = property.pos.iter().map(Pos::line).collect();
            path.push(StateLink::initial_marker(target, lines));
        }
        Ok(path)
    }
}

fn collect_instruction_lines(instructions: &[&Instruction]) -> Vec<usize> {
    let mut lines: Vec<usize> = instructions
        .iter()
        .filter_map(|instruction| instruction.pos.as_ref().map(Pos::line))
        .filter(|line| *line > 0)
        .collect();
    lines.sort_unstable();
    lines.dedup();
    lines
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyKind {
    /// Every execution runs until all the processes end, or runs forever.
    DeadlockFreedom,
    /// A condition of an `always` block.
    Invariant,
    /// A formula of a `check` block.
    Ltl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyStatus {
    Holds,
    Violated,
    /// The exploration stopped before a conclusion.
    Unknown,
}

/// A property of the program and what the checker concluded about it.
#[derive(Debug, Clone)]
pub struct Property {
    pub kind: PropertyKind,
    pub pos: Option<Pos>,
    pub status: PropertyStatus,
}

impl Property {
    fn new(kind: PropertyKind, pos: Option<Pos>) -> Self {
        Self {
            kind,
            pos,
            status: PropertyStatus::Unknown,
        }
    }

    /// The property as written in the program, on one line.
    pub fn text(&self) -> String {
        let source = self.pos.as_ref().and_then(|pos| {
            lookup_source(&pos.file_path)?
                .get(pos.start..pos.end)
                .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        });
        match (self.kind, source) {
            (PropertyKind::DeadlockFreedom, _) => "no deadlock".to_string(),
            (_, Some(text)) => text,
            (PropertyKind::Invariant, None) => "invariant".to_string(),
            (PropertyKind::Ltl, None) => "formula".to_string(),
        }
    }
}

#[derive(Debug)]
pub enum Verdict<'a> {
    Verified,
    Violated {
        /// Index of the violated property in `CheckResult::properties`.
        property: usize,
        path: Vec<StateLink<'a>>,
        cycle_start: Option<usize>,
    },
    Inconclusive,
}

#[derive(Debug)]
pub struct CheckResult<'a> {
    pub verdict: Verdict<'a>,
    pub properties: Vec<Property>,
    pub graph: StateGraph<'a>,
}

/// How far the exploration went.
#[derive(Debug, Clone, Copy)]
pub struct Progress {
    pub states: usize,
    /// States discovered but not expanded yet.
    pub pending: usize,
    pub depth: usize,
}

pub struct CheckOptions<'o> {
    pub max_states: Option<usize>,
    /// Report states where every remaining process is blocked. Disable it for
    /// programs whose processes are meant to wait forever, such as servers.
    pub deadlocks: bool,
    pub on_progress: Option<&'o mut dyn FnMut(Progress)>,
}

impl Default for CheckOptions<'_> {
    fn default() -> Self {
        Self {
            max_states: None,
            deadlocks: true,
            on_progress: None,
        }
    }
}

/// A violation found during the exploration.
enum Violation<'a> {
    /// The violated property and the state that violates it.
    Safety(usize, StateId),
    /// The violated property and its counterexample.
    Ltl(usize, product::Counterexample<'a>),
}

/// A formula with its automaton and its index in the list of properties.
struct LtlProperty<'a> {
    index: usize,
    formula: &'a CompiledLtlExpression,
    automaton: BuchiAutomaton,
}

/// Check the project and return its verdict together with the explored graph.
/// The exploration stops at the first violation. A state limit of zero is invalid.
pub fn check<'a>(
    project: &'a CompiledProject,
    options: CheckOptions<'_>,
) -> AlthreadResult<CheckResult<'a>> {
    if options.max_states == Some(0) {
        return Err(AlthreadError::new(
            ErrorType::RuntimeError,
            None,
            "The state limit must be at least 1".to_string(),
        ));
    }

    let mut properties = Vec::new();
    let deadlock_property = options.deadlocks.then(|| {
        properties.push(Property::new(PropertyKind::DeadlockFreedom, None));
        properties.len() - 1
    });
    let first_invariant = properties.len();
    properties.extend(
        project
            .always_conditions
            .iter()
            .map(|(_, _, _, pos)| Property::new(PropertyKind::Invariant, Some(pos.clone()))),
    );
    let mut formulas = Vec::new();
    for (i, formula) in project.compiled_ltl_formulas.iter().enumerate() {
        log::debug!("Compiled LTL Formula #{}: {}", i + 1, formula);
        let body = match formula {
            CompiledLtlExpression::ForLoop { body, .. }
            | CompiledLtlExpression::Exists { body, .. } => body.as_ref(),
            _ => formula,
        };
        formulas.push(LtlProperty {
            index: properties.len(),
            formula,
            automaton: BuchiAutomaton::new(body.clone()),
        });
        let pos = project.ltl_formulas.get(i).map(|node| node.pos.clone());
        properties.push(Property::new(PropertyKind::Ltl, pos));
    }

    let (mut graph, violation) = explore(
        project,
        options,
        deadlock_property,
        first_invariant,
        &formulas,
    )?;

    let violation = match violation {
        Some(Violation::Safety(index, state)) => {
            properties[index].status = PropertyStatus::Violated;
            Some((index, graph.path_to(state, &properties[index])?, None))
        }
        Some(Violation::Ltl(index, (path, cycle_start))) => {
            properties[index].status = PropertyStatus::Violated;
            Some((index, path, cycle_start))
        }
        None => {
            // A violation of one property is sufficient, but tell the status of all.
            let mut violation = None;
            for ltl in &formulas {
                if let Some((path, cycle_start)) =
                    product::check_formula(&graph, ltl.formula, &ltl.automaton)?
                {
                    properties[ltl.index].status = PropertyStatus::Violated;
                    violation.get_or_insert((ltl.index, path, cycle_start));
                }
            }
            if graph.exhaustive {
                for property in &mut properties {
                    if property.status == PropertyStatus::Unknown {
                        property.status = PropertyStatus::Holds;
                    }
                }
            }
            violation
        }
    };

    let verdict = match violation {
        Some((property, path, cycle_start)) => {
            graph.violation_cycle_start = cycle_start;
            Verdict::Violated {
                property,
                path,
                cycle_start,
            }
        }
        None if graph.exhaustive => Verdict::Verified,
        None => Verdict::Inconclusive,
    };
    Ok(CheckResult {
        verdict,
        properties,
        graph,
    })
}

/// Breadth-first exploration of the reachable states, up to the first violation
/// or the state limit.
fn explore<'a>(
    project: &'a CompiledProject,
    options: CheckOptions<'_>,
    deadlock_property: Option<usize>,
    first_invariant: usize,
    formulas: &[LtlProperty<'a>],
) -> AlthreadResult<(StateGraph<'a>, Option<Violation<'a>>)> {
    let CheckOptions {
        max_states,
        mut on_progress,
        ..
    } = options;
    let check_invariants = !project.always_conditions.is_empty();

    let mut initial_vm = VM::new(project);
    initial_vm.start(0);
    let initial_vm = Rc::new(initial_vm);
    let mut graph = StateGraph::new(initial_vm.clone());
    let initial_state = graph.initial_state;
    if check_invariants {
        if let Some(index) = initial_vm.violated_invariant()? {
            graph.exhaustive = false;
            let violation = Violation::Safety(first_invariant + index, initial_state);
            return Ok((graph, Some(violation)));
        }
    }

    // The states contain `Rc`s, but are never modified once they are keys.
    #[allow(clippy::mutable_key_type)]
    let mut known_states: FxHashMap<CheckerState<'a>, StateId> = FxHashMap::default();
    known_states.insert(CheckerState::new(initial_vm), initial_state);
    let mut queue = VecDeque::from([initial_state]);
    let mut expanded_count = 0;
    let mut next_ltl_check = FIRST_LTL_CHECK;

    while let Some(current) = queue.pop_front() {
        let current_vm = graph.vm(current).clone();
        let next_level = graph.nodes[current].level + 1;
        let successors = current_vm.successors()?;
        let is_deadlock = successors.is_empty() && current_vm.has_unfinished_process();
        let mut edges = Vec::with_capacity(successors.len());
        let mut fully_expanded = true;
        let mut violation = None;

        for (step, vm) in successors {
            let vm = Rc::new(vm);
            let mut newly_discovered = false;
            let to = match known_states.entry(CheckerState::new(vm.clone())) {
                Entry::Occupied(entry) => *entry.get(),
                Entry::Vacant(entry) => {
                    if max_states.is_some_and(|max| graph.nodes.len() >= max) {
                        graph.exhaustive = false;
                        fully_expanded = false;
                        continue;
                    }
                    let new_state = graph.push_state(vm.clone(), Some(current), next_level);
                    entry.insert(new_state);
                    queue.push_back(new_state);
                    newly_discovered = true;
                    new_state
                }
            };
            edges.push(GraphEdge { to, step });

            // The invariants hold in the current state, so they can only fail
            // in a new state whose shared variables or processes differ.
            if newly_discovered && check_invariants && !vm.has_same_shared_state(&current_vm) {
                if let Some(index) = vm.violated_invariant()? {
                    fully_expanded = false;
                    violation = Some(Violation::Safety(first_invariant + index, to));
                    break;
                }
            }
        }

        edges.shrink_to_fit();
        graph.nodes[current].successors = edges;
        graph.nodes[current].expanded = fully_expanded;
        expanded_count += 1;

        if let (Some(property), true) = (deadlock_property, is_deadlock) {
            violation = Some(Violation::Safety(property, current));
        }
        if violation.is_none() && expanded_count == next_ltl_check && !queue.is_empty() {
            next_ltl_check *= 2;
            for ltl in formulas {
                if let Some(counterexample) =
                    product::check_formula(&graph, ltl.formula, &ltl.automaton)?
                {
                    violation = Some(Violation::Ltl(ltl.index, counterexample));
                    break;
                }
            }
        }
        if violation.is_some() {
            graph.exhaustive = false;
            return Ok((graph, violation));
        }

        if expanded_count % PROGRESS_INTERVAL == 0 {
            if let Some(on_progress) = &mut on_progress {
                on_progress(Progress {
                    states: graph.nodes.len(),
                    pending: queue.len(),
                    depth: graph.nodes.last().map_or(0, |node| node.level),
                });
            }
        }
    }

    Ok((graph, None))
}

/// Check only the properties written in the program, and return a nonempty
/// counterexample when one is violated. The witness of an infinite execution ends
/// with a closed loop, whose first edge is `graph.violation_cycle_start`. An empty
/// path proves the properties only when `graph.exhaustive` is true.
pub fn check_program(
    project: &CompiledProject,
    max_states: Option<usize>,
) -> AlthreadResult<(Vec<StateLink<'_>>, StateGraph<'_>)> {
    let result = check(
        project,
        CheckOptions {
            max_states,
            deadlocks: false,
            ..CheckOptions::default()
        },
    )?;
    let path = match result.verdict {
        Verdict::Violated { path, .. } => path,
        Verdict::Verified | Verdict::Inconclusive => Vec::new(),
    };
    Ok((path, result.graph))
}
