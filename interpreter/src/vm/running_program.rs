use std::{
    hash::{Hash, Hasher},
    rc::Rc,
};

use crate::{
    ast::token::{datatype::DataType, literal::Literal},
    compiler::{stdlib::invoke_interface_method, CompiledProject},
    error::{AlthreadError, AlthreadResult, ErrorType, Pos},
};

use super::{
    channels::Channels,
    instruction::{Instruction, InstructionType},
    str_to_expr_error, GlobalAction, GlobalActions, Globals, Memory,
};

#[derive(Debug, Clone)]
struct StackFrame<'a> {
    return_ip: usize,                   // the instruction pointer to return to
    caller_fp: usize,                   // the frame pointer of the caller
    caller_code: &'a [Instruction],     // the code of the caller
    expected_return_type: &'a DataType, // the expected return type of the function
    pos: Option<&'a Pos>, // the position in the source code where this frame was created
}

impl PartialEq for StackFrame<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.return_ip == other.return_ip
            && self.caller_fp == other.caller_fp
            && std::ptr::eq(self.caller_code, other.caller_code)
            && self.expected_return_type == other.expected_return_type
    }
}

impl Hash for StackFrame<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.return_ip.hash(state);
        self.caller_fp.hash(state);
        self.caller_code.as_ptr().hash(state);
        self.caller_code.len().hash(state);
        self.expected_return_type.hash(state);
    }
}

/// An active function call of a process, or the body of its program.
#[derive(Debug)]
pub struct CallFrame<'a> {
    /// None for the program body.
    pub function: Option<&'a str>,
    pub instruction_pointer: usize,
    pub pos: Option<&'a Pos>,
    /// Index in the memory of the process of the first value of this frame.
    pub memory_start: usize,
}

#[derive(Debug, Clone)]
pub struct RunningProgramState<'a> {
    pub name: &'a str,

    memory: Memory,
    current_code: &'a [Instruction],
    instruction_pointer: usize,
    pub id: usize,
    pub clock: usize, //counts number of send event

    call_site_pos: Option<Rc<Pos>>, // Where this program was called from

    project: &'a CompiledProject,
    call_stack: Vec<StackFrame<'a>>,
    frame_pointer: usize,
}

impl PartialEq for RunningProgramState<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.clock == other.clock && self.same_execution_state(other)
    }
}

impl Hash for RunningProgramState<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash_execution_state(state);
        self.clock.hash(state);
    }
}

impl<'a> RunningProgramState<'a> {
    pub(super) fn same_execution_state(&self, other: &Self) -> bool {
        self.id == other.id
            && self.memory == other.memory
            && self.name == other.name
            && self.instruction_pointer == other.instruction_pointer
            && std::ptr::eq(self.current_code, other.current_code)
            && self.frame_pointer == other.frame_pointer
            && self.call_stack == other.call_stack
    }

    pub(super) fn hash_execution_state<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.memory.hash(state);
        self.name.hash(state);
        self.instruction_pointer.hash(state);
        self.current_code.as_ptr().hash(state);
        self.current_code.len().hash(state);
        self.frame_pointer.hash(state);
        self.call_stack.hash(state);
    }

    fn destructure_tuple_at_offset(
        &mut self,
        tuple_offset: usize,
        pos: Option<Pos>,
    ) -> AlthreadResult<()> {
        let size = self.memory.len();
        if tuple_offset >= size {
            let e = AlthreadError::new(
                ErrorType::RuntimeError,
                pos,
                format!(
                    "Cannot destructure tuple at stack offset {}: stack has only {} values",
                    tuple_offset, size
                ),
            );
            return Err(self.build_error_stack(e));
        }

        let index = size - 1 - tuple_offset;
        let tuple = self.memory.remove(index).into_tuple().map_err(|message| {
            let e = AlthreadError::new(ErrorType::TypeError, pos.clone(), message);
            self.build_error_stack(e)
        })?;

        for (insertion_index, value) in tuple.into_iter().enumerate() {
            self.memory.insert(index + insertion_index, value);
        }

        Ok(())
    }

    fn call_interface_method_on_literal(
        &self,
        name: &str,
        receiver: &mut Literal,
        mut args: Literal,
        pos: Option<Pos>,
    ) -> AlthreadResult<(Literal, bool)> {
        invoke_interface_method(self.project.stdlib.as_ref(), name, receiver, &mut args, pos)
            .map_err(|e| self.build_error_stack(e))
    }

    fn call_interface_method(
        &mut self,
        name: &str,
        receiver_mem_idx: usize,
        args: Literal,
        pos: Option<Pos>,
    ) -> AlthreadResult<Literal> {
        let mut lit = self
            .memory
            .get(receiver_mem_idx)
            .expect("Panic: stack is empty, cannot perform method call")
            .clone();

        let (ret, _mutates_receiver) =
            self.call_interface_method_on_literal(name, &mut lit, args, pos)?;
        self.memory[receiver_mem_idx] = lit;

        Ok(ret)
    }

    /// Start the program called `name` in the compiled project.
    pub fn new(
        project: &'a CompiledProject,
        id: usize,
        name: &str,
        args: Literal,
        call_site_pos: Option<Pos>,
    ) -> Self {
        let (name, code) = project
            .programs_code
            .get_key_value(name)
            .unwrap_or_else(|| panic!("program '{name}' not found"));
        let has_arguments = match &args {
            Literal::Tuple(values) => !values.is_empty(),
            _ => panic!("args should be a tuple"),
        };

        Self {
            id,
            name,
            memory: if has_arguments {
                vec![args]
            } else {
                Vec::new()
            },
            current_code: &code.instructions,
            instruction_pointer: 0,
            clock: 0,
            project,
            call_stack: Vec::new(),
            frame_pointer: 0,
            call_site_pos: call_site_pos.map(Rc::new),
        }
    }

    pub(super) fn shrink_to_fit(&mut self) {
        self.memory.shrink_to_fit();
        self.call_stack.shrink_to_fit();
    }

    pub fn build_error_stack(&self, mut error: AlthreadError) -> AlthreadError {
        // Push the current instruction context
        if let Some(pos) = self.current_instruction().ok().and_then(|i| i.pos.clone()) {
            error.push_stack(pos);
        }

        // Push function call stack
        for frame in self.call_stack.iter().rev() {
            if let Some(pos) = frame.pos {
                error.push_stack(pos.clone());
            }
        }

        // Push program call context
        if let Some(call_pos) = &self.call_site_pos {
            error.push_stack(call_pos.as_ref().clone());
        }

        error
    }

    pub fn current_state(&self) -> (&Memory, usize, usize) {
        (&self.memory, self.instruction_pointer, self.clock)
    }

    /// The active function calls, innermost first. The last one is the body of
    /// the program itself.
    pub fn call_frames(&self) -> Vec<CallFrame<'a>> {
        let instruction = self.current_code.get(self.instruction_pointer);
        let mut frames = vec![CallFrame {
            function: self.function_name(self.current_code),
            instruction_pointer: self.instruction_pointer,
            pos: instruction.and_then(|instruction| instruction.pos.as_ref()),
            memory_start: self.frame_pointer,
        }];
        frames.extend(self.call_stack.iter().rev().map(|frame| CallFrame {
            function: self.function_name(frame.caller_code),
            instruction_pointer: frame.return_ip,
            pos: frame.pos,
            memory_start: frame.caller_fp,
        }));
        frames
    }

    /// The name of the function that contains `code`, or None for the program body.
    fn function_name(&self, code: &[Instruction]) -> Option<&'a str> {
        self.project
            .user_functions
            .iter()
            .find(|(_, function)| std::ptr::eq(function.body.as_slice(), code))
            .map(|(name, _)| name.as_str())
    }

    pub fn current_instruction(&self) -> AlthreadResult<&'a Instruction> {
        self.current_code
            .get(self.instruction_pointer)
            .ok_or_else(|| {
                AlthreadError::new(
                    ErrorType::InstructionNotAllowed,
                    None,
                    format!(
                "the current instruction pointer points to no instruction (pointer:{}, program:{})",
                self.instruction_pointer, self.name
            ),
                )
            })
    }

    pub fn has_terminated(&self) -> bool {
        if let Ok(inst) = self.current_instruction() {
            inst.is_end()
        } else {
            true
        }
    }

    /// Run the instructions up to the next global one, which form a single
    /// transition of the program. Executed instructions are appended to
    /// `instructions` when a trace is wanted; otherwise the actions only tell
    /// their kind, without the printed text or the message contents.
    pub(super) fn next_global(
        &mut self,
        globals: &mut Globals,
        channels: &mut Channels<'a>,
        next_pid: &mut usize,
        mut instructions: Option<&mut Vec<&'a Instruction>>,
    ) -> AlthreadResult<GlobalActions> {
        let record_trace = instructions.is_some();
        let mut actions = Vec::new();
        let mut wait = false;
        let mut end = false;
        loop {
            let (at_wait, at_end) = self.next_atomic(
                globals,
                channels,
                next_pid,
                record_trace,
                &mut actions,
                instructions.as_deref_mut(),
            )?;

            if at_wait {
                wait = true;
                break;
            }
            if at_end {
                end = true;
                break;
            }
            if self.is_next_instruction_global() {
                break;
            }
        }
        Ok(GlobalActions { actions, wait, end })
    }

    pub fn is_next_instruction_global(&mut self) -> bool {
        self.current_instruction()
            .map_or(true, |inst| !inst.control.is_local())
    }

    fn next_atomic(
        &mut self,
        globals: &mut Globals,
        channels: &mut Channels<'a>,
        next_pid: &mut usize,
        record_trace: bool,
        actions: &mut Vec<GlobalAction>,
        mut instructions: Option<&mut Vec<&'a Instruction>>,
    ) -> AlthreadResult<(bool, bool)> {
        // if the next instruction is not the start of an atomic block, we execute the next instruction
        if !self.current_instruction()?.is_atomic_start() {
            if let Some(insts) = instructions.as_deref_mut() {
                insts.push(self.current_instruction()?);
            }
            let action = self.next(globals, channels, next_pid, record_trace)?;
            if let Some(action) = action {
                if action == GlobalAction::Wait {
                    return Ok((true, false));
                } else if action == GlobalAction::EndProgram {
                    return Ok((false, true));
                }
                actions.push(action);
            }
            return Ok((false, false));
        }
        // else we execute all the instructions until the end of the atomic block
        loop {
            if let Some(insts) = instructions.as_deref_mut() {
                insts.push(self.current_instruction()?);
            }
            let action = self.next(globals, channels, next_pid, record_trace)?;
            if let Some(action) = action {
                if action == GlobalAction::Wait {
                    return Ok((true, false));
                }
                actions.push(action);
            }
            if self.current_instruction()?.is_atomic_end() {
                break;
            }
        }
        Ok((false, false))
    }

    fn next(
        &mut self,
        globals: &mut Globals,
        channels: &mut Channels<'a>,
        next_pid: &mut usize,
        record_trace: bool,
    ) -> AlthreadResult<Option<GlobalAction>> {
        let cur_inst = self.current_instruction()?;

        let mut action = None;

        // debug current instruction
        //println!("Program '{}' (pid {}) executing instruction at {}: {}", self.name, self.id, self.instruction_pointer, cur_inst.control);

        let pos_inc = match &cur_inst.control {
            InstructionType::Empty => 1,
            InstructionType::AtomicStart => 1,
            InstructionType::AtomicEnd => 1,
            InstructionType::Label { .. } => 1,
            InstructionType::Break {
                unstack_len, jump, ..
            } => {
                for _ in 0..*unstack_len {
                    self.memory.pop();
                }
                *jump
            }
            InstructionType::JumpIf {
                jump_false,
                unstack_len,
            } => {
                let cond = self.memory.last().unwrap().is_true();
                for _ in 0..*unstack_len {
                    self.memory.pop();
                }
                if cond {
                    1
                } else {
                    *jump_false
                }
            }
            InstructionType::Jump(jump) => *jump,
            InstructionType::Expression(exp) => {
                let lit = exp.eval(&self.memory).map_err(|msg| {
                    let e =
                        AlthreadError::new(ErrorType::ExpressionError, cur_inst.pos.clone(), msg);
                    self.build_error_stack(e)
                })?;
                self.memory.push(lit);
                1
            }
            InstructionType::ExpressionAndCleanup {
                expression,
                unstack_len,
            } => {
                let lit = expression.eval(&self.memory).map_err(|msg| {
                    let e =
                        AlthreadError::new(ErrorType::ExpressionError, cur_inst.pos.clone(), msg);
                    self.build_error_stack(e)
                })?;
                // Pop the temporary values from function calls from the stack.
                for _ in 0..*unstack_len {
                    self.memory.pop();
                }
                // Push the final result of the expression.
                self.memory.push(lit);
                1
            }
            InstructionType::MakeTupleAndCleanup {
                elements,
                unstack_len,
            } => {
                let mut evaluated_elements = Vec::new();

                for expr_node in elements {
                    let val = expr_node.eval(&self.memory).map_err(|msg| {
                        let e = AlthreadError::new(
                            ErrorType::ExpressionError,
                            cur_inst.pos.clone(),
                            msg,
                        );
                        self.build_error_stack(e)
                    })?;
                    evaluated_elements.push(val);
                }

                for _ in 0..*unstack_len {
                    if self.memory.pop().is_none() {
                        let e = AlthreadError::new(
                            ErrorType::RuntimeError,
                            cur_inst.pos.clone(),
                            "Stack underflow during tuple cleanup.".to_string(),
                        );
                        return Err(self.build_error_stack(e));
                    }
                }

                self.memory.push(Literal::Tuple(evaluated_elements));
                1
            }
            InstructionType::GlobalReads { variables, .. } => {
                for var_name in variables {
                    self.memory.push(globals[var_name.as_str()].clone());
                }
                1
            }
            InstructionType::GlobalAssignment {
                identifier,
                operator,
                unstack_len,
            } => {
                let lit = self
                    .memory
                    .last()
                    .expect("Panic: stack is empty, cannot perform assignment")
                    .clone();
                for _ in 0..*unstack_len {
                    self.memory.pop();
                }

                let lit = operator
                    .apply(&globals[identifier.as_str()], &lit)
                    .map_err(str_to_expr_error(cur_inst.pos.clone()))?;

                globals.set(identifier, lit);
                action = Some(GlobalAction::Write(identifier.clone()));
                1
            }
            InstructionType::LocalAssignment {
                index,
                unstack_len,
                operator,
            } => {
                let lit = self
                    .memory
                    .last()
                    .expect("Panic: stack is empty, cannot perform assignment")
                    .clone();
                for _ in 0..*unstack_len {
                    self.memory.pop();
                }

                let len = self.memory.len();

                self.memory[len - 1 - index] = operator
                    .apply(&self.memory[len - 1 - *index], &lit)
                    .map_err(str_to_expr_error(cur_inst.pos.clone()))?;
                1
            }
            InstructionType::Unstack { unstack_len } => {
                for _ in 0..*unstack_len {
                    self.memory.pop();
                }
                1
            }
            InstructionType::Declaration { unstack_len } => {
                let lit = self
                    .memory
                    .last()
                    .expect("Panic: stack is empty, cannot perform declaration with value")
                    .clone();
                for _ in 0..*unstack_len {
                    self.memory.pop();
                }
                self.memory.push(lit);
                1
            }
            InstructionType::RunCall { name, unstack_len } => {
                let args = self
                    .memory
                    .last()
                    .expect("Panic: stack is empty, cannot run call")
                    .clone();
                for _ in 0..*unstack_len {
                    self.memory.pop();
                }
                self.memory
                    .push(Literal::Process(name.as_str().into(), *next_pid));
                action = Some(GlobalAction::StartProgram(
                    name.clone(),
                    *next_pid,
                    args,
                    cur_inst.pos.clone(),
                ));
                *next_pid += 1;
                1
            }
            InstructionType::EndProgram => {
                if self.call_stack.is_empty() {
                    action = Some(GlobalAction::EndProgram);
                    0
                } else {
                    let return_value = Literal::Null;
                    let frame = self.call_stack.pop().unwrap();
                    self.memory.truncate(self.frame_pointer);
                    self.frame_pointer = frame.caller_fp;
                    self.instruction_pointer = frame.return_ip;
                    self.current_code = frame.caller_code;
                    self.memory.push(return_value);
                    0
                }
            }
            InstructionType::Return { has_value } => {
                let return_value = if *has_value {
                    self.memory
                        .pop()
                        .expect("Stack empty, expected return value")
                } else {
                    Literal::Null
                };

                // get the frame to restore caller state
                let frame = self
                    .call_stack
                    .pop()
                    .expect("Panic: stack is empty, cannot perform return");

                if return_value.get_datatype() != *frame.expected_return_type {
                    let e = AlthreadError::new(
                        ErrorType::FunctionReturnTypeMismatch,
                        cur_inst.pos.clone(),
                        format!(
                            "expected {:?}, got {:?}",
                            frame.expected_return_type,
                            return_value.get_datatype()
                        ),
                    );
                    return Err(self.build_error_stack(e));
                }

                // clean up the memory to the frame pointer
                self.memory.truncate(self.frame_pointer);

                // restore the frame pointer and instruction pointer
                self.frame_pointer = frame.caller_fp;
                self.instruction_pointer = frame.return_ip;

                // restore the current code to the caller's code
                self.current_code = frame.caller_code;

                self.memory.push(return_value);
                0
            }
            InstructionType::FnCall {
                name, unstack_len, ..
            } => {
                match name.as_str() {
                    "print" => {
                        if record_trace {
                            let lit = self
                                .memory
                                .last()
                                .expect("Panic: stack is empty, cannot perform function call")
                                .clone();

                            for _ in 0..*unstack_len {
                                self.memory.pop();
                            }

                            let str_val = lit
                                .into_tuple()
                                .unwrap_or_default()
                                .iter()
                                .map(std::string::ToString::to_string)
                                .collect::<Vec<_>>()
                                .join(" ");
                            action = Some(GlobalAction::Print(str_val));
                        } else {
                            for _ in 0..*unstack_len {
                                self.memory.pop();
                            }
                            action = Some(GlobalAction::Print(String::new()));
                        }
                        self.memory.push(Literal::Null);

                        1
                    }
                    "assert" => {
                        let lit = self
                            .memory
                            .last()
                            .expect("Panic: stack is empty, cannot perform function call.")
                            .clone();

                        for _ in 0..*unstack_len {
                            self.memory.pop();
                        }

                        let args = lit
                            .into_tuple()
                            .expect("assert expects a tuple as argument");
                        let condition = &args[0];
                        let message = &args[1];

                        if !condition.is_true() {
                            let e = AlthreadError::new(
                                ErrorType::AssertionFailed,
                                cur_inst.pos.clone(),
                                format!("Assertion failed: {}", message),
                            );
                            return Err(self.build_error_stack(e));
                        }
                        self.memory.push(Literal::Null);
                        1
                    }
                    _ => {
                        if let Some(func_def) = self.project.user_functions.get(name) {
                            let args_tuple_lit = self.memory.pop().unwrap();

                            let arg_values = match args_tuple_lit {
                                Literal::Tuple(v) => v,
                                _ => {
                                    // should never happen
                                    return Err(AlthreadError::new(
                                        ErrorType::RuntimeError,
                                        cur_inst.pos.clone(),
                                        format!("function {} expects a tuple as argument", name),
                                    ));
                                }
                            };

                            // store the current state in the call stack
                            self.call_stack.push(StackFrame {
                                return_ip: self.instruction_pointer + 1,
                                caller_fp: self.frame_pointer,
                                caller_code: self.current_code,
                                expected_return_type: &func_def.return_type,
                                pos: cur_inst.pos.as_ref(),
                            });

                            self.frame_pointer = self.memory.len();

                            for arg in arg_values {
                                self.memory.push(arg);
                            }

                            self.current_code = &func_def.body;
                            self.instruction_pointer = 0;

                            0
                        } else {
                            let e = AlthreadError::new(
                                ErrorType::UndefinedFunction,
                                cur_inst.pos.clone(),
                                format!("undefined function {}", name),
                            );

                            return Err(self.build_error_stack(e));
                        }
                    }
                }
            }
            InstructionType::MethodCall {
                name,
                receiver_idx,
                unstack_len,
                drop_receiver,
                arguments,
                global_receiver,
            } => {
                let args = match &arguments {
                    None => self
                        .memory
                        .last()
                        .expect("Panic: stack is empty, cannot perform method call")
                        .clone(),
                    Some(offsets) => {
                        let top = self.memory.len() - 1;
                        Literal::Tuple(
                            offsets
                                .iter()
                                .map(|offset| self.memory[top - offset].clone())
                                .collect(),
                        )
                    }
                };
                let ret = if let Some(global_name) = global_receiver {
                    let mut receiver = globals[global_name.as_str()].clone();

                    let (ret, mutates_receiver) = self.call_interface_method_on_literal(
                        name,
                        &mut receiver,
                        args,
                        cur_inst.pos.clone(),
                    )?;

                    if mutates_receiver {
                        globals.set(global_name, receiver);
                        action = Some(GlobalAction::Write(global_name.clone()));
                    }

                    ret
                } else {
                    let receiver_mem_idx = self.memory.len() - 1 - *receiver_idx;
                    self.call_interface_method(name, receiver_mem_idx, args, cur_inst.pos.clone())?
                };

                for _ in 0..*unstack_len {
                    self.memory.pop();
                }

                if *drop_receiver && self.memory.pop().is_none() {
                    let e = AlthreadError::new(
                        ErrorType::RuntimeError,
                        cur_inst.pos.clone(),
                        "Stack underflow during method call cleanup.".to_string(),
                    );
                    return Err(self.build_error_stack(e));
                }

                self.memory.push(ret);
                1
            }
            InstructionType::WaitStart { .. } => 1,
            InstructionType::Wait {
                unstack_len, jump, ..
            } => {
                let cond = self.memory.last().unwrap().is_true();
                for _ in 0..*unstack_len {
                    self.memory.pop();
                }
                if cond {
                    1
                } else {
                    action = Some(GlobalAction::Wait);
                    *jump
                }
            }
            InstructionType::DestructureTuple { tuple_offset } => {
                self.destructure_tuple_at_offset(*tuple_offset, cur_inst.pos.clone())?;
                1
            }

            InstructionType::Push(literal) => {
                self.memory.push(literal.clone());
                1
            }
            InstructionType::Send {
                channel_name,
                unstack_len,
            } => {
                let value = self
                    .memory
                    .last()
                    .expect("Panic: stack is empty, cannot send")
                    .clone();

                for _ in 0..*unstack_len {
                    self.memory.pop();
                }
                self.clock += 1;
                if record_trace {
                    channels.send(self.id, channel_name, value.clone(), self.clock);
                    action = Some(GlobalAction::Send(crate::vm::SendInfo {
                        from: crate::vm::ProcessInfo {
                            process_id: self.id,
                            process_name: self.name.to_string(),
                        },
                        to: crate::vm::ChannelInfo {
                            channel_name: channel_name.clone(),
                        },
                        message: value,
                        n_msg: self.clock,
                    }));
                } else {
                    channels.send(self.id, channel_name, value, self.clock);
                    action = Some(GlobalAction::Broadcast(Vec::new()));
                }
                1
            }
            InstructionType::Broadcast {
                channel_name: pattern,
                unstack_len,
            } => {
                let value = self
                    .memory
                    .last()
                    .expect("Panic: stack is empty, cannot broadcast")
                    .clone();

                for _ in 0..*unstack_len {
                    self.memory.pop();
                }

                let targets = channels.broadcast_targets(self.id, pattern);

                if record_trace {
                    let mut send_infos = Vec::with_capacity(targets.len());

                    for name in targets {
                        self.clock += 1;
                        channels.send(self.id, name, value.clone(), self.clock);
                        send_infos.push(crate::vm::SendInfo {
                            from: crate::vm::ProcessInfo {
                                process_id: self.id,
                                process_name: self.name.to_string(),
                            },
                            to: crate::vm::ChannelInfo {
                                channel_name: name.to_string(),
                            },
                            message: value.clone(),
                            n_msg: self.clock,
                        });
                    }

                    action = Some(GlobalAction::Broadcast(send_infos));
                } else {
                    for name in targets {
                        self.clock += 1;
                        channels.send(self.id, name, value.clone(), self.clock);
                    }
                    action = Some(GlobalAction::Broadcast(Vec::new()));
                }
                1
            }
            InstructionType::ChannelPeek(channel_name) => {
                let values = channels.peek(self.id, channel_name);
                match values {
                    Some(value) => {
                        // value must be a tuple, and we destructure it on the stack
                        for v in value
                            .clone()
                            .into_tuple()
                            .expect("Panic: cannot convert peeked value to tuple")
                        {
                            self.memory.push(v);
                        }
                        self.memory.push(Literal::Bool(true));
                    }
                    None => {
                        self.memory.push(Literal::Bool(false));
                    }
                }
                1
            }
            InstructionType::ChannelPop(channel_name) => {
                channels.pop(self.id, channel_name);
                1
            }
            InstructionType::Connect {
                sender_pid,
                sender_channel,
                receiver_pid,
                receiver_channel,
            } => {
                let sender_pid = match *sender_pid {
                    None => self.id,
                    Some(idx) => self
                        .memory
                        .get(self.memory.len() - 1 - idx)
                        .expect("Panic: stack is empty, cannot connect")
                        .clone()
                        .to_pid()
                        .expect("Panic: cannot convert to pid"),
                };

                let receiver_pid = match receiver_pid {
                    None => self.id,
                    Some(idx) => self
                        .memory
                        .get(self.memory.len() - 1 - idx)
                        .expect("Panic: stack is empty, cannot connect")
                        .clone()
                        .to_pid()
                        .expect("Panic: cannot convert to pid"),
                };

                channels
                    .connect(sender_pid, sender_channel, receiver_pid, receiver_channel)
                    .map_err(|msg| {
                        AlthreadError::new(
                            ErrorType::RuntimeError,
                            cur_inst.pos.clone(),
                            format!("Failed to connect channels: {}", msg),
                        )
                    })?;

                // Notify globally that the connection exists so any sender waiting for this connection can resume.
                action = Some(GlobalAction::Connect(sender_pid, sender_channel.clone()));
                1
            }
            InstructionType::CreateListFromStack {
                element_count,
                element_type,
            } => {
                // Pop elements from the stack and create a list
                let mut elements = Vec::new();
                for _ in 0..*element_count {
                    let element = self
                        .memory
                        .pop()
                        .expect("Panic: stack is empty, cannot create list");

                    elements.insert(0, element); // Insert at beginning to maintain order
                }

                // Use the provided element type
                let list = Literal::list(element_type.clone(), elements);
                self.memory.push(list);
                1
            }
            InstructionType::ConvertEmptyListType { to_element_type } => {
                // Convert the type of an empty list on top of stack
                let list = self
                    .memory
                    .pop()
                    .expect("Panic: stack is empty, cannot convert list type");

                if let Literal::List(current_type, elements) = list {
                    if elements.is_empty() {
                        // Only convert empty lists
                        let new_list = Literal::list(to_element_type.clone(), Vec::new());
                        self.memory.push(new_list);
                    } else {
                        // Non-empty lists keep their current type
                        let old_list = Literal::List(current_type, elements);
                        self.memory.push(old_list);
                    }
                } else {
                    panic!(
                        "Expected list on stack for type conversion, but found: {:?}",
                        list
                    );
                }
                1
            }
            InstructionType::Exit => panic!("Instruction 'Exit' not implemented"),
        };
        let new_pos = (self.instruction_pointer as i64) + pos_inc;
        if new_pos < 0 {
            return Err(AlthreadError::new(
                ErrorType::RuntimeError,
                None,
                "instruction pointer is becomming negative".to_string(),
            ));
        }
        self.instruction_pointer = new_pos as usize;
        Ok(action)
    }
}
