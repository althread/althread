use althread::ast::token::literal::Literal;
use althread::{
    checker::{
        check, check_program, ltl::compiled::CompiledLtlExpression as L, CheckOptions, CheckResult,
        PropertyKind, PropertyStatus, StateGraph, StateLink, Verdict,
    },
    compiler::CompiledProject,
    module_resolver::StandardFileSystem,
    parser,
};
use std::{collections::HashMap, path::Path};

fn compile(source: &str) -> CompiledProject {
    let mut inputs = HashMap::from([(String::new(), source.to_string())]);
    parser::parse_ast(source, "")
        .unwrap()
        .compile(Path::new(""), StandardFileSystem, &mut inputs)
        .unwrap()
}

fn limit(max_states: usize) -> CheckOptions<'static> {
    CheckOptions {
        max_states: Some(max_states),
        ..CheckOptions::default()
    }
}

fn statuses(result: &CheckResult) -> Vec<(PropertyKind, PropertyStatus)> {
    result
        .properties
        .iter()
        .map(|property| (property.kind, property.status))
        .collect()
}

/// Follow the exact returned edges, including the terminal stutter, and verify
/// that the advertised loop is nonempty and closes at its starting VM state.
fn assert_lasso(path: &[StateLink], graph: &StateGraph<'_>) {
    let cycle_start = graph.violation_cycle_start.expect("LTL witness has a loop");
    assert!(cycle_start < path.len());
    let mut current = graph.initial_state;
    let mut loop_state = None;
    for (index, edge) in path.iter().enumerate() {
        if index == cycle_start {
            loop_state = Some(current);
        }
        let node = &graph.nodes[current];
        if edge.name == "_stutter_" {
            assert!(node.expanded && node.successors.is_empty());
            assert_eq!(edge.to, current);
        } else {
            assert!(graph
                .successor_links(current)
                .unwrap()
                .iter()
                .any(|candidate| {
                    candidate.to == edge.to
                        && candidate.pid == edge.pid
                        && candidate.instructions == edge.instructions
                        && candidate.actions == edge.actions
                }));
        }
        current = edge.to;
    }
    assert_eq!(Some(current), loop_state);
}

// Next and temporal Exists are tested through the compiled API because the
// current source parser does not expose those temporal forms.
fn make_existential(project: &mut CompiledProject) {
    let L::ForLoop {
        list_expression,
        list_read_variables,
        loop_var_name,
        body,
    } = project.compiled_ltl_formulas.remove(0)
    else {
        panic!("expected a quantified test formula")
    };
    project.compiled_ltl_formulas.push(L::Exists {
        list_expression,
        list_read_variables,
        loop_var_name,
        body,
    });
}

#[test]
fn gba_requires_every_acceptance_set() {
    let project = compile("main { print(1); } check { (always true) || (always false); }");
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    assert!(graph.exhaustive);
    assert!(
        path.is_empty(),
        "A tautology was reported as violated: {path:?}"
    );
}

#[test]
fn gba_accepts_when_both_eventual_obligations_are_met() {
    let project = compile("shared { let X: int = 0; } main { loop { X = 1 - X; } } check { (always X == 0) || (always X == 1); }");
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    assert!(graph.exhaustive);
    // Once both values were seen, no continuation can satisfy the property.
    assert_eq!(graph.violation_cycle_start, None);
    // The negated property requires eventually seeing both values. Its witness
    // must visit them, rather than accepting just one of its acceptance sets.
    let mut values = std::collections::HashSet::from([graph.vm(0).globals["X"].clone()]);
    for edge in &path {
        values.insert(graph.vm(edge.to).globals["X"].clone());
    }
    assert_eq!(values.len(), 2);
}

#[test]
fn independent_formulas_still_report_a_failing_property() {
    let project = compile("shared { let X: int = 0; } main { X = 1; } check { eventually X == 1; eventually X == 2; }");
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    assert_lasso(&path, &graph);
}

#[test]
fn true_formula_is_valid() {
    let mut project = compile("main {}");
    project.compiled_ltl_formulas.push(L::Boolean(true));
    let (path, _) =
        check_program(&project, Some(100)).expect("Empty counterexample automaton means valid");
    assert!(path.is_empty());
}

#[test]
fn exists_true_is_valid() {
    let mut project = compile("main { print(1); } check { for p in 0..1 { eventually true }; }");
    make_existential(&mut project);
    let (path, _) = check_program(&project, Some(100)).unwrap();
    assert!(
        path.is_empty(),
        "An existential with a satisfying witness was reported as violated"
    );
}

#[test]
fn spawn_does_not_skip_first_predicate() {
    let project = compile("program Worker() { await false; } main { run Worker(); } check { for p in $.procs.Worker { p.reaches(end) }; }");
    let (path, _) = check_program(&project, Some(100)).unwrap();
    assert!(!path.is_empty(), "Worker is not at end when first observed");
}

#[test]
fn liveness_witness_contains_a_cycle() {
    let project = compile("shared { let Done: bool = false; } main {} check { eventually Done; }");
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    assert_lasso(&path, &graph);
    assert!(!path.is_empty());
    let mut states = std::collections::HashSet::from([0]);
    assert!(
        path.iter().any(|edge| !states.insert(edge.to)),
        "Liveness counterexample has no cycle: {path:?}"
    );
}

#[test]
fn state_limit_is_a_hard_limit() {
    let project = compile(
        "shared { let X: int = 0; } program A() { X = 1; } main { run A(); run A(); run A(); }",
    );
    let (_, graph) = check_program(&project, Some(3)).unwrap();
    assert!(
        graph.nodes.len() <= 3,
        "Limit 3 yielded {} states",
        graph.nodes.len()
    );
}

#[test]
fn function_return_addresses_are_part_of_state() {
    let project = compile("shared { let X: int = 0; } fn f() -> void { X = 0; } main { f(); f(); X = 1; } check { eventually X == 1; }");
    let mut vm = althread::vm::VM::new(&project);
    vm.start(0);
    for _ in 0..20 {
        let successors = vm.next().unwrap();
        if successors.is_empty() {
            break;
        }
        assert_eq!(successors.len(), 1);
        vm = successors.into_iter().next().unwrap().1;
    }
    assert_eq!(
        vm.globals["X"],
        althread::ast::token::literal::Literal::Int(1)
    );
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    assert!(
        path.is_empty(),
        "Deterministically terminating function calls got merged: {path:?}, {} states",
        graph.nodes.len()
    );
}

#[test]
fn function_state_merging_must_not_hide_invariant_failure() {
    let project = compile("shared { let X: int = 0; } fn f() -> void { X = 0; } main { f(); f(); X = 1; } always { X == 0; }");
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    assert!(
        !path.is_empty(),
        "The checker omitted the reachable state X=1"
    );
    assert!(graph
        .vm(path.last().unwrap().to)
        .check_invariants()
        .is_err());
}

#[test]
fn invariant_violation_stops_bfs_early() {
    let project = compile(
        r"
shared { let A = 0; let B = 0; let C = 0; }
program IncA() { for i in 0..10 { A = A + 1; } }
program IncB() { for i in 0..10 { B = B + 1; } }
program IncC() { for i in 0..10 { C = C + 1; } }
main { run IncA(); run IncB(); run IncC(); }
always { A < 2; }
",
    );
    let (path, graph) = check_program(&project, Some(10_000)).unwrap();
    assert!(!path.is_empty());
    assert!(
        graph.nodes.len() < 500,
        "expected early exit on invariant violation, explored {} states",
        graph.nodes.len()
    );
    assert!(graph
        .vm(path.last().unwrap().to)
        .check_invariants()
        .is_err());
}

#[test]
fn exact_state_limit_can_still_be_exhaustive() {
    let project = compile("main { print(1); }");
    let (_, graph) = check_program(&project, Some(2)).unwrap();
    assert_eq!(graph.nodes.len(), 2);
    assert!(
        graph.exhaustive,
        "Both reachable states fit within the limit"
    );
}

#[test]
fn new_monitor_consumes_spawn_state_once() {
    let mut project = compile("program Worker() { print(1); } main { run Worker(); } check { for p in $.procs.Worker { p.reaches(end) }; }");
    if let L::ForLoop { body, .. } = &mut project.compiled_ltl_formulas[0] {
        **body = L::Next(body.clone());
    }
    let (path, _) = check_program(&project, Some(100)).unwrap();
    assert!(
        path.is_empty(),
        "Worker reaches end in the next step after spawn"
    );
}

#[test]
fn liveness_witness_includes_loop() {
    let project =
        compile("shared { let Done: bool = false; } main { print(1); } check { eventually Done; }");
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    assert_lasso(&path, &graph);
    assert!(!path.is_empty());
    let mut states = std::collections::HashSet::from([0]);
    assert!(
        path.iter().any(|edge| !states.insert(edge.to)),
        "Liveness counterexample has no cycle: {path:?}"
    );
}

#[test]
fn cyclic_execution_has_a_replayable_lasso() {
    let project = compile(
        "shared { let X: int = 0; } main { loop { X = 1 - X; } } check { eventually X == 2; }",
    );
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    assert!(graph.exhaustive);
    assert_lasso(&path, &graph);
    assert!(path.iter().all(|edge| edge.name != "_stutter_"));
}

#[test]
fn witness_preserves_the_violating_history_when_vm_paths_merge() {
    let project = compile(
        r"
shared { let X: int = 0; let Gate: bool = false; }
program Chooser() {
    if Gate {
        X = 1;
        X = 0;
    } else {
        X = 0;
        X = 0;
        X = 0;
    }
}
program Setter() { Gate = true; }
main { run Chooser(); run Setter(); }
check { eventually X == 1; }
",
    );
    let (path, graph) = check_program(&project, Some(1000)).unwrap();
    assert!(graph.exhaustive);
    assert_lasso(&path, &graph);
    // Both branches merge into the same terminal VM state. The shorter branch
    // satisfies the property; the counterexample must follow the longer one.
    for edge in &path {
        assert_eq!(
            graph.vm(edge.to).globals["X"],
            althread::ast::token::literal::Literal::Int(0)
        );
    }
}

#[test]
fn existential_keeps_a_satisfied_instance_among_failing_instances() {
    let mut project = compile("main { print(1); } check { for p in 0..2 { eventually p == 1 }; }");
    make_existential(&mut project);
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    assert!(graph.exhaustive && path.is_empty());
}

#[test]
fn existential_initial_alternatives_are_not_separate_obligations() {
    let mut project = compile(
        "main { print(1); } check { for p in 0..2 { (always p == 0) && (eventually p == 1) }; }",
    );
    make_existential(&mut project);
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    // Neither p=0 nor p=1 can satisfy both conjuncts.
    assert_lasso(&path, &graph);
}

#[test]
fn empty_quantified_domains_have_opposite_verdicts() {
    let mut project = compile("main {} check { for p in 0..0 { eventually true }; }");
    let (path, _) = check_program(&project, Some(100)).unwrap();
    assert!(path.is_empty());
    make_existential(&mut project);
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    assert_lasso(&path, &graph);
}

#[test]
fn false_formula_at_initial_state_has_a_witness() {
    let mut project = compile("main {}");
    project.compiled_ltl_formulas.push(L::Boolean(false));
    let (path, graph) = check_program(&project, Some(1)).unwrap();
    assert!(graph.exhaustive);
    assert_eq!(graph.violation_cycle_start, None);
    assert_eq!(path.len(), 1);
    assert!(path[0].is_initial_marker());
}

#[test]
fn zero_state_limit_is_rejected() {
    let project = compile("main {}");
    assert!(check_program(&project, Some(0)).is_err());
}

#[test]
fn budget_does_not_hide_a_cycle_between_known_states() {
    let project = compile(
        "shared { let X: int = 0; } main { loop { X = 1 - X; } } check { eventually X == 2; }",
    );
    let (_, full) = check_program(&project, None).unwrap();
    let (path, graph) = check_program(&project, Some(full.nodes.len())).unwrap();
    assert!(graph.exhaustive);
    assert_lasso(&path, &graph);
}

#[test]
#[ignore = "manual release-mode benchmark; timings are not test assertions"]
fn distinct_formula_scaling() {
    for count in [1, 4, 8, 12] {
        let formulas = (1..=count)
            .map(|i| format!("always eventually X >= {i};"))
            .collect::<Vec<_>>()
            .join(" ");
        let project = compile(&format!(
            "shared {{ let X: int = 0; }} main {{ print(1); X = 100; }} check {{ {formulas} }}"
        ));
        let mut samples = Vec::new();
        let mut states = 0;
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let (path, graph) = check_program(&project, Some(100)).unwrap();
            samples.push(start.elapsed());
            assert!(path.is_empty());
            states = graph.nodes.len();
        }
        samples.sort();
        println!(
            "DISTINCT_SCALING formulas={count} vm_states={states} median={:?}",
            samples[1]
        );
    }
}

#[test]
fn invariant_failure_is_a_verdict_even_on_a_partial_graph() {
    let project = compile("shared { let X = 1; } main { X = 0; } always { X == 0; }");
    let result = check(&project, limit(1)).unwrap();
    assert!(!result.graph.exhaustive);
    assert!(matches!(result.verdict, Verdict::Violated { .. }));
}

#[test]
fn send_clock_does_not_prevent_a_cycle_and_replay_recovers_message_ids() {
    use althread::vm::GlobalAction;

    let project = compile(
        "main {
            channel self.out (int)> self.in;
            loop { send out(1); await receive in(x); }
        }
        check { eventually false; }",
    );
    let result = check(&project, limit(20)).unwrap();
    assert!(result.graph.exhaustive);
    let Verdict::Violated {
        mut path,
        cycle_start,
        ..
    } = result.verdict
    else {
        panic!("expected a liveness counterexample");
    };
    assert_lasso(&path, &result.graph);

    // Replay an extra lap to cross an edge that reused an earlier VM state.
    path.extend_from_within(cycle_start.unwrap()..);
    let mut sends = Vec::new();
    let mut deliveries = Vec::new();
    result
        .graph
        .replay_path(&path, |_, _, actions| {
            for action in actions {
                match action {
                    GlobalAction::Send(send) => sends.push(send.n_msg),
                    GlobalAction::Deliver(delivery) => deliveries.push(delivery.sender_clock),
                    _ => {}
                }
            }
        })
        .unwrap();
    assert!(sends.len() >= 2 && deliveries.len() >= 2);
    assert_eq!(sends.as_slice(), (1..=sends.len()).collect::<Vec<_>>());
    assert_eq!(deliveries.as_slice(), &sends[..deliveries.len()]);
}

const TWO_LOCKS: &str = r"
shared { let A = false; let B = false; }
program First() {
    await !A;
    A = true;
    await !B;
    B = true;
    B = false;
    A = false;
}
program Second() {
    await !B;
    B = true;
    await !A;
    A = true;
    A = false;
    B = false;
}
main { run First(); run Second(); }
";

#[test]
fn deadlock_is_a_violation_with_a_counterexample() {
    let project = compile(TWO_LOCKS);
    let result = check(&project, limit(1000)).unwrap();
    let Verdict::Violated {
        property,
        path,
        cycle_start: None,
    } = &result.verdict
    else {
        panic!("expected a deadlock, got {:?}", result.verdict);
    };
    assert_eq!(
        result.properties[*property].kind,
        PropertyKind::DeadlockFreedom
    );
    let last = path.last().unwrap().to;
    assert!(result.graph.is_deadlock(last));
    assert_eq!(result.graph.vm(last).globals["A"], Literal::Bool(true));
    assert_eq!(result.graph.vm(last).globals["B"], Literal::Bool(true));

    let blocked = result.graph.vm(last).unfinished_processes().unwrap();
    let names: Vec<&str> = blocked.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["First", "Second"]);
    assert_eq!(blocked[0].waiting_for, ["shared variable `B`"]);
    assert_eq!(blocked[1].waiting_for, ["shared variable `A`"]);
}

#[test]
fn deadlock_detection_is_optional() {
    let project = compile(TWO_LOCKS);
    let result = check(
        &project,
        CheckOptions {
            deadlocks: false,
            ..limit(1000)
        },
    )
    .unwrap();
    assert!(matches!(result.verdict, Verdict::Verified));
    assert!(result.properties.is_empty());
    // The state remains identifiable, so that a graph can highlight it.
    assert!((0..result.graph.nodes.len()).any(|state| result.graph.is_deadlock(state)));
}

#[test]
fn an_initially_blocked_program_is_a_deadlock() {
    let project = compile("shared { let Ready = false; } main { await Ready; }");
    let result = check(&project, limit(10)).unwrap();
    let Verdict::Violated { path, .. } = &result.verdict else {
        panic!("expected a deadlock");
    };
    assert!(path[0].is_initial_marker());
}

#[test]
fn normal_termination_and_infinite_loops_are_not_deadlocks() {
    for source in [
        "main {}",
        "program A() {} main { run A(); }",
        "shared { let X = 0; } main { loop { X = 1 - X; } }",
        "main { channel self.out (int)> self.in; send out(1); }",
    ] {
        let project = compile(source);
        let result = check(&project, limit(100)).unwrap();
        assert!(
            matches!(result.verdict, Verdict::Verified),
            "{source}: {:?}",
            result.verdict
        );
    }
}

#[test]
fn the_violated_property_is_identified() {
    use PropertyKind::{DeadlockFreedom, Invariant, Ltl};
    use PropertyStatus::{Holds, Unknown, Violated};

    let project = compile(
        "shared { let X = 0; } main { X = 1; X = 2; }\nalways { X >= 0;\n X < 2; } check { eventually X == 2; }",
    );
    let result = check(&project, limit(100)).unwrap();
    let Verdict::Violated { property, .. } = result.verdict else {
        panic!("expected an invariant violation");
    };
    assert_eq!(result.properties[property].text(), "X < 2");
    assert_eq!(result.properties[property].pos.as_ref().unwrap().line(), 3);
    assert_eq!(
        statuses(&result),
        [
            (DeadlockFreedom, Unknown),
            (Invariant, Unknown),
            (Invariant, Violated),
            (Ltl, Unknown)
        ]
    );

    let project = compile(
        "shared { let X = 0; } main { X = 1; } check { eventually X == 1; always X == 0; always X < 5; eventually X == 3; }",
    );
    let result = check(&project, limit(100)).unwrap();
    let Verdict::Violated { property, .. } = result.verdict else {
        panic!("expected an LTL violation");
    };
    assert_eq!(result.properties[property].text(), "always X == 0");
    assert_eq!(
        statuses(&result),
        [
            (DeadlockFreedom, Holds),
            (Ltl, Holds),
            (Ltl, Violated),
            (Ltl, Holds),
            (Ltl, Violated)
        ]
    );
}

#[test]
fn nothing_is_concluded_when_the_limit_is_reached() {
    let project = compile("shared { let X = 0; } main { X = 1; X = 2; X = 3; } always { X < 9; }");
    let result = check(&project, limit(2)).unwrap();
    assert!(matches!(result.verdict, Verdict::Inconclusive));
    assert!(result
        .properties
        .iter()
        .all(|property| property.status == PropertyStatus::Unknown));
}

const THREE_COUNTERS: &str = r"
shared { let A = 0; let B = 0; let C = 0; }
program IncA() { for i in 0..30 { A = A + 1; } }
program IncB() { for i in 0..30 { B = B + 1; } }
program IncC() { for i in 0..30 { C = C + 1; } }
main { run IncA(); run IncB(); run IncC(); }
";

#[test]
fn ltl_violations_are_found_before_the_exploration_ends() {
    let project = compile(&format!("{THREE_COUNTERS} check {{ always A < 2; }}"));
    let result = check(&project, limit(100_000)).unwrap();
    assert!(matches!(result.verdict, Verdict::Violated { .. }));
    assert!(
        result.graph.nodes.len() < 5000,
        "explored {} states",
        result.graph.nodes.len()
    );
}

#[test]
fn progress_is_reported_during_the_exploration() {
    let project = compile(THREE_COUNTERS);
    let mut reported = Vec::new();
    let mut on_progress = |progress: althread::checker::Progress| reported.push(progress.states);
    let result = check(
        &project,
        CheckOptions {
            on_progress: Some(&mut on_progress),
            ..limit(5000)
        },
    )
    .unwrap();
    assert_eq!(result.graph.nodes.len(), 5000);
    assert!(reported.len() >= 2 && reported.is_sorted());
}

#[test]
fn safety_formulas_stop_at_the_violating_state() {
    let project = compile(
        "shared { let X = 0; } main { X = 1; X = 2; X = 3; loop { X = 3; } } check { always X < 2; }",
    );
    let (path, graph) = check_program(&project, Some(100)).unwrap();
    assert_eq!(graph.violation_cycle_start, None);
    let values: Vec<_> = path
        .iter()
        .map(|link| graph.vm(link.to).globals["X"].to_integer().unwrap())
        .collect();
    assert_eq!(values.last(), Some(&2));
    assert!(values[..values.len() - 1].iter().all(|x| *x < 2));
}
