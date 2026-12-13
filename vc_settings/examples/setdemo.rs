//! An example CLI with settings: every layer, `config show --origin`, `config set` and `unset`, `config schema` and
//! `check`. The tests of vc_settings drive it.

use clap::{Parser, Subcommand, ValueEnum};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use vc_settings::{
    Layer, Layers, Loaded, MustUnderstand, Part, SaveError, Secret, Tool, show, show_json,
};
use vc_ui::{Exit, ExitError, Paint, Warning, error_line};

/// The settings of setdemo.
#[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct Demo {
    /// How much is logged
    pub log: Log,
    /// The MCP server
    pub mcp: Mcp,
    /// The agents by name
    pub agents: BTreeMap<String, Agent>,
    /// What agents may do
    pub approvals: MustUnderstand<Approvals>,
}

/// How much is logged.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Log {
    /// Errors only
    Quiet,
    /// Errors and warnings
    #[default]
    Normal,
    /// Everything
    Full,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct Mcp {
    /// Whether the server runs
    pub enabled: bool,
    /// The port it listens on
    pub port: u16,
    /// The hosts it answers
    pub hosts: Vec<String>,
    /// The certificate; a relative path is meant from the file that names it
    pub certificate: Option<PathBuf>,
    /// The token a client shows
    pub token: Option<Secret<String>>,
}

impl Default for Mcp {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 8080,
            hosts: vec!["localhost".to_owned()],
            certificate: None,
            token: None,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Agent {
    /// The model it runs on
    pub model: String,
    /// The sessions it may have at once
    pub sessions_max: Option<u32>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Approvals {
    /// The tools an agent may call without a question
    pub tools: Vec<String>,
    /// The tools an agent may never call
    pub never: Vec<String>,
}

/// Shows how a CLI takes its settings from files, the environment and flags
#[derive(Parser)]
#[command(
    name = "setdemo",
    after_help = "Examples:\n  setdemo run --port 9000\n  SETDEMO_MCP_ENABLED=true setdemo config show --origin\n  \
                  setdemo config set mcp.hosts '[\"a\", \"b\"]'"
)]
struct Cli {
    /// The port the server listens on (setting mcp.port)
    #[arg(long, global = true)]
    port: Option<u16>,
    /// Run the server (setting mcp.enabled)
    #[arg(long, global = true)]
    enable: bool,
    /// Read FILE in place of the project's setdemo.toml
    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Say what the server would do
    Run,
    /// Show the settings
    Config {
        #[command(subcommand)]
        command: Config,
    },
    /// Refuse unknown keys, bad values and held sections in any settings file
    Check,
}

#[derive(Subcommand)]
enum Config {
    /// Print the settings in use
    Show {
        /// Only this setting or section
        key: Option<String>,
        /// Say where each value came from
        #[arg(long)]
        origin: bool,
        /// Print JSON, always with the origins
        #[arg(long)]
        json: bool,
    },
    /// Change a setting in a settings file, keeping its comments
    Set {
        /// The setting, dotted as in the file: mcp.port, agents.bob.model
        key: String,
        /// The value: true, 8080 and ["a", "b"] are what they say, anything else is a text
        value: String,
        /// The file to change
        #[arg(long, value_enum, default_value_t)]
        file: File,
    },
    /// Take a setting out of a settings file, so the layers below decide it
    Unset {
        /// The setting, dotted as in the file
        key: String,
        /// The file to change
        #[arg(long, value_enum, default_value_t)]
        file: File,
    },
    /// Print the JSON Schema of the settings
    Schema,
}

/// A settings file that `config set` changes.
#[derive(Clone, Copy, Default, ValueEnum)]
enum File {
    /// The person's own, under ~/.config
    #[default]
    User,
    /// The project's, found from the current directory up, or the one --config names
    Project,
    /// The one for everybody on the machine
    System,
}

impl File {
    const fn layer(self) -> Layer {
        match self {
            Self::User => Layer::User,
            Self::Project => Layer::Project,
            Self::System => Layer::System,
        }
    }
}

impl std::fmt::Display for File {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let value = self.to_possible_value().expect("no value is skipped");
        f.write_str(value.get_name())
    }
}

pub fn tool() -> Tool<Demo> {
    Tool::new("setdemo", env!("CARGO_PKG_VERSION")).env("mcp.token", "SETDEMO_TOKEN")
}

fn main() -> Exit {
    vc_ui::restore_sigpipe();
    let cli: Cli = vc_ui::parse();
    vc_ui::finish("setdemo", run(&cli), |_| None)
}

fn run(cli: &Cli) -> Result<(), ExitError> {
    let tool = tool();
    let layers = || layers(cli, &tool);
    match &cli.command {
        Command::Run => {
            let loaded = load(layers())?;
            let mcp = &loaded.settings.mcp;
            let running = if mcp.enabled { "on" } else { "off" };
            println!("server {running}, port {}", mcp.port);
            match loaded.settings.approvals.get() {
                Ok(approvals) => println!("allowed: {}", approvals.tools.join(", ")),
                Err(_) => println!("allowed: nothing, the approvals are held"),
            }
        }
        Command::Config {
            command: Config::Show { key, origin, json },
        } => {
            let loaded = load(layers())?;
            let entries = match key {
                None => loaded.entries,
                Some(key) => loaded.entries_at(key),
            };
            if entries.is_empty() {
                let key = key.as_deref().unwrap_or_default();
                return Err(Exit::BAD_ARGS.error(format!("there is no setting `{key}`")));
            }
            if *json {
                println!("{:#}", show_json(&entries));
            } else {
                let paint = Paint::stdout();
                let part = |part, text: &str| match part {
                    Part::Key => paint.id(text),
                    Part::Value => text.to_owned(),
                    Part::Comment => paint.dim(text),
                };
                print!("{}", show(&entries, *origin, part));
            }
        }
        Command::Config {
            command: Config::Set { key, value, file },
        } => {
            let path = file_of(cli, &tool, *file)?;
            let mut edit = tool.edit_file(file.layer(), &path).map_err(save_error)?;
            edit.set_text(key, value).map_err(save_error)?;
            edit.save().map_err(save_error)?;
            changed(&layers().resolve(), key, Some(file.layer()));
        }
        Command::Config {
            command: Config::Unset { key, file },
        } => {
            let path = file_of(cli, &tool, *file)?;
            let mut edit = tool.edit_file(file.layer(), &path).map_err(save_error)?;
            if !edit.unset(key).map_err(save_error)? {
                let warning = Warning(format!("`{key}` was not set in {}", path.display()));
                eprintln!("{}", error_line("setdemo", &warning, Paint::stderr()));
            }
            edit.save().map_err(save_error)?;
            changed(&layers().resolve(), key, None);
        }
        Command::Config {
            command: Config::Schema,
        } => println!("{:#}", tool.schema()),
        Command::Check => {
            let problems = layers().check();
            for problem in &problems {
                eprintln!("{}", error_line("setdemo", problem, Paint::stderr()));
            }
            if !problems.is_empty() {
                let found = format!("{} to fix in the settings", problems.len());
                return Err(Exit::CONFIG.error(found));
            }
            println!("the settings are fine");
        }
    }
    Ok(())
}

fn files(cli: &Cli, tool: &Tool<Demo>) -> vc_settings::Files {
    let files = tool.files();
    match &cli.config {
        Some(config) => files.with_project(config),
        None => files,
    }
}

/// The settings file that `config set` changes: a project file that is not there yet is made in the current
/// directory.
fn file_of(cli: &Cli, tool: &Tool<Demo>, file: File) -> Result<PathBuf, ExitError> {
    let files = files(cli, tool);
    if let Some(path) = files.path(file.layer()) {
        return Ok(path.to_owned());
    }
    match file {
        File::Project => {
            let cwd = std::env::current_dir().map_err(|e| Exit::FAILURE.error(e.to_string()))?;
            Ok(cwd.join("setdemo.toml"))
        }
        File::User | File::System => {
            let why = format!(
                "there is no {file} settings file here: HOME and XDG_CONFIG_HOME are not set"
            );
            Err(Exit::CONFIG.error(why))
        }
    }
}

fn save_error(e: SaveError) -> ExitError {
    let exit = match &e {
        SaveError::NoSetting { .. } | SaveError::Refused(_) => Exit::BAD_ARGS,
        SaveError::Unreadable(_) => Exit::CONFIG,
        SaveError::Changed { .. } => Exit::TEMP_FAIL,
        _ => Exit::FAILURE,
    };
    exit.error(e.to_string())
}

/// Prints the setting `key` as it is now in use, with a warning where a later layer wins over the file `written`.
fn changed(loaded: &Loaded<Demo>, key: &str, written: Option<Layer>) {
    let entries = loaded.entries_at(key);
    let paint = Paint::stdout();
    let part = |part, text: &str| match part {
        Part::Key => paint.id(text),
        Part::Value => text.to_owned(),
        Part::Comment => paint.dim(text),
    };
    print!("{}", show(&entries, true, part));
    let Some(written) = written else { return };
    for entry in entries.iter().filter(|e| e.origin.layer > written) {
        let why = format!(
            "`{}` comes from the {}, which wins over the {}",
            entry.key,
            entry.origin,
            written.name()
        );
        eprintln!("{}", error_line("setdemo", &Warning(why), Paint::stderr()));
    }
}

fn layers<'t>(cli: &Cli, tool: &'t Tool<Demo>) -> Layers<'t, Demo> {
    tool.layers()
        .files(&files(cli, tool))
        .process_env()
        .flag("mcp.port", "--port", cli.port)
        .flag("mcp.enabled", "--enable", cli.enable.then_some(true))
}

/// The settings, with each warning on stderr.
fn load(layers: Layers<'_, Demo>) -> Result<Loaded<Demo>, ExitError> {
    let loaded = layers
        .load()
        .map_err(|e| Exit::CONFIG.error(e.to_string()))?;
    for problem in &loaded.problems {
        let warning = Warning(problem.to_string());
        eprintln!("{}", error_line("setdemo", &warning, Paint::stderr()));
    }
    Ok(loaded)
}
