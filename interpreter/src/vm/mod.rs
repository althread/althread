use std::{
    collections::{BTreeSet, HashSet},
    hash::{Hash, Hasher},
    rc::Rc,
};

use channels::Channels;
use fastrand::Rng;

use globals::Globals;
use instruction::{Instruction, InstructionType};
use running_program::RunningProgramState;
use serde::Serialize;

use crate::{
    ast::{
        statement::waiting_case::WaitDependency,
        token::{datatype::DataType, literal::Literal},
    },
    compiler::CompiledProject,
    error::{AlthreadError, AlthreadResult, ErrorType, Pos},
};

pub mod channels;
pub mod globals;
pub mod instruction;
pub mod running_program;
pub mod vec_map;

pub type Memory = Vec<Literal>;

#[derive(Debug)]
pub struct ExecutionStepInfo<I = Instruction> {
    pub prog_name: String,
    pub prog_id: usize,
    pub instructions: Vec<I>,
    pub invariant_error: AlthreadResult<()>,
    pub actions: Vec<GlobalAction>,
}

impl ExecutionStepInfo<&Instruction> {
    fn into_owned(self) -> ExecutionStepInfo {
        ExecutionStepInfo {
            prog_name: self.prog_name,
            prog_id: self.prog_id,
            instructions: self.instructions.into_iter().cloned().collect(),
            invariant_error: self.invariant_error,
            actions: self.actions,
        }
    }
}

/// One transition of a given state: a process step, or a message delivery on
/// one of the pending links of that state (in their sorted order).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduledStep {
    Program(usize),
    Deliver(usize),
}

fn str_to_expr_error(pos: Option<Pos>) -> impl Fn(String) -> AlthreadError {
    move |msg| AlthreadError::new(ErrorType::ExpressionError, pos.clone(), msg)
}

#[derive(Debug, PartialEq, Clone, Serialize)]
pub struct ProcessInfo {
    pub process_id: usize,
    pub process_name: String,
}

#[derive(Debug, PartialEq, Clone, Serialize)]
pub struct ChannelInfo {
    pub channel_name: String,
}

#[derive(Debug, PartialEq, Clone, Serialize)]
pub struct SendInfo {
    pub from: ProcessInfo,
    pub to: ChannelInfo,
    pub message: Literal,
    pub n_msg: usize,
}

#[derive(Debug, PartialEq, Clone, Serialize)]
pub struct DeliverInfo {
    pub from: ProcessInfo,
    pub to: ProcessInfo,
    pub channel_name: String,
    pub message: Literal,
    pub sender_clock: usize,
}

#[derive(Debug, PartialEq, Clone, Serialize)]
pub enum GlobalAction {
    StartProgram(String, usize, Literal, Option<Pos>),
    Print(String),
    Write(String),
    Send(SendInfo),
    Broadcast(Vec<SendInfo>),
    Deliver(DeliverInfo),
    Connect(usize, String),
    EndProgram,
    Wait,
    Exit,
}

#[derive(Debug, PartialEq, Clone)]
pub struct GlobalActions {
    pub actions: Vec<GlobalAction>,
    pub wait: bool,
    pub end: bool,
}

/// Whether the scheduler may pick a process.
#[derive(Debug, Clone, Copy)]
enum ProcessStatus<'a> {
    Ready,
    /// Parked by a random run until one of the dependencies changes.
    Waiting(&'a WaitDependency),
    Ended,
}

/// A process that cannot run any more although it did not reach its end.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockedProcess {
    pub pid: usize,
    pub name: String,
    /// The instruction that blocks.
    pub pos: Option<Pos>,
    /// What the process waits for, e.g. "shared variable `Ready`".
    pub waiting_for: Vec<String>,
}

/// A state of the program. Cloning is cheap: the parts are shared between
/// states, and copied by the step that changes them.
#[derive(Debug, Clone)]
pub struct VM<'a> {
    pub globals: Globals,
    pub channels: Channels<'a>,
    /// Indexed by process id.
    pub running_programs: Vec<Rc<RunningProgramState<'a>>>,
    pub project: &'a CompiledProject,

    /// Same length and order as `running_programs`.
    status: Vec<ProcessStatus<'a>>,
    next_program_id: usize,
    rng: Rng,
}

impl<'a> VM<'a> {
    pub fn new(compiled_project: &'a CompiledProject) -> Self {
        Self {
            globals: Globals::new(&compiled_project.global_memory),
            channels: Channels::new(),
            running_programs: Vec::new(),
            project: compiled_project,
            status: Vec::new(),
            next_program_id: 0,
            rng: Rng::new(),
        }
    }

    pub fn start(&mut self, seed: u64) {
        self.rng = Rng::with_seed(seed);
        self.next_program_id = 1;
        self.run_program("main", 0, Literal::empty_tuple(), None);
    }

    fn run_program(
        &mut self,
        program_name: &str,
        pid: usize,
        args: Literal,
        call_site_pos: Option<Pos>,
    ) {
        assert_eq!(
            self.running_programs.len(),
            pid,
            "process ids are allocated in order"
        );
        self.running_programs.reserve_exact(1);
        self.running_programs.push(Rc::new(RunningProgramState::new(
            self.project,
            pid,
            program_name,
            args,
            call_site_pos,
        )));
        self.status.reserve_exact(1);
        self.status.push(ProcessStatus::Ready);
    }

    /// Wake the parked processes whose dependencies match.
    fn wake(&mut self, is_ready: impl Fn(usize, &WaitDependency) -> bool) {
        for (pid, status) in self.status.iter_mut().enumerate() {
            if matches!(status, ProcessStatus::Waiting(dependency) if is_ready(pid, dependency)) {
                *status = ProcessStatus::Ready;
            }
        }
    }

    /// Apply the effects of a process step on the other processes. Return true
    /// when a property over the shared state may have changed.
    fn process_runtime_actions(&mut self, actions: &[GlobalAction]) -> bool {
        let mut need_to_check_invariants = false;

        for action in actions {
            match action {
                GlobalAction::Wait | GlobalAction::EndProgram => {
                    unreachable!("{action:?} should not be in the list of actions");
                }
                GlobalAction::Deliver(_) => {
                    unreachable!("Deliver is VM-generated and cannot come from a program step")
                }
                GlobalAction::Connect(sender_id, sender_channel) => {
                    self.wake(|pid, dependency| {
                        pid == *sender_id && dependency.channels_connection.contains(sender_channel)
                    });
                }
                GlobalAction::Write(var_name) => {
                    self.wake(|_, dependency| dependency.variables.contains(var_name));
                    need_to_check_invariants = true;
                }
                GlobalAction::StartProgram(name, pid, args, call_site_pos) => {
                    self.run_program(name, *pid, args.clone(), call_site_pos.clone());
                    // Invariants can quantify over the running processes.
                    need_to_check_invariants = true;
                }
                GlobalAction::Exit => {
                    self.running_programs.clear();
                    self.status.clear();
                }
                GlobalAction::Print(_) | GlobalAction::Send(_) | GlobalAction::Broadcast(_) => {}
            }
        }

        need_to_check_invariants
    }

    fn wait_dependencies_satisfied_now(&self, pid: usize, dependencies: &WaitDependency) -> bool {
        dependencies
            .channels_state
            .iter()
            .any(|channel_name| self.channels.has_buffered_message(pid, channel_name))
            || dependencies
                .channels_connection
                .iter()
                .any(|channel_name| self.channels.has_connection_from(pid, channel_name))
    }

    /// Run one transition of process `pid`. Return its actions, and whether
    /// invariants must be checked, or None if the process has ended or blocks.
    ///
    /// This is the only place where a process executes. Without `instructions`,
    /// the actions carry no message contents (see `RunningProgramState::next_global`).
    fn step_process(
        &mut self,
        pid: usize,
        instructions: Option<&mut Vec<&'a Instruction>>,
    ) -> AlthreadResult<Option<(Vec<GlobalAction>, bool)>> {
        let program = Rc::make_mut(&mut self.running_programs[pid]);
        let actions = program.next_global(
            &mut self.globals,
            &mut self.channels,
            &mut self.next_program_id,
            instructions,
        )?;

        if actions.wait {
            if !actions.actions.is_empty() {
                return Err(AlthreadError::new(
                    ErrorType::RuntimeError,
                    None,
                    "A process reached `wait` after producing global actions in the same step. Wait guards must stay side-effect free, and successful wait branches must complete before a later wait is reported.".to_string(),
                ));
            }
            let InstructionType::WaitStart { dependencies, .. } =
                &program.current_instruction()?.control
            else {
                unreachable!("waiting on an instruction that is not a WaitStart instruction")
            };
            if !self.wait_dependencies_satisfied_now(pid, dependencies) {
                self.status[pid] = ProcessStatus::Waiting(dependencies);
            }
            return Ok(None);
        }

        let need_to_check_invariants = self.process_runtime_actions(&actions.actions);
        if actions.end {
            if let Some(status) = self.status.get_mut(pid) {
                *status = ProcessStatus::Ended;
            }
        }
        Ok(Some((actions.actions, need_to_check_invariants)))
    }

    /// Deliver one message, and wake the receiver if it waits for it.
    fn step_delivery(&mut self, link: usize) -> channels::DeliveryInfo<'a> {
        let delivery = self
            .channels
            .deliver(link)
            .expect("pending link must have a deliverable message");
        self.wake(|pid, dependency| {
            pid == delivery.to_program_id
                && dependency.channels_state.contains(delivery.to_channel_name)
        });
        delivery
    }

    fn process_name(&self, pid: usize) -> String {
        self.running_programs
            .get(pid)
            .map_or_else(|| format!("PID_{pid}"), |p| p.name.to_string())
    }

    fn delivery_step_info(
        &self,
        delivery: channels::DeliveryInfo<'a>,
    ) -> ExecutionStepInfo<&'a Instruction> {
        ExecutionStepInfo {
            prog_name: format!(
                "__deliver__ {}#{}",
                delivery.to_channel_name, delivery.to_program_id
            ),
            prog_id: delivery.to_program_id,
            instructions: Vec::new(),
            invariant_error: Ok(()),
            actions: vec![GlobalAction::Deliver(DeliverInfo {
                from: ProcessInfo {
                    process_id: delivery.message.sender,
                    process_name: self.process_name(delivery.from_program_id),
                },
                to: ProcessInfo {
                    process_id: delivery.to_program_id,
                    process_name: self.process_name(delivery.to_program_id),
                },
                channel_name: delivery.to_channel_name.to_string(),
                message: delivery.message.payload.as_ref().clone(),
                sender_clock: delivery.message.clock,
            })],
        }
    }

    /// Execute one scheduled step and describe it. Return None if the process
    /// has ended or blocks.
    fn step(
        &mut self,
        step: ScheduledStep,
        check_invariants: bool,
    ) -> AlthreadResult<Option<ExecutionStepInfo<&'a Instruction>>> {
        let pid = match step {
            ScheduledStep::Program(pid) => pid,
            ScheduledStep::Deliver(link) => {
                let delivery = self.step_delivery(link);
                return Ok(Some(self.delivery_step_info(delivery)));
            }
        };
        let prog_name = self.running_programs[pid].name.to_string();
        let mut instructions = Vec::new();
        let Some((actions, need_to_check_invariants)) =
            self.step_process(pid, Some(&mut instructions))?
        else {
            return Ok(None);
        };
        Ok(Some(ExecutionStepInfo {
            prog_name,
            prog_id: pid,
            instructions,
            actions,
            invariant_error: if check_invariants && need_to_check_invariants {
                self.check_invariants()
            } else {
                Ok(())
            },
        }))
    }

    /// Every step the scheduler may try. Some processes may turn out to block.
    fn scheduled_steps(&self) -> impl Iterator<Item = ScheduledStep> + use<'_, 'a> {
        self.status
            .iter()
            .enumerate()
            .filter(|(_, status)| matches!(status, ProcessStatus::Ready))
            .map(|(pid, _)| ScheduledStep::Program(pid))
            .chain((0..self.channels.pending_link_count()).map(ScheduledStep::Deliver))
    }

    /// The steps to explore from this state: the process that reached its end
    /// has nothing left to do.
    fn explored_steps(&self) -> impl Iterator<Item = ScheduledStep> + use<'_, 'a> {
        self.scheduled_steps().filter(|step| match step {
            ScheduledStep::Program(pid) => !self.running_programs[*pid].has_terminated(),
            ScheduledStep::Deliver(_) => true,
        })
    }

    pub fn next_random(&mut self) -> AlthreadResult<ExecutionStepInfo> {
        let mut candidates: Vec<ScheduledStep> = self.scheduled_steps().collect();
        while !candidates.is_empty() {
            let choice = self.rng.usize(0..candidates.len());
            // Keep the order, so that a seed always gives the same execution.
            if let Some(info) = self.step(candidates.remove(choice), true)? {
                return Ok(info.into_owned());
            }
        }
        Err(self.deadlock_error())
    }

    pub fn next_step_pid(&mut self, pid: usize) -> AlthreadResult<Option<ExecutionStepInfo>> {
        if self.running_programs[pid].has_terminated() {
            return Ok(None);
        }
        Ok(self
            .step(ScheduledStep::Program(pid), true)?
            .map(ExecutionStepInfo::into_owned))
    }

    /// List all the next possible states of the VM.
    pub fn next(&self) -> AlthreadResult<Vec<(ExecutionStepInfo, VM<'a>)>> {
        let mut successors = Vec::new();
        for step in self.explored_steps() {
            let mut vm = self.clone();
            if let Some(info) = vm.step(step, false)? {
                successors.push((info.into_owned(), vm));
            }
        }
        Ok(successors)
    }

    /// List all the next possible states, without describing the steps.
    pub(crate) fn successors(&self) -> AlthreadResult<Vec<(ScheduledStep, Self)>> {
        let mut successors = Vec::new();
        for step in self.explored_steps() {
            let mut vm = self.clone();
            let enabled = match step {
                ScheduledStep::Program(pid) => {
                    let enabled = vm.step_process(pid, None)?.is_some();
                    // The checker keeps the state: do not keep spare capacity.
                    if let (true, Some(program)) = (enabled, vm.running_programs.get_mut(pid)) {
                        Rc::make_mut(program).shrink_to_fit();
                    }
                    enabled
                }
                ScheduledStep::Deliver(link) => {
                    vm.step_delivery(link);
                    true
                }
            };
            if enabled {
                successors.push((step, vm));
            }
        }
        Ok(successors)
    }

    /// Execute a step that is enabled in this state and describe it.
    pub(crate) fn advance(
        &mut self,
        step: ScheduledStep,
    ) -> AlthreadResult<Option<ExecutionStepInfo<&'a Instruction>>> {
        self.step(step, false)
    }

    /// Processes that did not reach their end. In a state without successors,
    /// they are deadlocked.
    pub fn unfinished_processes(&self) -> AlthreadResult<Vec<BlockedProcess>> {
        let mut blocked = Vec::new();
        for (pid, program) in self.running_programs.iter().enumerate() {
            if program.has_terminated() {
                continue;
            }
            // The process may stop before the `await` that blocks it: run it on
            // a copy to find the instruction that blocks and its dependencies.
            let mut vm = self.clone();
            if matches!(vm.status[pid], ProcessStatus::Ready) {
                vm.step_process(pid, None)?;
            }
            let waiting_for = match vm.status.get(pid) {
                Some(ProcessStatus::Waiting(dependencies)) => describe_dependencies(dependencies),
                _ => Vec::new(),
            };
            let pos = vm
                .running_programs
                .get(pid)
                .and_then(|program| program.current_instruction().ok())
                .and_then(|instruction| instruction.pos.clone());
            blocked.push(BlockedProcess {
                pid,
                name: program.name.to_string(),
                pos,
                waiting_for,
            });
        }
        Ok(blocked)
    }

    /// True if some process did not reach its end.
    pub fn has_unfinished_process(&self) -> bool {
        self.running_programs
            .iter()
            .any(|program| !program.has_terminated())
    }

    pub fn deadlock_error(&self) -> AlthreadError {
        match self.unfinished_processes() {
            Ok(blocked) => {
                AlthreadError::new(ErrorType::Deadlock, None, deadlock_message(&blocked))
            }
            Err(error) => error,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.running_programs.is_empty()
            || (self
                .status
                .iter()
                .all(|status| matches!(status, ProcessStatus::Ended))
                && !self.channels.has_pending_deliveries())
    }

    /// The index and position of the first `always` condition that does not hold.
    pub fn violated_invariant(&self) -> AlthreadResult<Option<usize>> {
        for (index, (_deps, read_vars, expr, pos)) in
            self.project.always_conditions.iter().enumerate()
        {
            // A small memory stack with the value of the variables that are read.
            let memory: Memory = read_vars
                .iter()
                .map(|name| self.read_shared(name))
                .collect();
            let condition = expr
                .eval_with_scope(&memory, read_vars, self)
                .map_err(|e| {
                    AlthreadError::new(ErrorType::ExpressionError, Some(pos.clone()), e)
                })?;
            if !condition.is_true() {
                return Ok(Some(index));
            }
        }
        Ok(None)
    }

    pub fn check_invariants(&self) -> AlthreadResult<()> {
        match self.violated_invariant()? {
            None => Ok(()),
            Some(index) => Err(AlthreadError::new(
                ErrorType::InvariantError,
                Some(self.project.always_conditions[index].3.clone()),
                "The invariant is not respected".to_string(),
            )),
        }
    }

    /// True if no condition over the shared variables and the set of processes
    /// can evaluate differently in the two states.
    pub(crate) fn has_same_shared_state(&self, other: &Self) -> bool {
        self.globals.is_shared_with(&other.globals)
            && self.running_programs.len() == other.running_programs.len()
    }

    /// The value of a shared variable, or the processes listed by `$.procs.name`.
    fn read_shared(&self, name: &str) -> Literal {
        match name.strip_prefix("$.procs.") {
            Some(program) => self.processes_named(program),
            None => self.globals[name].clone(),
        }
    }

    /// The list of processes started from the program `name`.
    pub fn processes_named(&self, name: &str) -> Literal {
        Literal::list(
            DataType::Process(name.to_string()),
            self.running_programs
                .iter()
                .filter(|p| p.name == name)
                .map(|p| Literal::Process(p.name.into(), p.id))
                .collect(),
        )
    }
}

fn describe_dependencies(dependencies: &WaitDependency) -> Vec<String> {
    fn sorted<'s>(names: &'s HashSet<String>, what: &'s str) -> impl Iterator<Item = String> + 's {
        names
            .iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(move |name| format!("{what} `{name}`"))
    }
    sorted(&dependencies.channels_state, "a message on channel")
        .chain(sorted(
            &dependencies.channels_connection,
            "a connection of channel",
        ))
        .chain(sorted(&dependencies.variables, "shared variable"))
        .collect()
}

/// Explain which processes are stuck, where, and what they wait for.
pub fn deadlock_message(blocked: &[BlockedProcess]) -> String {
    let mut message = "every remaining process is blocked".to_string();
    for process in blocked {
        message.push_str(&format!("\n- {}#{}", process.name, process.pid));
        if let Some(pos) = &process.pos {
            message.push_str(&format!(" at line {}", pos.line()));
        }
        if !process.waiting_for.is_empty() {
            message.push_str(&format!(" waits for {}", process.waiting_for.join(" or ")));
        }
    }
    message
}

impl VM<'_> {
    /// The scheduling status is not hashed: it follows from the rest of the state.
    fn hash_execution_state<H: Hasher>(&self, state: &mut H) {
        self.globals.hash(state);
        self.next_program_id.hash(state);
        self.running_programs.len().hash(state);
    }

    fn same_execution_state(&self, other: &Self) -> bool {
        self.next_program_id == other.next_program_id
            && self.running_programs.len() == other.running_programs.len()
            && std::ptr::eq(self.project, other.project)
            && self.globals == other.globals
            && self.status.iter().zip(&other.status).all(|statuses| {
                matches!(
                    statuses,
                    (ProcessStatus::Ready, ProcessStatus::Ready)
                        | (ProcessStatus::Ended, ProcessStatus::Ended)
                        | (ProcessStatus::Waiting(_), ProcessStatus::Waiting(_))
                )
            })
    }
}

impl Hash for VM<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash_execution_state(state);
        self.channels.hash(state);
        self.running_programs.hash(state);
    }
}

impl PartialEq for VM<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.same_execution_state(other)
            && self.channels == other.channels
            && self.running_programs == other.running_programs
    }
}

impl Eq for VM<'_> {}

/// State identity within one compiled project, ignoring message trace metadata.
/// The hash is stored because tables hash their keys again when they grow.
pub(crate) struct CheckerState<'a> {
    hash: u64,
    vm: Rc<VM<'a>>,
}

impl<'a> CheckerState<'a> {
    pub(crate) fn new(vm: Rc<VM<'a>>) -> Self {
        let mut hasher = crate::checker::fxhash::FxHasher::default();
        vm.hash_execution_state(&mut hasher);
        vm.channels.hash_execution_state(&mut hasher);
        for program in &vm.running_programs {
            program.hash_execution_state(&mut hasher);
        }
        Self {
            hash: hasher.finish(),
            vm,
        }
    }
}

impl Hash for CheckerState<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

impl PartialEq for CheckerState<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
            && self.vm.same_execution_state(&other.vm)
            && self.vm.channels.same_execution_state(&other.vm.channels)
            && self
                .vm
                .running_programs
                .iter()
                .zip(&other.vm.running_programs)
                .all(|(left, right)| Rc::ptr_eq(left, right) || left.same_execution_state(right))
    }
}

impl Eq for CheckerState<'_> {}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, path::Path};

    use crate::{module_resolver::VirtualFileSystem, parser};

    use super::*;

    fn compile_vm(source: &str) -> VM<'static> {
        let mut input_map = HashMap::new();
        input_map.insert("main.alt".to_string(), source.to_string());

        let ast = parser::parse_ast(source, "main.alt").unwrap();
        let compiled_project = Box::new(
            ast.compile(
                Path::new("main.alt"),
                VirtualFileSystem::new(input_map.clone()),
                &mut input_map,
            )
            .unwrap(),
        );
        let compiled_project = Box::leak(compiled_project);

        let mut vm = VM::new(compiled_project);
        vm.start(0);
        vm
    }

    fn step_program_to_wait_start(vm: &mut VM<'_>, pid: usize) {
        loop {
            let instruction = vm.running_programs[pid]
                .current_instruction()
                .unwrap()
                .control
                .clone();
            if matches!(instruction, InstructionType::WaitStart { .. }) {
                break;
            }
            assert!(vm.next_step_pid(pid).unwrap().is_some());
        }
    }

    fn deliver_pending_message(vm: &mut VM<'_>, to_pid: usize, to_channel: &str) {
        let link = vm
            .channels
            .pending_deliveries()
            .keys()
            .position(|(_, _, pid, channel)| *pid == to_pid && *channel == to_channel)
            .unwrap();
        vm.step_delivery(link);
    }

    #[test]
    fn wait_first_evaluates_all_receive_guards_atomically() {
        let source = r#"
program sender() {}

main {
    let a = run sender();
    let b = run sender();

    channel a.out (int)> self.fromA;
    channel b.out (int)> self.fromB;

  loop await first {
    receive fromA(v) => print("A", v);
    receive fromB(v) => print("B", v);
  }
}
        "#;

        let mut vm = compile_vm(source);
        step_program_to_wait_start(&mut vm, 0);

        let mut executed_instructions = Vec::new();
        let actions = Rc::make_mut(&mut vm.running_programs[0])
            .next_global(
                &mut vm.globals,
                &mut vm.channels,
                &mut vm.next_program_id,
                Some(&mut executed_instructions),
            )
            .unwrap();

        assert!(actions.wait);
        assert_eq!(actions.actions, [] as [GlobalAction; 0]);
        assert!(executed_instructions
            .iter()
            .any(|inst| { inst.control == InstructionType::ChannelPeek("fromA".to_string()) }));
        assert!(executed_instructions
            .iter()
            .any(|inst| { inst.control == InstructionType::ChannelPeek("fromB".to_string()) }));
    }

    #[test]
    fn wait_does_not_park_when_a_watched_channel_already_has_data() {
        let source = r#"
program sender() {
  send out(1);
}

main {
  let a = run sender();
  let b = run sender();

  channel a.out (int)> self.fromA;
  channel b.out (int)> self.fromB;

  loop await first {
    receive fromA(v) => print("A", v);
    receive fromB(v) => print("B", v);
  }
}
        "#;

        let mut vm = compile_vm(source);
        step_program_to_wait_start(&mut vm, 0);

        let _sender_step = vm.next_step_pid(1).unwrap();
        deliver_pending_message(&mut vm, 0, "fromA");

        let step = vm.next_step_pid(0).unwrap();

        assert!(step.is_some());
        assert!(matches!(vm.status[0], ProcessStatus::Ready));
        assert!(step
            .as_ref()
            .unwrap()
            .actions
            .iter()
            .any(|action| matches!(action, GlobalAction::Print(message) if message == "A 1")));
    }

    #[test]
    fn wait_seq_restarts_atomic_evaluation_after_a_successful_block() {
        let source = r#"
shared {
    let Ready = true;
}

main {
    channel self.out (string)> self.in;
    send out("tail");

    await seq {
        (Ready) => {
            print("CASE 1");
            Ready = false;
        }
        receive in(msg) => {
            print("TAIL", msg);
        }
    }
}
                "#;

        let mut vm = compile_vm(source);
        step_program_to_wait_start(&mut vm, 0);
        deliver_pending_message(&mut vm, 0, "in");

        let first_step = vm.next_step_pid(0).unwrap().unwrap();

        assert!(first_step.actions.iter().any(|action| matches!(
            action,
            GlobalAction::Print(message) if message == "CASE 1"
        )));

        let mut saw_tail = first_step.actions.iter().any(|action| {
            matches!(
                action,
                GlobalAction::Print(message) if message == "TAIL tail"
            )
        });
        for _ in 0..4 {
            if saw_tail {
                break;
            }
            let Some(step) = vm.next_step_pid(0).unwrap() else {
                break;
            };
            if step.actions.iter().any(|action| {
                matches!(
                    action,
                    GlobalAction::Print(message) if message == "TAIL tail"
                )
            }) {
                saw_tail = true;
            }
        }

        assert!(saw_tail);
    }

    #[test]
    fn wait_seq_does_not_skip_a_blocked_matched_case() {
        let source = r#"
shared {
    let Ready = true;
}

main {
    channel self.block_out (string)> self.block_in;
    channel self.tail_out (string)> self.tail_in;
    send tail_out("tail");

    await seq {
        (Ready) => {
            await receive block_in(msg) => {
                print("BLOCK", msg);
            }
            Ready = false;
        }
        receive tail_in(msg) => {
            print("TAIL", msg);
        }
    }
}
                "#;

        let mut vm = compile_vm(source);
        step_program_to_wait_start(&mut vm, 0);
        deliver_pending_message(&mut vm, 0, "tail_in");

        let mut observed_actions = Vec::new();
        let mut blocked = false;
        for _ in 0..4 {
            if let Some(step) = vm.next_step_pid(0).unwrap() {
                observed_actions.extend(step.actions);
            } else {
                blocked = true;
                break;
            }
        }

        assert!(blocked);
        assert!(matches!(vm.status[0], ProcessStatus::Waiting(_)));
        assert!(!observed_actions.iter().any(|action| matches!(
            action,
            GlobalAction::Print(message) if message == "TAIL tail"
        )));

        vm.channels.send(
            0,
            "block_out",
            Literal::Tuple(vec![Literal::String("go".to_string())]),
            1,
        );
        deliver_pending_message(&mut vm, 0, "block_in");

        let mut resumed_actions = Vec::new();
        for _ in 0..8 {
            let Some(step) = vm.next_step_pid(0).unwrap() else {
                break;
            };
            resumed_actions.extend(step.actions);
        }

        let print_messages = resumed_actions
            .iter()
            .filter_map(|action| match action {
                GlobalAction::Print(message) => Some(message.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();

        let block_index = print_messages
            .iter()
            .position(|message| *message == "BLOCK go")
            .unwrap();
        let tail_index = print_messages
            .iter()
            .position(|message| *message == "TAIL tail")
            .unwrap();

        assert!(block_index < tail_index);
    }

    #[test]
    fn deadlock_error_formats_blocked_programs_and_exit_marks_vm_finished() {
        let deadlock_source = r"
shared { let Ready = false; }
main {
    await Ready;
}
";
        let mut vm = compile_vm(deadlock_source);
        assert!(vm.next().unwrap().is_empty());
        assert!(!vm.is_finished());
        let err = vm.deadlock_error();
        assert!(matches!(err.error_type, ErrorType::Deadlock));
        assert!(
            err.message
                .contains("main#0 at line 4 waits for shared variable `Ready`"),
            "{}",
            err.message
        );

        // After hitting wait in next_random, deadlock error is returned without panicking.
        let random_err = vm.next_random().unwrap_err();
        assert_eq!(random_err.message, err.message);

        // GlobalAction::Exit removes every process, so the VM is finished.
        vm.process_runtime_actions(&[GlobalAction::Exit]);
        assert!(vm.is_finished());
    }
}
