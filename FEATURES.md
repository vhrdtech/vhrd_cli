# vhrd_cli features and roadmap

This file is the single source of truth for what vhrd_cli does, what is broken and what is planned, for humans and AI agents alike. [CHANGELOG.md](CHANGELOG.md) records what changed and when; this file records the current state.

## How to use this file

- **Status** of each item:
  - ✅ done
  - 🚧 in progress or partially done (the note says what is missing)
  - 🐛 implemented, but with known bugs
  - ⬜ stub: types or API exist but do nothing yet
  - 📋 planned
  - 💡 idea, not committed to
  - ⛔ blocked (the note says on what)
  - 🔍 probably done or obsolete, needs a check before closing
- **IDs** (`COMP-1`, `UI-2`) are stable: never renumber or reuse one. New items take the next free number of their area. Use the ID in commit messages, CHANGELOG entries and code `TODO`s (`// TODO(COMP-1): ...`).
- Items are grouped by area. Each area lists what works first, then open items by priority.
- When finishing work, update the item in the same commit: mark it ✅, add a pointer (crate, module, test) and move it up to the done items of its area. Don't delete done items. Items that turn out obsolete go to [Dropped and superseded](#dropped-and-superseded) with a one-line reason.
- A bug you find but don't fix gets an entry (🐛 on the feature, or a new item) with what triggers it.

## Crates

- `vc_build`: the `--version` line (VER-1).
- `vc_ui`: colour, the error line, exit codes, safe printing (UI-1), the parse entry point (UI-3).
- `vc_complete`: shell completion and the rc block (COMP-1, COMP-2).
- `vc_usage`: usage records per subcommand and flag, and their report (USAGE-1).
- `vc_picker`: the fuzzy picker below the prompt, on Tab and on a key (PICK-1).
- `vc_secret_file`: secret files on Windows: DPAPI sealing, owners, owner-only access (SECRET-1).
- `vc_settings`: settings in layers with the origin of every value (CFG-1), and one setting changed in a file (CFG-2).
- `vc_steps`: the steps of a long run (STEPS-1).
- `vc_prompt`: frames, passwords and questions at the terminal (PROMPT-1).
- `vc_release_key`: a minisign key from a KeePassXC database (KEY-1).
- `repo_checks` (not published): the repo-wide tests.
- `vc_test` (not published): the test harness the crates' tests share.

The other `vc_*` crates are planned under their areas below.

## GUIDE: the CLI UX guide

- ✅ **GUIDE-1 cli-ux-guide**: [docs/ux-guide.md](docs/ux-guide.md), how the CLIs look and behave, in sections from the command line's shape to testing, with a checklist for a new CLI. The rules every UI shares are linked from vhrd_egui's UX guide, section 2. Checked by `repo_checks/tests/docs.rs`.

## REPO: the repo itself

- ✅ **REPO-1 workspace-skeleton**: the Cargo workspace, dual MIT or Apache-2.0, the just recipes `test` (with `--changed`), `lint`, `install` and `deploy`, nextest with a slow-test kill, the Rust build profiles. `repo_checks/tests/docs.rs` keeps the guide's path, sections and links, and keeps private paths out of the Markdown.
- ✅ **REPO-2 crates-io**: `vc_build`, `vc_ui` and `vc_complete` on crates.io, each with a README and the license files.

## VER: the --version line

- ✅ **VER-1 vc-build**: [`vc_build`](vc_build/src/lib.rs), the `--version` line `tool 0.4.2 (a1b2c3d-dirty, commit 3 Oct 2026 18:20 UTC)` from a worktree-safe `build.rs` helper without extra crates (guide section 11): `vc_build::emit()` in build.rs, `build_info!()` and `Info::line()` in the binary, `version!()` for clap's `#[command(version = ...)]`. The commit's time, `-dirty` from `git status --porcelain` (cargo's own mark in a checkout does not count), the SHA of `.cargo_vcs_info.json` in a crates.io package, `unknown` without git. v0.1.

## UI: colour, errors and safe printing

- ✅ **UI-1 vc-ui**: `vc_ui`, on anstyle without indicatif. `--color auto|always|never` (`ColorFlag`), off per stream when it is not a terminal or with `NO_COLOR` set and not empty; one style set with paint helpers (good, warn, err, dim, id, date, status words, `next:` hints, `HEADING`) and `Paint::ON`/`OFF` for tests; `visible_width` and `strip_ansi` (CSI, OSC, wide characters); the error line `tool: message: cause: cause`, escaped, red or yellow for a `Warning`; `Exit` with 0, 1, 2, tool categories 3 to 63, 75 and 78, and `finish` for the end of `main`; `Untrusted` and `escape` for outside strings (control characters, bidi characters, line and paragraph separators); `restore_sigpipe` (guide sections 6 and 7). Tests: unit tests per module, `vc_ui/tests/process.rs` runs SIGPIPE, the error line and exit codes in a child process.
- ✅ **UI-3 missing-choices**: `vc_ui::parse` and `vc_ui::matches` ([`parse.rs`](vc_ui/src/parse.rs)), called in place of clap's `Parser::parse` and `get_matches`: a missing argument with possible values lists them with their help texts, also within a required group, and a missing subcommand lists the subcommands with theirs (guide section 7). Every usage error, `--help` and `--version` follow `--color` and `NO_COLOR`; exit codes stay clap's. `try_parse_from` and `try_matches_from` return the error instead. `vc_test::missing_choices_listed` ([`choices.rs`](vc_test/src/choices.rs)) runs a CLI's binary through its command tree and fails where an error leaves the choices out. Where clap prints the short help instead of an error (`arg_required_else_help`), that help stays as clap has it. Tests: unit tests in `parse.rs`, `vc_complete/tests/it/usage.rs` on the example CLI `vcdemo`.

## COMP: shell completion

- ✅ **COMP-1 vc-complete**: `vc_complete`, bash, zsh and fish completion with live values and help texts on clap_complete's dynamic completion (guide section 5). One call at the top of `main` (`complete`, or `Completion` for extra registration lines and the pick widget); the quoting bash adapter with `@`, `:` and `=` word breaks and no file-name fallback, zsh with a menu for candidates that replace the word, fish with the picked-candidate mark (`vc_complete/src/adapters.rs`); candidate helpers `cand`, `filtered`, `values`, the line helpers `split_line`, `CurrentWord`, `comp_words`, `word_after` (`src/lib.rs`, `src/line.rs`). An error or a panic in a completer gives no candidates and nothing on stderr. Tests: `tests/it/protocol.rs` (bash as readline drives it, the zsh and fish answers), `tests/it/shells.rs` (TAB in bash, zsh and fish in a pty, a missing shell skipped with a line), driving the example CLI `examples/vcdemo.rs`. v0.1.
- ✅ **COMP-2 rc-block**: `vc_complete::rc`, the marked completion block in `~/.bashrc`, `~/.zshrc` and fish's `config.fish` for a list of CLIs given by the caller, each sourced only where it is installed: added once, replaced in place when it differs, the hand-written `source <(COMPLETE=...)` lines it replaces taken out, a backup of the old file, and no line lost when the end marker is missing (`vc_complete/src/rc.rs`). v0.1.

## CMD: the command registry

- 📋 **CMD-1 vc-cmd**: `vc_cmd`, commands that register themselves per module (linkme), their help rows, the registry test and the help-coverage checks (guide sections 3 and 4). v0.2.

## CFG: settings

- ✅ **CFG-1 vc-settings**: [`vc_settings`](vc_settings/src/lib.rs), the guide's section 10 for CLIs and apps, without clap or a GUI. A serde struct with doc comments declares the settings, and its JSON Schema (schemars) drives the rest (`schema.rs`, `tool.rs`). Layers: defaults, the system, user and project `TOOL.toml` (`files.rs`), `TOOL_*` variables and flags (`layers.rs`), merged per key with the place of every value (`resolve.rs`). Unknown keys warn, `Layers::check` refuses them; `load` refuses a bad value, `resolve` leaves it out and names it. `MustUnderstand` sections are held whole, also where a project file sets one or the system or user file is unreadable; `Secret` values are never shown (`mark.rs`). `show` and `show_json` give `config show --origin` (`loaded.rs`). Files are bounded (`FILE_BYTES_MAX`) and so are the bad values named per layer. Builds for wasm32, checked by `just lint`. Tests: `vc_settings/tests/it`, every layer through the library and through the example CLI `examples/setdemo.rs` with real files.
- ✅ **CFG-2 save-settings**: [`vc_settings::Edit`](vc_settings/src/edit.rs) changes one setting in the file of one layer through toml_edit, for a settings page and `config set`: `Tool::edit_file` (or `Tool::edit` for stored text), `Edit::set`, `set_text`, `unset`, `save`. Comments, order and unknown keys stay; a change that brings a problem is refused and the text stays; a section emptied by `unset` goes unless a comment is on it. `save` writes a new file that replaces the old one, keeps a link and the permissions, and refuses a file changed since it was read. `Layers::flag_text` takes `--set KEY=VALUE`, and `Layers::flag` reports a key that is no setting as a bad value, never a panic. setdemo has `config set` and `config unset`. Tests: `vc_settings/tests/it/edit.rs`, `cli.rs`, `layers.rs`.

## USAGE: usage records

- ✅ **USAGE-1 vc-usage**: [`vc_usage`](vc_usage/src/lib.rs), a local, cheap record of each invocation per subcommand and per flag (guide section 11). Signals from clap's tree and matches, never positional or free-form values (`signal.rs`); an append-only log folded under a lock into a counts file at `LOG_BYTES_MAX`, at most `SIGNALS_MAX` signals, the source per run (terminal, script, agent) (`store.rs`); the report of every signal of the tree with its counts, the never-used ones included (`report.rs`). `record` never fails or prints. Tests: unit tests per module, scratch directories only. v0.2.
- ✅ **USAGE-2 vc-usage-opt-in**: recording is opt-in, off by default (`Store::locate`, `store.rs`): nothing until `TOOL_USAGE_DIR=DIR` or `TOOL_USAGE=on`; `TOOL_USAGE_DIR=off` stays off even then. No directory is created until enabled. v0.2.

## STEPS: long runs

- 🚧 **STEPS-1 vc-steps**: [`vc_steps`](vc_steps/src/lib.rs), on indicatif (guide section 8). Done: `Step`, a spinner with the elapsed time, then one line with a mark, the result and the duration; `start_with_output` for a program that prints itself; a step dropped by `?` leaves a failed line; one line per step without a terminal. `Bar` and `Bars` (`bars.rs`, the text in `transfer.rs`): transfers side by side with a bar, the amount, the speed, the time left, "no data for 20 s" when nothing comes; without a terminal a plain line a minute. Tests: the text with an injected clock; `tests/it` drives `stepdemo` and `bardemo` in a pipe and a pty. Missing: headers per step and node, tables measured on visible text, the deploy summary.

## PROMPT: asking a person

- ✅ **PROMPT-1 vc-prompt**: [`vc_prompt`](vc_prompt/src/lib.rs), what only a person can give (guide section 9): `Frame`, a yellow box wrapped to 30 to 100 columns (`frame.rs`); `Person` with `Terminal`, which reads the controlling terminal and never stdin, and refuses without one, and `Script` for tests; `password`, a `*` per character and three tries; `confirm`, no by default (`person.rs`). Tests: `tests/it` types into `promptdemo` in a pty: stars, backspace, Ctrl-C with the echo back on, `NO_COLOR`, a pipe on stdin that answers nothing, no controlling terminal.

## KEY: release signing keys

- ✅ **KEY-1 vc-release-key**: [`vc_release_key`](vc_release_key/src/lib.rs), a minisign secret key that never is a file: `Attachment` reads it through `keepassxc-cli`, the password on its stdin (`attachment.rs`); `KeyText` opens it, also from a file or a pipe (`key.rs`); `KeyError` names what is missing. A tool run unoptimised sets `opt-level = 3` for scrypt in its own dev profile. Tests: `tests/it` with a stand-in for `keepassxc-cli` and a throw-away key; the arguments and messages are those of KeePassXC 2.8.0.

## TPL: the example CLI

- 📋 **TPL-1 vc-template**: `vc_template`, a small CLI that uses every piece and shows how a new CLI starts. v0.2.

## PICK: the picker

- ✅ **PICK-1 vc-picker**: [`vc_picker`](vc_picker/src/lib.rs), the fuzzy picker drawn below the prompt on `/dev/tty` (guide sections 5.1 to 5.3): columns with a header that fit the terminal, the caller's own ranking (`Source`) then fuzzy matching with fzf's syntax, matched letters lit, a bottom line, Enter / Ctrl-Y / Esc (`state.rs`, `layout.rs`, `draw.rs`, `term.rs`). `vc_picker::tab` opens it from a completer with several hits and gives the pick as the one candidate; `vc_complete::tab_picker` says where it may run (bash, zsh, fish, not with `TOOL_TAB_PICKER=0`). The key: `vc_complete::Completion::pick_widget` registers the widget, `rc::Block::pick_key` binds it in the block (`Key::Alt('d')`). Tests: unit tests per module; `vc_picker/tests/it` drives the example CLI `pickdemo` in bash, zsh and fish in a pty (Tab, Ctrl-Y, Esc, `TOOL_TAB_PICKER=0`, Alt+D on and off). v0.3.
- 📋 **PICK-3 help-lookup**: the help lookup over every command, flag and help text on the picker (guide section 4.1). Waits on CMD-1.

## SECRET: secret files

- ✅ **SECRET-1 vc-secret-file**: [`vc_secret_file`](vc_secret_file/src/lib.rs), what a secret store needs on Windows in place of mode `600`, the owner check and `O_NOFOLLOW`: `seal` and `unseal` with DPAPI in the user's scope and `CRYPTPROTECT_UI_FORBIDDEN`, the opened bytes wiped on drop and DPAPI's copy wiped before it is freed; `Sid::of_process`, `Sid::owner_of` an open file; `restrict_to_owner` sets the owner to the process's user and a protected access list for that user alone. `Sid` and `is_sealed` are plain Rust on every OS. The unsafe code is in `src/windows.rs`. Tests: `src/sid.rs` unit tests, `tests/it/main.rs` on Windows.

## Dropped and superseded

None yet.
