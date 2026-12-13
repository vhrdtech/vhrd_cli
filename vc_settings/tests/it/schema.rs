//! What a settings page reads, and what a settings type has to be.

use crate::setdemo::tool;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use vc_settings::{Key, Layer, Tool};

#[test]
fn the_schema_has_the_default_the_doc_and_the_marks() {
    let tool = tool();
    let schema = tool.schema();
    let mcp = &schema["properties"]["mcp"];
    assert_eq!(
        mcp["properties"]["port"],
        json!({
            "description": "The port it listens on",
            "type": "integer",
            "format": "uint16",
            "minimum": 0,
            "maximum": 65535,
            "default": 8080,
        })
    );
    assert_eq!(mcp["properties"]["token"]["default"], json!(null));
    assert_eq!(schema["properties"]["approvals"]["x-must-understand"], true);
    // a file sets only what it changes, but an agent has to have a model
    assert_eq!(
        (&schema["required"], &mcp["required"]),
        (&json!(null), &json!(null))
    );
    let agent = &schema["properties"]["agents"]["additionalProperties"];
    assert_eq!(agent["required"], json!(["model"]));
}

#[test]
fn the_keys_are_in_the_order_of_the_struct() {
    let keys = tool().keys();
    let names: Vec<&str> = keys.iter().map(|k| k.key.as_str()).collect();
    assert_eq!(
        names,
        [
            "log",
            "mcp.enabled",
            "mcp.port",
            "mcp.hosts",
            "mcp.certificate",
            "mcp.token",
            "agents",
            "approvals.tools",
            "approvals.never",
        ]
    );
    assert_eq!(
        keys[0],
        Key {
            key: "log".to_owned(),
            doc: "How much is logged".to_owned(),
            default: Some("\"normal\"".to_owned()),
            choices: ["quiet", "normal", "full"].map(str::to_owned).to_vec(),
            env: "SETDEMO_LOG".to_owned(),
        }
    );
    assert_eq!(keys[5].env, "SETDEMO_TOKEN");
    assert_eq!(keys[5].default, None);
}

#[derive(Default, Serialize, Deserialize, JsonSchema)]
struct Undocumented {
    port: u16,
}

#[test]
#[should_panic(expected = "the setting `port` has no doc comment")]
fn a_setting_without_a_doc_comment_is_refused() {
    Tool::<Undocumented>::new("demo", "1");
}

#[derive(Default, Serialize, Deserialize, JsonSchema)]
struct Clash {
    /// One
    a_b: u16,
    /// A section
    a: Inner,
}

#[derive(Default, Serialize, Deserialize, JsonSchema)]
struct Inner {
    /// Two
    b: u16,
}

#[test]
#[should_panic(expected = "`a.b` and `a_b` both read DEMO_A_B: name one with Tool::env")]
fn two_settings_with_one_variable_are_refused() {
    Tool::<Clash>::new("demo", "1").layers();
}

#[test]
fn a_clash_is_solved_by_naming_a_variable() {
    let tool = Tool::<Clash>::new("demo", "1").env("a.b", "DEMO_INNER_B");
    let env = |k: &str| (k == "DEMO_INNER_B").then(|| "2".into());
    assert_eq!(tool.layers().env(env).load().unwrap().settings.a.b, 2);
}

#[test]
fn a_flag_for_no_setting_is_refused_also_when_it_is_not_given() {
    // a key mistyped in the code stops every load, so that any test finds it
    let tool = tool();
    let refused = tool
        .layers()
        .flag("mcp.prot", "--port", None::<u16>)
        .load()
        .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "--port: `mcp.prot`: there is no such setting; known here: enabled, port, hosts, certificate, token"
    );
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
struct Tree {
    /// The folders by name, each with folders of its own
    folders: BTreeMap<String, Folder>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
struct Folder {
    /// Whether it is shown open
    #[serde(default)]
    open: bool,
    /// The folders in it
    #[serde(default)]
    folders: BTreeMap<String, Self>,
}

#[test]
fn a_type_that_holds_itself_merges_and_has_its_keys_checked() {
    let tool = Tool::<Tree>::new("demo", "1");
    let loaded = tool
        .layers()
        .text(
            Layer::User,
            "/u",
            "folders.a.folders.b = { open = true, colour = 1 }",
        )
        .text(Layer::Project, "/p", "folders.a.folders.c.open = true")
        .load()
        .unwrap();
    let a = &loaded.settings.folders["a"];
    assert_eq!(a.folders.keys().collect::<Vec<_>>(), ["b", "c"]);
    assert!(a.folders["b"].open && a.folders["c"].open);
    let unknown: Vec<&str> = loaded.problems.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(unknown, ["folders.a.folders.b.colour"]);
}
