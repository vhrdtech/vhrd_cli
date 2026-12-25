# vhrd_cli

Small shared crates for Rust command-line tools, and the guide they follow: the twin of [vhrd_egui](https://github.com/vhrdtech/vhrd_egui) for CLIs.

- **The guide:** [docs/ux-guide.md](docs/ux-guide.md) says how a CLI looks and behaves: completion, help, colour, output, errors and exit codes, progress, prompts, configuration, `--version` and the tests that keep it so. Read it before building or changing a CLI.
- **The crates** (`vc_*`) do the parts every CLI needs, so a new CLI gets them by adding a dependency instead of copying code:
  - `vc_build`: the `--version` line with version, git SHA and commit time.
  - `vc_ui`: colour that turns off without a terminal or with `NO_COLOR`, the error line, exit codes, safe printing of outside strings, and parsing whose errors list the choices for a missing argument or subcommand.
  - `vc_complete`: bash, zsh and fish completion with live values and help texts, on clap's dynamic completion.
  - `vc_usage`: each run counted per subcommand and flag in a small local file, and a report that names the parts nobody uses.
  - planned: `vc_cmd`: commands that register themselves.
  - `vc_picker`: a fuzzy picker below the prompt, opened by Tab when a value has several hits or by a key such as Alt+D.
  - `vc_secret_file`: secret files on Windows, sealed with DPAPI for the user, their owner checked, access for the owner alone.
  - `vc_settings`: settings from defaults, files, environment variables and flags in one typed struct, with the origin of every value.
  - `vc_steps`: the steps of a long run, a spinner while each works, or a bar with speed and time left for a transfer, then one line with its result and duration; tables and deploy summaries are planned.
  - `vc_prompt`: a yellow frame where a person has to act, passwords shown as `*`, yes or no questions, and tries that end.
  - `vc_release_key`: a minisign release key read from a KeePassXC database and opened at the terminal.
  - planned: `vc_template`: a small CLI that shows every piece.

`vc_build`, `vc_ui` and `vc_complete` are on crates.io: `vc_ui = "0.3"`. A CLI takes the others as git dependencies on the default branch, with no tag or rev: `vc_picker = { git = "https://github.com/vhrdtech/vhrd_cli" }`. Its Cargo.lock fixes the version.

Heavy parts (progress bars, the terminal UI of the picker) sit in crates of their own, so a small CLI pays only for what it uses.

What works and what is planned: [FEATURES.md](FEATURES.md). Changes: [CHANGELOG.md](CHANGELOG.md). Working on the repo: [AGENTS.md](AGENTS.md).

## Commands

- `just test`: all tests (`just test --changed`: only the crates changed against main and their dependents).
- `just lint`: clippy (for `vc_settings` on wasm32 too), formatting and unused dependencies; it only checks.
- `just install`, `just deploy`: build with the deploy profile; `deploy` first brings the checkout up to main.

The tests run through [cargo-nextest](https://nexte.st/); `just lint` needs [cargo-machete](https://github.com/bnjbvr/cargo-machete).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this work, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
