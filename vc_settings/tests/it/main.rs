//! The tests of vc_settings: the layers, held sections and the schema through the library (`layers`, `held`,
//! `schema`, `edit`), and the example CLI `setdemo` with real files, variables and flags (`cli`).
#[expect(dead_code, reason = "the tests use only its settings")]
#[path = "../../examples/setdemo.rs"]
mod setdemo;

#[cfg(unix)]
mod cli;
mod edit;
mod held;
mod layers;
mod schema;

use vc_settings::Loaded;

/// The lines of `config show --origin` for `key`.
fn shown<T>(loaded: &Loaded<T>, key: &str) -> String {
    vc_settings::show(&loaded.entries_at(key), true, |_, s| s.to_owned())
}

/// The problems as they print.
fn lines(problems: &[vc_settings::Problem]) -> Vec<String> {
    problems.iter().map(ToString::to_string).collect()
}
