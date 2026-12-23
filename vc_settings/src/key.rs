//! Key paths, and values as one line of TOML.

use std::fmt::Write as _;
use toml::{Table, Value};

/// The path of a setting from the top of a file, one element per table.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct KeyPath(pub(crate) Vec<String>);

impl KeyPath {
    /// `key` as it is written in a file: `agents."a b".limit`.
    pub(crate) fn parse(key: &str) -> Result<Self, String> {
        let keys = toml_edit::Key::parse(key).map_err(|e| format!("is no key: {}", e.message()))?;
        Ok(Self(keys.iter().map(|k| k.get().to_owned()).collect()))
    }

    pub(crate) fn child(&self, key: &str) -> Self {
        let mut keys = self.0.clone();
        keys.push(key.to_owned());
        Self(keys)
    }

    pub(crate) fn starts_with(&self, prefix: &Self) -> bool {
        self.0.starts_with(&prefix.0)
    }

    /// The path as it is written in a file: `agents."a b".limit`.
    pub(crate) fn dotted(&self) -> String {
        let keys: Vec<String> = self.0.iter().map(|k| key(k)).collect();
        keys.join(".")
    }

    /// The value at this path, through tables only.
    pub(crate) fn get<'t>(&self, table: &'t Table) -> Option<&'t Value> {
        let (first, rest) = self.0.split_first()?;
        let mut keys = rest.iter();
        keys.try_fold(table.get(first)?, |at, key| at.as_table()?.get(key))
    }

    /// Puts `value` at this path, making the tables on the way. A value that is no table and stands in the way is
    /// replaced.
    pub(crate) fn set(&self, table: &mut Table, value: Value) {
        let Some((last, tables)) = self.0.split_last() else {
            return;
        };
        let mut at = table;
        for key in tables {
            let next = at
                .entry(key.clone())
                .or_insert_with(|| Value::Table(Table::new()));
            if !next.is_table() {
                *next = Value::Table(Table::new());
            }
            let Value::Table(inner) = next else {
                unreachable!("made a table above")
            };
            at = inner;
        }
        at.insert(last.clone(), value);
    }

    /// Takes the value at this path out of the tables around it; the empty path empties the table.
    pub(crate) fn remove(&self, table: &mut Table) {
        let Some((last, tables)) = self.0.split_last() else {
            table.clear();
            return;
        };
        let mut at = table;
        for key in tables {
            let Some(Value::Table(inner)) = at.get_mut(key) else {
                return;
            };
            at = inner;
        }
        at.remove(last);
    }
}

/// `key` as TOML writes it: bare where it can be, quoted otherwise.
fn key(key: &str) -> String {
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare { key.to_owned() } else { quoted(key) }
}

/// `text` as a TOML string on one line.
fn quoted(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", escaped(&text))
}

/// `text` with control characters, bidi characters and line separators written as TOML escapes them, so that text
/// from a file cannot move the cursor, start a line or reorder one.
pub(crate) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{61c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => {
                push_code(&mut out, c);
            }
            c if c.is_control() => push_code(&mut out, c),
            c => out.push(c),
        }
    }
    out
}

fn push_code(out: &mut String, c: char) {
    write!(out, "\\u{:04X}", u32::from(c)).expect("writing to a String cannot fail");
}

/// `value` as TOML on one line.
pub(crate) fn one_line(value: &Value) -> String {
    match value {
        Value::String(s) => quoted(s),
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(one_line).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Table(table) if table.is_empty() => "{}".to_owned(),
        Value::Table(table) => {
            let pairs: Vec<String> = table
                .iter()
                .map(|(k, v)| format!("{} = {}", key(k), one_line(v)))
                .collect();
            format!("{{ {} }}", pairs.join(", "))
        }
        Value::Integer(_) | Value::Float(_) | Value::Boolean(_) | Value::Datetime(_) => {
            value.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(keys: &[&str]) -> KeyPath {
        KeyPath(keys.iter().map(|k| (*k).to_owned()).collect())
    }

    #[test]
    fn a_key_is_quoted_only_where_toml_asks_for_it() {
        assert_eq!(path(&["mcp", "port-2"]).dotted(), "mcp.port-2");
        assert_eq!(path(&["agents", "a.b", ""]).dotted(), "agents.\"a.b\".\"\"");
    }

    #[test]
    fn a_value_is_one_line_that_reads_back() {
        let text = "s = \"a\\nb\\u001b\\u202e\\\"\"\nl = [1, 2.0, true]\nt = { a = 1979-05-27, \"b c\" = [] }\ne = {}";
        let table: Table = text.parse().unwrap();
        for (k, v) in &table {
            let line = format!("{k} = {}", one_line(v));
            assert!(!line.contains(['\n', '\u{1b}', '\u{202e}']), "{line:?}");
            assert_eq!(line.parse::<Table>().unwrap().get(k), Some(v), "{line}");
        }
    }

    #[test]
    fn a_line_or_paragraph_separator_starts_no_line() {
        assert_eq!(escaped("a\u{2028}b"), "a\\u2028b");
        assert_eq!(escaped("a\u{2029}b"), "a\\u2029b");
    }

    #[test]
    fn a_key_parses_as_it_is_written() {
        let parsed = KeyPath::parse("agents.\"a.b\" . limit").unwrap();
        assert_eq!(parsed, path(&["agents", "a.b", "limit"]));
        assert_eq!(parsed.dotted(), "agents.\"a.b\".limit");
        assert!(
            KeyPath::parse("a..b")
                .unwrap_err()
                .starts_with("is no key: ")
        );
    }

    #[test]
    fn set_get_and_remove_go_through_tables() {
        let mut table: Table = "a = 1".parse().unwrap();
        let deep = path(&["a", "b", "c"]);
        deep.set(&mut table, Value::Integer(2));
        assert_eq!(deep.get(&table), Some(&Value::Integer(2)));
        path(&["a", "x", "c"]).remove(&mut table);
        deep.remove(&mut table);
        assert_eq!(table.to_string(), "[a.b]\n");
        KeyPath::default().remove(&mut table);
        assert!(table.is_empty());
    }
}
