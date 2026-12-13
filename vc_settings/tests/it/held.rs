//! Must-understand sections: what holds one, and that nothing makes a held one look like its default. Secrets.

use crate::setdemo::{Demo, tool};
use crate::{lines, shown};
use vc_settings::{Files, Layer, Layers, Loaded, ProblemKind, Tool};

const USER: &str = "[approvals]\ntools = [\"read\"]\nnever = [\"rm\"]\n";

fn load<'t>(
    tool: &'t Tool<Demo>,
    with: impl Fn(Layers<'t, Demo>) -> Layers<'t, Demo>,
) -> Loaded<Demo> {
    with(tool.layers()).resolve()
}

fn why(loaded: &Loaded<Demo>) -> String {
    let held = loaded.settings.approvals.get();
    held.expect_err("the approvals are held").to_string()
}

#[test]
fn a_section_that_is_understood_is_used() {
    let tool = tool();
    let loaded = load(&tool, |l| {
        l.text(Layer::System, "/s", "approvals.tools = [\"a\"]")
            .text(Layer::User, "/u", USER)
    });
    let approvals = loaded.settings.approvals.get().unwrap();
    assert_eq!(
        (&*approvals.tools, &*approvals.never),
        (&["read".to_owned()][..], &["rm".to_owned()][..])
    );
    assert_eq!(loaded.problems, []);
}

#[test]
fn an_unknown_key_holds_the_section_and_warns_once() {
    let tool = tool();
    let layers = || {
        tool.layers()
            .text(Layer::User, "/u", &format!("{USER}ask = [\"write\"]\n"))
    };
    let loaded = layers().load().unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let reason = format!(
        "unknown key `approvals.ask` (not known to setdemo {version}: a typo, or written for a newer one; known \
         here: tools, never)"
    );
    assert_eq!(why(&loaded), format!("/u:4: {reason}"));
    let warning = format!("/u:4: `approvals` is held, none of it is used: {reason}");
    assert_eq!(lines(&loaded.problems), [&*warning]);
    assert_eq!(lines(&layers().check()), [&*warning]);
    assert_eq!(
        shown(&loaded, "approvals"),
        format!("# approvals is held, none of it is used: /u:4: {reason}\n")
    );
}

#[test]
fn a_later_layer_does_not_free_a_held_section() {
    let tool = tool();
    let loaded = load(&tool, |l| {
        l.text(Layer::System, "/s", "approvals.ask = 1")
            .text(Layer::User, "/u", USER)
            .flag("approvals.tools", "--allow", Some(["write"]))
    });
    assert!(why(&loaded).starts_with("/s:1: unknown key `approvals.ask`"));
}

#[test]
fn a_bad_value_holds_the_section() {
    let tool = tool();
    let loaded = load(&tool, |l| {
        l.text(
            Layer::User,
            "/u",
            "[approvals]\ntools = [\"read\"]\nnever = \"rm\"",
        )
    });
    assert_eq!(loaded.problems[0].kind, ProblemKind::Held);
    assert_eq!(
        lines(&loaded.problems),
        [
            "/u:1: `approvals` is held, none of it is used: never: invalid type: string \"rm\", expected a sequence"
        ]
    );
}

#[test]
fn a_project_file_cannot_set_the_section() {
    let tool = tool();
    let loaded = load(&tool, |l| {
        l.text(Layer::User, "/u", USER).text(
            Layer::Project,
            "/p",
            "mcp.port = 1\napprovals.tools = [\"rm\"]",
        )
    });
    let reason =
        "a project file cannot set it, it may come from somebody else: move it to the user file";
    assert_eq!(why(&loaded), format!("/p:2: {reason}"));
    assert_eq!(loaded.settings.mcp.port, 1);
}

#[test]
fn an_unreadable_user_file_holds_the_section_and_a_project_file_does_not() {
    let tool = tool();
    let loaded = load(&tool, |l| l.text(Layer::User, "/u", "= 1"));
    assert!(
        why(&loaded).starts_with("/u is not TOML: "),
        "{}",
        why(&loaded)
    );
    let loaded = load(&tool, |l| {
        l.text(Layer::User, "/u", USER)
            .text(Layer::Project, "/p", "= 1")
    });
    assert_eq!(loaded.settings.approvals.get().unwrap().tools, ["read"]);
}

#[test]
fn a_file_that_must_exist_is_refused_when_it_does_not() {
    let tool = tool();
    let files = Files::default().with_project("/nonexistent/setdemo.toml");
    let refused = tool.layers().files(&files).load().unwrap_err().to_string();
    assert!(
        refused.starts_with("/nonexistent/setdemo.toml: cannot be read: "),
        "{refused}"
    );
}

/// A must-understand section inside another section, and where one cannot be.
mod nested {
    use super::*;
    use schemars::JsonSchema;
    use serde::{Deserialize, Serialize};
    use std::collections::BTreeMap;
    use vc_settings::{MustUnderstand, Secret};

    #[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
    struct Nested {
        /// The server
        server: Server,
        /// The rules, in order
        rules: MustUnderstand<Vec<Rule>>,
    }

    #[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
    struct Server {
        /// The port
        port: u16,
        /// The keys
        keys: MustUnderstand<Keys>,
    }

    #[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    struct Keys {
        /// The pin
        pin: Secret<String>,
    }

    #[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    struct Rule {
        /// The tool it is about
        tool: String,
    }

    fn resolve(text: &str) -> Loaded<Nested> {
        let tool = Tool::<Nested>::new("nested", "1");
        tool.layers().text(Layer::User, "/u", text).resolve()
    }

    #[test]
    fn a_section_that_is_no_table_holds_what_is_in_it() {
        let loaded = resolve("server = 5");
        let held = loaded.settings.server.keys.get().unwrap_err().to_string();
        assert_eq!(
            held,
            "/u:1: invalid type: integer `5`, expected struct Server"
        );
        assert_eq!(loaded.settings.server.port, 0);
    }

    #[test]
    fn a_list_is_held_whole() {
        for bad in ["{ tool = 1 }", "{ tool = \"b\", when = \"c\" }"] {
            let loaded = resolve(&format!("rules = [{{ tool = \"a\" }}, {bad}]"));
            assert!(loaded.settings.rules.get().is_err(), "{bad}");
            assert_eq!(loaded.problems.len(), 1);
            assert_eq!(loaded.problems[0].key, "rules");
        }
    }

    #[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
    struct Droppable {
        /// The groups by name
        groups: BTreeMap<String, Group>,
    }

    #[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
    struct Group {
        /// The rules, each held alone
        rules: Vec<MustUnderstand<Rule>>,
    }

    #[test]
    #[should_panic(expected = "`groups` is replaced whole and has a must-understand section in it")]
    fn a_section_that_a_project_file_could_drop_is_refused() {
        Tool::<Droppable>::new("demo", "1");
    }

    #[derive(Debug, Default, Serialize, Deserialize, JsonSchema)]
    struct Servers {
        /// The low end
        low: Option<u16>,
        /// The servers by name, each with its own keys
        servers: BTreeMap<String, Server>,
    }

    #[test]
    fn a_map_entry_can_have_a_section() {
        let tool = Tool::<Servers>::new("demo", "1");
        let loaded = tool
            .layers()
            .text(
                Layer::User,
                "/u",
                "servers.a = { port = 1, keys = { pin = \"1\" } }",
            )
            .text(Layer::Project, "/p", "low = 1\nservers.a.keys.pin = \"2\"")
            .resolve();
        assert_eq!(loaded.settings.low, Some(1));
        let a = &loaded.settings.servers["a"];
        assert_eq!((a.port, a.keys.get().is_err()), (1, true));
    }

    #[test]
    fn a_secret_is_in_no_line_and_no_debug_output() {
        for text in ["server.keys.pin = 1234", "server.keys.pin = \"1234\""] {
            let tool = Tool::<Nested>::new("nested", "1");
            let layers = tool.layers().text(Layer::User, "/u", text);
            let debug = format!("{layers:?}");
            let loaded = layers.resolve();
            let json = vc_settings::show_json(&loaded.entries);
            let shown = shown(&loaded, "server.keys");
            let all = format!(
                "{debug} {loaded:?} {json} {shown} {:?}",
                lines(&loaded.problems)
            );
            assert!(!all.contains("1234"), "{all}");
            assert!(shown.contains("not shown"), "{shown}");
        }
    }
}
