# vc_complete

Shell completion for tools built with clap, in bash, zsh, and fish. The shell asks the tool itself on every press of Tab, so it can offer live values, such as the devices connected right now, each with a help text.

```rust,no_run
use clap::{Arg, Command};
use clap_complete::ArgValueCompleter;

fn cli() -> Command {
    Command::new("mycli").arg(Arg::new("device").add(ArgValueCompleter::new(
        vc_complete::values(|| {
            Ok::<_, std::io::Error>(vec![("2100AB".to_string(), "Board on the desk".to_string())])
        }),
    )))
}

fn main() {
    vc_complete::complete(cli); // answers the shell and exits, or returns
    let _matches = cli().get_matches();
}
```

To turn it on, add one line to the shell's configuration:

| Shell | Line |
|---|---|
| bash | `source <(COMPLETE=bash mycli)` |
| zsh | `source <(COMPLETE=zsh mycli)` |
| fish | `COMPLETE=fish mycli \| source` |

- Values with spaces, quotes, `@`, `:`, or `=` complete correctly in bash.
- An error or a panic while listing values gives no candidates and no output, so pressing Tab never disturbs the line.
- The module `rc` writes the line above into the shell's configuration and keeps it current.

The crate builds on the dynamic completion of `clap_complete`, which that crate still marks as unstable.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.
