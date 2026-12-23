//! The person who is asked, at the terminal or scripted in a test, and the rules for what they answer.

use std::collections::VecDeque;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead as _, BufReader, IsTerminal as _, Read as _, Write as _};

use vc_ui::{BUSY, Paint};
use zeroize::Zeroizing;

use crate::frame::Frame;

/// How often [`password`] asks before it gives up.
pub const PASSWORD_TRIES_MAX: u32 = 3;

/// More than anyone types to a yes or no question.
const ANSWER_LEN_MAX_BYTES: u64 = 1024;

/// The terminal a program was started at, wherever its stdin comes from.
#[cfg(not(windows))]
const TERMINAL_PATH: &str = "/dev/tty";
#[cfg(windows)]
const TERMINAL_PATH: &str = "CONIN$";

/// Who is asked: [`Terminal`] in a program, [`Script`] in its tests.
pub trait Person {
    /// Shows a frame.
    fn show(&mut self, frame: &Frame);

    /// Says a line that belongs to what is asked, such as how many tries are left.
    fn say(&mut self, line: &str);

    /// Asks for a password once. [`password`] asks again after a wrong one.
    ///
    /// # Errors
    ///
    /// When nothing can be read.
    fn password(&mut self, prompt: &str) -> Result<Zeroizing<String>, PromptError>;

    /// The answer to a yes or no question, as typed. [`confirm`] says whether it is a yes.
    ///
    /// # Errors
    ///
    /// When nothing can be read.
    fn answer(&mut self, question: &str) -> Result<String, PromptError>;
}

/// The person at the terminal the program was started at.
///
/// Everything typed is read from that terminal (`/dev/tty`, on Windows `CONIN$`), never from stdin. So stdin may be a
/// pipe that carries data, and a `yes |` in front of the program answers nothing.
#[derive(Debug)]
pub struct Terminal {
    input: File,
}

impl Terminal {
    /// The terminal of this program, opened before anything is asked.
    ///
    /// # Errors
    ///
    /// [`PromptError::NoTerminal`] when the program has none, as in a service or a CI job, or when stderr is
    /// redirected: the person would not see what is asked.
    pub fn new() -> Result<Self, PromptError> {
        match File::open(TERMINAL_PATH) {
            Ok(input) if input.is_terminal() && io::stderr().is_terminal() => Ok(Self { input }),
            _ => Err(PromptError::NoTerminal),
        }
    }

    fn prompt(text: &str) -> Result<(), PromptError> {
        let mark = Paint::stderr().paint(BUSY, "❯");
        let mut out = io::stderr().lock();
        write!(out, "{mark} {text}")
            .and_then(|()| out.flush())
            .map_err(PromptError::Io)
    }
}

impl Person for Terminal {
    fn show(&mut self, frame: &Frame) {
        // a closed stderr shows in the question that follows
        frame.print().ok();
    }

    fn say(&mut self, line: &str) {
        // as for a frame
        writeln!(io::stderr().lock(), "{line}").ok();
    }

    fn password(&mut self, prompt: &str) -> Result<Zeroizing<String>, PromptError> {
        Self::prompt(&format!("{prompt}: "))?;
        let stars = rpassword::ConfigBuilder::new()
            .password_feedback_mask('*')
            .build();
        rpassword::read_password_with_config(stars)
            .map(Zeroizing::new)
            .map_err(PromptError::Io)
    }

    fn answer(&mut self, question: &str) -> Result<String, PromptError> {
        Self::prompt(&format!("{question} [y/N] "))?;
        // a terminal gives one line per read, so the buffer takes nothing of the next answer
        let mut answer = Vec::new();
        BufReader::new(&self.input)
            .take(ANSWER_LEN_MAX_BYTES)
            .read_until(b'\n', &mut answer)
            .map_err(PromptError::Io)?;
        Ok(String::from_utf8_lossy(&answer).into_owned())
    }
}

/// A person for tests: answers from a list, and keeps what was shown and asked.
///
/// ```
/// use vc_prompt::{Script, confirm};
///
/// let mut person = Script::new(["n"]);
/// assert!(!confirm(&mut person, "Publish?").unwrap());
/// assert_eq!(person.seen, ["Publish?"]);
/// // nothing is left to answer with
/// assert!(confirm(&mut person, "Really?").is_err());
/// ```
#[derive(Debug, Default)]
pub struct Script {
    /// What is typed next, first one first.
    pub typed: VecDeque<String>,
    /// The frames (100 columns wide), lines, prompts and questions so far.
    pub seen: Vec<String>,
}

impl Script {
    /// A person who types `typed`, one per password or question.
    pub fn new<T: Into<String>>(typed: impl IntoIterator<Item = T>) -> Self {
        Self {
            typed: typed.into_iter().map(Into::into).collect(),
            seen: Vec::new(),
        }
    }

    fn next(&mut self, asked: &str) -> Result<String, PromptError> {
        self.seen.push(asked.to_owned());
        let end = || PromptError::Io(io::ErrorKind::UnexpectedEof.into());
        self.typed.pop_front().ok_or_else(end)
    }
}

impl Person for Script {
    fn show(&mut self, frame: &Frame) {
        self.seen.push(frame.lines(100).join("\n"));
    }

    fn say(&mut self, line: &str) {
        self.seen.push(line.to_owned());
    }

    fn password(&mut self, prompt: &str) -> Result<Zeroizing<String>, PromptError> {
        self.next(prompt).map(Zeroizing::new)
    }

    fn answer(&mut self, question: &str) -> Result<String, PromptError> {
        self.next(question)
    }
}

/// Asks a yes or no question, no by default: only [`is_yes`] answers are a yes.
///
/// # Errors
///
/// When nothing can be read.
pub fn confirm(person: &mut dyn Person, question: &str) -> Result<bool, PromptError> {
    Ok(is_yes(&person.answer(question)?))
}

/// Whether `answer` is `y` or `yes` in any case; everything else is a no, also an empty answer.
///
/// ```
/// assert!(vc_prompt::is_yes("Yes\n"));
/// assert!(!vc_prompt::is_yes("yes please"));
/// assert!(!vc_prompt::is_yes(""));
/// ```
pub fn is_yes(answer: &str) -> bool {
    let answer = answer.trim();
    answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes")
}

/// Asks for a password until `open` takes it, [`PASSWORD_TRIES_MAX`] times at most.
///
/// `open` gives `None` for a wrong password, after it said so, and an error for what no other password mends.
///
/// # Errors
///
/// The error of `open`, or a [`PromptError`]: [`PromptError::WrongPassword`] after the last try.
pub fn password<T, E: From<PromptError>>(
    person: &mut dyn Person,
    prompt: &str,
    mut open: impl FnMut(Zeroizing<String>) -> Result<Option<T>, E>,
) -> Result<T, E> {
    for tries_left in (0..PASSWORD_TRIES_MAX).rev() {
        if let Some(opened) = open(person.password(prompt)?)? {
            return Ok(opened);
        }
        match tries_left {
            0 => {}
            1 => person.say("  Try again, this is the last try."),
            n => person.say(&format!("  Try again, {n} tries left.")),
        }
    }
    let prompt = prompt.to_owned();
    Err(PromptError::WrongPassword { prompt }.into())
}

/// Why nothing was answered.
#[derive(Debug)]
#[non_exhaustive]
pub enum PromptError {
    /// The program has no terminal, or its stderr is redirected.
    NoTerminal,
    /// The terminal could not be read or written, or was closed.
    Io(io::Error),
    /// The password was wrong [`PASSWORD_TRIES_MAX`] times.
    WrongPassword {
        /// What was asked for.
        prompt: String,
    },
}

impl fmt::Display for PromptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoTerminal => f.write_str(
                "no terminal: a person has to type here, so run this in a terminal, with stderr shown there",
            ),
            Self::Io(_) => f.write_str("nothing was typed at the terminal"),
            Self::WrongPassword { prompt } => {
                write!(f, "{prompt}: wrong {PASSWORD_TRIES_MAX} times")
            }
        }
    }
}

impl std::error::Error for PromptError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(source) => Some(source),
            Self::NoTerminal | Self::WrongPassword { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_y_and_yes_are_a_yes() {
        for yes in ["y\n", "Y\n", "yes\n", " YES \r\n"] {
            assert!(is_yes(yes), "{yes:?}");
        }
        for no in ["", "\n", "n\n", "no\n", "ye\n", "yes!\n", "ok\n", "1\n"] {
            assert!(!is_yes(no), "{no:?}");
        }
    }

    #[test]
    fn a_wrong_password_is_asked_again() {
        let mut person = Script::new(["wrong", "right"]);
        let opened = password(&mut person, "Password", |typed| {
            Ok::<_, PromptError>((*typed == "right").then_some(7))
        });
        assert_eq!(opened.expect("the second one is right"), 7);
        let expected = ["Password", "  Try again, 2 tries left.", "Password"];
        assert_eq!(person.seen, expected);
    }

    #[test]
    fn three_wrong_passwords_end_it_and_are_in_no_text() {
        let mut person = Script::new(["secret-1", "secret-2", "secret-3", "secret-4"]);
        let e = password(&mut person, "Password", |_| {
            Ok::<_, PromptError>(None::<()>)
        })
        .expect_err("none is right");
        assert_eq!(e.to_string(), "Password: wrong 3 times");
        assert_eq!(person.typed, ["secret-4"]);
        let texts = format!("{e:?} {:?}", person.seen);
        assert!(!texts.contains("secret"), "{texts}");
    }

    #[test]
    fn an_error_of_open_is_not_asked_again() {
        let mut person = Script::new(["one", "two"]);
        let e = password(&mut person, "Password", |_| {
            Err::<Option<()>, _>(PromptError::NoTerminal)
        });
        assert!(matches!(e, Err(PromptError::NoTerminal)));
        assert_eq!(person.typed, ["two"]);
    }
}
