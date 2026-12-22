//! Conversion of the interpreter's values to the ones of the editor.

use std::{borrow::Borrow, collections::HashMap};

use althread::{
    ast::token::literal::Literal as VmLiteral,
    error::{AlthreadError, Pos},
    vm::{channels::Message, instruction::Instruction, GlobalAction, SendInfo, VM},
};

use crate::types::{
    BlockedProcess, CallFrame, ChannelState, Literal, MessageEventKind, MessageFlowEvent,
    PendingDelivery, ProgramState, RuntimeErrorInfo, SourceLine, StepInfo, StepKind, TraceStep,
    VMState, VariableInfo, WaitingSend, WebPos,
};

fn web_pos(pos: &Pos) -> WebPos {
    WebPos {
        line: pos.line(),
        col: pos.column(),
        start: pos.start,
        end: pos.end,
        file_path: pos.file_path.clone(),
    }
}

pub fn runtime_error(error: &AlthreadError) -> RuntimeErrorInfo {
    RuntimeErrorInfo {
        pos: error.pos.as_deref().map(web_pos),
        message: error.message.clone(),
        error_type: format!("{:?}", error.error_type),
        stack: error.stack.iter().map(|pos| web_pos(pos)).collect(),
    }
}

pub fn source_line(pos: &Pos) -> SourceLine {
    SourceLine {
        file: pos.file_path.clone(),
        line: pos.line(),
    }
}

fn literal(value: &VmLiteral) -> Literal {
    match value {
        VmLiteral::Null => Literal::Null,
        VmLiteral::Int(n) => Literal::Int(*n),
        VmLiteral::Float(f) => Literal::Float(f.into_inner()),
        VmLiteral::String(s) => Literal::String(s.clone()),
        VmLiteral::Bool(b) => Literal::Bool(*b),
        VmLiteral::List(_, items) => Literal::List(literals(items)),
        VmLiteral::Tuple(items) => Literal::Tuple(literals(items)),
        VmLiteral::Process(name, id) => Literal::Process(name.to_string(), *id),
    }
}

fn literals(values: &[VmLiteral]) -> Vec<Literal> {
    values.iter().map(literal).collect()
}

fn payloads<'m>(messages: impl IntoIterator<Item = &'m Message>) -> Vec<Literal> {
    messages
        .into_iter()
        .map(|message| literal(&message.payload))
        .collect()
}

fn process_state(vm: &VM, pid: usize) -> ProgramState {
    let program = &vm.running_programs[pid];
    let (memory, instruction_pointer, clock) = program.current_state();
    let call_frames = program.call_frames();
    let has_ended = program.current_instruction().is_ok_and(Instruction::is_end);
    let location = |pos: &Pos| {
        if has_ended {
            // The position is the whole program: it ends at its closing brace.
            source_line(&Pos::new(
                pos.file_path.clone(),
                pos.end.saturating_sub(1),
                pos.end,
            ))
        } else {
            source_line(pos)
        }
    };
    let mut memory_end = memory.len();
    let mut frames = Vec::with_capacity(call_frames.len());
    for frame in &call_frames {
        let mut variables = HashMap::new();
        if frame.function.is_none() {
            if let Some(debug) = vm.project.program_debug_info.get(program.name) {
                for variable in &debug.local_variables {
                    let in_scope = variable.scope_start_ip <= frame.instruction_pointer
                        && variable
                            .scope_end_ip
                            .is_none_or(|end| frame.instruction_pointer < end);
                    if let (true, Some(value)) = (in_scope, memory.get(variable.stack_index)) {
                        variables.insert(
                            variable.name.clone(),
                            VariableInfo {
                                value: literal(value),
                                var_type: variable.datatype.to_string(),
                            },
                        );
                    }
                }
            }
        }
        let start = frame.memory_start.min(memory_end);
        frames.push(CallFrame {
            function: frame.function.unwrap_or(program.name).to_string(),
            instruction_pointer: frame.instruction_pointer,
            location: frame.pos.map(location),
            variables,
            memory: literals(&memory[start..memory_end]),
        });
        memory_end = start;
    }

    ProgramState {
        pid,
        name: program.name.to_string(),
        instruction_pointer,
        memory: literals(memory),
        clock,
        location: call_frames[0].pos.map(location),
        frames,
    }
}

pub fn vm_state(vm: &VM) -> VMState {
    VMState {
        globals: vm
            .globals
            .iter()
            .map(|(name, value)| (name.to_string(), literal(value)))
            .collect(),
        channels: vm
            .channels
            .state()
            .iter()
            .map(|((pid, name), messages)| ChannelState {
                pid: *pid,
                name: (*name).to_string(),
                values: payloads(messages.iter()),
            })
            .collect(),
        pending_deliveries: vm
            .channels
            .pending_deliveries()
            .iter()
            .map(
                |((from_pid, from_channel, to_pid, to_channel), messages)| PendingDelivery {
                    from_pid: *from_pid,
                    from_channel: (*from_channel).to_string(),
                    to_pid: *to_pid,
                    to_channel: (*to_channel).to_string(),
                    values: payloads(messages.iter()),
                },
            )
            .collect(),
        waiting_send: vm
            .channels
            .waiting_send()
            .iter()
            .map(|((pid, name), messages)| WaitingSend {
                pid: *pid,
                name: (*name).to_string(),
                values: payloads(messages.iter()),
            })
            .collect(),
        locals: (0..vm.running_programs.len())
            .map(|pid| process_state(vm, pid))
            .collect(),
    }
}

/// Describe a step from what the interpreter reports about it.
pub fn step_info<I: Borrow<Instruction>>(
    process: &str,
    pid: usize,
    instructions: &[I],
    actions: &[GlobalAction],
) -> StepInfo {
    if let [GlobalAction::Deliver(delivery)] = actions {
        return StepInfo {
            kind: StepKind::Deliver,
            process: delivery.to.process_name.clone(),
            pid,
            lines: Vec::new(),
            instructions: vec![format!(
                "deliver {} <- {}#{} : {}",
                delivery.channel_name,
                delivery.from.process_name,
                delivery.from.process_id,
                delivery.message
            )],
        };
    }
    let mut lines = Vec::new();
    // The end of a program is implicit: its closing brace is not worth showing.
    let visible = instructions.iter().map(Borrow::borrow);
    for pos in visible
        .filter(|i| !i.is_end())
        .filter_map(|i| i.pos.as_ref())
    {
        let line = source_line(pos);
        if line.line > 0 && !lines.contains(&line) {
            lines.push(line);
        }
    }
    StepInfo {
        kind: if instructions.is_empty() {
            StepKind::Stutter
        } else {
            StepKind::Run
        },
        process: process.to_string(),
        pid,
        lines,
        instructions: instructions
            .iter()
            .map(|i| i.borrow().to_string())
            .collect(),
    }
}

/// Describe the step number `step` (from 1), that leads to the state `vm`.
pub fn trace_step(info: StepInfo, actions: &[GlobalAction], vm: &VM, step: usize) -> TraceStep {
    let mut output = Vec::new();
    let mut messages = Vec::new();
    let send = |send: &SendInfo| MessageFlowEvent {
        kind: MessageEventKind::Send,
        sender: send.from.process_id,
        receiver: vm
            .channels
            .connections()
            .iter()
            .find(|((pid, channel), _)| {
                *pid == send.from.process_id && *channel == send.to.channel_name
            })
            .map(|(_, (receiver, _))| *receiver),
        channel: send.to.channel_name.clone(),
        message: send.message.to_string(),
        number: send.n_msg,
        process: send.from.process_name.clone(),
        step,
        lines: info.lines.clone(),
    };
    for action in actions {
        match action {
            GlobalAction::Print(text) => output.push(text.clone()),
            GlobalAction::Send(message) => messages.push(send(message)),
            GlobalAction::Broadcast(broadcast) => messages.extend(broadcast.iter().map(send)),
            GlobalAction::Deliver(delivery) => messages.push(MessageFlowEvent {
                kind: MessageEventKind::Receive,
                sender: delivery.from.process_id,
                receiver: Some(delivery.to.process_id),
                channel: delivery.channel_name.clone(),
                message: delivery.message.to_string(),
                number: delivery.sender_clock,
                process: delivery.to.process_name.clone(),
                step,
                lines: Vec::new(),
            }),
            _ => {}
        }
    }
    TraceStep {
        info,
        output,
        messages,
        state: vm_state(vm),
    }
}

/// The processes that did not end, in a state where nothing can happen.
pub fn blocked_processes(vm: &VM) -> Result<Vec<BlockedProcess>, AlthreadError> {
    Ok(vm
        .unfinished_processes()?
        .into_iter()
        .map(|process| BlockedProcess {
            pid: process.pid,
            name: process.name,
            location: process.pos.as_ref().map(source_line),
            waiting_for: process.waiting_for,
        })
        .collect())
}
