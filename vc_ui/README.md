# vc_ui

The parts of a command-line tool's output that every tool needs, for tools built with clap:

- Colors that turn off without a terminal or with `NO_COLOR`, and a `--color` flag
- One error line, `tool: message: cause`, with documented exit codes
- Usage errors that list the choices for a missing argument or subcommand
- Safe printing of strings from outside: control and direction characters are escaped, so a device name or a file name cannot change the terminal

```rust,no_run
use clap::Parser;
use vc_ui::{ColorFlag, Exit};

#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    color: ColorFlag,
    name: String,
}

fn run(cli: &Cli) -> Result<(), vc_ui::ExitError> {
    if cli.name.is_empty() {
        return Err(Exit::BAD_ARGS.error("the name is empty"));
    }
    println!("{} {}", vc_ui::good("hello"), vc_ui::escape(&cli.name));
    Ok(())
}

fn main() -> std::process::ExitCode {
    vc_ui::restore_sigpipe();
    let cli: Cli = vc_ui::parse();
    cli.color.apply();
    vc_ui::finish("tool", run(&cli), |_| None).into()
}
```

The [guide for command-line tools](https://github.com/vhrdtech/vhrd_cli/blob/main/docs/ux-guide.md) explains the rules behind it.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.
