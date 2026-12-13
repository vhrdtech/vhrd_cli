//! Settings in layers for CLIs and apps (CFG-1): built-in defaults, the system, user and project files, the
//! `TOOL_*` environment variables and the flags, merged per key into one struct, with the origin of every value.
//! The rules are in the CLI UX guide, `docs/ux-guide.md` section 10.
//!
//! - A struct declares the settings ([`Settings`]): `Default` gives the defaults, the doc comments the doc lines,
//!   the field types check the values. Its JSON Schema ([`Tool::schema`]) is what a settings page reads.
//! - [`Tool::layers`] takes the files ([`Files`]), the environment and the flags, and [`Layers::load`] merges them:
//!   sections and maps key by key, everything else whole.
//! - A key this version does not know is skipped with one warning in [`Loaded::problems`]; [`Layers::check`] is for
//!   `TOOL check`, which refuses it. A [`MustUnderstand`] section (rights, approvals, secrets) with such a key is
//!   held whole, and so is one that a project file sets.
//! - [`show`] and [`show_json`] give the lines of `config show --origin`; a [`Secret`] is never shown.
//! - [`Tool::edit_file`] changes one setting in a file for `config set` and a settings page ([`Edit`]), keeping its
//!   comments, its order and the keys this version does not know (CFG-2). [`Layers::flag_text`] takes
//!   `--set KEY=VALUE`.
//!
//! The crate prints nothing, knows no clap and no GUI, and builds for wasm32, where there are no files: the stored
//! text goes to [`Layers::text`].
//!
//! A `main` with one setting as a flag, and the `config show` and `check` commands:
//!
//! ```no_run
//! use schemars::JsonSchema;
//! use serde::{Deserialize, Serialize};
//! use vc_settings::{MustUnderstand, Part, Tool};
//! use vc_ui::{Exit, Warning, error_line};
//!
//! #[derive(Default, Serialize, Deserialize, JsonSchema)]
//! struct Demo {
//!     /// The MCP server
//!     mcp: Mcp,
//!     /// What agents may do
//!     approvals: MustUnderstand<Approvals>,
//! }
//!
//! #[derive(Default, Serialize, Deserialize, JsonSchema)]
//! struct Mcp {
//!     /// The port to listen on
//!     port: u16,
//! }
//!
//! #[derive(Default, Serialize, Deserialize, JsonSchema)]
//! struct Approvals {
//!     /// The tools an agent may call without a question
//!     tools: Vec<String>,
//! }
//!
//! fn run(port: Option<u16>) -> Result<(), vc_ui::ExitError> {
//!     let tool = Tool::<Demo>::new("demo", env!("CARGO_PKG_VERSION"));
//!     let layers = || {
//!         let layers = tool.layers().files(&tool.files()).process_env();
//!         layers.flag("mcp.port", "--port", port)
//!     };
//!     let loaded = layers().load().map_err(|e| Exit::CONFIG.error(e.to_string()))?;
//!     for problem in &loaded.problems {
//!         let line = error_line("demo", &Warning(problem.to_string()), vc_ui::Paint::stderr());
//!         eprintln!("{line}");
//!     }
//!     // demo config show --origin
//!     let paint = vc_ui::Paint::stdout();
//!     print!("{}", vc_settings::show(&loaded.entries, true, |part, s| match part {
//!         Part::Key => paint.id(s),
//!         Part::Value => s.to_owned(),
//!         Part::Comment => paint.dim(s),
//!     }));
//!     // demo check
//!     let refused = !layers().check().is_empty();
//!     # let _ = refused;
//!     Ok(())
//! }
//! ```

mod edit;
mod files;
mod key;
mod layers;
mod loaded;
mod mark;
mod origin;
mod resolve;
mod schema;
mod tool;

pub use edit::{Edit, SaveError};
pub use files::{FILE_BYTES_MAX, Files};
pub use layers::Layers;
pub use loaded::{Entry, Loaded, Part, Shown, show, show_json};
pub use mark::{Held, MustUnderstand, Secret};
pub use origin::{Layer, Origin, Problem, ProblemKind, Refused};
pub use tool::{Key, Settings, Tool};
