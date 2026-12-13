//! Changing settings in one file, for `config set` and a settings page: its comments, its order and the keys this
//! version does not know stay as they are.

use crate::files;
use crate::key::KeyPath;
use crate::layers::{line_at, lines_of};
use crate::origin::{Layer, Origin, Problem, ProblemKind, Refused};
use crate::schema::Node;
use crate::tool::{Settings, Tool};
use serde::Serialize;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use toml::{Table, Value};
use toml_edit::{Array, DocumentMut, InlineTable, Item};

/// Changes to the settings file of one layer, from [`Tool::edit`] or [`Tool::edit_file`].
///
/// Every change is checked against the schema as the file's own layer over the defaults, and refused when it would
/// bring a problem the file did not have: a bad value, an unknown key, a must-understand section in a project file.
/// A value that needs another layer to be whole (a map entry whose required key is in the system file) is refused
/// too; set the entry whole.
///
/// ```no_run
/// # use schemars::JsonSchema;
/// # use serde::{Deserialize, Serialize};
/// use vc_settings::{Layer, Tool};
///
/// #[derive(Default, Serialize, Deserialize, JsonSchema)]
/// struct Demo {
///     /// The port to listen on
///     port: u16,
/// }
///
/// let tool = Tool::<Demo>::new("demo", "0.2.0");
/// let files = tool.files();
/// let Some(path) = files.path(Layer::User) else {
///     return Ok(()); // no home directory
/// };
/// let mut edit = tool.edit_file(Layer::User, path)?;
/// let origin = edit.set("port", 9000)?;
/// edit.save()?;
/// println!("port = 9000  # {origin}");
/// # Ok::<(), vc_settings::SaveError>(())
/// ```
pub struct Edit<'t, T> {
    tool: &'t Tool<T>,
    layer: Layer,
    name: String,
    doc: DocumentMut,
    /// The problems the text had when it was read: a change may keep them, never add one.
    before: Vec<Problem>,
    /// The file, with its text as it was last read or written; `None` for a text.
    file: Option<(PathBuf, Option<String>)>,
}

impl<T> fmt::Debug for Edit<'_, T> {
    /// The file without its text, which can hold secrets.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Edit")
            .field("layer", &self.layer)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Why a change to a settings file was not made.
#[derive(Debug)]
#[non_exhaustive]
pub enum SaveError {
    /// The key is no setting.
    NoSetting {
        /// The key as given.
        key: String,
        /// Why, with the known keys where they help.
        why: String,
    },
    /// The file as it is cannot be changed: it is not TOML, or too long.
    Unreadable(Refused),
    /// The change would bring these problems into the file.
    Refused(Refused),
    /// The file cannot be read.
    Read {
        /// The file.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// The file cannot be written.
    Write {
        /// The file.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// Something else changed the file since it was read; nothing was written.
    Changed {
        /// The file.
        path: PathBuf,
    },
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSetting { key, why } => write!(f, "`{key}`: {why}"),
            Self::Unreadable(refused) | Self::Refused(refused) => refused.fmt(f),
            Self::Read { path, source } => {
                write!(f, "{}: cannot be read: {source}", path.display())
            }
            Self::Write { path, source } => {
                write!(f, "{}: cannot be written: {source}", path.display())
            }
            Self::Changed { path } => write!(
                f,
                "{}: changed since it was read, nothing was written: read it again and redo the change",
                path.display()
            ),
        }
    }
}

impl std::error::Error for SaveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unreadable(refused) | Self::Refused(refused) => Some(refused),
            Self::Read { source, .. } | Self::Write { source, .. } => Some(source),
            Self::NoSetting { .. } | Self::Changed { .. } => None,
        }
    }
}

impl<T: Settings> Tool<T> {
    /// Changes to `text`, the settings file of `layer` called `name`, for settings that are not in a file: a
    /// browser's storage. [`Edit::text`] gives the changed text.
    ///
    /// # Errors
    ///
    /// [`SaveError::Unreadable`] when `text` is not TOML.
    ///
    /// # Panics
    ///
    /// When `layer` is none of the three file layers.
    pub fn edit(&self, layer: Layer, name: &str, text: &str) -> Result<Edit<'_, T>, SaveError> {
        let before = self.layers().text(layer, name, text).check();
        let unreadable: Vec<Problem> = before
            .iter()
            .filter(|p| p.kind == ProblemKind::Unreadable)
            .cloned()
            .collect();
        if !unreadable.is_empty() {
            return Err(SaveError::Unreadable(Refused {
                problems: unreadable,
            }));
        }
        let doc = text.parse::<DocumentMut>().map_err(|e| {
            let line = e.span().map(|s| line_at(text, s.start));
            SaveError::Unreadable(Refused {
                problems: vec![problem(
                    layer,
                    name,
                    line,
                    format!("is not TOML: {}", e.message()),
                )],
            })
        })?;
        Ok(Edit {
            tool: self,
            layer,
            name: name.to_owned(),
            doc,
            before,
            file: None,
        })
    }

    /// Changes to the settings file of `layer` at `path`; a file that is not there is made by [`Edit::save`], with
    /// its directory.
    ///
    /// # Errors
    ///
    /// [`SaveError::Read`] when the file cannot be read, [`SaveError::Unreadable`] when it is not TOML or too long.
    ///
    /// # Panics
    ///
    /// When `layer` is none of the three file layers.
    pub fn edit_file(&self, layer: Layer, path: &Path) -> Result<Edit<'_, T>, SaveError> {
        let read = |path: &Path| {
            files::read(path, false).map_err(|source| SaveError::Read {
                path: path.to_owned(),
                source,
            })
        };
        let text = read(path)?;
        let mut edit = self.edit(
            layer,
            &path.to_string_lossy(),
            text.as_deref().unwrap_or_default(),
        )?;
        edit.file = Some((path.to_owned(), text));
        Ok(edit)
    }
}

impl<T: Settings> Edit<'_, T> {
    /// Sets the setting or section `key`, dotted as in a file (`mcp.port`, `agents.bob.model`), to `value`. A
    /// section given whole replaces the one in the file key by key, so the comments of the keys it keeps stay.
    ///
    /// Gives the place of the value in the changed text.
    ///
    /// # Errors
    ///
    /// [`SaveError::NoSetting`] when `key` is no setting, [`SaveError::Refused`] when `value` is not one it can
    /// have; the text stays as it was.
    pub fn set(&mut self, key: &str, value: impl Serialize) -> Result<Origin, SaveError> {
        let (path, _) = self.find(key)?;
        let value = Value::try_from(value).map_err(|e| {
            let why = format!("`{}`: {e}", path.dotted());
            SaveError::Refused(Refused {
                problems: vec![problem(self.layer, &self.name, None, why)],
            })
        })?;
        self.change(&path, |doc| put(doc.as_item_mut(), &path.0, &value))?;
        Ok(self.origin(&path))
    }

    /// Sets the setting `key` to `text` as a person types it after `config set KEY`: it is read as a `TOOL_*`
    /// variable is, so `true`, `8080` and `["a", "b"]` are what they say, and anything else is a text.
    ///
    /// # Errors
    ///
    /// As [`Edit::set`].
    pub fn set_text(&mut self, key: &str, text: &str) -> Result<Origin, SaveError> {
        let (path, node) = self.find(key)?;
        let value = node.read_text(text);
        self.change(&path, |doc| put(doc.as_item_mut(), &path.0, &value))?;
        Ok(self.origin(&path))
    }

    /// Takes `key` out of the file, so the layers below decide it again. A section left empty goes too, unless a
    /// comment is on it. `key` may also be one this version does not know, to take it out.
    ///
    /// Gives whether the file had it.
    ///
    /// # Errors
    ///
    /// [`SaveError::NoSetting`] when `key` is neither a setting nor in the file, [`SaveError::Refused`] when the
    /// file would be wrong without it (a map entry's required key).
    pub fn unset(&mut self, key: &str) -> Result<bool, SaveError> {
        let path = KeyPath::parse(key).map_err(|why| no_setting(key, why))?;
        let tool = self.tool;
        let defaults = &tool.defaults;
        let mut found = false;
        self.change(&path, |doc| {
            found = take(doc.as_item_mut(), &path.0, &KeyPath::default(), defaults)
        })?;
        if !found {
            self.find(key)?;
        }
        Ok(found)
    }

    /// The text with the changes.
    pub fn text(&self) -> String {
        self.doc.to_string()
    }

    /// Writes the changes into the file: to a new file beside it that then takes its place, so a reader sees the old
    /// file or the new one. A link stays a link, and the file it points at is written.
    ///
    /// # Errors
    ///
    /// [`SaveError::Changed`] when something else changed the file since [`Tool::edit_file`] read it,
    /// [`SaveError::Write`] when it cannot be written.
    ///
    /// # Panics
    ///
    /// When the edit is of a text from [`Tool::edit`], not of a file: take [`Edit::text`] there.
    pub fn save(&mut self) -> Result<(), SaveError> {
        let text = self.text();
        let (path, read) = self
            .file
            .as_mut()
            .expect("Edit::save is for an edit from Tool::edit_file, Edit::text for one of a text");
        let now = files::read(path, false).map_err(|source| SaveError::Read {
            path: path.clone(),
            source,
        })?;
        if now != *read {
            return Err(SaveError::Changed { path: path.clone() });
        }
        files::write(path, &text).map_err(|source| SaveError::Write {
            path: path.clone(),
            source,
        })?;
        *read = Some(text);
        Ok(())
    }

    /// The path and schema of the setting `key`.
    fn find(&self, key: &str) -> Result<(KeyPath, Node<'_>), SaveError> {
        let path = KeyPath::parse(key).map_err(|why| no_setting(key, why))?;
        let table = self.doc.to_string().parse::<Table>().unwrap_or_default();
        match self.tool.find(&path, &table) {
            Ok(node) if !path.0.is_empty() => Ok((path, node)),
            Ok(_) => Err(no_setting(key, "is no key".to_owned())),
            Err(why) => Err(no_setting(key, why)),
        }
    }

    /// Makes a change, and takes it back when it brings a problem the text did not have.
    fn change(
        &mut self,
        path: &KeyPath,
        change: impl FnOnce(&mut DocumentMut),
    ) -> Result<(), SaveError> {
        let before = self.doc.clone();
        change(&mut self.doc);
        let text = self.doc.to_string();
        let mut added = self.added(&text);
        if u64::try_from(text.len()).is_ok_and(|n| n > files::FILE_BYTES_MAX) {
            let why = format!("would be longer than {} bytes", files::FILE_BYTES_MAX);
            added.push(problem(self.layer, &self.name, None, why));
        }
        if added.is_empty() {
            return Ok(());
        }
        self.doc = before;
        // what the change itself brings first
        added.sort_by_key(|p| !p.key.starts_with(&path.dotted()));
        Err(SaveError::Refused(Refused { problems: added }))
    }

    /// The problems of `text` that the text as read did not have, the line aside: a change moves lines.
    fn added(&self, text: &str) -> Vec<Problem> {
        let after = self
            .tool
            .layers()
            .text(self.layer, &self.name, text)
            .check();
        let same = |a: &Problem, b: &Problem| (a.kind, &a.key, &a.why) == (b.kind, &b.key, &b.why);
        let new = |p: &Problem| !self.before.iter().any(|b| same(b, p));
        after.into_iter().filter(new).collect()
    }

    fn origin(&self, path: &KeyPath) -> Origin {
        Origin {
            layer: self.layer,
            source: self.name.clone(),
            line: lines_of(&self.text()).get(path).copied(),
        }
    }
}

fn no_setting(key: &str, why: String) -> SaveError {
    SaveError::NoSetting {
        key: key.to_owned(),
        why,
    }
}

fn problem(layer: Layer, name: &str, line: Option<usize>, why: String) -> Problem {
    Problem {
        kind: ProblemKind::BadValue,
        key: String::new(),
        origin: Origin {
            layer,
            source: name.to_owned(),
            line,
        },
        why,
    }
}

/// Puts `value` at `keys` below `item`, making the tables on the way. A value that stands in the way is replaced.
fn put(item: &mut Item, keys: &[String], value: &Value) {
    let Some((first, rest)) = keys.split_first() else {
        replace(item, value);
        return;
    };
    if !item.is_table_like() {
        // where a value stood, a table has to be one too
        *item = Item::Value(InlineTable::new().into());
    }
    let inline = item.is_inline_table();
    let Some(table) = item.as_table_like_mut() else {
        unreachable!("made a table above")
    };
    if table.get(first).is_none_or(Item::is_none) {
        let new = if rest.is_empty() {
            Item::Value(to_edit(value))
        } else if inline {
            Item::Value(InlineTable::new().into())
        } else {
            // its header shows only once a value is in it
            let mut table = toml_edit::Table::new();
            table.set_implicit(true);
            Item::Table(table)
        };
        table.insert(first, new);
        if inline {
            // `a = { b = 1 }` gets `, c = 2` after the space that closed it
            table.fmt();
        }
        if rest.is_empty() {
            return;
        }
    }
    if let Some(next) = table.get_mut(first) {
        put(next, rest, value);
    }
}

/// `item` with `value` in place of what it had, the comments around it kept.
fn replace(item: &mut Item, value: &Value) {
    if let (Value::Table(new), true) = (value, item.is_table_like()) {
        let Some(table) = item.as_table_like_mut() else {
            unreachable!("a table, as asked above")
        };
        let gone: Vec<String> = table
            .iter()
            .map(|(k, _)| k.to_owned())
            .filter(|k| !new.contains_key(k))
            .collect();
        for key in gone {
            table.remove(&key);
        }
        for (key, value) in new {
            put(item, std::slice::from_ref(key), value);
        }
        return;
    }
    match item {
        Item::Value(old) => {
            let decor = old.decor().clone();
            *old = to_edit(value);
            *old.decor_mut() = decor;
        }
        _ => *item = Item::Value(to_edit(value)),
    }
}

/// Takes `keys` out from below `item`, at `at`, and the sections it leaves empty; whether it was there.
fn take(item: &mut Item, keys: &[String], at: &KeyPath, defaults: &Table) -> bool {
    let Some((first, rest)) = keys.split_first() else {
        return false;
    };
    let Some(table) = item.as_table_like_mut() else {
        return false;
    };
    if rest.is_empty() {
        return table.remove(first).is_some();
    }
    let Some(inner) = table.get_mut(first) else {
        return false;
    };
    let at = at.child(first);
    if !take(inner, rest, &at, defaults) {
        return false;
    }
    // a map entry stays: there an empty table still says that the entry is there
    let section = at.get(defaults).is_some_and(Value::is_table);
    if section && inner.as_table_like().is_some_and(|t| t.is_empty()) && !commented(inner) {
        table.remove(first);
    }
    true
}

/// Whether a comment is on the table `item`, above its header or after it.
fn commented(item: &Item) -> bool {
    let decor = match item {
        Item::Table(table) => table.decor(),
        Item::Value(value) => value.decor(),
        Item::None | Item::ArrayOfTables(_) => return false,
    };
    let has = |raw: Option<&toml_edit::RawString>| {
        raw.and_then(|r| r.as_str())
            .is_some_and(|s| s.contains('#'))
    };
    has(decor.prefix()) || has(decor.suffix())
}

/// `value` for toml_edit.
fn to_edit(value: &Value) -> toml_edit::Value {
    match value {
        Value::String(s) => s.as_str().into(),
        Value::Integer(i) => (*i).into(),
        Value::Float(f) => (*f).into(),
        Value::Boolean(b) => (*b).into(),
        Value::Datetime(d) => (*d).into(),
        Value::Array(items) => items.iter().map(to_edit).collect::<Array>().into(),
        Value::Table(table) => {
            let pairs = table.iter().map(|(k, v)| (k.as_str(), to_edit(v)));
            pairs.collect::<InlineTable>().into()
        }
    }
}
