//! A tool's settings type with its schema, defaults and environment variables.

use crate::files::Files;
use crate::key::{KeyPath, one_line};
use crate::layers::Layers;
use crate::schema::Node;
use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use toml::{Table, Value};

/// A settings type: a struct with `Serialize`, `Deserialize`, `JsonSchema` and `Default`. Implemented for every
/// type that has them.
///
/// The default of a setting is what `Default` gives, its doc line is the field's doc comment, and its type checks
/// the value. A field that may be unset is an `Option`. `#[serde(alias)]` is not seen: the schema has one name per
/// setting.
pub trait Settings: Serialize + DeserializeOwned + JsonSchema + Default {}

impl<T: Serialize + DeserializeOwned + JsonSchema + Default> Settings for T {}

/// One setting, as [`Tool::keys`] lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    /// The key in a file, dotted: `mcp.port`.
    pub key: String,
    /// The doc line.
    pub doc: String,
    /// The default as TOML; `None` when the setting is unset or secret.
    pub default: Option<String>,
    /// The texts the value is one of; empty when it is no such choice.
    pub choices: Vec<String>,
    /// The environment variable that sets it.
    pub env: String,
}

/// The settings of one tool: the type `T`, the tool's name and version, and the environment variables.
///
/// ```
/// use schemars::JsonSchema;
/// use serde::{Deserialize, Serialize};
/// use vc_settings::Tool;
///
/// #[derive(Serialize, Deserialize, JsonSchema)]
/// struct Demo {
///     /// The port to listen on
///     port: u16,
/// }
///
/// impl Default for Demo {
///     fn default() -> Self {
///         Self { port: 8080 }
///     }
/// }
///
/// let tool = Tool::<Demo>::new("demo", "0.2.0");
/// let port = &tool.keys()[0];
/// assert_eq!((port.key.as_str(), port.env.as_str()), ("port", "DEMO_PORT"));
/// assert_eq!(port.doc, "The port to listen on");
/// assert_eq!(port.default.as_deref(), Some("8080"));
/// ```
#[derive(Debug)]
pub struct Tool<T> {
    name: String,
    version: String,
    schema: Json,
    pub(crate) defaults: Table,
    env: BTreeMap<KeyPath, String>,
    settings: PhantomData<fn() -> T>,
}

impl<T: Settings> Tool<T> {
    /// The settings `T` of the tool `name`, which names the files (`name.toml`) and the variables (`NAME_*`).
    /// `version` is said where a file has a key this version does not know.
    ///
    /// # Panics
    ///
    /// When `name` is not made of ASCII letters, digits, `-` and `_`, or `T` cannot be settings: it is no struct
    /// with named fields, a setting has no doc comment, a [`crate::MustUnderstand`] section is inside a list or an
    /// enum with data, or its defaults cannot be written as TOML and read back.
    /// All of it is fixed in the code, so a test that calls this finds it.
    pub fn new(name: &str, version: &str) -> Self {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        assert!(
            !name.is_empty() && name.chars().all(plain),
            "a tool's name is ASCII letters, digits, `-` and `_`, not {name:?}"
        );
        let generator = SchemaSettings::draft2020_12()
            .with(|s| s.inline_subschemas = true)
            .into_generator();
        let mut schema = generator.into_root_schema_for::<T>().to_value();
        let defaults = Table::try_from(T::default())
            .unwrap_or_else(|e| panic!("the default settings of {name} are no TOML table: {e}"));
        if let Err(e) = T::deserialize(Value::Table(defaults.clone())) {
            panic!("the default settings of {name} do not read back: {e}");
        }
        let root = Node::root(&schema);
        let leaves = root.leaves();
        assert!(!leaves.is_empty(), "{name} has no settings in its schema");
        if let Some(path) = root.droppable_section() {
            panic!(
                "`{}` is replaced whole and has a must-understand section in it: wrap all of it in MustUnderstand",
                path.dotted()
            );
        }
        let prefix = variable(name);
        let mut env = BTreeMap::new();
        let mut written = Vec::new();
        for (path, node) in leaves {
            let key = path.dotted();
            assert!(
                node.doc().is_some(),
                "the setting `{key}` has no doc comment"
            );
            env.insert(
                path.clone(),
                format!("{prefix}_{}", variable(&path.0.join("_"))),
            );
            if let Some(value) = path.get(&defaults).filter(|_| !node.secret()) {
                let value = serde_json::to_value(value)
                    .unwrap_or_else(|e| panic!("the default of `{key}` is no JSON: {e}"));
                written.push((path, value));
            }
        }
        for (path, value) in written {
            write_default(&mut schema, &path, value);
        }
        drop_required(&mut schema);
        Self {
            name: name.to_owned(),
            version: version.to_owned(),
            schema,
            defaults,
            env,
            settings: PhantomData,
        }
    }

    /// `variable` in place of the derived name for `key`: `WW_SERIAL` for `device.serial`.
    ///
    /// # Panics
    ///
    /// When there is no setting `key`.
    #[must_use]
    pub fn env(mut self, key: &str, variable: &str) -> Self {
        let path = self.path(key);
        self.env.insert(path, variable.to_owned());
        self
    }

    /// The tool's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The tool's version.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The JSON Schema of the settings, for a settings page: types, limits, doc lines and choices, with the
    /// `default` of every setting. No section with defaults has `required` keys, so it also checks a file that sets
    /// only some. A [`crate::MustUnderstand`] section has `"x-must-understand": true`, a
    /// [`crate::Secret`] has `"writeOnly": true` and no default.
    pub const fn schema(&self) -> &Json {
        &self.schema
    }

    /// Every setting in the order of the struct, for completion and for help.
    pub fn keys(&self) -> Vec<Key> {
        let leaves = self.root().leaves().into_iter();
        leaves
            .map(|(path, node)| Key {
                key: path.dotted(),
                doc: node.doc().unwrap_or_default(),
                default: path
                    .get(&self.defaults)
                    .filter(|_| !node.secret())
                    .map(one_line),
                choices: node.choices(),
                env: self.env[&path].clone(),
            })
            .collect()
    }

    /// The files of this tool for this process, [`Files::of_process`].
    pub fn files(&self) -> Files {
        Files::of_process(&self.name)
    }

    /// The layers on top of the defaults, none yet.
    ///
    /// # Panics
    ///
    /// When two settings have the same environment variable (`a_b` and `a.b`): [`Tool::env`] names one anew.
    pub fn layers(&self) -> Layers<'_, T> {
        let mut seen = BTreeMap::new();
        for (path, variable) in &self.env {
            if let Some(other) = seen.insert(variable, path) {
                panic!(
                    "`{}` and `{}` both read {variable}: name one with Tool::env",
                    other.dotted(),
                    path.dotted()
                );
            }
        }
        Layers::new(self)
    }

    pub(crate) const fn root(&self) -> Node<'_> {
        Node::root(&self.schema)
    }

    pub(crate) const fn variables(&self) -> &BTreeMap<KeyPath, String> {
        &self.env
    }

    /// The schema of the setting or section at `path`, or why there is none. `table` picks the alternative of an enum
    /// with data on the way. A path may go into a map: `agents.bob.model`.
    pub(crate) fn find(&self, path: &KeyPath, table: &Table) -> Result<Node<'_>, String> {
        let along = self.root().along(path, table);
        match along.last() {
            Some((_, node)) if along.len() == path.0.len() => Ok(*node),
            last => {
                let at = last.map_or_else(|| self.root(), |(_, node)| *node);
                let mut why = "there is no such setting".to_owned();
                if let Some(known) = at.known_here() {
                    why.push_str("; ");
                    why.push_str(&known);
                }
                Err(why)
            }
        }
    }

    /// The path of the setting `key`.
    ///
    /// # Panics
    ///
    /// When there is none.
    pub(crate) fn path(&self, key: &str) -> KeyPath {
        let found = self.env.keys().find(|p| p.dotted() == key);
        found
            .unwrap_or_else(|| panic!("{} has no setting `{key}`", self.name))
            .clone()
    }
}

/// `text` as a part of an environment variable's name.
fn variable(text: &str) -> String {
    let word = |c: char| {
        if c.is_ascii_alphanumeric() {
            c.to_ascii_uppercase()
        } else {
            '_'
        }
    };
    text.chars().map(word).collect()
}

/// Drops `required` from the sections that have defaults: a file says only what it changes.
fn drop_required(section: &mut Json) {
    let Some(section) = section.as_object_mut() else {
        return;
    };
    if let Some(Json::Object(keys)) = section.get_mut("properties") {
        keys.values_mut().for_each(drop_required);
        section.remove("required");
    }
}

/// Puts `default` into the schema of the setting at `path`. A section behind an `Option` has no default of its own.
fn write_default(schema: &mut Json, path: &KeyPath, default: Json) {
    let mut at = schema;
    for key in &path.0 {
        let Some(next) = at.get_mut("properties").and_then(|p| p.get_mut(key)) else {
            return;
        };
        at = next;
    }
    if let Some(setting) = at.as_object_mut() {
        setting.insert("default".to_owned(), default);
    }
}
