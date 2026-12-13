//! The parse entry point (guide section 7): clap's own parsing, with the choices added to an error that asks for
//! one. clap lists the possible values after a wrong value, but not after a missing one.

use crate::color::{ColorChoice, ID, Paint, set_color};
use crate::width::visible_width;
use clap::builder::StyledStr;
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Arg, ArgMatches, Command, Error, Parser, ValueEnum as _};
use std::ffi::OsString;
use std::io::Write as _;

/// The command line as `C`, in place of [`Parser::parse`]: on a usage error it prints the error and exits with 2,
/// on `--help` and `--version` it prints them and exits with 0.
///
/// A missing argument with a fixed set of values lists them, a missing subcommand lists the subcommands, each with
/// its help text:
///
/// ```text
/// error: the following required arguments were not provided:
///   <EFFECT>
///
///   tip: possible values for <EFFECT>:
///     solid    One colour
///     breathe  Fades in and out
///
/// Usage: tool glow <EFFECT>
/// ```
///
/// Colour follows the rest of the crate: `--color` when the CLI has [`crate::ColorFlag`], `NO_COLOR`, and off
/// without a terminal.
///
/// ```no_run
/// #[derive(clap::Parser)]
/// struct Cli {
///     #[command(flatten)]
///     color: vc_ui::ColorFlag,
/// }
///
/// let cli: Cli = vc_ui::parse();
/// cli.color.apply();
/// ```
pub fn parse<C: Parser>() -> C {
    let args: Vec<OsString> = std::env::args_os().collect();
    plain_parse(&args).unwrap_or_else(|err| stop(&C::command, &args, err))
}

/// The command line as clap's matches, in place of [`Command::get_matches`]: [`parse`] for a CLI on clap's builder
/// API. `cli` builds the command, as `vc_complete::complete` takes it.
///
/// ```no_run
/// fn cli() -> clap::Command {
///     clap::Command::new("tool").subcommand(clap::Command::new("ls").about("List the devices"))
/// }
///
/// let matches = vc_ui::matches(cli);
/// ```
pub fn matches(cli: impl Fn() -> Command) -> ArgMatches {
    let args: Vec<OsString> = std::env::args_os().collect();
    cli()
        .try_get_matches_from(&args)
        .unwrap_or_else(|err| stop(&cli, &args, err))
}

/// `args` as `C`, or the error [`parse`] would print. The first argument is the program's name.
///
/// ```
/// #[derive(Clone, Debug, clap::ValueEnum)]
/// enum Effect {
///     /// One colour
///     Solid,
/// }
///
/// #[derive(Debug, clap::Parser)]
/// struct Cli {
///     effect: Effect,
/// }
///
/// let err = vc_ui::try_parse_from::<Cli>(["tool"]).unwrap_err();
/// assert!(err.to_string().contains("possible values for <EFFECT>:\n    solid  One colour\n"));
/// assert_eq!(err.exit_code(), 2);
/// ```
pub fn try_parse_from<C: Parser>(
    args: impl IntoIterator<Item = impl Into<OsString>>,
) -> Result<C, Error> {
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    plain_parse(&args).map_err(|err| with_choices(&C::command, &args, err, Paint::stderr()))
}

/// `args` as clap's matches, or the error [`matches()`] would print. The first argument is the program's name.
///
/// ```
/// use clap::Command;
///
/// let cli = || {
///     Command::new("tool")
///         .subcommand_required(true)
///         .subcommand(Command::new("ls").about("List the devices"))
/// };
/// let err = vc_ui::try_matches_from(cli, ["tool"]).unwrap_err();
/// assert!(err.to_string().contains("subcommands of 'tool':\n    ls    List the devices\n"));
/// ```
pub fn try_matches_from(
    cli: impl Fn() -> Command,
    args: impl IntoIterator<Item = impl Into<OsString>>,
) -> Result<ArgMatches, Error> {
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    cli()
        .try_get_matches_from(&args)
        .map_err(|err| with_choices(&cli, &args, err, Paint::stderr()))
}

fn plain_parse<C: Parser>(args: &[OsString]) -> Result<C, Error> {
    let mut matches = C::command().try_get_matches_from(args)?;
    C::from_arg_matches_mut(&mut matches).map_err(|err| err.format(&mut C::command()))
}

/// Prints `err` and ends the run with clap's exit code for it: 2, or 0 for `--help` and `--version`.
fn stop(cli: &dyn Fn() -> Command, args: &[OsString], err: Error) -> ! {
    // parsing failed, so the CLI never gets to apply its flag
    if let Some(choice) = color_flag(&cli(), args) {
        set_color(choice);
    }
    let err = with_choices(cli, args, err, Paint::stderr());
    // when the stream is gone there is nobody left to tell
    if err.use_stderr() {
        let text = rendered(&err, Paint::stderr());
        std::io::stderr().lock().write_all(text.as_bytes()).ok();
    } else {
        let text = rendered(&err, Paint::stdout());
        std::io::stdout().lock().write_all(text.as_bytes()).ok();
    }
    std::process::exit(err.exit_code())
}

fn rendered(err: &Error, paint: Paint) -> String {
    let text = err.render();
    if paint.is_on() {
        text.ansi().to_string()
    } else {
        text.to_string()
    }
}

/// The value of `--color` on a command line that did not parse, when `root` has the flag.
fn color_flag(root: &Command, args: &[OsString]) -> Option<ColorChoice> {
    if !root.get_arguments().any(|a| a.get_long() == Some("color")) {
        return None;
    }
    let mut words = args
        .iter()
        .skip(1)
        .map(|a| a.to_string_lossy())
        .take_while(|a| a != "--");
    while let Some(word) = words.next() {
        let value = match word.strip_prefix("--color") {
            Some("") => words.next()?,
            Some(rest) => match rest.strip_prefix('=') {
                Some(value) => value.to_owned().into(),
                None => continue,
            },
            None => continue,
        };
        return ColorChoice::from_str(&value, false).ok();
    }
    None
}

/// `err` with the choices it asks for, names in [`ID`]'s colour when `paint` is on. Every other error comes back
/// as it is.
fn with_choices(
    cli: &dyn Fn() -> Command,
    args: &[OsString],
    mut err: Error,
    paint: Paint,
) -> Error {
    let lists = match err.kind() {
        ErrorKind::MissingRequiredArgument => {
            let Some(ContextValue::Strings(missing)) = err.get(ContextKind::InvalidArg) else {
                return err;
            };
            missing_values(&commands(cli, args), missing, paint)
        }
        ErrorKind::MissingSubcommand => {
            let list = commands(cli, args)
                .last()
                .and_then(|cmd| subcommands(cmd, paint));
            if list.is_some() {
                // clap's own list: the same names without their help texts
                err.remove(ContextKind::ValidSubcommand);
            }
            list.into_iter().collect()
        }
        _ => return err,
    };
    if !lists.is_empty() {
        err.insert(ContextKind::Suggested, ContextValue::StyledStrs(lists));
    }
    err
}

/// The commands the line names, from the root to the last subcommand.
fn commands(cli: &dyn Fn() -> Command, args: &[OsString]) -> Vec<Command> {
    let mut root = cli().ignore_errors(true);
    // with `ignore_errors` the matches hold everything up to the error
    let matches = root.try_get_matches_from_mut(args);
    let mut path = vec![root];
    let mut level = matches.as_ref().ok();
    while let Some((name, below)) = level.and_then(ArgMatches::subcommand) {
        let Some(sub) = path.last().and_then(|cmd| cmd.find_subcommand(name)) else {
            break;
        };
        let sub = sub.clone();
        path.push(sub);
        level = Some(below);
    }
    path
}

/// A list per missing argument that has possible values. All of `missing` belong to one command of `path`, the last
/// one that has them all: clap checks a subcommand before its parent.
fn missing_values(path: &[Command], missing: &[String], paint: Paint) -> Vec<StyledStr> {
    path.iter()
        .rev()
        .find_map(|cmd| {
            missing
                .iter()
                .map(|shown| named(cmd, shown))
                .collect::<Option<Vec<_>>>()
        })
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .filter_map(|arg| possible_values(arg, paint))
        .collect()
}

/// The argument of `cmd` that clap's error shows as `shown`, or the arguments of the group it shows.
fn named<'a>(cmd: &'a Command, shown: &str) -> Option<Vec<&'a Arg>> {
    let shown = bare(shown);
    if let Some(arg) = cmd
        .get_arguments()
        .find(|arg| bare(&arg.to_string()) == shown)
    {
        return Some(vec![arg]);
    }
    cmd.get_groups()
        .map(|group| {
            group
                .get_args()
                .filter_map(|id| cmd.get_arguments().find(|arg| arg.get_id() == id))
                .collect::<Vec<_>>()
        })
        .find(|args| {
            let names: Vec<String> = args.iter().map(|arg| bare(&arg.to_string())).collect();
            names.join("|") == shown
        })
}

/// An argument's name without the marks for required, optional and repeated, which differ between an error, a group
/// and the argument itself.
fn bare(shown: &str) -> String {
    shown.replace("...", "").replace(['<', '>', '[', ']'], "")
}

fn possible_values(arg: &Arg, paint: Paint) -> Option<StyledStr> {
    let rows = arg
        .get_possible_values()
        .iter()
        .filter(|value| !value.is_hide_set())
        .map(|value| (value.get_name().to_owned(), first_line(value.get_help())))
        .collect();
    let arg = arg.clone().required(true);
    list(&format!("possible values for {arg}:"), rows, paint)
}

fn subcommands(cmd: &Command, paint: Paint) -> Option<StyledStr> {
    let rows = cmd
        .get_subcommands()
        .filter(|sub| !sub.is_hide_set())
        .map(|sub| (sub.get_name().to_owned(), first_line(sub.get_about())))
        .collect();
    let name = cmd.get_bin_name().unwrap_or_else(|| cmd.get_name());
    list(&format!("subcommands of '{name}':"), rows, paint)
}

fn first_line(text: Option<&StyledStr>) -> String {
    text.map(ToString::to_string)
        .and_then(|text| text.trim().lines().next().map(str::to_owned))
        .unwrap_or_default()
}

/// `title` and a line per name with its help text in a column of its own; `None` without a name.
fn list(title: &str, rows: Vec<(String, String)>, paint: Paint) -> Option<StyledStr> {
    let width = rows.iter().map(|(name, _)| visible_width(name)).max()?;
    let mut text = title.to_owned();
    for (name, help) in rows {
        text.push_str("\n    ");
        text.push_str(&paint.paint(ID, &name));
        if !help.is_empty() {
            text.push_str(&" ".repeat(width - visible_width(&name) + 2));
            text.push_str(&help);
        }
    }
    Some(text.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strip_ansi;
    use clap::builder::PossibleValue;
    use clap::{ArgGroup, value_parser};

    fn effect() -> Arg {
        Arg::new("effect").value_name("EFFECT").value_parser([
            PossibleValue::new("solid").help("One colour"),
            PossibleValue::new("breathe").help("Fades in and out\nover two seconds"),
            PossibleValue::new("off"),
            PossibleValue::new("debug").help("For tests").hide(true),
        ])
    }

    fn lights() -> Command {
        Command::new("demo")
            .arg(
                Arg::new("color")
                    .long("color")
                    .value_parser(value_parser!(ColorChoice)),
            )
            .subcommand(
                Command::new("lights")
                    .about("The lights")
                    .subcommand_required(true)
                    .subcommand(
                        Command::new("glow")
                            .about("Set the glow")
                            .arg(effect().required(true)),
                    )
                    .subcommand(Command::new("secret").about("For tests").hide(true)),
            )
    }

    fn error(cli: impl Fn() -> Command, line: &str) -> Error {
        try_matches_from(cli, line.split(' ')).expect_err(line)
    }

    /// The lists in `err`, without clap's lines around them.
    fn tips(err: &Error) -> String {
        let text = err.to_string();
        let start = text.find("  tip: ").unwrap_or(text.len());
        let end = text.find("\n\nUsage").unwrap_or(text.len());
        text.get(start..end).unwrap_or_default().to_owned()
    }

    #[test]
    fn missing_argument_lists_its_values_with_their_help() {
        let err = error(lights, "demo lights glow");
        assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument);
        assert_eq!(err.exit_code(), 2);
        assert_eq!(
            tips(&err),
            "  tip: possible values for <EFFECT>:\n    \
             solid    One colour\n    \
             breathe  Fades in and out\n    \
             off",
            "in:\n{err}"
        );
    }

    #[test]
    fn missing_subcommand_lists_them_with_their_about_once() {
        let err = error(lights, "demo lights");
        assert_eq!(err.kind(), ErrorKind::MissingSubcommand);
        assert_eq!(err.exit_code(), 2);
        assert!(
            tips(&err).starts_with(
                "  tip: subcommands of 'demo lights':\n    glow  Set the glow\n    help  "
            ),
            "{err}"
        );
        assert!(!err.to_string().contains("[subcommands:"), "{err}");
        assert!(!err.to_string().contains("secret"), "{err}");
    }

    #[test]
    fn options_repeated_and_conditional_arguments_are_found() {
        let cli = || {
            Command::new("demo")
                .arg(effect().long("with").required(true))
                .arg(
                    effect()
                        .id("more")
                        .value_name("MORE")
                        .num_args(1..)
                        .required(true),
                )
                .arg(
                    Arg::new("file")
                        .long("file")
                        .action(clap::ArgAction::SetTrue),
                )
                .arg(
                    effect()
                        .id("unless")
                        .long("unless")
                        .value_name("UNLESS")
                        .required_unless_present("file"),
                )
        };
        let tips = tips(&error(cli, "demo"));
        for name in ["--with <EFFECT>", "<MORE>...", "--unless <UNLESS>"] {
            assert!(
                tips.contains(&format!("possible values for {name}:\n    solid")),
                "{name} in:\n{tips}"
            );
        }
    }

    #[test]
    fn missing_group_lists_the_values_of_its_arguments() {
        let cli = || {
            Command::new("demo")
                .arg(effect())
                .arg(
                    Arg::new("preset")
                        .long("preset")
                        .value_parser(["day", "night"]),
                )
                .group(
                    ArgGroup::new("what")
                        .args(["effect", "preset"])
                        .required(true),
                )
        };
        let tips = tips(&error(cli, "demo"));
        assert!(tips.contains("for <EFFECT>:\n    solid"), "{tips}");
        assert!(tips.contains("for --preset <preset>:\n    day"), "{tips}");
    }

    #[test]
    fn parents_missing_argument_is_found_behind_a_complete_subcommand() {
        let cli = || {
            Command::new("demo")
                .arg(effect().long("with").required(true))
                .subcommand(Command::new("run").arg(Arg::new("file").required(true)))
        };
        let parents = tips(&error(cli, "demo run a.txt"));
        assert!(parents.contains("for --with <EFFECT>:"), "{parents}");
        assert_eq!(
            tips(&error(cli, "demo run")),
            "",
            "FILE has no fixed values"
        );
    }

    #[test]
    fn other_errors_stay_as_clap_has_them() {
        for line in ["demo lights glow pink", "demo lights glwo", "demo --help"] {
            let plain = lights()
                .try_get_matches_from(line.split(' '))
                .expect_err(line);
            assert_eq!(error(lights, line).to_string(), plain.to_string());
        }
    }

    #[test]
    fn names_are_coloured_and_nothing_else_changes() {
        let args: Vec<OsString> = ["demo", "lights", "glow"].map(Into::into).into();
        let render = |paint| {
            let err = lights().try_get_matches_from(&args).expect_err("no effect");
            rendered(&with_choices(&lights, &args, err, paint), paint)
        };
        let (on, off) = (render(Paint::ON), render(Paint::OFF));
        assert!(on.contains(&Paint::ON.id("breathe")), "{on:?}");
        assert!(!off.contains('\x1b'), "{off:?}");
        assert_eq!(strip_ansi(&on), off);
    }

    #[test]
    fn color_flag_is_read_from_a_line_that_does_not_parse() {
        let flag = |line: &str| {
            let args: Vec<OsString> = line.split(' ').map(Into::into).collect();
            color_flag(&lights(), &args)
        };
        assert_eq!(flag("demo --color never lights"), Some(ColorChoice::Never));
        assert_eq!(
            flag("demo lights --color=always"),
            Some(ColorChoice::Always)
        );
        for none in [
            "demo lights",
            "demo --color",
            "demo --color pink",
            "demo -- --color never",
        ] {
            assert_eq!(flag(none), None, "{none}");
        }
        let args = ["demo", "--color", "never"].map(Into::into);
        assert_eq!(color_flag(&Command::new("demo"), &args), None);
    }
}
