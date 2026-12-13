//! The settings as loaded, and how `config show` prints them.

use crate::key::{KeyPath, escaped, one_line};
use crate::mark::held;
use crate::origin::{Origin, Problem};
use crate::schema::Node;
use serde_json::{Map, Value as Json, json};
use toml::{Table, Value};

/// Settings with the origin of each value, from [`crate::Layers::load`] or [`crate::Layers::resolve`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Loaded<T> {
    /// The settings.
    pub settings: T,
    /// What was skipped, held or left out on the way.
    pub problems: Vec<Problem>,
    /// Every setting in the order of the struct, the unset ones too; a map gives one entry per value in it.
    pub entries: Vec<Entry>,
}

/// One setting as `config show` prints it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The key, dotted as in a file.
    pub key: String,
    /// The value in use.
    pub value: Shown,
    /// Where it came from.
    pub origin: Origin,
}

/// A value in use, as far as it can be shown.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// The value.
    Value(Value),
    /// No layer sets it and it has no default.
    Unset,
    /// A [`crate::Secret`] that is set.
    Secret,
    /// A held [`crate::MustUnderstand`] section, with the reason.
    Held(String),
}

/// A part of a line of [`show`], for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The key.
    Key,
    /// The value.
    Value,
    /// A comment: the origin, or why there is no value.
    Comment,
}

impl<T> Loaded<T> {
    /// Where the value of the setting `key` came from; `None` when there is no such setting.
    ///
    /// For a path in a file that is meant from the file's directory, take [`Origin::file`].
    pub fn origin(&self, key: &str) -> Option<&Origin> {
        let entry = self.entries.iter().find(|e| e.key == key);
        entry.map(|e| &e.origin)
    }

    /// The entries at `key` or inside the section `key`; empty when there is no such setting.
    pub fn entries_at(&self, key: &str) -> Vec<Entry> {
        let inside = |e: &&Entry| {
            let rest = e.key.strip_prefix(key);
            rest.is_some_and(|r| r.is_empty() || r.starts_with('.'))
        };
        self.entries.iter().filter(inside).cloned().collect()
    }
}

/// `entries` as the lines of `config show`, `key = value`; `with_origin` adds a comment that says where each came
/// from. It reads as TOML: what has no value to show is a comment line.
///
/// `paint` colours a part; `|_, s| s.to_owned()` leaves it plain.
pub fn show(entries: &[Entry], with_origin: bool, paint: impl Fn(Part, &str) -> String) -> String {
    let comment = |text: &str| paint(Part::Comment, &format!("# {}", escaped(text)));
    let mut out = String::new();
    for entry in entries {
        let why = match &entry.value {
            Shown::Value(value) => {
                out.push_str(&paint(Part::Key, &entry.key));
                out.push_str(" = ");
                out.push_str(&paint(Part::Value, &one_line(value)));
                if with_origin {
                    out.push_str("  ");
                    out.push_str(&comment(&entry.origin.to_string()));
                }
                out.push('\n');
                continue;
            }
            Shown::Unset => format!("{} is not set", entry.key),
            Shown::Secret if with_origin => {
                format!("{} is set, not shown: {}", entry.key, entry.origin)
            }
            Shown::Secret => format!("{} is set, not shown", entry.key),
            // the reason names the place
            Shown::Held(why) => format!("{} is held, none of it is used: {why}", entry.key),
        };
        out.push_str(&comment(&why));
        out.push('\n');
    }
    out
}

/// `entries` as JSON, an object by key. Each has `value` (null when there is none to show), `origin` with `layer`,
/// `source` and `line`, and `secret` or `held` where that is why.
pub fn show_json(entries: &[Entry]) -> Json {
    let mut all = Map::new();
    for entry in entries {
        let origin = &entry.origin;
        let mut one = json!({
            "value": null,
            "origin": {
                "layer": origin.layer.name(),
                "source": (!origin.source.is_empty()).then_some(&origin.source),
                "line": origin.line,
            },
        });
        match &entry.value {
            Shown::Value(value) => one["value"] = to_json(value),
            Shown::Unset => {}
            Shown::Secret => one["secret"] = true.into(),
            Shown::Held(why) => one["held"] = why.as_str().into(),
        }
        all.insert(entry.key.clone(), one);
    }
    Json::Object(all)
}

fn to_json(value: &Value) -> Json {
    match value {
        Value::String(s) => s.as_str().into(),
        Value::Integer(i) => (*i).into(),
        // JSON has no infinity and no NaN
        Value::Float(f) => {
            serde_json::Number::from_f64(*f).map_or_else(|| f.to_string().into(), Json::Number)
        }
        Value::Boolean(b) => (*b).into(),
        Value::Datetime(d) => d.to_string().into(),
        Value::Array(items) => items.iter().map(to_json).collect(),
        Value::Table(table) => table
            .iter()
            .map(|(k, v)| (k.clone(), to_json(v)))
            .collect::<Map<_, _>>()
            .into(),
    }
}

/// The entries of `table`, the settings at `root`.
pub(crate) fn entries(
    root: Node<'_>,
    table: &Table,
    origin: impl Fn(&KeyPath) -> Origin,
) -> Vec<Entry> {
    let mut walk = Walk {
        origin,
        out: Vec::new(),
    };
    walk.section(root, Some(table), &KeyPath::default());
    walk.out
}

struct Walk<F> {
    origin: F,
    out: Vec<Entry>,
}

impl<F: Fn(&KeyPath) -> Origin> Walk<F> {
    /// The named keys of a section, then those a map or an open table has beside them.
    fn section(&mut self, node: Node<'_>, table: Option<&Table>, at: &KeyPath) {
        for (key, child) in node.keys() {
            self.setting(child, table.and_then(|t| t.get(key)), &at.child(key));
        }
        for (key, value) in table.into_iter().flatten() {
            if node.keys().any(|(k, _)| k == key) {
                continue;
            }
            if let Some(child) = node.child(key, table.unwrap_or(&Table::new())) {
                self.setting(child, Some(value), &at.child(key));
            }
        }
    }

    fn setting(&mut self, node: Node<'_>, value: Option<&Value>, at: &KeyPath) {
        let shown = match value {
            Some(value) => {
                if let Some(why) = held(value) {
                    Shown::Held(why.to_owned())
                } else if node.secret() {
                    Shown::Secret
                } else if let Value::Table(table) = value
                    && node.merges()
                    && !table.is_empty()
                {
                    self.section(node, Some(table), at);
                    return;
                } else {
                    Shown::Value(value.clone())
                }
            }
            None if node.keys().next().is_some() && !node.recursive() => {
                self.section(node, None, at);
                return;
            }
            None => Shown::Unset,
        };
        self.out.push(Entry {
            key: at.dotted(),
            value: shown,
            origin: (self.origin)(at),
        });
    }
}
