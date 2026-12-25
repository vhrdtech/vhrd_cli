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

#[test]
fn a_log_gets_no_bar_and_one_line_per_transfer() {
    let dir = Scratch::new("bars-log");
    let mut child = clean(&example("bardemo"), &dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("bardemo starts");
    let mut stdin = child.stdin.take().expect("a pipe");
    stdin
        .write_all(b"a 500000\nb 7\na 2000000\na done\n")
        .expect("bardemo reads");
    drop(stdin);
    let out = child.wait_with_output().expect("bardemo ends");
    let text = String::from_utf8(out.stderr).expect("UTF-8");
    assert_eq!(
        without_durations(&text),
        "✔ Downloaded a\n✘ Downloading b.zip: failed"
    );
}

#[cfg(unix)]
#[test]
fn a_terminal_shows_the_bars_side_by_side_then_their_results() {
    let dir = Scratch::new("bars-pty");
    let mut terminal = vc_test::Pty::start(&dir, &example("bardemo"), &[], &[]);
    terminal.wait("Downloading a.tar.gz");
    terminal.wait("0 B of 2.0 MB");
    terminal.wait("Downloading b.zip  0 B");
    terminal.send("a 1000000\n");
    let drawn = terminal.wait("1.0 MB of 2.0 MB");
    assert!(
        drawn.contains("\x1b[33m━━━━━━━━━━\x1b[0m\x1b[2m──────────\x1b[0m"),
        "half a bar: {drawn:?}"
    );
    terminal.send("b 350000\n");
    terminal.wait("Downloading b.zip  350 KB");
    terminal.send("a done\n");
    terminal.wait("✔\x1b[0m Downloaded a (");
    // the other bar goes on below the line that stays
    terminal.send("b 360000\n");
    terminal.wait("Downloading b.zip  360 KB");
    // the end of stdin
    terminal.send("\x04");
    terminal.wait("✘\x1b[0m Downloading b.zip: failed (");
}

#[cfg(unix)]
#[test]
fn a_bar_moves_while_it_is_redrawn() {
    let dir = Scratch::new("bars-run");
    let mut terminal = vc_test::Pty::start(&dir, &example("bardemo"), &[], &[]);
    terminal.wait("0 B of 2.0 MB");
    // the redraws and the moves take the same locks: in another order each would wait for the other for ever
    for _ in 0..5 {
        terminal.send("a run\n");
    }
    terminal.send("a done\n");
    terminal.wait("Downloaded a (");
}
