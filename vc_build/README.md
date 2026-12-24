# vc_build

The `--version` line of a command-line tool, with the version, the git commit, and the time of the commit:

```text
tool 0.3.1 (efc600d, commit 26 Oct 2026 10:02 UTC)
```

The crate uses only the standard library. Add it both as a dependency and as a build dependency:

```toml
[dependencies]
vc_build = "0.3"

[build-dependencies]
vc_build = "0.3"
```

Ask git for the commit in `build.rs`:

```rust,ignore
fn main() {
    vc_build::emit();
}
```

Then hand the line to clap, or print it yourself:

```rust,ignore
#[derive(clap::Parser)]
#[command(version = vc_build::version!())]
struct Cli {}
```

- The SHA ends in `-dirty` when the checkout has changes.
- The time is that of the commit, not of the build, so building the same commit again gives the same line.
- A tool installed from crates.io shows the commit that its package was made from, and `unknown` for the time.
- Without git, the commit is `unknown`. The build never fails because of it.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.
