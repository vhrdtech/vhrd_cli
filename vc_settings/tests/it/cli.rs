//! `setdemo` as a person runs it: real files, variables and flags, and what it prints.

use std::path::{Path, PathBuf};
use vc_settings::{Files, Layer};
use vc_test::{Scratch, clean, example};

struct Run {
    out: String,
    err: String,
    code: Option<i32>,
}

/// Runs `setdemo ARGS` in `cwd` under the scratch directory.
fn run(dir: &Scratch, cwd: &str, env: &[(&str, &str)], args: &[&str]) -> Run {
    let mut command = clean(&example("setdemo"), dir);
    command.current_dir(dir.0.join(cwd));
    command.envs(env.iter().copied());
    let output = command.args(args).output().unwrap();
    let dir = dir.0.canonicalize().unwrap();
    let text = |bytes: &[u8]| {
        let text = String::from_utf8_lossy(bytes);
        text.replace(&*dir.to_string_lossy(), "DIR")
    };
    Run {
        out: text(&output.stdout),
        err: text(&output.stderr),
        code: output.status.code(),
    }
}

fn write(dir: &Scratch, path: &str, text: &str) -> PathBuf {
    let path = dir.0.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path
}

const USER_FILE: &str = "home/.config/setdemo/setdemo.toml";

#[test]
fn config_show_origin_names_the_place_of_every_value() {
    let dir = Scratch::new("settings-origin");
    write(
        &dir,
        USER_FILE,
        "log = \"full\"\n[mcp]\nport = 1\nhosts = [\"u\"]\ntoken = \"hunter2\"\n",
    );
    // found from a directory below it
    write(
        &dir,
        "project/setdemo.toml",
        "# the project\n[mcp]\nhosts = [\"p\"]\n",
    );
    std::fs::create_dir_all(dir.0.join("project/src/deep")).unwrap();
    let env = [("SETDEMO_MCP_PORT", "2")];
    let args = ["config", "show", "--origin", "--enable"];
    let r = run(&dir, "project/src/deep", &env, &args);
    assert_eq!((r.err.as_str(), r.code), ("", Some(0)));
    assert_eq!(
        r.out,
        "log = \"full\"  # user file DIR/home/.config/setdemo/setdemo.toml:1\n\
         mcp.enabled = true  # flag --enable\n\
         mcp.port = 2  # environment SETDEMO_MCP_PORT\n\
         mcp.hosts = [\"p\"]  # project file DIR/project/setdemo.toml:3\n\
         # mcp.certificate is not set\n\
         # mcp.token is set, not shown: user file DIR/home/.config/setdemo/setdemo.toml:5\n\
         agents = {}  # default\n\
         approvals.tools = []  # default\n\
         approvals.never = []  # default\n"
    );

    let args = ["config", "show", "mcp.port", "--port", "3"];
    let r = run(&dir, "project", &env, &args);
    assert_eq!(r.out, "mcp.port = 3\n");

    let r = run(
        &dir,
        "project",
        &env,
        &["config", "show", "mcp.port", "--json"],
    );
    let json: serde_json::Value = r.out.parse().unwrap();
    let origin =
        serde_json::json!({ "layer": "environment", "source": "SETDEMO_MCP_PORT", "line": null });
    assert_eq!(
        json["mcp.port"],
        serde_json::json!({ "value": 2, "origin": origin })
    );
}

#[test]
fn a_run_goes_on_with_one_warning_and_check_refuses() {
    let dir = Scratch::new("settings-check");
    let r = run(&dir, "home", &[], &["check"]);
    assert_eq!(
        (r.out.as_str(), r.code),
        ("the settings are fine\n", Some(0))
    );

    write(&dir, USER_FILE, "colour = 1\nmcp.port = 5\n");
    let r = run(&dir, "home", &[], &["run"]);
    assert_eq!(
        (r.out.as_str(), r.code),
        ("server off, port 5\nallowed: \n", Some(0))
    );
    assert_eq!(r.err.lines().count(), 1, "{}", r.err);
    assert!(
        r.err.contains("setdemo.toml:1: unknown key `colour`"),
        "{}",
        r.err
    );

    let r = run(&dir, "home", &[], &["check"]);
    assert_eq!((r.out.as_str(), r.code), ("", Some(78)));
    assert!(
        r.err.contains("setdemo.toml:1: unknown key `colour`"),
        "{}",
        r.err
    );
}

#[test]
fn a_bad_value_or_file_stops_a_run_with_78() {
    let dir = Scratch::new("settings-bad");
    let r = run(&dir, "home", &[("SETDEMO_MCP_PORT", "many")], &["run"]);
    assert_eq!((r.out.as_str(), r.code), ("", Some(78)));
    assert!(
        r.err.contains("SETDEMO_MCP_PORT: `mcp.port`: invalid type"),
        "{}",
        r.err
    );

    let r = run(&dir, "home", &[], &["run", "--config", "none.toml"]);
    assert_eq!(r.code, Some(78));
    assert!(r.err.contains("none.toml: cannot be read"), "{}", r.err);

    let long = "#".repeat(usize::try_from(vc_settings::FILE_BYTES_MAX).unwrap() + 1);
    write(&dir, USER_FILE, &long);
    let r = run(&dir, "home", &[], &["run"]);
    assert_eq!(r.code, Some(78));
    assert!(r.err.contains("longer than 262144 bytes"), "{}", r.err);
}

#[test]
fn a_named_file_takes_the_place_of_the_project_file() {
    let dir = Scratch::new("settings-named");
    write(
        &dir,
        "project/setdemo.toml",
        "mcp.port = 1\nmcp.enabled = true",
    );
    write(&dir, "other.toml", "mcp.port = 2");
    let r = run(&dir, "project", &[], &["run", "--config", "../other.toml"]);
    assert!(r.out.starts_with("server off, port 2\n"), "{}", r.out);
}

#[test]
fn a_project_cannot_grant_itself_an_approval() {
    let dir = Scratch::new("settings-grant");
    write(&dir, USER_FILE, "approvals.tools = [\"read\"]");
    write(&dir, "project/setdemo.toml", "approvals.tools = [\"rm\"]");
    let r = run(&dir, "project", &[], &["run"]);
    assert!(
        r.out
            .ends_with("allowed: nothing, the approvals are held\n"),
        "{}",
        r.out
    );
    assert!(r.err.contains("move it to the user file"), "{}", r.err);
    let r = run(&dir, "home", &[], &["run"]);
    assert!(r.out.ends_with("allowed: read\n"), "{}", r.out);
}

#[test]
fn the_files_are_where_the_guide_says() {
    let dir = Scratch::new("settings-locate");
    let user = write(&dir, USER_FILE, "");
    let home = dir.home().into_os_string();
    let env = |k: &str| (k == "HOME").then(|| home.clone());
    // the user's own file is no project file, also in its own directory
    let files = Files::locate("setdemo", env, user.parent());
    assert_eq!(
        files.system.as_deref(),
        Some(Path::new("/etc/setdemo/setdemo.toml"))
    );
    assert_eq!(files.user, Some(user));
    assert_eq!(files.project, None);
    // a relative XDG_CONFIG_HOME is ignored, as the XDG specification says
    let env = |k: &str| match k {
        "HOME" => Some(home.clone()),
        "XDG_CONFIG_HOME" => Some("relative".into()),
        _ => None,
    };
    assert_eq!(Files::locate("setdemo", env, None).user, files.user);
}

#[test]
fn the_system_file_is_read_below_the_user_file() {
    let dir = Scratch::new("settings-system");
    let files = Files {
        system: Some(write(
            &dir,
            "etc/setdemo.toml",
            "mcp.port = 1\nlog = \"quiet\"",
        )),
        user: Some(write(&dir, USER_FILE, "mcp.port = 2")),
        ..Files::default()
    };
    let tool = crate::setdemo::tool();
    let loaded = tool.layers().files(&files).load().unwrap();
    assert_eq!(loaded.settings.mcp.port, 2);
    let log = loaded.origin("log").unwrap();
    assert_eq!((log.layer, log.line), (Layer::System, Some(2)));
    assert_eq!(log.file(), files.system);
}

#[test]
fn config_set_changes_the_user_file_and_says_what_wins() {
    let dir = Scratch::new("settings-set");
    let user = write(&dir, USER_FILE, "# mine\n[mcp]\nport = 1  # old\n");
    std::fs::create_dir_all(dir.0.join("project")).unwrap();
    let r = run(&dir, "project", &[], &["config", "set", "mcp.port", "9000"]);
    assert_eq!((r.err.as_str(), r.code), ("", Some(0)));
    assert_eq!(
        r.out,
        "mcp.port = 9000  # user file DIR/home/.config/setdemo/setdemo.toml:3\n"
    );
    assert_eq!(
        std::fs::read_to_string(&user).unwrap(),
        "# mine\n[mcp]\nport = 9000  # old\n"
    );

    let env = [("SETDEMO_MCP_PORT", "2")];
    let r = run(
        &dir,
        "project",
        &env,
        &["config", "set", "mcp.port", "9001"],
    );
    assert_eq!(r.out, "mcp.port = 2  # environment SETDEMO_MCP_PORT\n");
    assert_eq!(
        r.err,
        "setdemo: `mcp.port` comes from the environment SETDEMO_MCP_PORT, which wins over the user file\n"
    );

    // a wrong key or value is a usage error, and the file stays
    let r = run(&dir, "project", &[], &["config", "set", "mcp.port", "x"]);
    assert_eq!(
        (r.err.as_str(), r.code),
        (
            "setdemo: DIR/home/.config/setdemo/setdemo.toml:3: `mcp.port`: invalid type: string \"x\", expected u16\n",
            Some(2)
        )
    );
    let r = run(&dir, "project", &[], &["config", "set", "mcp.prt", "1"]);
    assert_eq!(
        (r.err.as_str(), r.code),
        (
            "setdemo: `mcp.prt`: there is no such setting; known here: enabled, port, hosts, certificate, token\n",
            Some(2)
        )
    );
    assert_eq!(
        std::fs::read_to_string(&user).unwrap(),
        "# mine\n[mcp]\nport = 9001  # old\n"
    );
}

#[test]
fn config_set_makes_a_project_file_and_unset_takes_a_key_out() {
    let dir = Scratch::new("settings-unset");
    std::fs::create_dir_all(dir.0.join("project")).unwrap();
    let args = ["config", "set", "mcp.hosts", "[\"p\"]", "--file", "project"];
    let r = run(&dir, "project", &[], &args);
    assert_eq!(
        r.out,
        "mcp.hosts = [\"p\"]  # project file DIR/project/setdemo.toml:2\n"
    );
    let project = dir.0.join("project/setdemo.toml");
    assert_eq!(
        std::fs::read_to_string(&project).unwrap(),
        "[mcp]\nhosts = [\"p\"]\n"
    );

    // a project file cannot set approvals
    let args = [
        "config",
        "set",
        "approvals.tools",
        "[\"w\"]",
        "--file",
        "project",
    ];
    let r = run(&dir, "project", &[], &args);
    assert_eq!(r.code, Some(2));
    assert!(
        r.err
            .starts_with("setdemo: DIR/project/setdemo.toml:4: `approvals` is held"),
        "{}",
        r.err
    );

    let r = run(
        &dir,
        "project",
        &[],
        &["config", "unset", "mcp.hosts", "--file", "project"],
    );
    assert_eq!((r.err.as_str(), r.code), ("", Some(0)));
    assert_eq!(r.out, "mcp.hosts = [\"localhost\"]  # default\n");
    assert_eq!(std::fs::read_to_string(&project).unwrap(), "");
    let r = run(
        &dir,
        "project",
        &[],
        &["config", "unset", "mcp.hosts", "--file", "project"],
    );
    assert_eq!(
        r.err,
        "setdemo: `mcp.hosts` was not set in DIR/project/setdemo.toml\n"
    );
}
