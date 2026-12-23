# vc_release_key

A minisign release key from a KeePassXC database, opened at the terminal without the key ever being a file.

- `Attachment` reads the key file with `keepassxc-cli attachment-export --stdout`; the database password goes into the program's stdin.
- `KeyText` is the encrypted key file, from an attachment, a file or a pipe; `open` gives the `minisign::SecretKey`.
- `ask` and `ask_open` do both with a person: `*` per typed character, the wait shown as a step, three tries.
- `KeyError` says what is missing (program, database, entry, attachment) and what to do. No password and no part of the key is in an error.

Opening a minisign key is slow on purpose, and takes 1 GiB of memory: about a second in an optimised build, more than half a minute without optimisation. A dependency cannot set the optimisation. A tool run with `cargo run` needs this in the `Cargo.toml` of its own workspace:

```toml
[profile.dev.package.scrypt]
opt-level = 3
```

The database has to open with a password alone, without a key file or hardware key. The terminal rules are in the CLI UX guide, [docs/ux-guide.md](../docs/ux-guide.md) sections 8 and 9.
