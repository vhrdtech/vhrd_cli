//! A key file attached to an entry of a KeePassXC database, read with `keepassxc-cli`.

use std::io::{self, ErrorKind, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use vc_prompt::{Person, Zeroizing, password};
use vc_steps::Step;

use crate::error::KeyError;
use crate::key::{KeyText, read_bounded};

/// More than `keepassxc-cli` ever says.
const MESSAGE_LEN_MAX_BYTES: u64 = 64 * 1024;

/// A secret key file attached to an entry of a KeePassXC database that opens with a password alone.
#[derive(Clone, Debug)]
pub struct Attachment {
    program: PathBuf,
    database: PathBuf,
    entry: String,
    name: String,
}

impl Attachment {
    /// The attachment `name` of `entry` in the file `database`. An entry in a group is `group/entry`.
    pub fn new(
        database: impl Into<PathBuf>,
        entry: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        Self {
            program: "keepassxc-cli".into(),
            database: database.into(),
            entry: entry.into(),
            name: name.into(),
        }
    }

    /// Runs `program` in place of the `keepassxc-cli` on PATH.
    #[must_use]
    pub fn with_program(mut self, program: impl Into<PathBuf>) -> Self {
        self.program = program.into();
        self
    }

    /// The database file.
    pub fn database(&self) -> &Path {
        &self.database
    }

    /// Finds a missing program or database before a password is asked. The database is not opened.
    ///
    /// # Errors
    ///
    /// [`KeyError::NoDatabase`] or [`KeyError::Program`].
    pub fn check(&self) -> Result<(), KeyError> {
        if !self.database.is_file() {
            let database = self.database.clone();
            return Err(KeyError::NoDatabase { database });
        }
        let version = self.command().arg("--version").output();
        version.map_err(|e| self.not_run(e))?;
        Ok(())
    }

    /// Reads the key file with the database's `password`; `None` when that is wrong.
    ///
    /// # Errors
    ///
    /// When the program, the entry or the attachment is missing, or the database cannot be read.
    pub fn read(&self, password: &str) -> Result<Option<KeyText>, KeyError> {
        let mut child = self
            .command()
            .args(["attachment-export", "--stdout"])
            .arg(&self.database)
            .args([&self.entry, &self.name])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| self.not_run(e))?;
        let talked = talk(&mut child, password);
        if talked.is_err() {
            // it may have ended already
            child.kill().ok();
        }
        let status = child.wait().map_err(|e| self.not_run(e))?;
        let (key, message) = talked.map_err(|e| self.not_run(e))?;
        if !status.success() {
            return self.refused(&String::from_utf8_lossy(&message));
        }
        let from = format!("the attachment \"{}\" of \"{}\"", self.name, self.entry);
        KeyText::from_bytes(&key, from).map(Some)
    }

    /// Asks `person` for the database's password with `prompt`, three times at most, and reads the key file.
    ///
    /// # Errors
    ///
    /// As for [`Attachment::read`], and [`KeyError::Prompt`] when no right password came.
    pub fn ask(&self, person: &mut dyn Person, prompt: &str) -> Result<KeyText, KeyError> {
        password(person, prompt, |typed| {
            let step = Step::start("Reading the key from the KeePassXC database");
            let key = self.read(&typed)?;
            match key {
                Some(_) => step.done("Read the key from the KeePassXC database"),
                None => step.failed("Wrong password for the KeePassXC database"),
            }
            Ok(key)
        })
    }

    /// `None` for a wrong password, else the error that `message` stands for.
    fn refused<T>(&self, message: &str) -> Result<Option<T>, KeyError> {
        let database = self.database.clone();
        let entry = self.entry.clone();
        if message.contains("Invalid credentials") {
            return Ok(None);
        }
        if message.contains("Could not find entry") {
            return Err(KeyError::NoEntry { database, entry });
        }
        if message.contains("Could not find attachment") {
            let attachment = self.name.clone();
            return Err(KeyError::NoAttachment {
                database,
                entry,
                attachment,
            });
        }
        // it asks for the password also when that comes from a pipe
        let lines = message.lines().map(str::trim);
        let said: Vec<_> = lines
            .filter(|l| !l.is_empty() && !l.starts_with("Enter password"))
            .collect();
        let said = if said.is_empty() {
            "it did not say why".to_owned()
        } else {
            said.join(" ")
        };
        Err(KeyError::Database { database, said })
    }

    /// The program with English messages, whatever language KeePassXC is set to: they tell a wrong password from a
    /// missing entry.
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.env("LC_ALL", "C").env_remove("LANGUAGE");
        // the settings of the desktop application hold its language
        if cfg!(unix) {
            command.env("KPXC_CONFIG", "/dev/null");
        }
        command
    }

    fn not_run(&self, source: io::Error) -> KeyError {
        KeyError::Program {
            program: self.program.clone(),
            source,
        }
    }
}

/// Gives the program the password; what it then writes to stdout, the key, and to stderr.
fn talk(child: &mut Child, password: &str) -> io::Result<(Zeroizing<Vec<u8>>, Vec<u8>)> {
    let no_pipe = || io::Error::other("a pipe to the program is missing");
    let mut stdin = child.stdin.take().ok_or_else(no_pipe)?;
    let stdout = child.stdout.take().ok_or_else(no_pipe)?;
    let stderr = child.stderr.take().ok_or_else(no_pipe)?;

    let sent = stdin
        .write_all(password.as_bytes())
        .and_then(|()| stdin.write_all(b"\n"));
    drop(stdin);
    match sent {
        // it ended before it read the password: its message says why
        Err(e) if e.kind() != ErrorKind::BrokenPipe => return Err(e),
        _ => {}
    }

    std::thread::scope(|scope| {
        let message = scope.spawn(|| {
            let mut message = Vec::new();
            let read = stderr.take(MESSAGE_LEN_MAX_BYTES).read_to_end(&mut message);
            read.map(|_| message)
        });
        let key = read_bounded(stdout)?;
        let message = message
            .join()
            .expect("reading into a vector does not panic");
        Ok((key, message?))
    })
}
