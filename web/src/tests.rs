use crate::{
    check::{Check, DISPLAYED_STATES},
    compile_files,
    run::run,
    steps::StepByStep,
    types::{
        CheckResult, CheckVerdict, Literal, MessageEventKind, PropertyKind, PropertyStatus,
        RunOutcome, RunResult, SourceLine, StepKind,
    },
};
use std::collections::HashMap;

const WORKER: &str = r#"
shared { let Done = false; }
program Worker() {
    await receive inp(v) => {
        print("got", v);
        Done = true;
    }
}
main {
    let w = run Worker();
    channel self.out (int)> w.inp;
    send out(42);
}
"#;

/// Two processes with many interleavings.
const COUNTERS: &str = r"
shared { let A = 0; let B = 0; }
program IncA() { for i in 0..10 { A = A + 1; } }
program IncB() { for i in 0..10 { B = B + 1; } }
main { run IncA(); run IncB(); }
";

fn run_source(source: &str, max_steps: usize) -> RunResult {
    let program = compile_files(source, "main.alt", HashMap::new()).unwrap();
    run(program, 0, max_steps).unwrap()
}

fn check_source(source: &str) -> (Check, CheckResult) {
    let program = compile_files(source, "main.alt", HashMap::new()).unwrap();
    let check = Check::new(program, Some(2_000), true, None).unwrap();
    let result = check.result().unwrap();
    (check, result)
}

fn step_by_step(source: &str) -> StepByStep {
    StepByStep::new(compile_files(source, "main.alt", HashMap::new()).unwrap())
}

fn main_line(line: usize) -> SourceLine {
    SourceLine {
        file: "main.alt".to_string(),
        line,
    }
}

#[test]
fn a_program_can_import_a_package_of_the_virtual_file_system() {
    let source = "import { github.com/user/my-lib/numbers; } main { print(numbers.one()); }";
    let files = HashMap::from([(
        "deps/github_com_user_my_lib/numbers.alt".to_string(),
        "fn one() -> int { return 1; }".to_string(),
    )]);
    let program = compile_files(source, "main.alt", files).unwrap();
    let result = run(program, 0, 100).unwrap();
    let output: Vec<_> = result.trace.steps.iter().flat_map(|s| &s.output).collect();
    assert_eq!(output, ["1"]);
}

#[test]
fn run_stops_at_the_step_that_violates_an_invariant() {
    let result = run_source(
        "shared { let X = 0; }\nalways { X == 0; }\nmain {\n    X = 1;\n    X = 2;\n}\n",
        1_000,
    );
    assert_eq!(result.outcome, RunOutcome::Error);
    assert_eq!(result.error.unwrap().error_type, "InvariantError");
    // A step stops before the instruction that writes: the second one writes.
    assert_eq!(result.trace.steps.len(), 2);
    assert_eq!(result.trace.steps[1].info.lines[0], main_line(4));
}

#[test]
fn run_distinguishes_the_end_the_step_limit_and_a_deadlock() {
    let finished = run_source(WORKER, 1_000);
    assert_eq!(finished.outcome, RunOutcome::Finished);
    assert_eq!(finished.files, ["main.alt"]);
    let output: Vec<_> = finished
        .trace
        .steps
        .iter()
        .flat_map(|s| &s.output)
        .collect();
    assert_eq!(output, ["got 42"]);

    let limited = run_source("shared { let X = 0; } main { loop { X = 1 - X; } }", 7);
    assert_eq!(limited.outcome, RunOutcome::StepLimit);
    assert_eq!(limited.trace.steps.len(), 7);

    let stuck = run_source(
        "shared { let Ready = false; }\nmain {\n  await Ready;\n}",
        9,
    );
    assert_eq!(stuck.outcome, RunOutcome::Deadlock);
    assert_eq!(stuck.blocked[0].name, "main");
    assert_eq!(stuck.blocked[0].location, Some(main_line(3)));
    assert_eq!(stuck.blocked[0].waiting_for, ["shared variable `Ready`"]);
}

#[test]
fn a_process_blocked_on_a_receive_waits_for_the_channel_only() {
    let result = run_source(
        "program P() {\n    await receive inp(v);\n    print(v);\n}\nmain {\n    let p = run P();\n    channel self.out (int)> p.inp;\n}\n",
        100,
    );
    assert_eq!(result.outcome, RunOutcome::Deadlock);
    assert_eq!(
        result.blocked[0].waiting_for,
        ["a message on channel `inp`"]
    );
}

#[test]
fn a_process_that_ended_is_at_its_closing_brace() {
    let source = "shared { let X = 0; }\nmain {\n    X = 1;\n    print(X);\n}\n";
    let result = run_source(source, 100);
    let step = result.trace.steps.last().unwrap();
    assert_eq!(step.info.lines, [main_line(4)]);
    assert_eq!(step.state.locals[0].location, Some(main_line(5)));
}

#[test]
fn a_message_is_sent_and_received_at_different_steps() {
    let result = run_source(WORKER, 1_000);
    let events: Vec<_> = result
        .trace
        .steps
        .iter()
        .flat_map(|s| &s.messages)
        .collect();
    let [send, receive] = events[..] else {
        panic!("one message was sent: {events:?}");
    };
    assert_eq!(send.kind, MessageEventKind::Send);
    assert_eq!(receive.kind, MessageEventKind::Receive);
    assert_eq!((send.sender, send.receiver), (0, Some(1)));
    assert_eq!((receive.sender, receive.receiver), (0, Some(1)));
    assert_eq!(send.number, receive.number);
    assert_eq!(send.message, receive.message);
    assert_eq!((&*send.channel, &*receive.channel), ("out", "inp"));
    assert!(send.step < receive.step);
    assert_eq!(
        result.trace.steps[receive.step - 1].info.kind,
        StepKind::Deliver
    );
}

#[test]
fn the_counterexample_is_a_complete_trace() {
    let (_, result) = check_source(&format!("{WORKER}always {{ !Done; }}"));
    assert_eq!(result.verdict, CheckVerdict::Violated);
    let trace = result.trace.unwrap();
    assert_eq!(result.path.len(), trace.steps.len() + 1);
    assert!(trace.steps.iter().any(|step| step.output == ["got 42"]));
    let last = &trace.steps.last().unwrap().state;
    assert!(matches!(last.globals["Done"], Literal::Bool(true)));

    let violated = &result.properties[result.violated_property.unwrap()];
    assert_eq!(violated.kind, PropertyKind::Invariant);
    assert_eq!(violated.status, PropertyStatus::Violated);
    assert_eq!(violated.text, "!Done");
    assert!(result.blocked.is_empty());
}

#[test]
fn a_violation_of_the_initial_state_has_no_step() {
    let (_, result) = check_source("shared { let X = 1; } main {} always { X == 0; }");
    assert_eq!(result.verdict, CheckVerdict::Violated);
    assert!(result.trace.unwrap().steps.is_empty());
    assert_eq!(result.path, [0]);
}

#[test]
fn a_deadlock_is_explained_and_marked_in_the_graph() {
    let source = "shared { let Ready = false; }\nmain {\n  print(1);\n  await Ready;\n}";
    let (_, result) = check_source(source);
    let violated = &result.properties[result.violated_property.unwrap()];
    assert_eq!(violated.kind, PropertyKind::Deadlock);
    assert_eq!(result.blocked[0].location, Some(main_line(4)));
    let last = *result.path.last().unwrap();
    let node = result.nodes.iter().find(|node| node.id == last).unwrap();
    assert!(node.deadlock);

    let program = compile_files(source, "main.alt", HashMap::new()).unwrap();
    let allowed = Check::new(program, None, false, None).unwrap();
    assert_eq!(allowed.result().unwrap().verdict, CheckVerdict::Verified);
}

#[test]
fn an_infinite_counterexample_tells_what_repeats() {
    let (_, result) = check_source(
        "shared { let X = 0; let Y = 0; }
        main { loop { X = 1 - X; } }
        check { eventually Y == 1; }",
    );
    let trace = result.trace.unwrap();
    let start = result.cycle_start.unwrap();
    assert!(start < trace.steps.len());
    assert_eq!(result.path[start], *result.path.last().unwrap());
}

#[test]
fn a_large_graph_is_displayed_in_parts() {
    let (check, result) = check_source(COUNTERS);
    assert_eq!(result.verdict, CheckVerdict::Verified);
    assert!(result.state_count > DISPLAYED_STATES);
    let shown = result.nodes.len();
    assert!(shown > 1 && shown <= DISPLAYED_STATES);
    // Whole levels are displayed.
    let last_level = result.nodes[shown - 1].level;
    assert_eq!(check.states(&[shown]).unwrap()[0].level, last_level + 1);

    // The rest is available on demand.
    let hidden: Vec<usize> = result.nodes[shown - 1]
        .successors
        .iter()
        .map(|successor| successor.to)
        .collect();
    let states = check.states(&hidden).unwrap();
    assert_eq!(
        states.iter().map(|node| node.id).collect::<Vec<_>>(),
        hidden
    );
    assert!(check.states(&[usize::MAX]).unwrap().is_empty());
}

#[test]
fn a_large_graph_shows_the_counterexample_and_its_neighbours() {
    let (_, result) = check_source(&format!("{COUNTERS}always {{ A + B < 15; }}"));
    assert!(result.state_count > DISPLAYED_STATES);
    assert!(result.nodes.len() <= DISPLAYED_STATES);
    let shown: Vec<usize> = result.nodes.iter().map(|node| node.id).collect();
    for state in &result.path {
        assert!(shown.contains(state));
        let node = result.nodes.iter().find(|node| node.id == *state).unwrap();
        assert!(node.successors.iter().all(|s| shown.contains(&s.to)));
    }
}

#[test]
fn step_by_step_execution_goes_forward_and_back() {
    let mut session = step_by_step(COUNTERS);
    let start = session.start().unwrap();
    assert_eq!(start.status.choices.len(), 1);

    let mut status = start.status;
    let mut steps = 0;
    while !status.choices.is_empty() {
        let update = session.step(status.choices.len() - 1).unwrap().unwrap();
        status = update.status;
        steps += 1;
    }
    assert!(steps > 20);
    assert!(status.blocked.is_empty() && status.error.is_none());
    assert!(session.step(0).unwrap().is_none());

    // Take another branch from the state where both processes run.
    let status = session.rewind(3).unwrap();
    assert!(status.choices.len() > 1);
    let first = session.step(0).unwrap().unwrap().step;
    session.rewind(3).unwrap();
    let second = session.step(1).unwrap().unwrap().step;
    assert_ne!(first.info.pid, second.info.pid);
}

#[test]
fn step_by_step_execution_reports_deadlocks_violations_and_errors() {
    let stuck = step_by_step("shared { let Ready = false; } main { await Ready; }");
    let status = stuck.start().unwrap().status;
    assert!(status.choices.is_empty());
    assert_eq!(status.blocked[0].name, "main");

    // A process with nothing to do is not blocked.
    let empty = step_by_step("main {}").start().unwrap().status;
    assert!(empty.choices.is_empty() && empty.blocked.is_empty());

    let mut invalid =
        step_by_step("shared { let X = 0; } main { X = 1; X = 0; } always { X == 0; }");
    assert!(invalid.step(0).unwrap().unwrap().status.error.is_none());
    let update = invalid.step(0).unwrap().unwrap();
    assert_eq!(update.status.error.unwrap().error_type, "InvariantError");
    assert_eq!(update.status.choices.len(), 1);

    let mut failing = step_by_step("shared { let X = 0; } main { X = 0; X = 1 / X; }");
    failing.step(0).unwrap().unwrap();
    let update = failing.step(0).unwrap().unwrap();
    assert!(update.status.choices.is_empty());
    let error = update.status.error.unwrap();
    assert!(
        error.message.contains("divide by zero"),
        "{}",
        error.message
    );
}

#[test]
fn step_by_step_execution_offers_the_deliveries() {
    let mut session = step_by_step(WORKER);
    let mut status = session.start().unwrap().status;
    let delivery = loop {
        if let Some(choice) = status
            .choices
            .iter()
            .find(|choice| choice.kind == StepKind::Deliver)
        {
            break choice.clone();
        }
        status = session.step(0).unwrap().unwrap().status;
    };
    assert_eq!(delivery.process, "Worker");
    assert_eq!(delivery.instructions, ["deliver inp <- main#0 : (42)"]);
}

#[test]
fn the_state_inside_a_function_shows_the_calls() {
    let source = "shared { let X = 0; }
fn update(n: int) -> void {
    let k = n + 1;
    X = k;
    X = k + 1;
}
main {
    let local = 5;
    update(local);
    X = 0;
}";
    let result = run_source(source, 1_000);
    let inside = result
        .trace
        .steps
        .iter()
        .find(|step| step.state.locals[0].frames.len() == 2)
        .expect("a step stops inside the function");
    let [call, body] = &inside.state.locals[0].frames[..] else {
        unreachable!();
    };
    assert_eq!((&*call.function, &*body.function), ("update", "main"));
    assert!(call.variables.is_empty());
    assert!(matches!(body.variables["local"].value, Literal::Int(5)));
    assert_eq!(body.variables["local"].var_type, "int");
    assert_eq!(body.location, Some(main_line(9)));
}
