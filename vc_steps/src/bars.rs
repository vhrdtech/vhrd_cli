//! The bars of transfers, one line each, redrawn in place while they run side by side.

use std::io::IsTerminal as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use indicatif::{MultiProgress, ProgressBar, ProgressState, ProgressStyle};
use vc_ui::{ERR, OK, Paint};

use crate::transfer::{Bytes, Transfer};
use crate::{TICK, end_line, print_line};

/// How often a bar without a terminal says in a line how far it is.
const LOG_EVERY: Duration = Duration::from_secs(60);

/// The columns taken for a terminal that does not say how wide it is.
const COLUMNS_DEFAULT: usize = 80;

/// The spinner before a bar's text and one free column behind it.
const COLUMNS_AROUND: usize = 3;

/// The bars of transfers that run at the same time, one below the other on stderr.
///
/// Clones share the lines, so each thread can start bars of its own. Nothing else may write to the terminal while
/// a bar runs.
///
/// ```
/// use vc_steps::{Bars, Bytes};
///
/// let bars = Bars::new();
/// let mut first = bars.start("Downloading app.tar.gz", Some(Bytes(72_800_000)));
/// let second = bars.start("Downloading app.zip", None);
/// first.at(Bytes(23_400_000)); // called again and again, also while nothing arrives
/// second.failed("Downloading app.zip: no network");
/// first.done("Downloaded app.tar.gz");
/// ```
#[derive(Clone, Debug, Default)]
pub struct Bars {
    lines: MultiProgress,
}

impl Bars {
    /// No bars yet; nothing is drawn.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a bar below the running ones: `doing`, and the `total` to do, `None` where nobody knows.
    pub fn start(&self, doing: impl Into<String>, total: Option<Bytes>) -> Bar {
        let doing = doing.into();
        let started = Instant::now();
        let transfer = Arc::new(Mutex::new(Transfer::new(total)));
        let drawn = self.lines.add(ProgressBar::no_length());
        let plain = drawn.is_hidden();
        if !plain {
            let (transfer, doing) = (Arc::clone(&transfer), doing.clone());
            let line = move |_: &ProgressState, out: &mut dyn std::fmt::Write| {
                let columns = columns().saturating_sub(COLUMNS_AROUND);
                let transfer = transfer.lock().unwrap_or_else(PoisonError::into_inner);
                let line = transfer.line(&doing, started.elapsed(), columns, Paint::stderr());
                // a String takes every line
                out.write_str(&line).ok();
            };
            if let Ok(style) = ProgressStyle::with_template("{spinner} {line}") {
                drawn.set_style(style.with_key("line", line));
            }
            drawn.enable_steady_tick(TICK);
        } else if std::io::stderr().is_terminal() {
            // a terminal that cannot redraw a line
            print_line(&format!("… {doing}"));
        }
        Bar {
            doing,
            started,
            transfer,
            lines: self.lines.clone(),
            drawn,
            plain,
            said: Duration::ZERO,
            finished: false,
        }
    }
}

/// How wide the terminal on stderr is.
fn columns() -> usize {
    terminal_size::terminal_size_of(std::io::stderr())
        .map_or(COLUMNS_DEFAULT, |(width, _)| usize::from(width.0))
}

/// A transfer that takes a while, from [`Bar::start`] to [`Bar::done`] or [`Bar::failed`]: a bar with the bytes done
/// of the total, the speed and the time left, or how long nothing has come.
///
/// Without a terminal there is no bar: a plain line says how far it is once a minute. Dropped without an end, as `?`
/// does, it leaves the line of a failed step.
#[derive(Debug)]
#[must_use = "a bar that is dropped at once is a failed one"]
pub struct Bar {
    doing: String,
    started: Instant,
    transfer: Arc<Mutex<Transfer>>,
    lines: MultiProgress,
    drawn: ProgressBar,
    /// No bar is drawn; lines say how far it is.
    plain: bool,
    /// When the last plain line was due, since the start.
    said: Duration,
    finished: bool,
}

impl Bar {
    /// Starts a bar with no other beside it. For several at once: [`Bars::start`].
    pub fn start(doing: impl Into<String>, total: Option<Bytes>) -> Self {
        Bars::new().start(doing, total)
    }

    /// So much is `done` by now, all together. Call it also while nothing arrives, a few times a second: without a
    /// terminal the plain lines are written here.
    pub fn at(&mut self, done: Bytes) {
        let now = self.started.elapsed();
        // nothing of indicatif while this is locked: a redraw locks the bar first, then the transfer
        let mut transfer = self.transfer.lock().unwrap_or_else(PoisonError::into_inner);
        transfer.at(done, now);
        let due = self.plain && now.saturating_sub(self.said) >= LOG_EVERY;
        let text = due.then(|| transfer.text(now, Paint::stderr()));
        drop(transfer);
        if let Some(text) = text {
            self.said = now;
            print_line(&format!("… {}: {text}", self.doing));
        }
    }

    /// Ends the bar well: `✔ result (4 min 2 s)`.
    pub fn done(mut self, result: &str) {
        self.finish(&Paint::stderr().paint(OK, "✔"), result);
    }

    /// Ends the bar badly: `✘ why (4 min 2 s)`.
    pub fn failed(mut self, why: &str) {
        self.finish(&Paint::stderr().paint(ERR, "✘"), why);
    }

    fn finish(&mut self, mark: &str, text: &str) {
        self.finished = true;
        self.drawn.finish_and_clear();
        self.lines.remove(&self.drawn);
        let line = end_line(mark, text, self.started);
        self.lines.suspend(|| print_line(&line));
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        if !self.finished {
            let why = format!("{}: failed", self.doing);
            self.finish(&Paint::stderr().paint(ERR, "✘"), &why);
        }
    }
}
