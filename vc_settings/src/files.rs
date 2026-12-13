//! Where the settings files are, and reading one.

use crate::origin::Layer;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};

/// The size a settings file may have; a longer one is refused unread.
pub const FILE_BYTES_MAX: u64 = 256 * 1024;

/// The settings files of a tool, each `TOOL.toml`. A file that is not there is skipped.
///
/// The fields can be set freely: a window opened from the desktop has no project, and sets `project` to `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    /// For everybody on the machine: `/etc/TOOL/TOOL.toml`, on Windows `%PROGRAMDATA%\TOOL\TOOL.toml`.
    pub system: Option<PathBuf>,
    /// For the person: `$XDG_CONFIG_HOME/TOOL/TOOL.toml` (default `~/.config`), on Windows
    /// `%APPDATA%\TOOL\TOOL.toml`.
    pub user: Option<PathBuf>,
    /// For the project: the nearest `TOOL.toml` in the current directory or above it.
    pub project: Option<PathBuf>,
    /// Whether a missing project file is an error: the person named it, with `--config FILE`.
    pub project_must_exist: bool,
}

impl Files {
    /// The files of `tool` for this process. None on wasm32, which has no files: give the text of the stored
    /// settings to [`crate::Layers::text`] there.
    pub fn of_process(tool: &str) -> Self {
        if cfg!(target_family = "wasm") {
            return Self::default();
        }
        let cwd = std::env::current_dir().ok();
        Self::locate(tool, |k| std::env::var_os(k), cwd.as_deref())
    }

    /// The files of `tool`, with the environment from `env` and the project searched from `cwd` upwards.
    ///
    /// The user's and the system's own file is never taken for a project file, also when `cwd` is its directory.
    ///
    /// ```
    /// use std::path::Path;
    /// use vc_settings::Files;
    ///
    /// let env = |k: &str| (k == "XDG_CONFIG_HOME").then(|| "/x".into());
    /// let files = Files::locate("demo", env, None);
    /// # #[cfg(unix)]
    /// assert_eq!(files.user.as_deref(), Some(Path::new("/x/demo/demo.toml")));
    /// assert_eq!(files.project, None);
    /// ```
    pub fn locate(tool: &str, env: impl Fn(&str) -> Option<OsString>, cwd: Option<&Path>) -> Self {
        let name = format!("{tool}.toml");
        // the XDG spec: a path that is not absolute is ignored
        let dir = |k: &str| env(k).map(PathBuf::from).filter(|p| p.is_absolute());
        let (system, user) = if cfg!(windows) {
            (dir("PROGRAMDATA"), dir("APPDATA"))
        } else {
            let home = || dir("HOME").map(|h| h.join(".config"));
            (
                Some(PathBuf::from("/etc")),
                dir("XDG_CONFIG_HOME").or_else(home),
            )
        };
        let file = |base: PathBuf| base.join(tool).join(&name);
        let (system, user) = (system.map(file), user.map(file));
        let own = [&system, &user].map(|p| p.as_ref().and_then(|p| p.canonicalize().ok()));
        let project = cwd.and_then(|cwd| {
            cwd.ancestors().map(|d| d.join(&name)).find(|p| {
                p.is_file()
                    && p.canonicalize()
                        .map_or(true, |p| !own.iter().flatten().any(|o| *o == p))
            })
        });
        Self {
            system,
            user,
            project,
            project_must_exist: false,
        }
    }

    /// The file of `layer`; `None` where there is none, and for the layers that are no file.
    pub fn path(&self, layer: Layer) -> Option<&Path> {
        match layer {
            Layer::System => self.system.as_deref(),
            Layer::User => self.user.as_deref(),
            Layer::Project => self.project.as_deref(),
            Layer::Default | Layer::Env | Layer::Flags => None,
        }
    }

    /// `path` in place of the project file that was found, for a `--config FILE` flag. It has to exist.
    #[must_use]
    pub fn with_project(mut self, path: impl Into<PathBuf>) -> Self {
        self.project = Some(path.into());
        self.project_must_exist = true;
        self
    }
}

/// The text of the file at `path`, `None` when there is none.
pub(crate) fn read(path: &Path, must_exist: bool) -> io::Result<Option<String>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound && !must_exist => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut text = String::new();
    let read = file.take(FILE_BYTES_MAX + 1).read_to_string(&mut text)?;
    if u64::try_from(read).is_ok_and(|n| n > FILE_BYTES_MAX) {
        return Err(io::Error::other(format!(
            "longer than {FILE_BYTES_MAX} bytes"
        )));
    }
    Ok(Some(text))
}

/// Writes `text` to a new file beside `path` that then takes its place, so a reader sees the old file or the new one.
/// The new file has the old one's permissions, and a link stays: the file it points at is written.
pub(crate) fn write(path: &Path, text: &str) -> io::Result<()> {
    let path = match fs::canonicalize(path) {
        Ok(target) => target,
        Err(e) if e.kind() == io::ErrorKind::NotFound => path.to_owned(),
        Err(e) => return Err(e),
    };
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::other("is no file"));
    };
    fs::create_dir_all(dir)?;
    let new = dir.join(format!(
        ".{}.{}.new",
        name.to_string_lossy(),
        std::process::id()
    ));
    let written = (|| {
        let mut file = fs::File::create(&new)?;
        match fs::metadata(&path) {
            Ok(old) => file.set_permissions(old.permissions())?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&new, &path)
    })();
    if written.is_err() {
        // the error that counts is the one above
        fs::remove_file(&new).ok();
    }
    written
}
