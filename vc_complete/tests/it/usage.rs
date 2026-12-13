//! The choices in `vcdemo`'s usage errors, as `vc_ui::matches` prints them.
use super::{scratch, vcdemo};
use clap::Arg;
use vc_test::*;

const GLOW: &str = "\
error: the following required arguments were not provided:
  <EFFECT>

  tip: possible values for <EFFECT>:
    solid    One colour
    breathe  Fades in and out

Usage: vcdemo glow <EFFECT>

For more information, try '--help'.
";

/// What `vcdemo` with `args` prints to stderr, a pipe; nothing goes to stdout and the exit code is 2.
fn usage_error(args: &[&str]) -> String {
    let dir = scratch("usage");
    let out = clean(&dir.0.join("bin/vcdemo"), &dir)
        .args(args)
        .output()
        .expect("vcdemo runs");
    assert_eq!(out.status.code(), Some(2), "{args:?}");
    assert!(out.stdout.is_empty(), "{args:?}");
    String::from_utf8(out.stderr).expect("UTF-8")
}

#[test]
fn every_missing_choice_is_listed() {
    let lines = missing_choices_listed(&example("vcdemo"), &vcdemo::cli());
    assert_eq!(lines, ["vcdemo glow", "vcdemo lights"]);
}

#[test]
#[should_panic(expected = "`vcdemo glow` (exit status: 2) leaves out [\"rainbow\"]")]
fn a_choice_left_out_fails_the_check() {
    let more = vcdemo::cli().mut_subcommand("glow", |glow| {
        glow.mut_arg("effect", |effect: Arg| {
            effect.value_parser(["solid", "breathe", "rainbow"])
        })
    });
    missing_choices_listed(&example("vcdemo"), &more);
}

#[test]
fn missing_value_is_plain_in_a_pipe() {
    assert_eq!(usage_error(&["glow"]), GLOW);
}

#[test]
fn missing_subcommand_lists_the_subcommands() {
    let text = usage_error(&["lights"]);
    assert!(
        text.contains(
            "  tip: subcommands of 'vcdemo lights':\n    on    Switch a light on\n    off   Switch a light off\n"
        ),
        "{text}"
    );
}

#[test]
fn color_flag_holds_for_the_usage_error() {
    let coloured = usage_error(&["glow", "--color", "always"]);
    assert!(
        coloured.contains(&vc_ui::Paint::ON.id("breathe")),
        "{coloured:?}"
    );
    assert_eq!(
        vc_ui::strip_ansi(&coloured),
        usage_error(&["glow", "--color", "never"])
    );
}

#[test]
fn usage_error_is_coloured_at_a_terminal() {
    let dir = scratch("usage-tty");
    let bin = dir.0.join("bin/vcdemo");
    let shown =
        |args: &[&str], env: &[(&str, &str)]| Pty::start(&dir, &bin, args, env).wait("try '");
    assert!(shown(&["glow"], &[]).contains(&vc_ui::Paint::ON.id("breathe")));
    assert!(!shown(&["glow", "--color=never"], &[]).contains('\x1b'));
    assert!(!shown(&["glow"], &[("NO_COLOR", "1")]).contains('\x1b'));
}
