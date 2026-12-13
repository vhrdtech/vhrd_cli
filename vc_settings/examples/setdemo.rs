//! An example CLI with settings: every layer, `config show --origin`, `config schema` and `check`. The tests of
//! vc_settings drive it.

use clap::{Parser, Subcommand};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use vc_settings::{Layers, Loaded, MustUnderstand, Part, Secret, Tool, show, show_json};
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
    after_help = "Examples:\n  setdemo run --port 9000\n  SETDEMO_MCP_ENABLED=true setdemo config show --origin"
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
    /// Print the JSON Schema of the settings
    Schema,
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

fn layers<'t>(cli: &Cli, tool: &'t Tool<Demo>) -> Layers<'t, Demo> {
    let mut files = tool.files();
    if let Some(config) = &cli.config {
        files = files.with_project(config);
    }
    tool.layers()
        .files(&files)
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
