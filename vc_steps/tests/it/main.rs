//! Drives the example `stepdemo`, in a pipe and at a real terminal.

use std::io::Write as _;
use std::process::Stdio;

use vc_test::{Scratch, clean, example};

/// Durations are the only part of a line that differs from run to run.
fn without_durations(text: &str) -> String {
    let lines = text.lines().map(|line| match line.rsplit_once(" (") {
        Some((start, took)) if took.ends_with(" s)") => start,
        _ => line,
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[test]
fn a_log_gets_one_line_per_step_without_escapes() {
    let dir = Scratch::new("steps-log");
    let mut child = clean(&example("stepdemo"), &dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("stepdemo starts");
    let mut stdin = child.stdin.take().expect("a pipe");
    stdin.write_all(b"\n\n").expect("stepdemo reads");
    let out = child.wait_with_output().expect("stepdemo ends");
    let text = String::from_utf8(out.stderr).expect("UTF-8");
    assert_eq!(
        without_durations(&text),
        "✔ Read 3 parts\n… Building\n✔ Built\n✘ Uploading: failed\nError: Custom { kind: Other, error: \"no network\" }"
    );
}

#[cfg(unix)]
#[test]
fn a_terminal_shows_what_runs_then_its_result() {
    let dir = Scratch::new("steps-pty");
    let mut terminal = vc_test::Pty::start(&dir, &example("stepdemo"), &[], &[]);
    terminal.wait("Reading the parts 0s");
    terminal.send("\n");
    terminal.wait("\x1b[1m\x1b[32m✔\x1b[0m Read 3 parts (");
    terminal.wait("Uploading 0s");
    terminal.send("\n");
    terminal.wait("✘\x1b[0m Uploading: failed (");
}
