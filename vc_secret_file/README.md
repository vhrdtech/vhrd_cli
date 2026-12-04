# vc_secret_file

Secret files on Windows: DPAPI sealing in the user's scope, the owner of an open file and owner-only access.

A CLI that keeps a secret in a file needs on Windows what mode `600`, the owner check and `O_NOFOLLOW` give it on Linux. This crate wraps the few Windows calls such a store makes, so the store holds no `unsafe` code:

- `seal` and `unseal`: DPAPI in the user's scope, never showing a dialog. Sealed bytes open only for the same Windows user on the same PC; opened bytes come back in a buffer wiped on drop.
- `Sid::of_process` and `Sid::owner_of`: the user this process runs as and the owner of an open file.
- `restrict_to_owner`: the file's owner set to this user, and an access list that lets in this user alone, inheriting nothing.
- `Sid` and `is_sealed` are plain Rust and work on every OS.

The crate's unsafe code is in `src/windows.rs`; each block says why it holds. Its item in [FEATURES.md](../FEATURES.md): `SECRET-1`.
