//! The layers on top of the defaults: files, the environment and flags, each a table with a place for every value.

use crate::files::{self, Files};
use crate::key::KeyPath;
use crate::loaded::Loaded;
use crate::mark::hold;
use crate::origin::{Layer, Origin, Problem, ProblemKind, Refused};
use crate::resolve;
use crate::schema::Node;
use crate::tool::{Settings, Tool};
use serde::Serialize;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::path::Path;
use toml::de::{DeTable, DeValue};
use toml::{Table, Value};

/// The layers of one load, from [`Tool::layers`]. The order of the calls does not matter: the [`Layer`] decides
/// which value wins.
///
/// ```
/// # use schemars::JsonSchema;
/// # use serde::{Deserialize, Serialize};
/// use vc_settings::{Layer, Tool};
///
/// #[derive(Default, Serialize, Deserialize, JsonSchema)]
/// struct Demo {
///     /// The port to listen on
///     port: u16,
///     /// Where the results go
///     out: Option<String>,
/// }
///
/// let tool = Tool::<Demo>::new("demo", "0.2.0");
/// let loaded = tool
///     .layers()
///     // a CLI says .files(&tool.files()) and .process_env() here
///     .text(Layer::User, "/x/demo.toml", "port = 1\nout = \"a\"")
///     .env(|k| (k == "DEMO_PORT").then(|| "2".into()))
///     .flag("out", "--out", Some("b"))
///     .load()?;
/// assert_eq!((loaded.settings.port, loaded.settings.out.as_deref()), (2, Some("b")));
/// let origin = |key| loaded.origin(key).map(ToString::to_string).unwrap_or_default();
/// assert_eq!(origin("port"), "environment DEMO_PORT");
/// assert_eq!(origin("out"), "flag --out");
/// # Ok::<(), vc_settings::Refused>(())
/// ```
pub struct Layers<'t, T> {
    tool: &'t Tool<T>,
    given: Vec<Given>,
    problems: Vec<Problem>,
}

impl<T> fmt::Debug for Layers<'_, T> {
    /// The layers without their values, which can be secret.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let layers: Vec<Layer> = self.given.iter().map(|g| g.layer).collect();
        f.debug_struct("Layers")
            .field("given", &layers)
            .field("problems", &self.problems)
            .finish_non_exhaustive()
    }
}

/// What one layer gives.
#[derive(Clone)]
pub(crate) struct Given {
    pub(crate) layer: Layer,
    pub(crate) table: Table,
    /// What could not be read, with the reason: the whole file at the empty path. The must-understand sections in
    /// it are held, as what the layer says about them is not known.
    pub(crate) lost: Vec<(KeyPath, String)>,
    source: Source,
}

#[derive(Clone)]
enum Source {
    /// A file's name and the line of each key and list item.
    Text(String, BTreeMap<KeyPath, usize>),
    /// The variable or flag of each value.
    Named(Vec<(KeyPath, String)>),
}

impl Given {
    /// Notes that what the layer says at `path` is not known. A project file sets no must-understand section, so
    /// nothing is lost with it.
    pub(crate) fn lose(&mut self, path: KeyPath, why: String) {
        if self.layer != Layer::Project {
            self.lost.push((path, why));
        }
    }

    /// Where the value at `path` stands in this layer.
    pub(crate) fn origin(&self, path: &KeyPath) -> Origin {
        let (source, line) = match &self.source {
            Source::Text(name, lines) => {
                let around = (1..=path.0.len()).rev();
                let mut lines = around.filter_map(|n| lines.get(&KeyPath(path.0[..n].to_vec())));
                (name.clone(), lines.next().copied())
            }
            Source::Named(names) => {
                let near = |(p, _): &&(KeyPath, String)| path.starts_with(p) || p.starts_with(path);
                let name = names.iter().find(near);
                (name.map(|(_, n)| n.clone()).unwrap_or_default(), None)
            }
        };
        Origin {
            layer: self.layer,
            source,
            line,
        }
    }
}

impl<'t, T: Settings> Layers<'t, T> {
    pub(crate) const fn new(tool: &'t Tool<T>) -> Self {
        Self {
            tool,
            given: Vec::new(),
            problems: Vec::new(),
        }
    }

    /// The system, user and project files, each where it exists.
    #[must_use]
    pub fn files(mut self, files: &Files) -> Self {
        let all = [
            (Layer::System, &files.system, false),
            (Layer::User, &files.user, false),
            (Layer::Project, &files.project, files.project_must_exist),
        ];
        for (layer, path, must_exist) in all {
            let Some(path) = path else { continue };
            match files::read(path, must_exist) {
                Ok(None) => {}
                Ok(Some(text)) => self = self.text(layer, &path.to_string_lossy(), &text),
                Err(e) => self.unreadable(layer, path, None, format!("cannot be read: {e}")),
            }
        }
        self
    }

    /// The `text` of a settings file called `name`, for settings that are not in a file: a browser's storage.
    ///
    /// # Panics
    ///
    /// When `layer` is none of the three file layers.
    #[must_use]
    pub fn text(mut self, layer: Layer, name: &str, text: &str) -> Self {
        assert!(
            matches!(layer, Layer::System | Layer::User | Layer::Project),
            "a text is the system, user or project layer, not {layer:?}"
        );
        match text.parse::<Table>() {
            Ok(table) => {
                let source = Source::Text(name.to_owned(), lines_of(text));
                self.give(layer, table, source);
            }
            Err(e) => {
                let line = e.span().map(|s| line_at(text, s.start));
                let why = format!("is not TOML: {}", e.message());
                self.unreadable(layer, Path::new(name), line, why);
            }
        }
        self
    }

    /// The tool's environment variables of this process.
    #[must_use]
    pub fn process_env(self) -> Self {
        self.env(|k| std::env::var_os(k))
    }

    /// The tool's environment variables, looked up with `get`. An empty one counts as not set. A value that is not a
    /// text is TOML: `true`, `8080`, `["a", "b"]`.
    ///
    /// A `TOOL_*` variable that is no setting is not reported: other parts of a tool read variables too.
    #[must_use]
    pub fn env(mut self, get: impl Fn(&str) -> Option<OsString>) -> Self {
        let mut table = Table::new();
        let mut names = Vec::new();
        for (path, node) in self.tool.root().leaves() {
            let variable = &self.tool.variables()[&path];
            let Some(text) = get(variable).filter(|v| !v.is_empty()) else {
                continue;
            };
            names.push((path.clone(), variable.clone()));
            if let Some(text) = text.to_str() {
                path.set(&mut table, node.read_text(text));
            } else {
                let why = "is not UTF-8".to_owned();
                self.bad_value(&path, Layer::Env, variable, why);
            }
        }
        self.give(Layer::Env, table, Source::Named(names));
        self
    }

    /// The setting `key` from the command line, `None` when `flag` was not given.
    ///
    /// Only what the person typed belongs here: with clap that is an `Option` field without a default value, and
    /// `given.then_some(true)` for a switch. A `key` that is no setting is a bad value of `flag`, also when the flag
    /// was not given: a key mistyped in the code stops every load, so that any test finds it.
    #[must_use]
    pub fn flag(mut self, key: &str, flag: &str, value: Option<impl Serialize>) -> Self {
        let path = match self.setting(key) {
            Ok((path, _)) => path,
            Err((path, why)) => {
                self.bad_value(&path, Layer::Flags, flag, why);
                return self;
            }
        };
        let Some(value) = value else { return self };
        match Value::try_from(value) {
            Ok(value) => self.give_flag(path, flag, value),
            Err(e) => self.bad_value(&path, Layer::Flags, flag, e.to_string()),
        }
        self
    }

    /// The setting `key` from the command line as text, for `--set KEY=VALUE`: the text is read as an environment
    /// variable's is, so `true`, `8080` and `["a", "b"]` are what they say. `key` may go into a map:
    /// `agents.bob.model`. A `key` that is no setting is a bad value of `flag`.
    ///
    /// ```
    /// # use schemars::JsonSchema;
    /// # use serde::{Deserialize, Serialize};
    /// use vc_settings::Tool;
    ///
    /// #[derive(Default, Serialize, Deserialize, JsonSchema)]
    /// struct Demo {
    ///     /// The port to listen on
    ///     port: u16,
    /// }
    ///
    /// let tool = Tool::<Demo>::new("demo", "0.2.0");
    /// let loaded = tool.layers().flag_text("port", "--set", "9000").load()?;
    /// assert_eq!(loaded.settings.port, 9000);
    /// let refused = tool.layers().flag_text("prt", "--set", "1").load().err();
    /// let problem = refused.map(|r| r.to_string()).unwrap_or_default();
    /// assert_eq!(problem, "--set: `prt`: there is no such setting; known here: port");
    /// # Ok::<(), vc_settings::Refused>(())
    /// ```
    #[must_use]
    pub fn flag_text(mut self, key: &str, flag: &str, text: &str) -> Self {
        match self.setting(key) {
            Ok((path, node)) => self.give_flag(path, flag, node.read_text(text)),
            Err((path, why)) => self.bad_value(&path, Layer::Flags, flag, why),
        }
        self
    }

    /// The settings with what is wrong left out, for an app that has to start: a bad value falls back to the layer
    /// below, an unreadable file counts as empty, and [`Loaded::problems`] names both. A
    /// [`crate::MustUnderstand`] section is held wherever a problem touches it.
    pub fn resolve(self) -> Loaded<T> {
        resolve::resolve(self.tool, self.given, self.problems)
    }

    /// The settings, for a command that uses them. What is left in [`Loaded::problems`] are warnings: print each
    /// once on stderr.
    ///
    /// # Errors
    ///
    /// [`Refused`] with every bad value and unreadable file. A bad value that a later layer replaces is none;
    /// [`Layers::check`] finds it.
    pub fn load(self) -> Result<Loaded<T>, Refused> {
        let loaded = self.resolve();
        let problems: Vec<Problem> = loaded
            .problems
            .iter()
            .filter(|p| !p.kind.is_warning())
            .cloned()
            .collect();
        if problems.is_empty() {
            Ok(loaded)
        } else {
            Err(Refused { problems })
        }
    }

    /// Every problem of every layer, for `TOOL check`, which refuses them all: unknown keys, held sections, bad
    /// values also where a later layer replaces them, and unreadable files.
    pub fn check(self) -> Vec<Problem> {
        let mut problems = self.problems;
        let mut given = self.given;
        given.sort_by_key(|g| g.layer);
        // each layer on top of those below it: there its values are the ones in use
        for upto in 1..=given.len() {
            let found = resolve::resolve(self.tool, given[..upto].to_vec(), Vec::new()).problems;
            for problem in found {
                if !problems.contains(&problem) {
                    problems.push(problem);
                }
            }
        }
        problems
    }

    /// The path and schema of the setting `key`, or the path as typed and why it is none.
    fn setting(&self, key: &str) -> Result<(KeyPath, Node<'t>), (KeyPath, String)> {
        let path = KeyPath::parse(key).map_err(|why| (KeyPath(vec![key.to_owned()]), why))?;
        match self.tool.find(&path, &Table::new()) {
            Ok(node) => Ok((path, node)),
            Err(why) => Err((path, why)),
        }
    }

    fn give_flag(&mut self, path: KeyPath, flag: &str, value: Value) {
        let mut table = Table::new();
        path.set(&mut table, value);
        let source = Source::Named(vec![(path, flag.to_owned())]);
        self.give(Layer::Flags, table, source);
    }

    fn give(&mut self, layer: Layer, table: Table, source: Source) {
        let mut given = Given {
            layer,
            table: Table::new(),
            lost: Vec::new(),
            source,
        };
        let mut sift = Sift {
            tool: (self.tool.name(), self.tool.version()),
            given: &given,
            problems: Vec::new(),
        };
        let mut value = Value::Table(table);
        sift.sift(&mut value, self.tool.root(), &KeyPath::default());
        self.problems.append(&mut sift.problems);
        if let Value::Table(table) = value {
            given.table = table;
        }
        self.given.push(given);
    }

    fn bad_value(&mut self, path: &KeyPath, layer: Layer, source: &str, why: String) {
        self.problems.push(Problem {
            kind: ProblemKind::BadValue,
            key: path.dotted(),
            origin: Origin {
                layer,
                source: source.to_owned(),
                line: None,
            },
            why,
        });
        // the section around a value that got lost before it was in a table
        let along = self.tool.root().along(path, &self.tool.defaults);
        let section = along.into_iter().find(|(_, n)| n.must_understand());
        let mut given = Given {
            layer,
            table: Table::new(),
            lost: Vec::new(),
            source: Source::Named(vec![(path.clone(), source.to_owned())]),
        };
        if let Some((section, _)) = section {
            section.set(&mut given.table, hold(format!("{source} cannot be read")));
        }
        self.given.push(given);
    }

    fn unreadable(&mut self, layer: Layer, path: &Path, line: Option<usize>, why: String) {
        let source = path.to_string_lossy().into_owned();
        let mut given = Given {
            layer,
            table: Table::new(),
            lost: Vec::new(),
            source: Source::Text(source.clone(), BTreeMap::new()),
        };
        given.lose(KeyPath::default(), format!("{source} {why}"));
        self.given.push(given);
        self.problems.push(Problem {
            kind: ProblemKind::Unreadable,
            key: String::new(),
            origin: Origin {
                layer,
                source,
                line,
            },
            why,
        });
    }
}

/// Takes the keys this version does not know out of a layer, and holds the must-understand sections.
struct Sift<'a> {
    tool: (&'a str, &'a str),
    given: &'a Given,
    problems: Vec<Problem>,
}

impl Sift<'_> {
    fn sift(&mut self, value: &mut Value, node: Node<'_>, at: &KeyPath) {
        if !node.must_understand() {
            self.sift_inside(value, node, at);
            return;
        }
        let before = self.problems.len();
        self.sift_inside(value, node, at);
        let inside = self.problems.split_off(before).into_iter().next();
        let (origin, why) = if self.given.layer == Layer::Project {
            let why = "a project file cannot set it, it may come from somebody else: move it to the user file";
            (self.given.origin(at), why.to_owned())
        } else if let Some(first) = inside {
            let why = match first.kind {
                ProblemKind::UnknownKey => format!("unknown key `{}` {}", first.key, first.why),
                // a held section inside this one
                _ => first.why,
            };
            (first.origin, why)
        } else {
            return;
        };
        *value = hold(format!("{}: {why}", origin.place()));
        self.problems.push(Problem {
            kind: ProblemKind::Held,
            key: at.dotted(),
            origin,
            why,
        });
    }

    fn sift_inside(&mut self, value: &mut Value, node: Node<'_>, at: &KeyPath) {
        match value {
            Value::Table(table) => {
                let nodes: Vec<Option<Node<'_>>> =
                    table.keys().map(|key| node.child(key, table)).collect();
                let mut known = nodes.iter().map(Option::is_some);
                for ((key, value), child) in table.iter_mut().zip(&nodes) {
                    let path = at.child(key);
                    match child {
                        Some(child) => self.sift(value, *child, &path),
                        None => self.unknown(&path, node),
                    }
                }
                table.retain(|_, _| known.next().unwrap_or(true));
            }
            Value::Array(items) => {
                for (i, item) in items.iter_mut().enumerate() {
                    self.sift(item, node.item(i), &at.child(&i.to_string()));
                }
            }
            Value::String(_)
            | Value::Integer(_)
            | Value::Float(_)
            | Value::Boolean(_)
            | Value::Datetime(_) => {}
        }
    }

    fn unknown(&mut self, path: &KeyPath, node: Node<'_>) {
        let (name, version) = self.tool;
        let mut why = format!("(not known to {name} {version}: a typo, or written for a newer one");
        if let Some(known) = node.known_here() {
            why.push_str("; ");
            why.push_str(&known);
        }
        why.push(')');
        self.problems.push(Problem {
            kind: ProblemKind::UnknownKey,
            key: path.dotted(),
            origin: self.given.origin(path),
            why,
        });
    }
}

/// The line of every key and list item in `text`.
pub(crate) fn lines_of(text: &str) -> BTreeMap<KeyPath, usize> {
    fn walk(value: &DeValue<'_>, at: &KeyPath, line: &impl Fn(usize) -> usize, out: &mut Lines) {
        match value {
            DeValue::Table(table) => walk_table(table, at, line, out),
            DeValue::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    let at = at.child(&i.to_string());
                    walk(item.get_ref(), &at, line, out);
                    out.insert(at, line(item.span().start));
                }
            }
            _ => {}
        }
    }
    fn walk_table(
        table: &DeTable<'_>,
        at: &KeyPath,
        line: &impl Fn(usize) -> usize,
        out: &mut Lines,
    ) {
        for (key, value) in table {
            let at = at.child(key.get_ref());
            walk(value.get_ref(), &at, line, out);
            out.insert(at, line(key.span().start));
        }
    }
    type Lines = BTreeMap<KeyPath, usize>;

    let ends: Vec<usize> = text.match_indices('\n').map(|(at, _)| at).collect();
    let line = |offset: usize| 1 + ends.partition_point(|end| *end < offset);
    let mut out = Lines::new();
    if let Ok(root) = DeTable::parse(text) {
        walk_table(root.get_ref(), &KeyPath::default(), &line, &mut out);
    }
    out
}

/// The line, from 1, of the byte at `offset`.
pub(crate) fn line_at(text: &str, offset: usize) -> usize {
    let before = text.as_bytes().get(..offset).unwrap_or(text.as_bytes());
    1 + before.iter().filter(|b| **b == b'\n').count()
}
