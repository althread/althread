//! Model checking. The state graph is kept, so that the editor can display the
//! parts of a large graph on demand.

use std::collections::BTreeSet;

use althread::{
    checker::{self, CheckOptions, Progress, StateGraph, Verdict},
    compiler::CompiledProject,
    error::AlthreadError,
};
use self_cell::self_cell;

use crate::{
    convert::{blocked_processes, source_line, step_info, trace_step, vm_state},
    types::{
        CheckResult, CheckVerdict, CheckedProperty, GraphNode, PropertyKind, PropertyStatus,
        Successor, Trace,
    },
};

/// Maximum number of states displayed at first.
pub const DISPLAYED_STATES: usize = 200;

type Checked<'a> = checker::CheckResult<'a>;

self_cell!(
    struct CheckedProject {
        owner: CompiledProject,
        #[covariant]
        dependent: Checked,
    }
);

pub struct Check {
    files: Vec<String>,
    checked: CheckedProject,
}

impl Check {
    pub fn new(
        (project, files): (CompiledProject, Vec<String>),
        max_states: Option<usize>,
        deadlocks: bool,
        on_progress: Option<&mut dyn FnMut(Progress)>,
    ) -> Result<Self, AlthreadError> {
        let checked = CheckedProject::try_new(project, |project| {
            checker::check(
                project,
                CheckOptions {
                    max_states,
                    deadlocks,
                    on_progress,
                },
            )
        })?;
        Ok(Self { files, checked })
    }

    pub fn result(&self) -> Result<CheckResult, AlthreadError> {
        let checked = self.checked.borrow_dependent();
        let graph = &checked.graph;

        let mut path = Vec::new();
        let mut trace = None;
        let mut violated_property = None;
        let mut cycle_start = None;
        let mut blocked = Vec::new();
        let verdict = match &checked.verdict {
            Verdict::Verified => CheckVerdict::Verified,
            Verdict::Inconclusive => CheckVerdict::Inconclusive,
            Verdict::Violated {
                property,
                path: links,
                cycle_start: cycle,
            } => {
                path.push(graph.initial_state);
                let mut steps = Vec::new();
                graph.replay_path(links, |link, vm, actions| {
                    if link.is_initial_marker() {
                        return;
                    }
                    path.push(link.to);
                    let info = step_info(&link.name, link.pid, &link.instructions, actions);
                    steps.push(trace_step(info, actions, vm, steps.len() + 1));
                })?;
                trace = Some(Trace {
                    initial: vm_state(graph.vm(graph.initial_state)),
                    steps,
                });
                violated_property = Some(*property);
                cycle_start = *cycle;
                if checked.properties[*property].kind == checker::PropertyKind::DeadlockFreedom {
                    blocked = blocked_processes(graph.vm(path[path.len() - 1]))?;
                }
                CheckVerdict::Violated
            }
        };

        Ok(CheckResult {
            files: self.files.clone(),
            verdict,
            properties: checked.properties.iter().map(property).collect(),
            state_count: graph.nodes.len(),
            depth: graph.nodes.last().map_or(0, |node| node.level),
            exhaustive: graph.exhaustive,
            violated_property,
            trace,
            nodes: displayed_states(graph, &path)
                .into_iter()
                .map(|state| graph_node(graph, state))
                .collect::<Result<_, _>>()?,
            path,
            cycle_start,
            blocked,
        })
    }

    /// Describe some states of the graph. Unknown identifiers are ignored.
    pub fn states(&self, states: &[usize]) -> Result<Vec<GraphNode>, AlthreadError> {
        let graph = &self.checked.borrow_dependent().graph;
        states
            .iter()
            .filter(|state| **state < graph.nodes.len())
            .map(|state| graph_node(graph, *state))
            .collect()
    }
}

fn property(property: &checker::Property) -> CheckedProperty {
    CheckedProperty {
        kind: match property.kind {
            checker::PropertyKind::DeadlockFreedom => PropertyKind::Deadlock,
            checker::PropertyKind::Invariant => PropertyKind::Invariant,
            checker::PropertyKind::Ltl => PropertyKind::Ltl,
        },
        text: property.text(),
        location: property.pos.as_ref().map(source_line),
        status: match property.status {
            checker::PropertyStatus::Holds => PropertyStatus::Holds,
            checker::PropertyStatus::Violated => PropertyStatus::Violated,
            checker::PropertyStatus::Unknown => PropertyStatus::Unknown,
        },
    }
}

fn graph_node(graph: &StateGraph, state: usize) -> Result<GraphNode, AlthreadError> {
    let node = &graph.nodes[state];
    Ok(GraphNode {
        id: state,
        level: node.level,
        deadlock: graph.is_deadlock(state),
        expanded: node.expanded,
        successors: graph
            .successor_links(state)?
            .into_iter()
            .map(|link| Successor {
                to: link.to,
                info: step_info(&link.name, link.pid, &link.instructions, &link.actions),
            })
            .collect(),
        state: vm_state(graph.vm(state)),
    })
}

/// The whole graph if it is small. Otherwise, the counterexample and the states
/// around it, or the first levels of the exploration.
fn displayed_states(graph: &StateGraph, path: &[usize]) -> BTreeSet<usize> {
    let count = graph.nodes.len();
    if count <= DISPLAYED_STATES {
        return (0..count).collect();
    }
    if path.is_empty() {
        // The states are numbered level by level: stop at the end of a level.
        let level = graph.nodes[DISPLAYED_STATES].level;
        let end = graph.nodes.partition_point(|node| node.level < level);
        return (0..if end > 1 { end } else { DISPLAYED_STATES }).collect();
    }
    let mut displayed: BTreeSet<usize> = path.iter().copied().take(DISPLAYED_STATES).collect();
    for edge in path
        .iter()
        .flat_map(|state| &graph.nodes[*state].successors)
    {
        if displayed.len() >= DISPLAYED_STATES {
            break;
        }
        displayed.insert(edge.to);
    }
    displayed
}
