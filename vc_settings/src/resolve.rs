//! Merging the layers and reading the result into the settings type.

use crate::key::KeyPath;
use crate::layers::Given;
use crate::loaded::{Loaded, entries};
use crate::mark::{held, hold};
use crate::origin::{Origin, Problem, ProblemKind};
use crate::schema::Node;
use crate::tool::{Settings, Tool};
use std::collections::BTreeMap;
use toml::{Table, Value};

/// The layer each value in use came from, by its index; a path that is not here has its default.
type Owners = BTreeMap<KeyPath, usize>;

/// Bad values named one by one; with more in a layer, all of the layer is left out. Each one costs a merge, and a
/// project file may come from somebody else.
const BAD_VALUES_MAX: usize = 20;

/// The settings from `given`, with the bad values left out.
pub(crate) fn resolve<T: Settings>(
    tool: &Tool<T>,
    mut given: Vec<Given>,
    mut problems: Vec<Problem>,
) -> Loaded<T> {
    given.sort_by_key(|g| g.layer);
    let root = tool.root();
    let mut left_out: Vec<Vec<KeyPath>> = vec![Vec::new(); given.len()];
    loop {
        let (table, owners) = merge_all(tool, &given);
        let error = match serde_path_to_error::deserialize(Value::Table(table.clone())) {
            Ok(settings) => {
                let origin = |path: &KeyPath| owner(&owners, &given, path);
                return Loaded {
                    settings,
                    problems,
                    entries: entries(root, &table, origin),
                };
            }
            Err(e) => e,
        };
        let path = path_of(error.path());
        // the defaults read (Tool::new), so a layer has brought what does not
        let (index, taken) = culprit(&owners, &path);
        let layer = &mut given[index];
        let origin = layer.origin(&path);
        if left_out[index].len() >= BAD_VALUES_MAX {
            let why = format!("has more than {BAD_VALUES_MAX} bad values, none of it is used");
            layer.table.clear();
            layer.lose(KeyPath::default(), format!("{}: {why}", origin.source));
            problems.push(Problem {
                kind: ProblemKind::Unreadable,
                key: String::new(),
                origin: Origin {
                    line: None,
                    ..origin
                },
                why,
            });
            continue;
        }
        let why = error.inner().message().to_owned();
        let reason = format!("{}: {why}", origin.place());
        // an entry that lacks the key that was just left out goes with it, without a problem of its own
        let follows = left_out[index].iter().any(|p| p.starts_with(&taken));
        if !follows {
            left_out[index].push(taken.clone());
        }
        let along = root.along(&path, &table);
        let section = along.into_iter().find(|(_, n)| n.must_understand());
        let (kind, key) = if let Some((section, _)) = section {
            section.set(&mut layer.table, hold(reason));
            (ProblemKind::Held, section)
        } else {
            taken.remove(&mut layer.table);
            layer.lose(taken, reason);
            (ProblemKind::BadValue, path)
        };
        if !follows {
            problems.push(Problem {
                kind,
                key: key.dotted(),
                origin,
                why,
            });
        }
    }
}

/// The layer to blame for an error at `path`, and what to take out of it: the value in use there, or, when the
/// error is about a whole section (a missing field, two settings that do not go together), what the topmost layer
/// says about the section.
fn culprit(owners: &Owners, path: &KeyPath) -> (usize, KeyPath) {
    let at_or_above = owners.iter().filter(|(p, _)| path.starts_with(p));
    if let Some((value, index)) = at_or_above.max_by_key(|(p, _)| p.0.len()) {
        return (*index, value.clone());
    }
    let mut section = path.clone();
    loop {
        let inside = owners.iter().filter(|(p, _)| p.starts_with(&section));
        if let Some((_, index)) = inside.max_by_key(|(_, i)| **i) {
            return (*index, section);
        }
        assert!(
            section.0.pop().is_some(),
            "the defaults alone are read without an error, as Tool::new checked"
        );
    }
}

fn merge_all<T: Settings>(tool: &Tool<T>, given: &[Given]) -> (Table, Owners) {
    let mut table = tool.defaults.clone();
    let mut owners = Owners::new();
    let top = KeyPath::default();
    for (index, given) in given.iter().enumerate() {
        merge(
            &mut table,
            &given.table,
            tool.root(),
            index,
            &top,
            &mut owners,
        );
    }
    for (index, given) in given.iter().enumerate() {
        if !given.lost.is_empty() {
            hold_sections(
                &mut table,
                tool.root(),
                (index, &given.lost),
                &top,
                &mut owners,
            );
        }
    }
    (table, owners)
}

/// Forgets who set what at and inside `path`.
fn disown(owners: &mut Owners, path: &KeyPath) {
    let inside = owners.range(path.clone()..);
    let inside: Vec<KeyPath> = inside
        .map(|(p, _)| p)
        .take_while(|p| p.starts_with(path))
        .cloned()
        .collect();
    for path in inside {
        owners.remove(&path);
    }
}

fn merge(
    into: &mut Table,
    from: &Table,
    node: Node<'_>,
    index: usize,
    at: &KeyPath,
    owners: &mut Owners,
) {
    for (key, value) in from {
        let path = at.child(key);
        let Some(child) = node.child(key, from) else {
            continue;
        };
        // held stays held: a later layer does not make what is not understood understood
        if into.get(key).is_some_and(|v| held(v).is_some()) {
            continue;
        }
        if let Value::Table(table) = value
            && child.merges()
            && !table.is_empty()
            && held(value).is_none()
        {
            if !into.get(key).is_some_and(Value::is_table) {
                into.insert(key.clone(), Value::Table(Table::new()));
                disown(owners, &path);
            }
            if let Some(Value::Table(inner)) = into.get_mut(key) {
                merge(inner, table, child, index, &path, owners);
            }
            continue;
        }
        if child.merges() && value.as_table().is_some_and(Table::is_empty) && into.contains_key(key)
        {
            // an empty table adds nothing
            continue;
        }
        into.insert(key.clone(), value.clone());
        disown(owners, &path);
        owners.insert(path, index);
    }
}

/// Holds the must-understand sections in what layer `index` has lost.
fn hold_sections(
    table: &mut Table,
    node: Node<'_>,
    (index, lost): (usize, &[(KeyPath, String)]),
    at: &KeyPath,
    owners: &mut Owners,
) {
    let mut keys: Vec<String> = node.keys().map(|(k, _)| k.to_owned()).collect();
    let others = table.keys().filter(|k| !keys.contains(k));
    let others: Vec<String> = others.cloned().collect();
    keys.extend(others);
    for key in keys {
        let Some(child) = node.child(&key, table) else {
            continue;
        };
        let path = at.child(&key);
        if child.must_understand() {
            let why = lost.iter().find(|(l, _)| path.starts_with(l));
            if let Some((_, why)) = why
                && !table.get(&key).is_some_and(|v| held(v).is_some())
            {
                table.insert(key, hold(why.clone()));
                disown(owners, &path);
                owners.insert(path, index);
            }
        } else if let Some(Value::Table(inner)) = table.get_mut(&key) {
            hold_sections(inner, child, (index, lost), &path, owners);
        }
    }
}

/// Where the value in use at `path` came from.
fn owner(owners: &Owners, given: &[Given], path: &KeyPath) -> Origin {
    let around = (1..=path.0.len()).rev();
    let mut found = around.filter_map(|n| owners.get(&KeyPath(path.0[..n].to_vec())));
    let index = found.next();
    index.map_or(Origin::DEFAULT, |index| given[*index].origin(path))
}

fn path_of(path: &serde_path_to_error::Path) -> KeyPath {
    use serde_path_to_error::Segment;
    let keys = path.iter().filter_map(|segment| match segment {
        Segment::Seq { index } => Some(index.to_string()),
        Segment::Map { key } => Some(key.clone()),
        Segment::Enum { variant } => Some(variant.clone()),
        Segment::Unknown => None,
    });
    KeyPath(keys.collect())
}
