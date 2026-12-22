//! The values sent to the editor. `tsify` generates their TypeScript definitions.

use serde::Serialize;
use std::collections::HashMap;
use tsify::Tsify;
use wasm_bindgen::prelude::*;

#[derive(Serialize, Tsify)]
pub struct WebPos {
    pub line: usize,
    pub col: usize,
    pub start: usize,
    pub end: usize,
    pub file_path: String,
}

#[derive(Serialize, Tsify)]
pub struct RuntimeErrorInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<WebPos>,
    pub message: String,
    pub error_type: String,
    pub stack: Vec<WebPos>,
}

/// A line of a source file.
#[derive(Serialize, Tsify, Clone, Debug, PartialEq, Eq)]
pub struct SourceLine {
    pub file: String,
    pub line: usize,
}

/// A literal value with its type and content.
#[derive(Serialize, Tsify)]
#[serde(tag = "type", content = "value")]
pub enum Literal {
    Null,
    Int(i64),
    Float(f64),
    String(String),
    Bool(bool),
    List(Vec<Literal>),
    Tuple(Vec<Literal>),
    Process(String, usize),
}

#[derive(Serialize, Tsify)]
pub struct VariableInfo {
    pub value: Literal,
    #[serde(rename = "type")]
    pub var_type: String,
}

/// An active function call of a process, or the body of its program.
#[derive(Serialize, Tsify)]
pub struct CallFrame {
    pub function: String,
    pub instruction_pointer: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<SourceLine>,
    #[tsify(type = "Record<string, VariableInfo>")]
    pub variables: HashMap<String, VariableInfo>,
    /// The raw values of the frame. The names of the variables of a function
    /// are not known.
    pub memory: Vec<Literal>,
}

/// The state of a process.
#[derive(Serialize, Tsify)]
pub struct ProgramState {
    pub pid: usize,
    pub name: String,
    pub instruction_pointer: usize,
    pub memory: Vec<Literal>,
    pub clock: usize,
    /// The next line to execute.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<SourceLine>,
    /// Innermost call first.
    pub frames: Vec<CallFrame>,
}

/// The messages received on a channel and not read yet.
#[derive(Serialize, Tsify)]
pub struct ChannelState {
    pub pid: usize,
    pub name: String,
    pub values: Vec<Literal>,
}

/// The messages sent on a channel and not delivered yet.
#[derive(Serialize, Tsify)]
pub struct PendingDelivery {
    pub from_pid: usize,
    pub from_channel: String,
    pub to_pid: usize,
    pub to_channel: String,
    pub values: Vec<Literal>,
}

/// The messages sent on a channel that is not connected yet.
#[derive(Serialize, Tsify)]
pub struct WaitingSend {
    pub pid: usize,
    pub name: String,
    pub values: Vec<Literal>,
}

/// A complete snapshot of the program.
#[derive(Serialize, Tsify)]
pub struct VMState {
    #[tsify(type = "Record<string, Literal>")]
    pub globals: HashMap<String, Literal>,
    pub channels: Vec<ChannelState>,
    pub pending_deliveries: Vec<PendingDelivery>,
    pub waiting_send: Vec<WaitingSend>,
    pub locals: Vec<ProgramState>,
}

#[derive(Serialize, Tsify, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// A process executes instructions.
    Run,
    /// A message arrives in the channel of a process.
    Deliver,
    /// Nothing can happen anymore: the state repeats forever.
    Stutter,
}

/// What a step does, without its effects.
#[derive(Serialize, Tsify, Clone, Debug)]
pub struct StepInfo {
    pub kind: StepKind,
    /// The program of the process that runs, or that receives the message.
    pub process: String,
    pub pid: usize,
    pub lines: Vec<SourceLine>,
    pub instructions: Vec<String>,
}

#[derive(Serialize, Tsify, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MessageEventKind {
    Send,
    Receive,
}

/// A message leaves or arrives. The two events have the same sender and number.
#[derive(Serialize, Tsify, Debug)]
pub struct MessageFlowEvent {
    pub kind: MessageEventKind,
    pub sender: usize,
    /// None if the channel is not connected yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receiver: Option<usize>,
    pub channel: String,
    pub message: String,
    pub number: usize,
    /// The program of the process where the event happens.
    pub process: String,
    /// The number of steps executed once the event happened.
    pub step: usize,
    pub lines: Vec<SourceLine>,
}

/// A step of an execution, with its effects and the state it leads to.
#[derive(Serialize, Tsify)]
pub struct TraceStep {
    #[serde(flatten)]
    pub info: StepInfo,
    pub output: Vec<String>,
    pub messages: Vec<MessageFlowEvent>,
    pub state: VMState,
}

/// A linear execution: a random run, a counterexample or a step-by-step session.
#[derive(Serialize, Tsify)]
pub struct Trace {
    pub initial: VMState,
    pub steps: Vec<TraceStep>,
}

/// A process that waits for something that cannot happen anymore.
#[derive(Serialize, Tsify)]
pub struct BlockedProcess {
    pub pid: usize,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<SourceLine>,
    pub waiting_for: Vec<String>,
}

#[derive(Serialize, Tsify, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunOutcome {
    Finished,
    Deadlock,
    Error,
    StepLimit,
}

#[derive(Serialize, Tsify)]
pub struct RunResult {
    /// The files of the program: the main one and the imported ones.
    pub files: Vec<String>,
    pub outcome: RunOutcome,
    pub trace: Trace,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RuntimeErrorInfo>,
    pub blocked: Vec<BlockedProcess>,
}

#[derive(Serialize, Tsify, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckVerdict {
    Verified,
    Violated,
    Inconclusive,
}

#[derive(Serialize, Tsify, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PropertyKind {
    Deadlock,
    Invariant,
    Ltl,
}

#[derive(Serialize, Tsify, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PropertyStatus {
    Holds,
    Violated,
    /// The exploration stopped before a conclusion.
    Unknown,
}

#[derive(Serialize, Tsify)]
pub struct CheckedProperty {
    pub kind: PropertyKind,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<SourceLine>,
    pub status: PropertyStatus,
}

/// A transition of the state graph.
#[derive(Serialize, Tsify)]
pub struct Successor {
    pub to: usize,
    #[serde(flatten)]
    pub info: StepInfo,
}

/// A state of the state graph with its outgoing transitions.
#[derive(Serialize, Tsify)]
pub struct GraphNode {
    pub id: usize,
    pub level: usize,
    /// Some processes did not end, but none can run.
    pub deadlock: bool,
    /// Every transition is known: the exploration did not stop here.
    pub expanded: bool,
    pub successors: Vec<Successor>,
    pub state: VMState,
}

#[derive(Serialize, Tsify)]
pub struct CheckResult {
    /// The files of the program: the main one and the imported ones.
    pub files: Vec<String>,
    pub verdict: CheckVerdict,
    pub properties: Vec<CheckedProperty>,
    pub state_count: usize,
    pub depth: usize,
    pub exhaustive: bool,
    /// Index in `properties` of the property that `trace` violates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub violated_property: Option<usize>,
    /// The counterexample.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace: Option<Trace>,
    /// The states of the graph visited by the counterexample.
    pub path: Vec<usize>,
    /// Index of the first step that repeats forever in the counterexample.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycle_start: Option<usize>,
    pub blocked: Vec<BlockedProcess>,
    /// The states to display first. The others are available on demand.
    pub nodes: Vec<GraphNode>,
}

/// What can happen next in a step-by-step execution.
#[derive(Serialize, Tsify)]
pub struct StepStatus {
    pub choices: Vec<StepInfo>,
    /// Not empty if the execution is in a deadlock.
    pub blocked: Vec<BlockedProcess>,
    /// The state is invalid, or a process cannot execute its next instruction.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RuntimeErrorInfo>,
}

#[derive(Serialize, Tsify)]
pub struct StepSessionStart {
    /// The files of the program: the main one and the imported ones.
    pub files: Vec<String>,
    pub initial: VMState,
    pub status: StepStatus,
}

#[derive(Serialize, Tsify)]
pub struct StepSessionUpdate {
    pub step: TraceStep,
    pub status: StepStatus,
}
