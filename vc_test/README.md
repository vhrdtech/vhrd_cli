# vc_test

The test harness of the vhrd_cli crates, not published: finds the example binaries cargo builds with the tests, makes scratch directories, starts commands with a clean environment, and runs bash, zsh and fish interactively in a pty so a test can type into them and read the line back.

`missing_choices_listed(bin, &cli)` walks a CLI's command tree, runs each command that asks for a choice without one, and fails where the error leaves the possible values or the subcommands out. A CLI in another repo calls it from its own tests, with `vc_test = { git = "https://github.com/vhrdtech/vhrd_cli" }` as a dev-dependency.

Only dev-dependencies use it, and it builds on Unix only.
