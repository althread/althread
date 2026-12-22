use std::{
    io::Write,
    process::{Command, Stdio},
};

/// Check a program given on the standard input. Return the exit status and the
/// text printed on both outputs.
fn check(source: &str, options: &[&str]) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_althread-cli"))
        .arg("check")
        .args(options)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), text)
}

#[test]
fn a_deadlock_is_a_violation_unless_it_is_allowed() {
    let source = "shared { let Ready = false; }\nmain {\n  print(1);\n  await Ready;\n}";
    let (status, text) = check(source, &[]);
    assert_eq!(status, Some(1), "{text}");
    assert!(text.contains("no deadlock"), "{text}");
    assert!(text.contains("main#0"), "{text}");
    assert!(text.contains("line 4"), "{text}");
    assert!(text.contains("shared variable `Ready`"), "{text}");

    let (status, text) = check(source, &["--allow-deadlock"]);
    assert_eq!(status, Some(0), "{text}");
    assert!(!text.contains("no deadlock"), "{text}");
}

#[test]
fn check_lists_the_status_of_each_property() {
    let source = "shared { let X = 0; }
main { X = 1; }
always { X < 5; }
check { always (X == 0); }";
    let (status, text) = check(source, &[]);
    assert_eq!(status, Some(1), "{text}");
    let line = |property: &str| {
        text.lines()
            .find(|line| line.contains(property) && line.contains(['✓', '✗', '?']))
            .unwrap_or_else(|| panic!("{property} is not listed:\n{text}"))
    };
    assert!(line("no deadlock").contains('✓'), "{text}");
    assert!(line("X < 5").contains('✓'), "{text}");
    assert!(line("X == 0").contains('✗'), "{text}");
}

#[test]
fn check_exit_codes_distinguish_verdicts_and_errors() {
    for (source, max_states, status, message) in [
        ("main { print(1); }", "2", 0, "Verified"),
        (
            "main {} check { eventually false; }",
            "1",
            1,
            "Property violated",
        ),
        (
            "main { print(1); } check { eventually false; }",
            "1",
            4,
            "Verification inconclusive",
        ),
        (
            "shared { let X = 0; } main {} always { 1 / X == 0; }",
            "2",
            3,
            "Cannot divide by zero",
        ),
        ("main {}", "0", 3, "The state limit must be at least 1"),
    ] {
        let (code, text) = check(source, &["--max-states", max_states]);
        assert_eq!(code, Some(status), "{text}");
        assert!(text.contains(message), "{text}");
    }
}

#[test]
fn run_reports_invariant_violation_with_nonzero_exit_and_correct_interactive_line() {
    let invariant_source = "shared { let X = 0; }\nalways { X == 0; }\nmain { X = 1; }\n";
    let mut child = Command::new(env!("CARGO_BIN_EXE_althread-cli"))
        .args(["run", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(invariant_source.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("invariant"), "{stderr}");

    let temp_path = std::env::temp_dir().join(format!(
        "althread_cli_interactive_{}.alt",
        std::process::id()
    ));
    std::fs::write(&temp_path, "main {\n    print(42);\n}\n").unwrap();
    let interactive = Command::new(env!("CARGO_BIN_EXE_althread-cli"))
        .args(["run", "--interactive", temp_path.to_str().unwrap()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let output = interactive.wait_with_output().unwrap();
    let _ = std::fs::remove_file(&temp_path);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("print(42);"),
        "expected interactive preview to show line 2 ('print(42);'), got:\n{stdout}"
    );
}
