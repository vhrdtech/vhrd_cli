//! The two wrapper types that mark a setting: a section that is held when it is not understood whole, and a value
//! that is never shown.

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::fmt;
use toml::{Table, Value};

/// The schema keyword of a [`MustUnderstand`] section.
pub(crate) const MUST_UNDERSTAND: &str = "x-must-understand";
/// The schema keyword of a [`Secret`] value, JSON Schema's own.
pub(crate) const SECRET: &str = "writeOnly";
/// The one key of the table that stands for a held section between the loader and [`MustUnderstand`].
const HELD_KEY: &str = "\0held";

/// A section that is used whole or not at all: rights, approvals, secrets. A key this version does not know, or a
/// value it cannot read, holds the section instead of being skipped, and the code that asks for it has to say what
/// happens then.
///
/// [`crate::Layers`] does the holding. It also holds a section that a project file sets, as that file can come with
/// a checkout from somebody else, and every section when the system or user file cannot be read at all.
///
/// Wrap a whole map or list rather than its entries: what an unreadable file said about an entry is not known, so
/// only the whole can be held. [`crate::Tool::new`] refuses a section inside a list or an enum with data, which a
/// project file could replace.
///
/// ```
/// use vc_settings::MustUnderstand;
///
/// let allowed = MustUnderstand::Understood(vec!["read"]);
/// let may_write = match allowed.get() {
///     Ok(tools) => tools.contains(&"write"),
///     Err(held) => {
///         eprintln!("nothing is allowed: {held}");
///         false
///     }
/// };
/// assert!(!may_write);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MustUnderstand<T> {
    /// Every key and value of the section is known to this version.
    Understood(T),
    /// Something in it is not; none of its values can be had.
    Held(Held),
}

impl<T> MustUnderstand<T> {
    /// The section, or why it is held.
    ///
    /// # Errors
    ///
    /// The [`Held`] reason, when the section is not understood whole.
    pub const fn get(&self) -> Result<&T, &Held> {
        match self {
            Self::Understood(section) => Ok(section),
            Self::Held(held) => Err(held),
        }
    }
}

impl<T: Default> Default for MustUnderstand<T> {
    fn default() -> Self {
        Self::Understood(T::default())
    }
}

impl<T: Serialize> Serialize for MustUnderstand<T> {
    /// A held section is an error: written back, it would lose what was not understood.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Understood(section) => section.serialize(serializer),
            Self::Held(held) => Err(serde::ser::Error::custom(held)),
        }
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for MustUnderstand<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        if let Some(why) = held(&value) {
            let why = why.to_owned();
            return Ok(Self::Held(Held { why }));
        }
        serde_path_to_error::deserialize(value)
            .map(Self::Understood)
            .map_err(|e| {
                let at = e.path().to_string();
                let message = e.inner().message();
                serde::de::Error::custom(if at == "." {
                    message.to_owned()
                } else {
                    format!("{at}: {message}")
                })
            })
    }
}

impl<T: JsonSchema> JsonSchema for MustUnderstand<T> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        format!("MustUnderstand_{}", T::schema_name()).into()
    }

    fn schema_id() -> Cow<'static, str> {
        format!("vc_settings::MustUnderstand<{}>", T::schema_id()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = generator.subschema_for::<T>();
        schema.insert(MUST_UNDERSTAND.to_owned(), true.into());
        schema
    }
}

/// Why a [`MustUnderstand`] section is held.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    why: String,
}

impl fmt::Display for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.why)
    }
}

impl std::error::Error for Held {}

/// The value that stands for a section held because of `why`.
pub(crate) fn hold(why: String) -> Value {
    Value::Table(Table::from_iter([(
        HELD_KEY.to_owned(),
        Value::String(why),
    )]))
}

/// Why the section is held, when `value` stands for a held one.
pub(crate) fn held(value: &Value) -> Option<&str> {
    value.as_table()?.get(HELD_KEY)?.as_str()
}

/// A value that [`crate::Loaded::entries`], the problem lines and `{:?}` never show: a token, a password.
///
/// ```
/// use vc_settings::Secret;
///
/// let token = Secret::new("hunter2".to_owned());
/// assert_eq!(format!("{token:?}"), "Secret(not shown)");
/// assert_eq!(token.expose(), "hunter2");
/// ```
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret<T>(T);

impl<T> Secret<T> {
    /// Wraps `value`.
    pub const fn new(value: T) -> Self {
        Self(value)
    }

    /// The value itself, for the one place that uses it.
    pub const fn expose(&self) -> &T {
        &self.0
    }
}

impl<T> fmt::Debug for Secret<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(not shown)")
    }
}

impl<T: Serialize> Serialize for Secret<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Secret<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match T::deserialize(deserializer) {
            Ok(value) => Ok(Self(value)),
            // the cause quotes the value ("invalid type: integer `1234`"), so it is left out on purpose
            Err(_quotes_it) => Err(serde::de::Error::custom(
                "not a value this setting can have (it is secret, so it is not shown)",
            )),
        }
    }
}

impl<T: JsonSchema> JsonSchema for Secret<T> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        format!("Secret_{}", T::schema_name()).into()
    }

    fn schema_id() -> Cow<'static, str> {
        format!("vc_settings::Secret<{}>", T::schema_id()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = generator.subschema_for::<T>();
        schema.insert(SECRET.to_owned(), true.into());
        schema
    }
}
