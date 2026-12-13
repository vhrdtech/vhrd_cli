//! The check that a CLI's usage errors name the choices they ask for.

use crate::{Scratch, clean};
use clap::Command;
use clap::error::{ContextKind, ContextValue, Error, ErrorKind};
use std::path::Path;
use std::process::Stdio;

/// Runs `bin` once per command of the tree `cli` where the bare command is a usage error that asks for a choice: a
/// missing argument with possible values, or a missing subcommand. Each error must name every choice with its help
/// text and exit with 2, as a CLI that parses with `vc_ui::parse` or `vc_ui::matches` does. Returns the lines run,
/// so a test can see that the ones it means are among them.
///
/// A command that parses without arguments is never run. Where clap answers with the command's short help instead
/// of an error (`arg_required_else_help`), the help must name the choices. Arguments required only together with
/// others are outside this check.
///
/// ```no_run
/// # fn cli() -> clap::Command { clap::Command::new("tool") }
/// let lines = vc_test::missing_choices_listed(&vc_test::example("tool"), &cli());
/// assert!(lines.contains(&"tool lights glow".to_owned()));
/// ```
///
/// # Panics
///
/// When an error leaves a choice out, with every such line, the missing words and what was printed; or when `bin`
/// cannot be started.
pub fn missing_choices_listed(bin: &Path, cli: &Command) -> Vec<String> {
    let dir = Scratch::new("choices");
    let mut lines = Vec::new();
    let mut failures = Vec::new();
    // clap works out how an argument is shown only when it builds the tree
    let mut tree = cli.clone();
    tree.build();
    for path in paths(&tree) {
        let words: Vec<&str> = path.iter().map(|cmd| cmd.get_name()).collect();
        // only clap's own refusal makes it safe to run the line
        let Err(err) = cli.clone().try_get_matches_from(&words) else {
            continue;
        };
        let expected = choices(&path, &err);
        if expected.is_empty() {
            continue;
        }
        let out = clean(bin, &dir)
            .args(words.iter().skip(1))
            .stdin(Stdio::null())
            .output()
            .unwrap_or_else(|e| panic!("{} starts: {e}", bin.display()));
        let stderr = String::from_utf8_lossy(&out.stderr);
        let line = words.join(" ");
        let printed = one_line(&stderr);
        let left_out: Vec<&String> = expected
            .iter()
            .filter(|choice| !printed.contains(choice.as_str()))
            .collect();
        if !left_out.is_empty() || out.status.code() != Some(2) {
            failures.push(format!(
                "`{line}` ({}) leaves out {left_out:?}:\n{stderr}",
                out.status
            ));
        }
        lines.push(line);
    }
    assert!(
        failures.is_empty(),
        "usage errors without their choices; parse with vc_ui::parse or vc_ui::matches:\n\n{}",
        failures.join("\n")
    );
    lines
}

/// Every command of the tree with the commands above it, the root first.
fn paths(root: &Command) -> Vec<Vec<&Command>> {
    let mut all = vec![vec![root]];
    let mut next = 0;
    while let Some(path) = all.get(next).cloned() {
        for sub in path
            .iter()
            .last()
            .into_iter()
            .flat_map(|cmd| cmd.get_subcommands())
        {
            let mut below = path.clone();
            below.push(sub);
            all.push(below);
        }
        next += 1;
    }
    all
}

/// What the answer to `err` must hold: each choice as `name help`, or only its name where clap prints the short
/// help.
fn choices(path: &[&Command], err: &Error) -> Vec<String> {
    let Some(last) = path.last() else {
        return Vec::new();
    };
    let subcommands = || {
        last.get_subcommands()
            .filter(|sub| !sub.is_hide_set())
            .map(|sub| row(sub.get_name(), sub.get_about().map(ToString::to_string)))
    };
    match err.kind() {
        ErrorKind::MissingSubcommand => subcommands().collect(),
        ErrorKind::MissingRequiredArgument => {
            let Some(ContextValue::Strings(missing)) = err.get(ContextKind::InvalidArg) else {
                return Vec::new();
            };
            // an argument by itself, or within a group as `<EFFECT|--preset <NAME>>`
            let missing: Vec<String> = missing.iter().map(|shown| bare(shown)).collect();
            let asked = |name: &str| {
                missing
                    .iter()
                    .any(|shown| shown == name || shown.split('|').any(|part| part == name))
            };
            path.iter()
                .flat_map(|cmd| cmd.get_arguments())
                .filter(|arg| asked(&bare(&arg.to_string())))
                .flat_map(|arg| arg.get_possible_values())
                .filter(|value| !value.is_hide_set())
                .map(|value| row(value.get_name(), value.get_help().map(ToString::to_string)))
                .collect()
        }
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => last
            .get_arguments()
            .filter(|arg| arg.is_required_set())
            .flat_map(|arg| arg.get_possible_values())
            .filter(|value| !value.is_hide_set())
            .map(|value| value.get_name().to_owned())
            .chain(subcommands())
            .collect(),
        _ => Vec::new(),
    }
}

/// An argument's name without the marks for required, optional and repeated.
fn bare(shown: &str) -> String {
    shown.replace("...", "").replace(['<', '>', '[', ']'], "")
}

/// A name and the first line of its help text, as [`one_line`] leaves them.
fn row(name: &str, help: Option<String>) -> String {
    let help = help.unwrap_or_default();
    let first = help.trim().lines().next().unwrap_or_default();
    one_line(&format!("{name} {first}"))
}

/// `text` with every run of spaces and line ends as one space: columns and wrapping don't matter.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
