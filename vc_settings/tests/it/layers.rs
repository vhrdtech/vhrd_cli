//! Which layer wins, what merges, and what happens to a key or value that is wrong.

use crate::setdemo::{Agent, Demo, Log, tool};
use crate::{lines, shown};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use vc_settings::{Layer, ProblemKind, Shown, Tool};

fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
    |name| {
        let found = pairs.iter().find(|(n, _)| *n == name);
        found.map(|(_, v)| OsString::from(v))
    }
}

#[test]
fn each_layer_wins_over_the_ones_below_it() {
    let tool = tool();
    let file = |port: u16| format!("[mcp]\nport = {port}\n");
    // given from the top down: the layer decides, not the order of the calls
    let layers = |from: usize| {
        let mut layers = tool.layers();
        if from >= 5 {
            layers = layers.flag("mcp.port", "--port", Some(5));
        }
        if from >= 4 {
            layers = layers.env(env(&[("SETDEMO_MCP_PORT", "4")]));
        }
        for (n, layer, name) in [
            (3, Layer::Project, "/p/setdemo.toml"),
            (2, Layer::User, "/u/setdemo.toml"),
            (1, Layer::System, "/s/setdemo.toml"),
        ] {
            if from >= usize::from(n) {
                layers = layers.text(layer, name, &file(n));
            }
        }
        layers
    };
    let expected = [
        (8080, "default"),
        (1, "system file /s/setdemo.toml:2"),
        (2, "user file /u/setdemo.toml:2"),
        (3, "project file /p/setdemo.toml:2"),
        (4, "environment SETDEMO_MCP_PORT"),
        (5, "flag --port"),
    ];
    for (from, (port, origin)) in expected.into_iter().enumerate() {
        let loaded = layers(from).load().unwrap();
        assert_eq!(loaded.settings.mcp.port, port);
        assert_eq!(
            shown(&loaded, "mcp.port"),
            format!("mcp.port = {port}  # {origin}\n")
        );
        // the keys beside it keep their defaults
        assert_eq!(loaded.settings.mcp.hosts, ["localhost"]);
        assert_eq!(loaded.origin("mcp.hosts").unwrap().layer, Layer::Default);
    }
}

#[test]
fn sections_and_maps_merge_by_key_and_lists_are_replaced() {
    let tool = tool();
    let loaded = tool
        .layers()
        .text(
            Layer::System,
            "/s",
            "[mcp]\nhosts = [\"a\", \"b\"]\n[agents.one]\nmodel = \"m1\"\nsessions_max = 1\n[agents.two]\nmodel = \"m2\"",
        )
        .text(
            Layer::User,
            "/u",
            "mcp.hosts = [\"c\"]\nmcp.enabled = true\n[agents.one]\nsessions_max = 9\n",
        )
        .load()
        .unwrap();
    let agent = |model: &str, sessions_max| Agent {
        model: model.to_owned(),
        sessions_max,
    };
    let agents = [
        ("one".to_owned(), agent("m1", Some(9))),
        ("two".to_owned(), agent("m2", None)),
    ];
    assert_eq!(loaded.settings.agents, BTreeMap::from(agents));
    assert_eq!(loaded.settings.mcp.hosts, ["c"]);
    assert_eq!(
        shown(&loaded, "agents"),
        "agents.one.model = \"m1\"  # system file /s:4\n\
         agents.one.sessions_max = 9  # user file /u:4\n\
         agents.two.model = \"m2\"  # system file /s:7\n\
         # agents.two.sessions_max is not set\n"
    );
}

#[test]
fn a_variable_is_text_for_a_text_and_toml_for_the_rest() {
    let tool = tool();
    let loaded = tool
        .layers()
        .env(env(&[
            ("SETDEMO_LOG", "full"),
            ("SETDEMO_MCP_ENABLED", "true"),
            ("SETDEMO_MCP_HOSTS", "[\"a\", \"b\"]"),
            ("SETDEMO_MCP_CERTIFICATE", "8080"),
            ("SETDEMO_AGENTS", "{ x = { model = \"m\" } }"),
            // empty counts as not set
            ("SETDEMO_MCP_PORT", ""),
            // named by the tool, so the derived name is none
            ("SETDEMO_TOKEN", "1979-05-27"),
            ("SETDEMO_MCP_TOKEN", "unused"),
        ]))
        .load()
        .unwrap();
    let Demo {
        log, mcp, agents, ..
    } = &loaded.settings;
    assert_eq!((log, mcp.enabled, mcp.port), (&Log::Full, true, 8080));
    assert_eq!(mcp.hosts, ["a", "b"]);
    assert_eq!(mcp.certificate.as_deref(), Some("8080".as_ref()));
    assert_eq!(agents["x"].model, "m");
    let token = mcp.token.as_ref().unwrap();
    assert_eq!(token.expose(), "1979-05-27");
    assert_eq!(
        shown(&loaded, "agents.x.model"),
        "agents.x.model = \"m\"  # environment SETDEMO_AGENTS\n"
    );
}

#[cfg(unix)]
#[test]
fn a_variable_that_is_no_text_is_named() {
    use std::os::unix::ffi::OsStringExt;
    let tool = tool();
    let env = |k: &str| (k == "SETDEMO_MCP_PORT").then(|| OsString::from_vec(vec![0xff]));
    let refused = tool.layers().env(env).load().unwrap_err();
    assert_eq!(
        refused.to_string(),
        "SETDEMO_MCP_PORT: `mcp.port`: is not UTF-8"
    );
}

#[test]
fn an_unknown_key_is_one_warning_and_the_rest_applies() {
    let tool = tool();
    let layers = || {
        tool.layers().text(
            Layer::User,
            "/u",
            "[mcp]\nprot = 1\nport = 2\n[agents.x]\nmodel = \"m\"\ncolour = \"red\"",
        )
    };
    let loaded = layers().load().unwrap();
    assert_eq!(loaded.settings.mcp.port, 2);
    assert_eq!(loaded.settings.agents["x"].model, "m");
    let version = env!("CARGO_PKG_VERSION");
    let expected = [
        format!(
            "/u:2: unknown key `mcp.prot` (not known to setdemo {version}: a typo, or written for a newer one; \
             known here: enabled, port, hosts, certificate, token)"
        ),
        format!(
            "/u:6: unknown key `agents.x.colour` (not known to setdemo {version}: a typo, or written for a newer \
             one; known here: model, sessions_max)"
        ),
    ];
    assert_eq!(lines(&loaded.problems), expected);
    // check refuses the same
    assert_eq!(lines(&layers().check()), expected);
}

#[test]
fn a_bad_value_is_refused_or_falls_back_to_the_layer_below() {
    let tool = tool();
    let layers = || {
        tool.layers()
            .text(Layer::System, "/s", "mcp.port = 7\nlog = \"loud\"")
            .text(Layer::User, "/u", "[mcp]\nport = 70000\nhosts = [\"a\", 1]")
    };
    let expected = [
        "/s:2: `log`: unknown variant `loud`, expected one of `quiet`, `normal`, `full`",
        "/u:2: `mcp.port`: invalid value: integer `70000`, expected u16",
        "/u:3: `mcp.hosts.1`: invalid type: integer `1`, expected a string",
    ];
    let refused = layers().load().unwrap_err();
    assert_eq!(lines(&refused.problems), expected);

    let loaded = layers().resolve();
    assert_eq!(lines(&loaded.problems), expected);
    assert_eq!(loaded.settings.mcp.port, 7);
    assert_eq!(loaded.settings.mcp.hosts, ["localhost"]);
    assert_eq!(loaded.settings.log, Log::Normal);
    assert_eq!(
        shown(&loaded, "mcp.port"),
        "mcp.port = 7  # system file /s:1\n"
    );
}

#[test]
fn check_finds_a_bad_value_that_a_later_layer_replaces() {
    let tool = tool();
    let layers = || {
        tool.layers()
            .text(Layer::User, "/u", "mcp.port = \"x\"")
            .flag("mcp.port", "--port", Some(1))
    };
    assert_eq!(layers().load().unwrap().problems, []);
    assert_eq!(
        lines(&layers().check()),
        ["/u:1: `mcp.port`: invalid type: string \"x\", expected u16"]
    );
}

#[test]
fn a_set_flag_is_read_as_a_variable_and_may_go_into_a_map() {
    let tool = tool();
    let loaded = tool
        .layers()
        .flag_text("mcp.port", "--set", "9000")
        .flag_text("mcp.hosts", "--set", "[\"a\", \"b\"]")
        .flag_text("agents.bob.model", "--set", "m")
        // a later flag wins over an earlier one
        .flag_text("mcp.port", "--set", "9001")
        .load()
        .unwrap();
    assert_eq!(loaded.settings.mcp.port, 9001);
    assert_eq!(loaded.settings.mcp.hosts, ["a", "b"]);
    assert_eq!(loaded.settings.agents["bob"].model, "m");
    assert_eq!(
        shown(&loaded, "mcp.port"),
        "mcp.port = 9001  # flag --set\n"
    );
    assert_eq!(
        shown(&loaded, "agents.bob.model"),
        "agents.bob.model = \"m\"  # flag --set\n"
    );
}

#[test]
fn a_flag_for_no_setting_is_a_bad_value_not_a_panic() {
    let tool = tool();
    let refused = tool
        .layers()
        .flag_text("mcp.prt", "--set", "1")
        .flag("nosuch", "--nosuch", Some(1))
        .flag_text("a..b", "--set", "1")
        .flag_text("agents.bob.colour", "--set", "red")
        .load()
        .unwrap_err();
    assert_eq!(
        lines(&refused.problems),
        [
            "--set: `mcp.prt`: there is no such setting; known here: enabled, port, hosts, certificate, token",
            "--nosuch: `nosuch`: there is no such setting; known here: log, mcp, agents, approvals",
            "--set: `\"a..b\"`: is no key: unquoted keys cannot be empty, expected letters, numbers, `-`, `_`",
            "--set: `agents.bob.colour`: there is no such setting; known here: model, sessions_max",
        ]
    );
    // a must-understand section is held rather than used without what the flag meant for it
    let loaded = tool
        .layers()
        .text(Layer::User, "/u", "[approvals]\ntools = [\"read\"]")
        .flag_text("approvals.toolz", "--set", "[\"write\"]")
        .resolve();
    assert!(loaded.settings.approvals.get().is_err());
}

#[test]
fn an_entry_without_a_required_key_is_left_out_whole() {
    let tool = tool();
    let loaded = tool
        .layers()
        .text(
            Layer::User,
            "/u",
            "[agents.a]\nsessions_max = 1\n[agents.b]\nmodel = \"m\"",
        )
        .resolve();
    assert_eq!(
        lines(&loaded.problems),
        ["/u:1: `agents.a`: missing field `model`"]
    );
    assert_eq!(loaded.settings.agents.keys().collect::<Vec<_>>(), ["b"]);
}

#[test]
fn a_text_that_is_no_toml_is_refused_with_its_line() {
    let tool = tool();
    let layers = || {
        tool.layers()
            .text(Layer::User, "/u", "[mcp]\nport = = 1")
            .text(Layer::Project, "/p", "mcp.port = 3")
    };
    let refused = layers().load().unwrap_err();
    assert_eq!(refused.problems[0].kind, ProblemKind::Unreadable);
    let line = refused.to_string();
    assert!(line.starts_with("/u:2: is not TOML: "), "{line}");
    // an app starts with what it has
    assert_eq!(layers().resolve().settings.mcp.port, 3);
}

#[test]
fn a_file_full_of_bad_values_is_left_out_whole() {
    let tool = tool();
    let bad: String = (0..150)
        .map(|i| format!("[agents.a{i}]\nmodel = {i}\n"))
        .collect();
    let loaded = tool
        .layers()
        .text(Layer::Project, "/p", &bad)
        .text(Layer::User, "/u", "mcp.port = 3")
        .resolve();
    // an entry that lacks its bad value is not named a second time
    assert_eq!(loaded.problems.len(), 21);
    assert_eq!(
        loaded.problems[20].to_string(),
        "/p: has more than 20 bad values, none of it is used"
    );
    assert!(loaded.settings.agents.is_empty());
    assert_eq!(loaded.settings.mcp.port, 3);
}

/// An enum with data, which is one value: two alternatives never mix.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum Device {
    #[default]
    Any,
    Serial {
        port: String,
        speed: Option<u32>,
    },
    Net {
        host: String,
    },
}

#[derive(Default, Serialize, Deserialize, JsonSchema)]
struct Choice {
    /// The device
    device: Device,
    /// Another one
    other: Option<Device>,
    /// Whatever a plugin reads
    plugin: BTreeMap<String, serde_json::Value>,
}

#[test]
fn an_enum_with_data_is_replaced_whole() {
    let tool = Tool::<Choice>::new("choice", "1");
    let loaded = tool
        .layers()
        .text(
            Layer::User,
            "/u",
            "device = { kind = \"serial\", port = \"a\", speed = 1 }\nother = { kind = \"net\", host = \"h\", speed = 1 }\nplugin.x.y = 1",
        )
        .text(Layer::Project, "/p", "device = { kind = \"net\", host = \"h\" }")
        .load()
        .unwrap();
    let net = Device::Net {
        host: "h".to_owned(),
    };
    assert_eq!(loaded.settings.device, net);
    assert_eq!(loaded.settings.other, Some(net));
    // the key of another alternative is unknown in this one; what a plugin reads is not looked into
    let unknown: Vec<&str> = loaded.problems.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(unknown, ["other.speed"]);
    assert_eq!(
        shown(&loaded, "device"),
        "device = { kind = \"net\", host = \"h\" }  # project file /p:1\n"
    );
}

#[test]
fn text_from_a_file_cannot_write_to_the_terminal() {
    let tool = tool();
    let loaded = tool
        .layers()
        .text(
            Layer::Project,
            "/p\u{1b}[2J",
            "mcp.hosts = [\"a\\u001b[2J\\u202e\"]\n[agents.\"\\u001b]0;x\"]\nmodel = \"m\"",
        )
        .load()
        .unwrap();
    let text = shown(&loaded, "mcp.hosts") + &shown(&loaded, "agents");
    assert!(!text.contains(['\u{1b}', '\u{202e}']), "{text:?}");
    let host = loaded.entries_at("mcp.hosts").remove(0);
    assert_eq!(
        host.value,
        Shown::Value(toml::Value::Array(vec!["a\u{1b}[2J\u{202e}".into()]))
    );
}
