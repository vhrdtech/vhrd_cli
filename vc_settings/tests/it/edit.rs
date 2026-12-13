//! Changing one setting in a file: what stays as it was, what is refused, and the file on disk.

use crate::lines;
use crate::setdemo::{Agent, tool};
use vc_settings::{Layer, SaveError};

/// The problems of a refused change as they print.
fn refused(error: SaveError) -> Vec<String> {
    match error {
        SaveError::Refused(refused) | SaveError::Unreadable(refused) => lines(&refused.problems),
        other => panic!("not refused: {other}"),
    }
}

const COMMENTED: &str =
    "# my settings\nlog = \"full\"  # loud\n\n[mcp]\n# the port\nport = 1  # old\nfuture = \"x\"\n";

#[test]
fn a_change_keeps_the_comments_the_order_and_the_unknown_keys() {
    let tool = tool();
    let mut edit = tool.edit(Layer::User, "/u", COMMENTED).unwrap();
    let origin = edit.set("mcp.port", 9000).unwrap();
    assert_eq!(origin.to_string(), "user file /u:6");
    edit.set_text("log", "quiet").unwrap();
    assert_eq!(
        edit.text(),
        "# my settings\nlog = \"quiet\"  # loud\n\n[mcp]\n# the port\nport = 9000  # old\nfuture = \"x\"\n"
    );
}

#[test]
fn a_new_key_goes_into_its_section_and_a_new_section_at_the_end() {
    let tool = tool();
    let mut edit = tool.edit(Layer::User, "/u", COMMENTED).unwrap();
    edit.set_text("mcp.hosts", "[\"a\", \"b\"]").unwrap();
    edit.set_text("agents.bob.model", "m").unwrap();
    let origin = edit.set_text("approvals.tools", "[\"read\"]").unwrap();
    assert_eq!(origin.line, Some(14));
    assert_eq!(
        edit.text(),
        "# my settings\nlog = \"full\"  # loud\n\n[mcp]\n# the port\nport = 1  # old\nfuture = \"x\"\n\
         hosts = [\"a\", \"b\"]\n\n[agents.bob]\nmodel = \"m\"\n\n[approvals]\ntools = [\"read\"]\n"
    );

    // dotted keys and inline tables are kept as they are written
    let mut edit = tool
        .edit(
            Layer::User,
            "/u",
            "mcp.port = 1\nagents = { bob = { model = \"m\" } }\n",
        )
        .unwrap();
    edit.set("mcp.enabled", true).unwrap();
    edit.set("agents.bob.sessions_max", 2).unwrap();
    edit.set_text("agents.eve.model", "n").unwrap();
    assert_eq!(
        edit.text(),
        "mcp.port = 1\nmcp.enabled = true\nagents = { bob = { model = \"m\", sessions_max = 2 }, eve = { model = \"n\" } }\n"
    );
}

#[test]
fn a_section_given_whole_replaces_the_one_in_the_file_key_by_key() {
    let tool = tool();
    let text = "[agents.bob]\n# the model\nmodel = \"m\"\nsessions_max = 2\n";
    let mut edit = tool.edit(Layer::User, "/u", text).unwrap();
    let agent = Agent {
        model: "n".to_owned(),
        sessions_max: None,
    };
    edit.set("agents.bob", &agent).unwrap();
    assert_eq!(edit.text(), "[agents.bob]\n# the model\nmodel = \"n\"\n");
}

#[test]
fn a_change_that_brings_a_problem_is_refused_and_the_text_stays() {
    let tool = tool();
    let mut edit = tool.edit(Layer::User, "/u", COMMENTED).unwrap();
    let error = edit.set_text("mcp.port", "70000").unwrap_err();
    assert_eq!(
        refused(error),
        ["/u:6: `mcp.port`: invalid value: integer `70000`, expected u16"]
    );
    let error = edit.set("mcp.prt", 1).unwrap_err();
    assert_eq!(
        error.to_string(),
        "`mcp.prt`: there is no such setting; known here: enabled, port, hosts, certificate, token"
    );
    // the agent needs its model
    let error = edit.set("agents.bob.sessions_max", 2).unwrap_err();
    assert_eq!(
        refused(error),
        ["/u:9: `agents.bob`: missing field `model`"]
    );
    assert_eq!(edit.text(), COMMENTED);

    // a project file cannot set a must-understand section
    let mut edit = tool.edit(Layer::Project, "/p", "").unwrap();
    let error = edit.set_text("approvals.tools", "[\"write\"]").unwrap_err();
    assert_eq!(
        refused(error),
        [
            "/p:1: `approvals` is held, none of it is used: a project file cannot set it, it may come from somebody \
          else: move it to the user file"
        ]
    );
    assert_eq!(edit.text(), "");
}

#[test]
fn a_text_that_is_no_toml_is_not_changed() {
    let tool = tool();
    let error = tool
        .edit(Layer::User, "/u", "log = \"full\"\n[mcp\n")
        .unwrap_err();
    assert_eq!(
        refused(error),
        ["/u:2: is not TOML: unclosed table, expected `]`"]
    );
}

#[test]
fn a_text_cannot_grow_past_the_limit() {
    let tool = tool();
    let mut edit = tool.edit(Layer::User, "/u", "").unwrap();
    let long = "a".repeat(usize::try_from(vc_settings::FILE_BYTES_MAX).unwrap());
    let error = edit.set("mcp.hosts", [long]).unwrap_err();
    assert_eq!(refused(error), ["/u: would be longer than 262144 bytes"]);
}

#[test]
fn unset_takes_the_key_and_the_section_it_leaves_empty() {
    let tool = tool();
    let text = "log = \"full\"\n[mcp]\nport = 1\n# kept\n[approvals]\ntools = []\n[agents.bob]\nmodel = \"m\"\n";
    let mut edit = tool.edit(Layer::User, "/u", text).unwrap();
    assert!(edit.unset("mcp.port").unwrap());
    assert!(edit.unset("approvals.tools").unwrap());
    assert!(!edit.unset("mcp.port").unwrap());
    assert_eq!(
        edit.text(),
        "log = \"full\"\n# kept\n[approvals]\n[agents.bob]\nmodel = \"m\"\n"
    );
    // a map entry needs its model, and is the entry itself
    let error = edit.unset("agents.bob.model").unwrap_err();
    assert_eq!(
        refused(error),
        ["/u:4: `agents.bob`: missing field `model`"]
    );
    assert!(edit.unset("agents.bob").unwrap());

    // a key this version does not know can be taken out, one that is nowhere is no setting
    let mut edit = tool.edit(Layer::User, "/u", COMMENTED).unwrap();
    assert!(edit.unset("mcp.future").unwrap());
    let error = edit.unset("mcp.past").unwrap_err();
    assert!(matches!(error, SaveError::NoSetting { .. }), "{error}");
}

#[cfg(unix)]
mod file {
    use super::*;
    use std::fs;
    use vc_test::Scratch;

    #[test]
    fn save_makes_the_file_and_its_directory() {
        let dir = Scratch::new("edit-new");
        let path = dir.0.join("home/.config/setdemo/setdemo.toml");
        let tool = tool();
        let mut edit = tool.edit_file(Layer::User, &path).unwrap();
        edit.set("mcp.port", 9000).unwrap();
        edit.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "[mcp]\nport = 9000\n");
        // a second change after the save
        edit.set("mcp.enabled", true).unwrap();
        edit.save().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[mcp]\nport = 9000\nenabled = true\n"
        );
        let names: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["setdemo.toml"]);
    }

    #[test]
    fn save_refuses_a_file_that_changed_since_it_was_read() {
        let dir = Scratch::new("edit-changed");
        let path = dir.0.join("setdemo.toml");
        fs::write(&path, "log = \"full\"\n").unwrap();
        let tool = tool();
        let mut edit = tool.edit_file(Layer::User, &path).unwrap();
        edit.set("mcp.port", 9000).unwrap();
        fs::write(&path, "log = \"quiet\"\n").unwrap();
        let error = edit.save().unwrap_err();
        assert!(matches!(error, SaveError::Changed { .. }), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "log = \"quiet\"\n");
    }

    #[test]
    fn save_keeps_a_link_and_the_permissions() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let dir = Scratch::new("edit-link");
        let target = dir.0.join("dotfiles/setdemo.toml");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, "log = \"full\"\n").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.0.join("setdemo.toml");
        symlink(&target, &link).unwrap();

        let tool = tool();
        let mut edit = tool.edit_file(Layer::User, &link).unwrap();
        edit.set("mcp.port", 9000).unwrap();
        edit.save().unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_to_string(&target).unwrap(),
            "log = \"full\"\n\n[mcp]\nport = 9000\n"
        );
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}
