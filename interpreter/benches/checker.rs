//! Time of the model checker: `cargo bench -p althread`.
//!
//! Each program is compiled once and checked several times; the fastest run is
//! reported, since other processes can only slow a run down.

use std::{
    collections::HashMap,
    fs,
    path::Path,
    time::{Duration, Instant},
};

use althread::{
    checker::{check, CheckOptions},
    compiler::CompiledProject,
    module_resolver::StandardFileSystem,
    parser,
};

const RUNS: usize = 5;

const COUNTERS: &str = "
shared { let A = 0; let B = 0; let C = 0; let D = 0; }
program IncA() { for i in 0..10 { A = A + 1; } }
program IncB() { for i in 0..10 { B = B + 1; } }
program IncC() { for i in 0..10 { C = C + 1; } }
program IncD() { for i in 0..10 { D = D + 1; } }
main { run IncA(); run IncB(); run IncC(); run IncD(); }
";

fn compile(name: &str, source: &str) -> CompiledProject {
    let mut inputs = HashMap::from([(name.to_string(), source.to_string())]);
    parser::parse_ast(source, name)
        .and_then(|ast| ast.compile(Path::new(name), StandardFileSystem, &mut inputs))
        .unwrap_or_else(|error| panic!("{name}: {}", error.message))
}

fn bench(name: &str, source: &str, max_states: usize) {
    let project = compile(name, source);
    let mut best = Duration::MAX;
    let mut states = 0;
    for _ in 0..RUNS {
        let start = Instant::now();
        let result = check(
            &project,
            CheckOptions {
                max_states: Some(max_states),
                deadlocks: false,
                on_progress: None,
            },
        )
        .unwrap_or_else(|error| panic!("{name}: {}", error.message));
        best = best.min(start.elapsed());
        states = result.graph.nodes.len();
    }
    println!(
        "{name:<36} {states:>7} states {:>9.2} ms {:>8.0} states/ms",
        best.as_secs_f64() * 1e3,
        states as f64 / best.as_secs_f64() / 1e3
    );
}

fn main() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples");
    for name in [
        "peterson_mutual_exlusion.alt",
        "ring-election-eventually.alt",
        "ltl-bounded-buffer.alt",
        "ltl-resource-allocation.alt",
        "tuple.alt",
    ] {
        let source = fs::read_to_string(examples.join(name)).expect("example file");
        bench(name, &source, 100_000);
    }
    bench("counters", COUNTERS, 100_000);
    let with_formula = format!("{COUNTERS} check {{ always A <= 10; eventually A == 10; }}");
    bench("counters with LTL", &with_formula, 20_000);
}
