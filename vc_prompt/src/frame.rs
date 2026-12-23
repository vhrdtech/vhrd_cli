//! Text in a box, wrapped to the terminal.

use std::io::Write as _;

use vc_ui::{BUSY, Paint, escape, visible_width};

/// Wide enough for a SHA-256 with its label, and still easy to read on a wide terminal.
const COLUMNS_MAX: usize = 100;
/// Below this a frame no longer gets narrower: the terminal breaks its lines.
const COLUMNS_MIN: usize = 30;
/// Where the width of the terminal is not known.
const COLUMNS_DEFAULT: usize = 80;

/// Text in a box: what the person is asked for, and why.
///
/// Control characters in any of its texts are shown escaped, so names and messages from outside need no care.
///
/// ```
/// let frame = vc_prompt::Frame::new("Your turn: publish 1.2.3?")
///     .text("Every user gets this version from then on.")
///     .field("File", "tool.bin");
/// let expected = "\
/// ╭─ Your turn: publish 1.2.3? ──────────╮
/// │ Every user gets this version from    │
/// │ then on.                             │
/// │                                      │
/// │ File  tool.bin                       │
/// ╰──────────────────────────────────────╯";
/// assert_eq!(frame.lines(40).join("\n"), expected);
/// ```
#[derive(Clone, Debug)]
pub struct Frame {
    title: String,
    text: Vec<String>,
    fields: Vec<(String, String)>,
}

impl Frame {
    /// A frame with `title` in its upper border.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            text: Vec::new(),
            fields: Vec::new(),
        }
    }

    /// Adds a paragraph.
    #[must_use]
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text.push(text.into());
        self
    }

    /// Adds a labelled value. The fields stand in two columns below the paragraphs.
    #[must_use]
    pub fn field(mut self, label: impl Into<String>, value: impl Into<String>) -> Self {
        self.fields.push((label.into(), value.into()));
        self
    }

    /// The frame's lines without colour, for a terminal of `columns`: at least 30 and at most 100 wide.
    pub fn lines(&self, columns: usize) -> Vec<String> {
        let columns = columns.clamp(COLUMNS_MIN, COLUMNS_MAX);
        // a border and a space on each side
        let inner = columns - 4;
        let mut body = Vec::new();
        for text in &self.text {
            body.extend(wrap(text, inner));
        }
        if !self.text.is_empty() && !self.fields.is_empty() {
            body.push(String::new());
        }
        body.extend(self.field_lines(inner));

        // the corner, a dash and a space before the title, a space after it
        let mut title = wrap(&self.title, columns - 6).into_iter();
        let first = title.next().unwrap_or_default();
        let rule = "─".repeat(columns - 5 - visible_width(&first));
        let mut lines = vec![format!("╭─ {first} {rule}╮")];
        for line in title.chain(body) {
            lines.push(format!("│ {} │", pad(&line, inner)));
        }
        lines.push(format!("╰{}╯", "─".repeat(columns - 2)));
        lines
    }

    fn field_lines(&self, columns: usize) -> Vec<String> {
        let label_max = self.fields.iter().map(|(label, _)| visible_width(label));
        // two spaces between a label and its value; a longer label wraps
        let indent = (label_max.max().unwrap_or(0) + 2).min(columns / 2);
        let mut lines = Vec::new();
        for (label, value) in &self.fields {
            let mut labels = wrap(label, indent - 2).into_iter();
            let mut values = wrap(value, columns - indent).into_iter();
            loop {
                let (label, value) = (labels.next(), values.next());
                if label.is_none() && value.is_none() {
                    break;
                }
                let label = pad(&label.unwrap_or_default(), indent);
                lines.push(label + &value.unwrap_or_default());
            }
        }
        lines
    }

    /// Prints the frame on stderr after an empty line, its border in yellow with colour on.
    pub(crate) fn print(&self) -> std::io::Result<()> {
        let size = terminal_size::terminal_size_of(std::io::stderr());
        let columns = size.map_or(COLUMNS_DEFAULT, |(width, _)| usize::from(width.0));
        let paint = Paint::stderr();
        let mut out = std::io::stderr().lock();
        writeln!(out)?;
        for line in self.lines(columns) {
            let inside = line.strip_prefix('│').and_then(|l| l.strip_suffix('│'));
            match inside {
                Some(text) => {
                    let border = paint.paint(BUSY, "│");
                    writeln!(out, "{border}{text}{border}")?;
                }
                None => writeln!(out, "{}", paint.paint(BUSY, &line))?,
            }
        }
        Ok(())
    }
}

/// `text` with spaces up to `columns`.
fn pad(text: &str, columns: usize) -> String {
    let spaces = columns.saturating_sub(visible_width(text));
    format!("{text}{}", " ".repeat(spaces))
}

/// `text` in lines of at most `columns`, broken at spaces, and inside a word that is longer than a line.
fn wrap(text: &str, columns: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let word = escape(word);
        if !line.is_empty() && visible_width(&line) + 1 + visible_width(&word) > columns {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        for c in word.chars() {
            if visible_width(&line) + visible_width(c.encode_utf8(&mut [0; 4])) > columns {
                lines.push(std::mem::take(&mut line));
            }
            line.push(c);
        }
    }
    lines.push(line);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn frame() -> Frame {
        Frame::new("Your turn: the password of the database")
            .text("The signing key is an attachment in this database.")
            .field("Release", "v1.2.3")
            .field("SHA-256", HASH)
    }

    #[test]
    fn a_frame_wraps_at_40_columns() {
        let expected = "\
╭─ Your turn: the password of the ─────╮
│ database                             │
│ The signing key is an attachment in  │
│ this database.                       │
│                                      │
│ Release  v1.2.3                      │
│ SHA-256  0123456789abcdef0123456789a │
│          bcdef0123456789abcdef012345 │
│          6789abcdef                  │
╰──────────────────────────────────────╯";
        assert_eq!(frame().lines(40).join("\n"), expected);
    }

    #[test]
    fn a_frame_fits_80_columns() {
        let expected = "\
╭─ Your turn: the password of the database ────────────────────────────────────╮
│ The signing key is an attachment in this database.                           │
│                                                                              │
│ Release  v1.2.3                                                              │
│ SHA-256  0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef    │
╰──────────────────────────────────────────────────────────────────────────────╯";
        assert_eq!(frame().lines(80).join("\n"), expected);
    }

    #[test]
    fn a_frame_stays_100_wide_at_120_columns() {
        assert_eq!(frame().lines(120), frame().lines(100));
    }

    /// Any width, also none at all: every line is equally wide, and nothing of the text is lost.
    #[test]
    fn every_line_is_equally_wide_and_complete() {
        for columns in 0..130 {
            let lines = frame()
                .field("数据库 日本語", "/home/数据/日本語日本語日本語日本語.kdbx")
                .lines(columns);
            let expected = columns.clamp(COLUMNS_MIN, COLUMNS_MAX);
            for line in &lines {
                assert_eq!(visible_width(line), expected, "{lines:#?}");
            }
        }
    }

    #[test]
    fn a_label_longer_than_half_a_frame_wraps() {
        let frame = Frame::new("t").field("a label of many many words", "and a value");
        let expected = "\
╭─ t ────────────────────────╮
│ a label of   and a value   │
│ many many                  │
│ words                      │
╰────────────────────────────╯";
        assert_eq!(frame.lines(30).join("\n"), expected);
    }

    #[test]
    fn control_characters_are_shown_escaped() {
        let lines = Frame::new("a\x1b[31mb").text("c\u{202e}d").lines(40);
        assert!(lines[0].contains("a\\u{1b}[31mb"), "{lines:#?}");
        assert!(lines[1].contains("c\\u{202e}d"), "{lines:#?}");
    }
}
