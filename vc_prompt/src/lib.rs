//! What a CLI asks a person for, as the CLI UX guide's section 9 has it: a yellow [`Frame`] that says what is asked
//! and why, passwords with a `*` per typed character, a yes or no question where only a yes is a yes, and a password
//! asked again after a wrong one, a few times at most.
//!
//! Everything goes to stderr as plain lines that stay in the scrollback. Colour follows [`vc_ui::Paint::stderr`].
//!
//! Typed answers come from the terminal the program was started at, never from stdin: a pipe on stdin may carry data,
//! and nothing in it counts as a person's answer.
//!
//! Code that asks takes a [`Person`]: [`Terminal`] in the program, [`Script`] in its tests.
//!
//! ```
//! use vc_prompt::{Frame, Person, PromptError, confirm, password};
//!
//! fn publish(person: &mut dyn Person) -> Result<bool, PromptError> {
//!     person.show(
//!         &Frame::new("Your turn: publish 1.2.3?")
//!             .text("Every user gets this version from then on.")
//!             .field("File", "tool-1.2.3.bin"),
//!     );
//!     // `None` is a wrong password: it is asked again
//!     let _key = password(person, "Key password", |typed| {
//!         Ok::<_, PromptError>((*typed == "correct horse").then_some("the key"))
//!     })?;
//!     confirm(person, "Publish 1.2.3?")
//! }
//!
//! // the program passes `&mut Terminal::new()?`
//! let mut person = vc_prompt::Script::new(["wrong", "correct horse", "yes"]);
//! assert!(publish(&mut person).unwrap());
//! ```
//!
//! # Passwords
//!
//! A typed password is in a [`Zeroizing`] buffer from the moment this crate has it, and in no error text. While it is
//! typed, `rpassword` holds it in a buffer that is wiped too, but may leave a copy of the first characters in freed
//! memory when that buffer grows. Ctrl-C ends the program as anywhere else and turns the echo back on first.

mod frame;
mod person;

pub use frame::Frame;
pub use person::{
    PASSWORD_TRIES_MAX, Person, PromptError, Script, Terminal, confirm, is_yes, password,
};
pub use zeroize::Zeroizing;
