//! The steps of a long run, as the CLI UX guide's section 8 has them: a spinner with the elapsed time while a step
//! works, then one line with a mark, the result and the duration, which stays in the scrollback.
//!
//! Everything goes to stderr. Without a terminal there is no spinner and each step is one line, for logs and agents.
//! Colour follows [`vc_ui::Paint::stderr`].
//!
//! ```
//! use vc_steps::Step;
//!
//! fn upload() -> std::io::Result<u32> {
//!     let step = Step::start("Uploading the files");
//!     let files = 3; // the work; a `?` here ends the step as failed
//!     step.done(&format!("Uploaded {files} files"));
//!     Ok(files)
//! }
//!
//! // while it works: ⠹ Uploading the files 4s
//! // afterwards:     ✔ Uploaded 3 files (4.2 s)
//! assert_eq!(upload().unwrap(), 3);
//! ```
//!
//! A transfer with a known amount is a [`Bar`], one of several at once in [`Bars`]:
//!
//! ```text
//! ⠹ Downloading app.tar.gz  ━━━━━━──────────────  23.4 MB of 72.8 MB, 350 KB/s, 2 min 21 s left
//! ⠹ Downloading app.zip  ━━──────────────────  7.6 MB of 72.9 MB, no data for 20 s
//! ```

mod bars;
mod transfer;

pub use bars::{Bar, Bars};
pub use transfer::Bytes;

use std::io::{IsTerminal as _, Write as _};
use std::time::{Duration, Instant};

use indicatif::{ProgressBar, ProgressStyle};
use vc_ui::{ERR, OK, Paint};

/// How often the spinner moves.
const TICK: Duration = Duration::from_millis(120);

/// Work that takes a while, from [`Step::start`] to [`Step::done`] or [`Step::failed`].
///
/// Dropped without either, as `?` does, it leaves the line of a failed step.
#[derive(Debug)]
#[must_use = "a step that is dropped at once is a failed one"]
pub struct Step {
    doing: String,
    started: Instant,
    spinner: ProgressBar,
    finished: bool,
}

impl Step {
    /// Starts a step that is silent while it works: a spinner says `doing` and the elapsed time.
    pub fn start(doing: impl Into<String>) -> Self {
        let step = Self::with_spinner(doing.into(), ProgressBar::new_spinner());
        if !step.spinner.is_hidden() {
            if let Ok(style) = ProgressStyle::with_template("{spinner} {msg} {elapsed}") {
                step.spinner.set_style(style);
            }
            step.spinner.set_message(step.doing.clone());
            step.spinner.enable_steady_tick(TICK);
        } else if std::io::stderr().is_terminal() {
            // a terminal that cannot redraw a line
            print_line(&format!("… {}", step.doing));
        }
        step
    }

    /// Starts a step whose program writes to the terminal itself, such as a build: a line says `doing`, and no
    /// spinner gets in the way of the output.
    pub fn start_with_output(doing: impl Into<String>) -> Self {
        let step = Self::with_spinner(doing.into(), ProgressBar::hidden());
        print_line(&format!("… {}", step.doing));
        step
    }

    fn with_spinner(doing: String, spinner: ProgressBar) -> Self {
        Self {
            doing,
            started: Instant::now(),
            spinner,
            finished: false,
        }
    }

    /// Ends the step well: `✔ result (1.4 s)`.
    pub fn done(mut self, result: &str) {
        self.finish(&Paint::stderr().paint(OK, "✔"), result);
    }

    /// Ends the step badly: `✘ why (1.4 s)`. For a failure that the run goes on after, such as a wrong password.
    pub fn failed(mut self, why: &str) {
        self.finish(&Paint::stderr().paint(ERR, "✘"), why);
    }

    fn finish(&mut self, mark: &str, text: &str) {
        self.finished = true;
        self.spinner.finish_and_clear();
        print_line(&end_line(mark, text, self.started));
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        if !self.finished {
            let why = format!("{}: failed", self.doing);
            self.finish(&Paint::stderr().paint(ERR, "✘"), &why);
        }
    }
}

/// The line that stays of a step: a mark, its result and how long it took.
fn end_line(mark: &str, text: &str, started: Instant) -> String {
    format!("{mark} {text} ({})", duration(started.elapsed()))
}

/// One line on stderr.
fn print_line(line: &str) {
    // a closed stderr is no reason to stop the work
    writeln!(std::io::stderr().lock(), "{line}").ok();
}

/// How long something took, as people write it.
///
/// ```
/// use std::time::Duration;
///
/// assert_eq!(vc_steps::duration(Duration::from_millis(1449)), "1.4 s");
/// assert_eq!(vc_steps::duration(Duration::from_secs(125)), "2 min 5 s");
/// assert_eq!(vc_steps::duration(Duration::from_secs(90 * 60)), "1 h 30 min");
/// ```
pub fn duration(took: Duration) -> String {
    let seconds = took.as_secs();
    if seconds < 60 {
        format!("{seconds}.{} s", took.subsec_millis() / 100)
    } else {
        in_seconds(took)
    }
}

/// A duration without parts of a second, in its two largest units.
fn in_seconds(took: Duration) -> String {
    match took.as_secs() {
        s @ ..60 => format!("{s} s"),
        s @ 60..3600 => format!("{} min {} s", s / 60, s % 60),
        s @ 3600.. => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}
