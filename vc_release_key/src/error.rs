//! Why there is no key.

use std::fmt;
use std::io;
use std::path::PathBuf;

use vc_prompt::PromptError;

/// Why there is no key. A wrong password is none of these, until it was wrong too often ([`PromptError`]).
#[derive(Debug)]
#[non_exhaustive]
pub enum KeyError {
    /// Nothing was typed, or a wrong password too often.
    Prompt(PromptError),
    /// `keepassxc-cli` could not be started or talked to.
    Program {
        /// The program.
        program: PathBuf,
        /// What went wrong: `NotFound` when it is not installed.
        source: io::Error,
    },
    /// There is no database file.
    NoDatabase {
        /// Where it should be.
        database: PathBuf,
    },
    /// The database has no such entry.
    NoEntry {
        /// The database.
        database: PathBuf,
        /// The entry's name.
        entry: String,
    },
    /// The entry has no such attachment.
    NoAttachment {
        /// The database.
        database: PathBuf,
        /// The entry's name.
        entry: String,
        /// The attachment's name.
        attachment: String,
    },
    /// `keepassxc-cli` could not read the database.
    Database {
        /// The database.
        database: PathBuf,
        /// What the program said.
        said: String,
    },
    /// The key could not be read.
    Read {
        /// Where the key is.
        from: String,
        /// What went wrong.
        source: io::Error,
    },
    /// What was read is no key file: empty, too large or not text.
    NoKeyFile {
        /// Where it is.
        from: String,
    },
    /// The key does not open, whatever the password: damaged, or not encrypted.
    Open {
        /// Where the key is from.
        from: String,
        /// What minisign says.
        source: minisign::PError,
    },
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Prompt(e) => e.fmt(f),
            Self::Program { program, source } if source.kind() == io::ErrorKind::NotFound => {
                write!(
                    f,
                    "{} is not installed: it comes with KeePassXC, install that",
                    program.display()
                )
            }
            Self::Program { program, .. } => write!(f, "could not run {}", program.display()),
            Self::NoDatabase { database } => {
                write!(f, "there is no KeePassXC database {}", database.display())
            }
            Self::NoEntry { database, entry } => write!(
                f,
                "the database {} has no entry \"{entry}\": add it, with the key file attached",
                database.display()
            ),
            Self::NoAttachment {
                database,
                entry,
                attachment,
            } => write!(
                f,
                "the entry \"{entry}\" in {} has no attachment \"{attachment}\": attach the key file under this name",
                database.display()
            ),
            Self::Database { database, said } => {
                write!(
                    f,
                    "keepassxc-cli could not read {}: {said}",
                    database.display()
                )
            }
            Self::Read { from, .. } => write!(f, "could not read the key from {from}"),
            Self::NoKeyFile { from } => write!(f, "{from} is no minisign key file"),
            Self::Open { from, .. } => write!(f, "the key from {from} does not open"),
        }
    }
}

impl std::error::Error for KeyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            // its text is this error's text
            Self::Prompt(e) => e.source(),
            Self::Program { source, .. } | Self::Read { source, .. } => Some(source),
            Self::Open { source, .. } => Some(source),
            Self::NoDatabase { .. }
            | Self::NoEntry { .. }
            | Self::NoAttachment { .. }
            | Self::Database { .. }
            | Self::NoKeyFile { .. } => None,
        }
    }
}

impl From<PromptError> for KeyError {
    fn from(e: PromptError) -> Self {
        Self::Prompt(e)
    }
}
