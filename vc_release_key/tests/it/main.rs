//! Reads and opens a throw-away key through the example `fake_keepassxc`, with a scripted person and at a real
//! terminal.

use std::path::PathBuf;

use vc_prompt::{Script, Zeroizing};
use vc_release_key::{Attachment, KeyError, KeyText};
use vc_test::{Scratch, example};

/// Made for these tests, and cheap to open: 1 MiB of memory in place of 1 GiB.
const KEY: &str = include_str!("throwaway.key");
const KEY_PASSWORD: &str = "key password";
const DATABASE_PASSWORD: &str = "database password";
const ENTRY: &str = "Demo signing key";
const NAME: &str = "demo.key";

/// The database that `fake_keepassxc` reads.
fn database(dir: &Scratch, key: &str) -> PathBuf {
    let path = dir.0.join("keys.kdbx");
    let text = format!("{DATABASE_PASSWORD}\n{ENTRY}\n{NAME}\n{key}");
    std::fs::write(&path, text).expect("scratch file");
    path
}

fn attachment(dir: &Scratch) -> Attachment {
    Attachment::new(database(dir, KEY), ENTRY, NAME).with_program(example("fake_keepassxc"))
}

/// The whole error, as a tool prints it, with the scratch directory left out.
fn text_of(e: &KeyError, dir: &Scratch) -> String {
    let line = vc_ui::error_line("tool", e, vc_ui::Paint::OFF);
    line.replace(dir.0.to_str().expect("a UTF-8 path"), "DIR")
}

#[test]
fn the_right_passwords_open_the_key() {
    let dir = Scratch::new("key-opens");
    let attachment = attachment(&dir);
    attachment.check().expect("program and database are there");
    let mut person = Script::new(["wrong", DATABASE_PASSWORD, "wrong", KEY_PASSWORD]);
    let text = attachment
        .ask(&mut person, "Database password")
        .expect("read");
    assert_eq!(text.as_str(), KEY);
    text.ask_open(&mut person, "Key password").expect("opened");
    let expected = [
        "Database password",
        "  Try again, 2 tries left.",
        "Database password",
        "Key password",
        "  Try again, 2 tries left.",
        "Key password",
    ];
    assert_eq!(person.seen, expected);
}

#[test]
fn three_wrong_passwords_end_it() {
    let dir = Scratch::new("key-wrong");
    let mut person = Script::new(["secret-1", "secret-2", "secret-3", DATABASE_PASSWORD]);
    let e = attachment(&dir)
        .ask(&mut person, "Database password")
        .expect_err("all wrong");
    assert_eq!(text_of(&e, &dir), "tool: Database password: wrong 3 times");
    assert_eq!(person.typed.len(), 1);

    let text = KeyText::from_reader(KEY.as_bytes(), "a pipe").expect("a key file");
    let mut person = Script::new(["secret-1", "secret-2", "secret-3"]);
    let e = text
        .ask_open(&mut person, "Key password")
        .expect_err("all wrong");
    assert_eq!(text_of(&e, &dir), "tool: Key password: wrong 3 times");
}

#[test]
fn what_is_missing_is_named() {
    let dir = Scratch::new("key-missing");
    let fake = example("fake_keepassxc");
    let path = database(&dir, KEY);
    let read = |a: Attachment| {
        let e = a.read(DATABASE_PASSWORD).expect_err("something is missing");
        text_of(&e, &dir)
    };
    assert_eq!(
        read(Attachment::new(&path, "Other", NAME).with_program(&fake)),
        "tool: the database DIR/keys.kdbx has no entry \"Other\": add it, with the key file attached"
    );
    assert_eq!(
        read(Attachment::new(&path, ENTRY, "other.key").with_program(&fake)),
        "tool: the entry \"Demo signing key\" in DIR/keys.kdbx has no attachment \"other.key\": attach the key file under this name"
    );
    assert_eq!(
        read(Attachment::new(dir.0.join("some-file.txt"), ENTRY, NAME).with_program(&fake)),
        "tool: keepassxc-cli could not read DIR/some-file.txt: Error while reading the database: Failed to read database file."
    );
    let no_program = attachment(&dir).with_program(dir.0.join("bin/keepassxc-cli"));
    for e in [
        no_program.check().expect_err("no program"),
        no_program.read(DATABASE_PASSWORD).expect_err("no program"),
    ] {
        assert!(matches!(e, KeyError::Program { .. }));
        let text = text_of(&e, &dir);
        let expected =
            "tool: DIR/bin/keepassxc-cli is not installed: it comes with KeePassXC, install that: ";
        assert!(text.starts_with(expected), "{text}");
    }
    let e = Attachment::new(dir.0.join("none.kdbx"), ENTRY, NAME)
        .check()
        .expect_err("no database");
    assert_eq!(
        text_of(&e, &dir),
        "tool: there is no KeePassXC database DIR/none.kdbx"
    );
}

#[test]
fn a_damaged_or_open_key_is_no_wrong_password() {
    let open = |text: &str| {
        let text = KeyText::from_reader(text.as_bytes(), "a pipe").expect("text");
        text.open(Zeroizing::new(KEY_PASSWORD.to_owned()))
    };
    assert!(matches!(open("no key"), Err(KeyError::Open { .. })));
    assert!(matches!(open(&KEY[..200]), Err(KeyError::Open { .. })));

    let pair = minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519);
    let pair = pair.expect("a key pair");
    let unencrypted = pair.sk.to_box(None).expect("a key box").into_string();
    let e = open(&unencrypted).expect_err("not encrypted");
    let dir = Scratch::new("key-unencrypted");
    assert_eq!(
        text_of(&e, &dir),
        "tool: the key from a pipe does not open: Key is not encrypted"
    );
}

/// What a person sees from the first frame to the open key, without either password in it.
#[cfg(unix)]
#[test]
fn the_passwords_are_typed_at_a_terminal() {
    let dir = Scratch::new("key-pty").with_bin("keepassxc-cli", &example("fake_keepassxc"));
    let path = database(&dir, KEY);
    let path = path.to_str().expect("a UTF-8 path");
    let mut terminal = vc_test::Pty::start(&dir, &example("keydemo"), &[path], &[]);
    let mut seen = terminal.wait("Database password: ");
    terminal.wait_echo_off();
    terminal.send("not this\r");
    seen += &terminal.wait("Wrong password for the KeePassXC database (");
    seen += &terminal.wait("Database password: ");
    terminal.wait_echo_off();
    terminal.send(&format!("{DATABASE_PASSWORD}\r"));
    seen += &terminal.wait(&"*".repeat(DATABASE_PASSWORD.len()));
    seen += &terminal.wait("Read the key from the KeePassXC database (");
    seen += &terminal.wait("Key password: ");
    terminal.wait_echo_off();
    terminal.send(&format!("{KEY_PASSWORD}\r"));
    seen += &terminal.wait("Opened the key (");
    seen += &terminal.wait("public key ");
    for password in ["not this", DATABASE_PASSWORD, KEY_PASSWORD] {
        assert!(!seen.contains(password), "{seen}");
    }
}
