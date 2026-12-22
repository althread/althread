//! Random execution.

use althread::{
    compiler::CompiledProject,
    error::{AlthreadError, ErrorType},
    vm::VM,
};

use crate::{
    convert::{blocked_processes, runtime_error, step_info, trace_step, vm_state},
    types::{RunOutcome, RunResult, Trace},
};

pub fn run(
    (project, files): (CompiledProject, Vec<String>),
    seed: u64,
    max_steps: usize,
) -> Result<RunResult, AlthreadError> {
    let mut vm = VM::new(&project);
    vm.start(seed);

    let mut trace = Trace {
        initial: vm_state(&vm),
        steps: Vec::new(),
    };
    let mut blocked = Vec::new();
    let (outcome, error) = loop {
        if vm.is_finished() {
            break (RunOutcome::Finished, None);
        }
        if trace.steps.len() == max_steps {
            break (RunOutcome::StepLimit, None);
        }
        let step = match vm.next_random() {
            Ok(step) => step,
            Err(error) if matches!(error.error_type, ErrorType::Deadlock) => {
                blocked = blocked_processes(&vm)?;
                break (RunOutcome::Deadlock, Some(error));
            }
            Err(error) => break (RunOutcome::Error, Some(error)),
        };
        let info = step_info(
            &step.prog_name,
            step.prog_id,
            &step.instructions,
            &step.actions,
        );
        let number = trace.steps.len() + 1;
        trace
            .steps
            .push(trace_step(info, &step.actions, &vm, number));
        if let Err(error) = step.invariant_error {
            break (RunOutcome::Error, Some(error));
        }
    };

    Ok(RunResult {
        files,
        outcome,
        trace,
        error: error.as_ref().map(runtime_error),
        blocked,
    })
}
