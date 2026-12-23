//! A minisign release key that never touches a disk: read from an attachment in a KeePassXC database through
//! `keepassxc-cli`, then opened with its own password.
//!
//! [`Attachment::ask`] and [`KeyText::ask_open`] ask a [`vc_prompt::Person`], show the wait as a [`vc_steps::Step`]
//! and ask again after a wrong password. The caller shows its own [`vc_prompt::Frame`] before each, since only it
//! knows what is signed. [`Attachment::read`] and [`KeyText::open`] do the same work without a person.
//!
//! ```no_run
//! use vc_prompt::{Frame, Person as _, Terminal};
//! use vc_release_key::{Attachment, KeyError};
//!
//! fn signing_key() -> Result<minisign::SecretKey, KeyError> {
//!     let mut person = Terminal::new()?;
//!     let attachment = Attachment::new("/home/me/keys.kdbx", "Tool signing key", "tool.key");
//!     // before a long build: a missing program or database should not show after minutes
//!     attachment.check()?;
//!     person.show(&Frame::new("Your turn: the password of the database").field("Release", "1.2.3"));
//!     let text = attachment.ask(&mut person, "Database password")?;
//!     person.show(&Frame::new("Your turn: the password of the key"));
//!     text.ask_open(&mut person, "Key password")
//! }
//! ```
//!
//! # Each user needs this in its profile
//!
//! A minisign key takes 1 GiB of memory and a second to open, on purpose. In a build without optimisation it is
//! more than half a minute. A profile counts only in the workspace that is built, so a tool that is run with
//! `cargo run` puts this into its own root `Cargo.toml`:
//!
//! ```toml
//! [profile.dev.package.scrypt]
//! opt-level = 3
//! ```
//!
//! # Where the secrets are
//!
//! The database password goes into the stdin of `keepassxc-cli` and nowhere else. Neither password nor the key is on
//! a command line, in the environment, in a file or in an error text. The buffers of this crate are wiped when they
//! are dropped, and minisign wipes its own.

mod attachment;
mod error;
mod key;

pub use attachment::Attachment;
pub use error::KeyError;
pub use key::{KEY_LEN_MAX_BYTES, KeyText};
