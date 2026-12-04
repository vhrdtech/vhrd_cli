//! Secret files on Windows: DPAPI sealing in the user's scope, the owner of an open file and owner-only access.
//!
//! A CLI that keeps a secret in a file (an API key, an app's client secret) needs on Windows what mode `600`, the
//! owner check and `O_NOFOLLOW` give it on Linux. Windows has no permission bits; it has the Data Protection API
//! (DPAPI) and access control lists. This crate wraps the few calls such a store makes, so the store itself holds no
//! `unsafe` code:
//!
//! - `seal` and `unseal`: DPAPI in the user's scope. The sealed bytes open only for the same Windows user on the
//!   same PC, so a copy of the file, of the disk or of a backup reads nothing elsewhere. Neither call ever shows a
//!   dialog (`CRYPTPROTECT_UI_FORBIDDEN`); the opened bytes come back in a buffer wiped on drop, and DPAPI's own copy
//!   is wiped before it is freed.
//! - `Sid::of_process` and `Sid::owner_of`: the user this process runs as, and the owner of an open file, to
//!   refuse a file someone else put there.
//! - `restrict_to_owner`: the file's owner set to this process's user, and an access list that lets in that user
//!   alone and inherits nothing from the folder.
//!
//! [`Sid`] and [`is_sealed`] are plain Rust and work on every OS; the rest is built on Windows only.
//!
//! ```no_run
//! # #[cfg(windows)]
//! # fn main() -> std::io::Result<()> {
//! let sealed = vc_secret_file::seal(b"client_secret = \"...\"", "twitch-app")?;
//! assert!(vc_secret_file::is_sealed(&sealed));
//! let plain = vc_secret_file::unseal(&sealed)?;
//! assert_eq!(&plain[..], b"client_secret = \"...\"");
//! # Ok(())
//! # }
//! # #[cfg(not(windows))]
//! # fn main() {}
//! ```

mod sid;
#[cfg(windows)]
mod windows;

pub use sid::{Sid, SidError};
#[cfg(windows)]
pub use windows::{restrict_to_owner, seal, unseal};

/// The first bytes of every DPAPI blob: version 1, then the GUID of DPAPI's provider,
/// `df9d8cd0-1501-11d1-8c7a-00c04fc297eb`, in its binary order.
pub const SEALED_PREFIX: [u8; 20] = [
    0x01, 0x00, 0x00, 0x00, 0xD0, 0x8C, 0x9D, 0xDF, 0x01, 0x15, 0xD1, 0x11, 0x8C, 0x7A, 0x00, 0xC0,
    0x4F, 0xC2, 0x97, 0xEB,
];

/// Whether `bytes` begin as a DPAPI blob does, so a plain file can be told from a sealed one before `unseal` is
/// tried. It says nothing about whether the blob opens for this user.
///
/// ```
/// assert!(!vc_secret_file::is_sealed(b"client_secret = \"...\""));
/// assert!(vc_secret_file::is_sealed(&vc_secret_file::SEALED_PREFIX));
/// ```
pub fn is_sealed(bytes: &[u8]) -> bool {
    bytes.starts_with(&SEALED_PREFIX)
}
