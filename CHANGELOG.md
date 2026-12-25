# Changelog

All notable changes to the vhrd_cli crates and docs. The format follows [Keep a Changelog](https://keepachangelog.com/), versions follow [Semantic Versioning](https://semver.org/). Feature IDs refer to [FEATURES.md](FEATURES.md).

## [Unreleased]

### Added

- `vc_steps`: `Bar` and `Bars` show transfers side by side: amount, speed, time left, or a stall (STEPS-1).
- `vc_steps`: `Bytes` writes an amount of data as people do, such as `72.8 MB` (STEPS-1).

### Changed

- `vc_steps`: `duration` has hours, such as `1 h 30 min` (STEPS-1).

## [0.3.6] - 2026-12-24

### Fixed

- `vc_complete` leaves out a value with a control character: bash could take part of it unquoted (COMP-1).

## [0.3.5] - 2026-12-24

### Fixed

- `vc_build`: the `--version` line keeps its form where the commit time is unknown (VER-1).

## [0.3.4] - 2026-12-24

### Added

- `vc_build`, `vc_ui` and `vc_complete` have a README and the license files in their packages, ready for crates.io (REPO-2).

### Changed

- `vc_build`: the `--version` line leaves the commit time out where it is unknown (VER-1).

### Fixed

- `vc_build`: a tool installed from crates.io shows the commit of its package (VER-1).
- `vc_build`: a tool installed with `cargo install --git` no longer shows `-dirty` (VER-1).
- `vc_ui::escape` also escapes U+061C, U+200E, U+200F and the separators U+2028 and U+2029 (UI-1).
- `vc_settings` escapes U+2028 and U+2029 in the keys and values it prints (CFG-1).

## [0.3.3] - 2026-12-23

### Changed

- `vc_prompt::Terminal` reads the terminal, never stdin: a pipe may carry data, and `yes |` answers nothing (PROMPT-1).

## [0.3.2] - 2026-12-23

### Added

- `vc_steps`: the steps of a long run, a spinner, then a line with result and duration (STEPS-1).
- `vc_prompt`: yellow frames, passwords shown as `*`, three tries, and yes or no questions with no as default (PROMPT-1).
- `vc_release_key`: a minisign key read from a KeePassXC attachment and opened at the terminal (KEY-1).
- The CLI UX guide's section 9 asks for a frame where a person must act and a `*` per typed character (PROMPT-1).
- `vc_test::Pty::wait_echo_off` waits until a program reads a password (PROMPT-1).

## [0.3.1] - 2026-12-14

### Fixed

- `vc_test` builds for Windows: its pty shells are Unix-only, a scratch `bin/` holds a copy there (UI-3).

## [0.3.0] - 2026-12-13

### Added

- `vc_settings::Edit`: change or unset one setting in a file, keeping its comments, order and unknown keys (CFG-2).
- The CLI UX guide's section 10 says how `config set`, `config unset` and `--set` change settings (CFG-2).
- `setdemo config set` and `config unset`: change the user, project or system file (CFG-2).
- `vc_settings::Layers::flag_text`: a `--set KEY=VALUE` flag, its text read as a variable's, into maps too (CFG-2).

### Changed

- `vc_settings::Layers::flag` reports a key that is no setting as a bad value instead of panicking (CFG-2).

## [0.2.0] - 2026-12-13

### Added

- `vc_settings`: typed settings from defaults, files, `TOOL_*` variables and flags, with the origin of every value (CFG-1).
- `vc_settings::MustUnderstand` and `Secret`: a section held whole when not understood, a value never shown (CFG-1).
- The CLI UX guide's section 10 names `vc_settings`, the file names and what a project file cannot set (CFG-1).

## [0.1.1] - 2026-12-13

### Added

- `vc_secret_file`: DPAPI sealing in the user's scope, file owners and owner-only access for secret files on Windows (SECRET-1).
- `vc_ui::parse` and `vc_ui::matches`: an error for a missing argument or subcommand lists the choices with help texts (UI-3).
- `vc_test::missing_choices_listed`: a CLI's own test fails where such an error leaves the choices out (UI-3).
- The CLI UX guide says that CLIs parse with `vc_ui::parse` or `vc_ui::matches` (UI-3).

### Changed

- `vc_ui` turns on clap's `color` feature: help and usage errors of its CLIs are coloured at a terminal (UI-3).

## [0.1.0] - 2026-11-25

### Added

- `vc_picker`: a fuzzy picker below the prompt with columns, fzf syntax and highlighted matches; `vc_picker::tab` opens it from a completer (PICK-1).
- `vc_complete::tab_picker` and `TOOL_TAB_PICKER=0`: where Tab may open a picker (PICK-1).
- `vc_complete::Completion::pick_widget` and `rc::Block::pick_key`: a key such as Alt+D opens the picker, set in the rc block (PICK-1).

### Changed

- Docs name the Portwright repo `portwright` (was `typec_dongle`, renamed).
- **Breaking:** `vc_complete::complete_with` is gone; `Completion::new(cli).extra(f).complete()` takes its place (PICK-1).

### Fixed

- zsh and fish complete a word typed with an open quote, such as `'alpha t` (COMP-1).
- fish puts a picked value on the line without its help text (COMP-1).

## [0.0.4] - 2026-11-15

### Changed

- `vc_usage` recording is opt-in, off by default: `TOOL_USAGE_DIR=DIR` or `TOOL_USAGE=on` enables it (USAGE-2).

## [0.0.3] - 2026-11-15

### Added

- `vc_usage`: each run counted per subcommand and flag in a bounded local file, and a report listing the unused parts (USAGE-1).
- `vc_build::civil_date`: the civil date of a day counted from 1970-01-01, the one date helper the crates share (VER-1).

## [0.0.2] - 2026-11-14

### Added

- `vc_complete`: bash, zsh and fish completion for clap CLIs with live values and help texts, on clap_complete's dynamic completion. One call at the top of `main`; a bash adapter that quotes values and handles the `@`, `:` and `=` word breaks without falling back to file names; zsh offers candidates that replace the typed word in a menu; fish takes a picker's choice. A failing or panicking completer gives no candidates and prints nothing. Helpers for candidates (`cand`, `filtered`, `values`) and the line being completed (`split_line`, `comp_words`, `word_after`), and the example CLI `vcdemo` (COMP-1).
- `vc_complete::rc`: the marked completion block in the bash, zsh and fish config files for a list of CLIs, written once, replaced when it changes, and taking the place of hand-written registration lines (COMP-2).
- `vc_ui`: colour from one style set with `--color auto|always|never`, off without a terminal or with `NO_COLOR`; paint helpers, `visible_width` and `strip_ansi`; the error line with the tool's name and the whole cause chain; the `Exit` type (0, 1, 2, tool categories 3 to 63, 75 and 78) and `finish` for the end of `main`; `Untrusted` escaping of outside strings; `restore_sigpipe` so `tool | head` ends quietly (UI-1).
- The CLI UX guide says the range of a tool's own exit categories, 3 to 63 (UI-1).
- `vc_build`: the `--version` line `0.3.1 (efc600d, commit 26 Oct 2026 10:02 UTC)` from one call in `build.rs` and `build_info!()` in the binary; worktree-safe, std only (VER-1).
- `vc_build::version!()`: the line as a `&'static str` for clap's `#[command(version = ...)]` (VER-1).
- `vc_ui::HEADING`: bold for a heading in a report (UI-1).
- docs: README, AGENTS.md, FEATURES.md and the guide name the v0.1 crates and their entry points.

## [0.0.1] - 2026-11-07

### Changed

- docs: internal references removed

## [0.0.0] - 2026-11-03

### Added

- The Cargo workspace, dual-licensed MIT or Apache-2.0, with README, AGENTS.md, FEATURES.md and the just recipes `test` (with `--changed`), `lint`, `install` and `deploy` (REPO-1).
- The CLI UX guide, `docs/ux-guide.md`: how the command-line tools look and behave, from completion and help to output, errors, progress, prompts, configuration, `--version` and tests. The rules every UI shares are linked from vhrd_egui's UX guide, section 2 (GUIDE-1).
- `repo_checks`, a test-only crate: the guide stays at its path with its sections and its link to the shared UI rules, AGENTS.md links to it, and no Markdown file carries a private path (REPO-1).
