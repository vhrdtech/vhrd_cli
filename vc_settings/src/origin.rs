//! Where a value came from, and what was wrong with one.

use std::fmt;
use std::path::PathBuf;

/// A layer of settings; a later one wins per key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Layer {
    /// Built into the tool.
    Default,
    /// The file for everybody on the machine.
    System,
    /// The person's file.
    User,
    /// The project's file.
    Project,
    /// The `TOOL_*` environment variables.
    Env,
    /// The command line.
    Flags,
}

impl Layer {
    /// The layer's word in the output.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::System => "system file",
            Self::User => "user file",
            Self::Project => "project file",
            Self::Env => "environment",
            Self::Flags => "flag",
        }
    }
}

/// Where a value came from. It prints as `config show --origin` shows it: `user file /x/demo.toml:3`,
/// `environment DEMO_PORT`, `flag --port`, `default`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// The layer.
    pub layer: Layer,
    /// The file, variable or flag; empty for a default.
    pub source: String,
    /// The line in the file, from 1.
    pub line: Option<usize>,
}

impl Origin {
    pub(crate) const DEFAULT: Self = Self {
        layer: Layer::Default,
        source: String::new(),
        line: None,
    };

    /// The file, when the value came from one: a path in it is meant from the file's directory.
    pub fn file(&self) -> Option<PathBuf> {
        matches!(self.layer, Layer::System | Layer::User | Layer::Project)
            .then(|| PathBuf::from(&self.source))
    }

    /// The source and line, as compilers print them.
    pub(crate) fn place(&self) -> String {
        match self.line {
            Some(line) => format!("{}:{line}", self.source),
            None => self.source.clone(),
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.layer.name())?;
        if self.layer == Layer::Default {
            return Ok(());
        }
        write!(f, " {}", self.place())
    }
}

/// What kind of [`Problem`] it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProblemKind {
    /// A key this version does not know; it is skipped.
    UnknownKey,
    /// A [`crate::MustUnderstand`] section that is not used.
    Held,
    /// A value the setting cannot have; it is left out.
    BadValue,
    /// A file that cannot be read, is not TOML or is bad throughout; all of it is left out.
    Unreadable,
}

impl ProblemKind {
    /// Whether a command that only reads goes on with a warning. The other problems stop it.
    pub const fn is_warning(self) -> bool {
        matches!(self, Self::UnknownKey | Self::Held)
    }
}

/// Something wrong in one layer. It prints as one line that names the place, the key and what to do; escape it
/// before it reaches a terminal (`vc_ui::error_line` does).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// What kind of problem it is.
    pub kind: ProblemKind,
    /// The key, dotted; empty when the whole file is meant.
    pub key: String,
    /// The layer it is in, with the place.
    pub origin: Origin,
    /// What is wrong.
    pub why: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.origin.place())?;
        match self.kind {
            ProblemKind::UnknownKey => write!(f, "unknown key `{}` {}", self.key, self.why),
            ProblemKind::Held => write!(
                f,
                "`{}` is held, none of it is used: {}",
                self.key, self.why
            ),
            // two settings at the top of the file that do not go together
            ProblemKind::BadValue if self.key.is_empty() => f.write_str(&self.why),
            ProblemKind::BadValue => write!(f, "`{}`: {}", self.key, self.why),
            ProblemKind::Unreadable => f.write_str(&self.why),
        }
    }
}

impl std::error::Error for Problem {}

/// The settings cannot be used as they are: a bad value or an unreadable file. A CLI exits 78 with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    /// What is wrong, at least one; warnings are not among them.
    pub problems: Vec<Problem>,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, problem) in self.problems.iter().enumerate() {
            let between = if i == 0 { "" } else { "; " };
            write!(f, "{between}{problem}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Refused {}
