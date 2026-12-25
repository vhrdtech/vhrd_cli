//! An amount of data, and how far a transfer is, as text: the amount, the speed, the time left. It reads no clock: every call takes the time
//! since the start.

use std::collections::VecDeque;
use std::fmt;
use std::time::Duration;

use vc_ui::{BUSY, DIM, Paint, WARN, visible_width};

use crate::in_seconds;

/// The speed is that of this last stretch of time.
const SPEED_WINDOW: Duration = Duration::from_secs(15);

/// No speed is given before this: the first bytes say little.
const SPEED_AFTER: Duration = Duration::from_secs(1);

/// The amount is kept at most this often, so the samples of a [`SPEED_WINDOW`] stay few.
const SAMPLE_EVERY: Duration = Duration::from_millis(250);

/// Without a new byte for this long the text says so, in place of the speed.
const STALLED_AFTER: Duration = Duration::from_secs(10);

/// The columns of a bar where the line has room, and of the shortest one.
const BAR_COLUMNS: usize = 20;
const BAR_COLUMNS_MIN: usize = 10;

/// What the text of the work keeps before the bar gives way to it.
const DOING_COLUMNS_MIN: usize = 24;

/// Between the parts of a line.
const GAP: &str = "  ";

/// The amount at a time since the start.
#[derive(Clone, Copy, Debug)]
struct Sample {
    at: Duration,
    bytes: Bytes,
}

/// A transfer's amount over time.
#[derive(Debug)]
pub(crate) struct Transfer {
    total: Option<Bytes>,
    bytes: Bytes,
    /// Never empty; the first is at or before the start of the [`SPEED_WINDOW`] once there is one that old.
    samples: VecDeque<Sample>,
    /// When the last new bytes came.
    moved: Duration,
}

impl Transfer {
    pub(crate) fn new(total: Option<Bytes>) -> Self {
        let start = Sample {
            at: Duration::ZERO,
            bytes: Bytes(0),
        };
        Self {
            total,
            bytes: Bytes(0),
            samples: VecDeque::from([start]),
            moved: Duration::ZERO,
        }
    }

    /// `bytes` are done at `now`. Fewer than before is a transfer that began again.
    pub(crate) fn at(&mut self, bytes: Bytes, now: Duration) {
        let sample = Sample { at: now, bytes };
        if bytes < self.bytes {
            self.samples = VecDeque::from([sample]);
        }
        if bytes != self.bytes {
            self.moved = now;
        }
        self.bytes = bytes;
        let due = |last: &Sample| now.saturating_sub(last.at) >= SAMPLE_EVERY;
        if self.samples.back().is_none_or(due) {
            self.samples.push_back(sample);
        }
        while self
            .samples
            .get(1)
            .is_some_and(|second| second.at + SPEED_WINDOW <= now)
        {
            self.samples.pop_front();
        }
    }

    /// The amount per second over the last [`SPEED_WINDOW`].
    fn speed(&self, now: Duration) -> Option<Bytes> {
        let old = |s: &&Sample| s.at + SPEED_WINDOW <= now;
        let from = self
            .samples
            .iter()
            .rev()
            .find(old)
            .or(self.samples.front())?;
        let span = now.saturating_sub(from.at);
        if span < SPEED_AFTER {
            return None;
        }
        let per_second =
            u128::from(self.bytes.0.saturating_sub(from.bytes.0)) * 1000 / span.as_millis();
        u64::try_from(per_second).ok().map(Bytes)
    }

    /// How long nothing has come, once that is worth saying.
    fn stalled(&self, now: Duration) -> Option<Duration> {
        let quiet = now.saturating_sub(self.moved);
        (quiet >= STALLED_AFTER).then_some(quiet)
    }

    /// `23.4 MB of 72.8 MB, 350 KB/s, 2 min 21 s left`, or `23.4 MB of 72.8 MB, no data for 20 s`.
    pub(crate) fn text(&self, now: Duration, paint: Paint) -> String {
        let mut text = self.bytes.to_string();
        if let Some(total) = self.total {
            text += &format!(" of {total}");
            if self.bytes >= total {
                return text;
            }
        }
        if let Some(quiet) = self.stalled(now) {
            let quiet = format!("no data for {}", in_seconds(quiet));
            return text + ", " + &paint.paint(WARN, &quiet);
        }
        let Some(speed) = self.speed(now) else {
            return text;
        };
        text += &format!(", {speed}/s");
        let left = self
            .total
            .unwrap_or_default()
            .0
            .saturating_sub(self.bytes.0);
        if left > 0 && speed.0 > 0 {
            text += &format!(
                ", {} left",
                in_seconds(Duration::from_secs(left.div_ceil(speed.0)))
            );
        }
        text
    }

    /// `doing`, the bar and [`Self::text`] in at most `columns`: the bar gets shorter and `doing` is cut in its
    /// middle before a number is. Without a total there is no bar.
    pub(crate) fn line(&self, doing: &str, now: Duration, columns: usize, paint: Paint) -> String {
        let text = self.text(now, paint);
        let room = columns.saturating_sub(visible_width(&text) + GAP.len());
        let with_bar = |bar: usize| room.checked_sub(bar + GAP.len());
        let fits = |bar: usize, doing_min: usize| with_bar(bar).is_some_and(|r| r >= doing_min);
        let doing_columns = visible_width(doing);
        let bar = if self.total.is_none() {
            0
        } else if fits(BAR_COLUMNS, doing_columns) {
            BAR_COLUMNS
        } else if fits(BAR_COLUMNS_MIN, DOING_COLUMNS_MIN.min(doing_columns)) {
            BAR_COLUMNS_MIN
        } else {
            0
        };
        if bar == 0 {
            return format!("{}{GAP}{text}", shortened(doing, room));
        }
        let doing = shortened(doing, with_bar(bar).unwrap_or_default());
        format!("{doing}{GAP}{}{GAP}{text}", self.bar(bar, paint))
    }

    /// The bar, `columns` wide: the done part heavy, the rest thin, so it reads without colour too.
    fn bar(&self, columns: usize, paint: Paint) -> String {
        let total = u128::from(self.total.unwrap_or_default().0.max(1));
        let wide = columns as u128;
        let done = (u128::from(self.bytes.0) * wide / total).min(wide);
        let done = usize::try_from(done).unwrap_or(columns);
        let rest = paint.paint(DIM, &"─".repeat(columns - done));
        paint.paint(BUSY, &"━".repeat(done)) + &rest
    }
}

/// `text` in at most `columns`, an `…` in its middle for what is cut: a file name keeps its start and its end.
fn shortened(text: &str, columns: usize) -> String {
    if visible_width(text) <= columns {
        return text.to_owned();
    }
    let Some(room) = columns.checked_sub(1) else {
        return String::new();
    };
    let fitting = |chars: &mut dyn Iterator<Item = char>, room: usize| {
        let mut kept = String::new();
        for c in chars {
            kept.push(c);
            if visible_width(&kept) > room {
                kept.pop();
                break;
            }
        }
        kept
    };
    let start = fitting(&mut text.chars(), room.div_ceil(2));
    let end = fitting(&mut text.chars().rev(), room / 2);
    format!("{start}…{}", end.chars().rev().collect::<String>())
}

/// An amount of data, written as people do: in units of 1000, one decimal from a megabyte on, never rounded up.
///
/// ```
/// use vc_steps::Bytes;
///
/// assert_eq!(Bytes(999).to_string(), "999 B");
/// assert_eq!(Bytes(350_000).to_string(), "350 KB");
/// assert_eq!(Bytes(72_890_000).to_string(), "72.8 MB");
/// assert_eq!(Bytes(1_250_000_000).to_string(), "1.2 GB");
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Bytes(pub u64);

impl fmt::Display for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bytes = self.0;
        let tenths = |unit: u64| (bytes / unit, bytes % unit / (unit / 10));
        match bytes {
            ..1_000 => write!(f, "{bytes} B"),
            1_000..1_000_000 => write!(f, "{} KB", bytes / 1_000),
            1_000_000..1_000_000_000 => {
                let (whole, tenth) = tenths(1_000_000);
                write!(f, "{whole}.{tenth} MB")
            }
            1_000_000_000.. => {
                let (whole, tenth) = tenths(1_000_000_000);
                write!(f, "{whole}.{tenth} GB")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1_000_000;

    fn s(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    /// `bytes_per_second` for `seconds`, looked at every 100 ms.
    fn steady(total: Option<Bytes>, bytes_per_second: u64, seconds: u64) -> Transfer {
        let mut transfer = Transfer::new(total);
        for tenth in 1..=seconds * 10 {
            let now = Duration::from_millis(tenth * 100);
            transfer.at(Bytes(bytes_per_second * tenth / 10), now);
        }
        transfer
    }

    #[test]
    fn the_first_moment_gives_no_speed() {
        let mut transfer = Transfer::new(Some(Bytes(72_800_000)));
        assert_eq!(transfer.text(s(0), Paint::OFF), "0 B of 72.8 MB");
        transfer.at(Bytes(64_000), Duration::from_millis(100));
        assert_eq!(
            transfer.text(Duration::from_millis(900), Paint::OFF),
            "64 KB of 72.8 MB"
        );
    }

    #[test]
    fn a_slow_transfer_says_its_speed_and_the_hours_left() {
        let transfer = steady(Some(Bytes(230 * MB)), 50_000, 60);
        assert_eq!(
            transfer.text(s(60), Paint::OFF),
            "3.0 MB of 230.0 MB, 50 KB/s, 1 h 15 min left"
        );
        let transfer = steady(Some(Bytes(73 * MB)), 350_000, 60);
        assert_eq!(
            transfer.text(s(60), Paint::OFF),
            "21.0 MB of 73.0 MB, 350 KB/s, 2 min 29 s left"
        );
    }

    #[test]
    fn the_speed_is_that_of_the_last_seconds() {
        let mut transfer = steady(Some(Bytes(100 * MB)), MB, 30);
        for second in 31..=60 {
            transfer.at(Bytes(30 * MB + (second - 30) * 100_000), s(second));
        }
        assert_eq!(
            transfer.text(s(60), Paint::OFF),
            "33.0 MB of 100.0 MB, 100 KB/s, 11 min 10 s left"
        );
        assert!(transfer.samples.len() < 80, "old samples go");
    }

    #[test]
    fn a_stalled_transfer_says_how_long_nothing_came() {
        let mut transfer = steady(Some(Bytes(100 * MB)), MB, 30);
        let says = |t: &Transfer, now| t.text(s(now), Paint::OFF);
        assert!(says(&transfer, 39).contains("/s"));
        assert_eq!(says(&transfer, 50), "30.0 MB of 100.0 MB, no data for 20 s");
        // looked at without a new byte, it is still stalled
        transfer.at(Bytes(30 * MB), s(95));
        assert_eq!(
            says(&transfer, 95),
            "30.0 MB of 100.0 MB, no data for 1 min 5 s"
        );
        transfer.at(Bytes(31 * MB), s(96));
        assert!(says(&transfer, 96).contains("/s"), "it goes on");
        // one that never began
        let never = Transfer::new(Some(Bytes(MB)));
        assert_eq!(says(&never, 12), "0 B of 1.0 MB, no data for 12 s");
    }

    #[test]
    fn a_complete_transfer_is_not_stalled() {
        let transfer = steady(Some(Bytes(30 * MB)), MB, 30);
        assert_eq!(transfer.text(s(60), Paint::OFF), "30.0 MB of 30.0 MB");
    }

    #[test]
    fn without_a_total_there_is_no_bar_and_no_time_left() {
        let transfer = steady(None, 350_000, 10);
        assert_eq!(
            transfer.line("Fetching", s(10), 100, Paint::OFF),
            "Fetching  3.5 MB, 350 KB/s"
        );
    }

    #[test]
    fn a_transfer_that_begins_again_has_the_new_speed() {
        let mut transfer = steady(Some(Bytes(100 * MB)), MB, 30);
        transfer.at(Bytes(0), s(31));
        transfer.at(Bytes(200_000), s(33));
        assert_eq!(
            transfer.text(s(33), Paint::OFF),
            "200 KB of 100.0 MB, 100 KB/s, 16 min 38 s left"
        );
    }

    #[test]
    fn the_line_fits_and_keeps_its_numbers() {
        let transfer = steady(Some(Bytes(100 * MB)), MB, 25);
        let doing = "Downloading app-x86_64-unknown-linux-gnu.tar.gz (2 of 10)";
        let numbers = "25.0 MB of 100.0 MB, 1.0 MB/s, 1 min 15 s left";
        let line = |columns| transfer.line(doing, s(25), columns, Paint::OFF);
        assert_eq!(
            line(140),
            format!("{doing}  ━━━━━───────────────  {numbers}")
        );
        assert_eq!(
            line(100),
            format!("Downloading app-x86_…nu.tar.gz (2 of 10)  ━━────────  {numbers}")
        );
        assert_eq!(line(60), format!("Downlo…f 10)  {numbers}"));
        for columns in 50..150 {
            let line = line(columns);
            assert!(visible_width(&line) <= columns, "{columns}: {line}");
            assert!(line.ends_with(numbers), "{columns}: {line}");
        }
    }

    #[test]
    fn a_bar_is_never_longer_than_its_columns() {
        let mut transfer = Transfer::new(Some(Bytes(10)));
        transfer.at(Bytes(u64::MAX), s(1));
        assert_eq!(transfer.bar(4, Paint::OFF), "━━━━");
        assert_eq!(Transfer::new(Some(Bytes(0))).bar(4, Paint::OFF), "────");
    }

    #[test]
    fn colour_marks_the_bar_and_a_stall() {
        let transfer = steady(Some(Bytes(100 * MB)), MB, 50);
        let line = transfer.line("Fetching", s(70), 100, Paint::ON);
        assert!(
            line.contains(&Paint::ON.paint(BUSY, "━━━━━━━━━━")),
            "{line}"
        );
        assert!(
            line.contains(&Paint::ON.paint(WARN, "no data for 20 s")),
            "{line}"
        );
    }
}
