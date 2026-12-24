//! A small CLI with live completion values, the way a real one uses vc_complete; the tests drive it in the shells.
//! It parses with `vc_ui::matches`, so a missing value or subcommand is answered with the choices: `vcdemo glow`,
//! `vcdemo lights`.
//!
//! Try it in bash: `cargo build --example vcdemo`, put `target/debug/examples` on `PATH`, then
//! `source <(COMPLETE=bash vcdemo)` and `vcdemo open <TAB>`.

use clap::builder::PossibleValue;
use clap::{Arg, ArgAction, Args as _, Command, FromArgMatches as _};
use clap_complete::{ArgValueCompleter, CompletionCandidate};
use std::ffi::OsStr;
use vc_ui::ColorFlag;

/// The documents `open` and `find` complete: names with spaces and quotes, each with a help text.
fn docs() -> Vec<(String, String)> {
    [
        ("alpha one", "the first document"),
        ("alpha two", "the second document"),
        ("beta", "a plain name"),
        ("it's", "a name with a quote"),
        ("odd\u{b};echo gone;", "a name with bash's separator in it"),
        ("odd\n;echo gone;", "a name of two lines"),
    ]
    .map(|(v, h)| (v.to_string(), h.to_string()))
    .to_vec()
}

/// Hosts, with `@` that bash breaks words at.
fn hosts() -> Result<Vec<(String, String)>, std::io::Error> {
    Ok(vec![
        ("user@build".into(), "the build machine".into()),
        ("user@core".into(), "the main machine".into()),
    ])
}

/// A search by words: every document that holds the typed word anywhere, so the candidates replace the word.
fn find(typed: &OsStr) -> Vec<CompletionCandidate> {
    let typed = typed.to_string_lossy().to_lowercase();
    docs()
        .into_iter()
        .filter(|(v, _)| v.to_lowercase().contains(&typed))
        .map(|(v, h)| vc_complete::cand(v, h))
        .collect()
}

/// What a picker would answer: one document, whatever was typed.
fn pick(_typed: &OsStr) -> Vec<CompletionCandidate> {
    vec![vc_complete::cand("alpha two", "picked").id(Some(vc_complete::PICKED.into()))]
}

/// The shell that asks, as the one candidate.
fn which_shell(_typed: &OsStr) -> Vec<CompletionCandidate> {
    vec![vc_complete::cand(
        vc_complete::shell().unwrap_or("none"),
        "the shell asking",
    )]
}

/// Whether Tab may open a picker here, as the one candidate: `on` or `off`.
fn tab_picker(_typed: &OsStr) -> Vec<CompletionCandidate> {
    let on = vc_complete::tab_picker("vcdemo");
    vec![vc_complete::cand(
        if on { "on" } else { "off" },
        "the picker on Tab",
    )]
}

fn value(name: &'static str, completer: ArgValueCompleter) -> Arg {
    Arg::new(name).action(ArgAction::Append).add(completer)
}

/// A required argument with a fixed set of values, each with a help text.
fn effect() -> Arg {
    Arg::new("effect")
        .value_name("EFFECT")
        .help("What the lights do")
        .required(true)
        .value_parser([
            PossibleValue::new("solid").help("One colour"),
            PossibleValue::new("breathe").help("Fades in and out"),
        ])
}

/// The command tree; the tests read it too.
pub fn cli() -> Command {
    ColorFlag::augment_args(Command::new("vcdemo"))
        .about("Shows vc_complete's live values")
        .subcommand(
            Command::new("glow")
                .about("Set what the lights do")
                .arg(effect()),
        )
        .subcommand(
            Command::new("lights")
                .about("The lights one by one")
                .subcommand_required(true)
                .subcommand(Command::new("on").about("Switch a light on"))
                .subcommand(Command::new("off").about("Switch a light off")),
        )
        .subcommand(Command::new("open").about("Open a document").arg(value(
            "doc",
            ArgValueCompleter::new(vc_complete::values(|| Ok::<_, std::io::Error>(docs()))),
        )))
        .subcommand(
            Command::new("find")
                .about("Find documents by a word")
                .arg(value("words", ArgValueCompleter::new(find))),
        )
        .subcommand(Command::new("host").about("Connect to a host").arg(value(
            "host",
            ArgValueCompleter::new(vc_complete::values(hosts)),
        )))
        .subcommand(
            Command::new("fail")
                .about("A value whose list fails")
                .arg(value(
                    "x",
                    ArgValueCompleter::new(vc_complete::values(|| {
                        Err::<Vec<(String, String)>, _>(std::io::Error::other("no bus"))
                    })),
                )),
        )
        .subcommand(
            Command::new("panic")
                .about("A value whose completer panics")
                .arg(value(
                    "x",
                    ArgValueCompleter::new(|_: &OsStr| -> Vec<CompletionCandidate> {
                        panic!("completer panicked")
                    }),
                )),
        )
        .subcommand(
            Command::new("pick")
                .about("A value a picker chose")
                .arg(value("doc", ArgValueCompleter::new(pick))),
        )
        .subcommand(
            Command::new("shell")
                .about("Completes the name of the shell asking")
                .arg(value("name", ArgValueCompleter::new(which_shell))),
        )
        .subcommand(
            Command::new("tabpick")
                .about("Completes whether Tab may open a picker")
                .arg(value("on", ArgValueCompleter::new(tab_picker))),
        )
}

fn main() {
    vc_complete::complete(cli);
    let m = vc_ui::matches(cli);
    ColorFlag::from_arg_matches(&m).unwrap_or_default().apply();
    if let Some((sub, args)) = m.subcommand() {
        // the global --color is not a String, and not a value of the subcommand
        let values: Vec<&String> = args
            .ids()
            .filter_map(|id| args.try_get_many::<String>(id.as_str()).ok().flatten())
            .flatten()
            .collect();
        println!("{sub}: {values:?}");
    }
}
