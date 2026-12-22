//! Step-by-step execution: the user chooses what happens next.

use althread::{
    compiler::CompiledProject,
    error::{AlthreadError, AlthreadResult},
    vm::{ExecutionStepInfo, VM},
};
use self_cell::self_cell;

use crate::{
    convert::{blocked_processes, runtime_error, step_info, trace_step, vm_state},
    types::{StepInfo, StepSessionStart, StepSessionUpdate, StepStatus},
};

struct Execution<'a> {
    /// The initial state and the state after each step. Never empty.
    states: Vec<VM<'a>>,
    /// The possible steps from the last state.
    next: AlthreadResult<Vec<(ExecutionStepInfo, VM<'a>)>>,
}

self_cell!(
    struct RunningProject {
        owner: CompiledProject,
        #[not_covariant]
        dependent: Execution,
    }
);

pub struct StepByStep {
    files: Vec<String>,
    execution: RunningProject,
}

impl StepByStep {
    pub fn new((project, files): (CompiledProject, Vec<String>)) -> Self {
        let execution = RunningProject::new(project, |project| {
            let mut vm = VM::new(project);
            vm.start(0);
            Execution {
                next: vm.next(),
                states: vec![vm],
            }
        });
        Self { files, execution }
    }

    pub fn start(&self) -> Result<StepSessionStart, AlthreadError> {
        self.execution.with_dependent(|_, execution| {
            Ok(StepSessionStart {
                files: self.files.clone(),
                initial: vm_state(&execution.states[0]),
                status: execution.status()?,
            })
        })
    }

    /// Execute one of the choices of the last status, or return None if it does
    /// not exist.
    pub fn step(&mut self, choice: usize) -> Result<Option<StepSessionUpdate>, AlthreadError> {
        self.execution
            .with_dependent_mut(|_, execution| execution.step(choice))
    }

    /// Go back to the state after the first `steps` steps.
    pub fn rewind(&mut self, steps: usize) -> Result<StepStatus, AlthreadError> {
        self.execution.with_dependent_mut(|_, execution| {
            execution.states.truncate(steps + 1);
            execution.next = execution.last().next();
            execution.status()
        })
    }
}

impl<'a> Execution<'a> {
    fn last(&self) -> &VM<'a> {
        self.states.last().expect("the initial state is kept")
    }

    fn step(&mut self, choice: usize) -> Result<Option<StepSessionUpdate>, AlthreadError> {
        let Ok(next) = &mut self.next else {
            return Ok(None);
        };
        if choice >= next.len() {
            return Ok(None);
        }
        let (step, vm) = next.swap_remove(choice);
        self.next = vm.next();
        self.states.push(vm);
        Ok(Some(StepSessionUpdate {
            step: trace_step(
                describe(&step),
                &step.actions,
                self.last(),
                self.states.len() - 1,
            ),
            status: self.status()?,
        }))
    }

    fn status(&self) -> Result<StepStatus, AlthreadError> {
        let vm = self.last();
        let (choices, next_error) = match &self.next {
            Ok(next) => (next.iter().map(|(step, _)| describe(step)).collect(), None),
            Err(error) => (Vec::new(), Some(runtime_error(error))),
        };
        let is_stuck = choices.is_empty() && next_error.is_none();
        Ok(StepStatus {
            blocked: if is_stuck {
                blocked_processes(vm)?
            } else {
                Vec::new()
            },
            choices,
            error: vm
                .check_invariants()
                .err()
                .map(|error| runtime_error(&error))
                .or(next_error),
        })
    }
}

fn describe(step: &ExecutionStepInfo) -> StepInfo {
    step_info(
        &step.prog_name,
        step.prog_id,
        &step.instructions,
        &step.actions,
    )
}
