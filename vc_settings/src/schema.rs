//! Reading the JSON Schema of a settings type: which keys a table has, which values are tables that merge, and
//! what a text from the environment stands for.

use crate::key::KeyPath;
use crate::mark::{MUST_UNDERSTAND, SECRET};
use serde_json::{Map, Value as Json};
use toml::{Table, Value};

/// Known keys named beside an unknown one; a longer list helps nobody find a typo.
const KNOWN_KEYS_MAX: usize = 12;

/// References followed in a row before the schema is taken as open; a real one needs one or two.
const REFS_MAX: usize = 16;

/// The schema that allows everything.
static OPEN: Json = Json::Bool(true);

/// A place in the schema.
#[derive(Clone, Copy)]
pub(crate) struct Node<'s> {
    root: &'s Json,
    at: &'s Json,
}

impl<'s> Node<'s> {
    pub(crate) const fn root(root: &'s Json) -> Self {
        Self { root, at: root }
    }

    const fn with(self, at: &'s Json) -> Self {
        Self {
            root: self.root,
            at,
        }
    }

    fn word(self, keyword: &str) -> Option<&'s Json> {
        self.at.get(keyword)
    }

    /// One step towards the schema that says what the value is: through a reference, or into the one alternative of
    /// an `Option` that is not null.
    fn step(self) -> Option<Self> {
        if let Some(target) = self.word("$ref").and_then(Json::as_str) {
            return Some(self.with(self.root.pointer(target.strip_prefix('#')?)?));
        }
        let mut some = self
            .word("anyOf")?
            .as_array()?
            .iter()
            .filter(|s| s.get("type").and_then(Json::as_str) != Some("null"));
        match (some.next(), some.next()) {
            (Some(only), None) => Some(self.with(only)),
            _ => None,
        }
    }

    /// This place and what it refers to, outermost first.
    fn steps(self) -> impl Iterator<Item = Self> {
        std::iter::successors(Some(self), |n| n.step()).take(REFS_MAX)
    }

    /// The schema that says what the value is.
    fn resolved(self) -> Self {
        self.steps().last().unwrap_or(self)
    }

    fn marked(self, keyword: &str) -> bool {
        self.steps()
            .any(|n| n.word(keyword) == Some(&Json::Bool(true)))
    }

    /// Whether this is a [`crate::MustUnderstand`] section.
    pub(crate) fn must_understand(self) -> bool {
        self.marked(MUST_UNDERSTAND)
    }

    /// Whether this is a [`crate::Secret`].
    pub(crate) fn secret(self) -> bool {
        self.marked(SECRET)
    }

    /// Whether this refers to a type that holds itself: every other type is written in place.
    pub(crate) fn recursive(self) -> bool {
        self.steps().any(|n| n.word("$ref").is_some())
    }

    /// The doc comment, its lines joined as Markdown joins them.
    pub(crate) fn doc(self) -> Option<String> {
        let text = self
            .steps()
            .find_map(|n| n.word("description"))?
            .as_str()?
            .trim();
        (!text.is_empty()).then(|| text.to_owned())
    }

    fn properties(self) -> Option<&'s Map<String, Json>> {
        self.word("properties")?.as_object()
    }

    /// The schema of the keys that are not named: of a map's values, or of anything in an open table. `None` where
    /// a key has to be one of the named ones.
    fn rest(self) -> Option<Self> {
        let patterns = self.word("patternProperties").and_then(Json::as_object);
        if let Some(of_pattern) = patterns.and_then(|p| p.values().next()) {
            return Some(self.with(of_pattern));
        }
        match self.word("additionalProperties") {
            Some(Json::Bool(false)) => None,
            Some(schema) => Some(self.with(schema)),
            None if self.properties().is_some() => None,
            None => Some(self.with(&OPEN)),
        }
    }

    fn list(self, keyword: &str) -> impl Iterator<Item = Self> {
        let items = self.word(keyword).and_then(Json::as_array);
        items.into_iter().flatten().map(move |s| self.with(s))
    }

    /// The alternatives of an enum with data.
    fn alternatives(self) -> impl Iterator<Item = Self> {
        self.list("oneOf").chain(self.list("anyOf"))
    }

    /// Whether a later layer's table adds to this one key by key: a section or a map. An enum with data is replaced
    /// whole, so that two alternatives never mix.
    pub(crate) fn merges(self) -> bool {
        let n = self.resolved();
        (n.word("type")
            .is_some_and(|t| names(t).any(|t| t == "object"))
            || n.properties().is_some())
            && n.alternatives().next().is_none()
    }

    /// The named keys of a section, in the order of the struct.
    pub(crate) fn keys(self) -> impl Iterator<Item = (&'s str, Self)> {
        let n = self.resolved();
        let keys = n.merges().then(|| n.properties()).flatten();
        keys.into_iter()
            .flatten()
            .map(move |(k, s)| (k.as_str(), n.with(s)))
    }

    /// The named keys of this section, said beside a key it does not have: `known here: a, b`. `None` when there
    /// are none, or too many to help.
    pub(crate) fn known_here(self) -> Option<String> {
        let known: Vec<&str> = self.keys().map(|(k, _)| k).collect();
        (1..=KNOWN_KEYS_MAX)
            .contains(&known.len())
            .then(|| format!("known here: {}", known.join(", ")))
    }

    /// The schema of `key` in `table`, a table at this place; `None` for a key this version does not know.
    pub(crate) fn child(self, key: &str, table: &Table) -> Option<Self> {
        let n = self.resolved();
        let mut parts = vec![n];
        parts.extend(n.list("allOf").map(Self::resolved));
        let alternatives: Vec<Self> = n.alternatives().map(Self::resolved).collect();
        let fitting = alternatives.iter().copied().filter(|a| a.fits(table));
        let before = parts.len();
        parts.extend(fitting);
        if parts.len() == before {
            parts.extend(alternatives);
        }
        let named = |p: &Self| Some(p.with(p.properties()?.get(key)?));
        if let Some(found) = parts.iter().find_map(named) {
            return Some(found);
        }
        // what says nothing about keys does not make them known, unless nothing else does
        let says = |p: &&Self| {
            p.properties().is_some()
                || p.word("additionalProperties").is_some()
                || p.word("patternProperties").is_some()
        };
        let mut saying = parts.iter().filter(says).peekable();
        if saying.peek().is_none() {
            return Some(self.with(&OPEN));
        }
        saying.find_map(|p| p.rest())
    }

    /// Whether `table` can be this alternative: it has every required key, and the fixed values match.
    fn fits(self, table: &Table) -> bool {
        let required = self.word("required").and_then(Json::as_array);
        let has_required = required
            .into_iter()
            .flatten()
            .filter_map(Json::as_str)
            .all(|k| table.contains_key(k));
        let fixed = self.properties().into_iter().flatten().all(|(k, s)| {
            match (s.get("const").and_then(Json::as_str), table.get(k)) {
                (Some(tag), Some(value)) => value.as_str() == Some(tag),
                _ => true,
            }
        });
        has_required && fixed
    }

    /// The schema of item `index` of a list.
    pub(crate) fn item(self, index: usize) -> Self {
        let n = self.resolved();
        let by_position = n.list("prefixItems").nth(index);
        by_position
            .or_else(|| n.word("items").map(|s| n.with(s)))
            .unwrap_or_else(|| n.with(&OPEN))
    }

    /// The fixed texts the value is one of; empty when it is not such a choice.
    pub(crate) fn choices(self) -> Vec<String> {
        let n = self.resolved();
        let direct = n.word("enum").and_then(Json::as_array);
        let one = n.word("const").into_iter();
        let mut all: Vec<&Json> = direct.into_iter().flatten().chain(one).collect();
        for alternative in n.alternatives() {
            let a = alternative.word("enum").and_then(Json::as_array);
            let before = all.len();
            all.extend(a.into_iter().flatten().chain(alternative.word("const")));
            if all.len() == before {
                // an alternative that takes more than fixed texts
                return Vec::new();
            }
        }
        all.into_iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    }

    /// The JSON types the value can have; empty when the schema does not say.
    fn types(self) -> Vec<&'s str> {
        let n = self.resolved();
        let mut all: Vec<&str> = n.word("type").into_iter().flat_map(names).collect();
        if !n.choices().is_empty() {
            all.push("string");
        }
        for alternative in n.alternatives() {
            all.extend(alternative.resolved().types());
        }
        all
    }

    /// The value that `text` from the environment stands for: the text itself for a string, otherwise TOML
    /// (`true`, `8080`, `["a", "b"]`). A text that fits neither stays a text, and reading it gives the error.
    pub(crate) fn read_text(self, text: &str) -> Value {
        let types = self.types();
        let parsed = format!("value = {text}")
            .parse::<Table>()
            .ok()
            .and_then(|mut t| (t.len() == 1).then(|| t.remove("value")).flatten());
        match parsed {
            Some(value) if types.is_empty() => value,
            Some(Value::String(_) | Value::Datetime(_)) | None => Value::String(text.to_owned()),
            Some(value) => {
                let whole_number = value.is_integer() && types.contains(&"number");
                if whole_number || types.contains(&json_type(&value)) {
                    value
                } else {
                    Value::String(text.to_owned())
                }
            }
        }
    }

    /// Every setting the schema names, with its path, in order: the keys of the sections, a map as one setting.
    pub(crate) fn leaves(self) -> Vec<(KeyPath, Self)> {
        fn walk<'s>(n: Node<'s>, at: &KeyPath, out: &mut Vec<(KeyPath, Node<'s>)>) {
            for (key, child) in n.keys() {
                let at = at.child(key);
                if child.keys().next().is_some() && !child.recursive() {
                    walk(child, &at, out);
                } else {
                    out.push((at, child));
                }
            }
        }
        let mut out = Vec::new();
        walk(self, &KeyPath::default(), &mut out);
        out
    }

    /// The schema at `path` and at every table on the way to it, outermost first.
    pub(crate) fn along(self, path: &KeyPath, table: &Table) -> Vec<(KeyPath, Self)> {
        let mut out = Vec::new();
        let mut at = KeyPath::default();
        let (mut node, mut values) = (self, Some(table));
        let empty = Table::new();
        for key in &path.0 {
            let Some(child) = node.child(key, values.unwrap_or(&empty)) else {
                break;
            };
            at = at.child(key);
            out.push((at.clone(), child));
            node = child;
            values = values.and_then(|t| t.get(key)).and_then(Value::as_table);
        }
        out
    }

    /// The setting whose list items, or whose alternatives as an enum, have a must-understand section in them. Such
    /// a value is replaced whole, so a project file could drop the section without naming it.
    pub(crate) fn droppable_section(self) -> Option<KeyPath> {
        self.leaves()
            .into_iter()
            .find(|(path, leaf)| {
                let along = self.along(path, &Table::new());
                !along.iter().any(|(_, n)| n.must_understand()) && leaf.drops_section()
            })
            .map(|(path, _)| path)
    }

    fn drops_section(self) -> bool {
        if self.must_understand() {
            return false;
        }
        let n = self.resolved();
        if n.merges() && !self.recursive() {
            // a layer only adds to a section or a map
            return n.keys().any(|(_, child)| child.drops_section())
                || n.rest().is_some_and(Self::drops_section);
        }
        marks_section(n.at) || (has_ref(n.at) && n.root.get("$defs").is_some_and(marks_section))
    }
}

/// Whether a must-understand section is anywhere in `schema`.
fn marks_section(schema: &Json) -> bool {
    anywhere(schema, &|s| {
        s.get(MUST_UNDERSTAND) == Some(&Json::Bool(true))
    })
}

fn has_ref(schema: &Json) -> bool {
    anywhere(schema, &|s| s.get("$ref").is_some())
}

fn anywhere(schema: &Json, found: &impl Fn(&Json) -> bool) -> bool {
    found(schema)
        || match schema {
            Json::Object(map) => map.values().any(|s| anywhere(s, found)),
            Json::Array(items) => items.iter().any(|s| anywhere(s, found)),
            _ => false,
        }
}

/// The names in a schema's `type`: one, or a list.
fn names(types: &Json) -> impl Iterator<Item = &str> {
    let list = types.as_array().map(Vec::as_slice);
    list.unwrap_or(std::slice::from_ref(types))
        .iter()
        .filter_map(Json::as_str)
}

const fn json_type(value: &Value) -> &'static str {
    match value {
        Value::String(_) | Value::Datetime(_) => "string",
        Value::Integer(_) => "integer",
        Value::Float(_) => "number",
        Value::Boolean(_) => "boolean",
        Value::Array(_) => "array",
        Value::Table(_) => "object",
    }
}
