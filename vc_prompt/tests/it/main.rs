//! Drives the example `promptdemo`, in a pipe and at a real terminal.

use std::process::Stdio;

use vc_test::{Scratch, clean, example};

#[test]
fn a_redirected_stderr_is_refused() {
    let dir = Scratch::new("prompt-pipe");
    let out = clean(&example("promptdemo"), &dir)
        .stdin(Stdio::null())
        .output()
        .expect("promptdemo runs");
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "Error: NoTerminal\n",
        "nothing is asked"
    );
}

#[cfg(unix)]
mod terminal {
    use std::path::Path;

    use vc_test::{Pty, Scratch, example, which};

    /// `promptdemo` under a shell that then says how it ended and how the terminal is set.
    fn start(dir: &Scratch, env: &[(&str, &str)]) -> Pty {
        start_as(dir, "\"$0\"", env)
    }

    /// As [`start`], with `command` as the shell line that runs `promptdemo`, which is its `$0`.
    fn start_as(dir: &Scratch, command: &str, env: &[(&str, &str)]) -> Pty {
        let script = format!("{command}; echo \"code $?\"; stty -a; echo end");
        let demo = example("promptdemo");
        let demo = demo.to_str().expect("a UTF-8 path");
        Pty::start(dir, Path::new("/bin/sh"), &["-c", &script, demo], env)
    }

    /// Whether `stty -a` in `text` says that typed characters are shown.
    fn echoes(text: &str) -> bool {
        text.split_whitespace().any(|word| word == "echo")
    }

    #[test]
    fn a_password_shows_as_stars() {
        let dir = Scratch::new("prompt-stars");
        let mut terminal = start(&dir, &[]);
        let mut seen = terminal.wait("Key password: ");
        assert!(seen.contains("\x1b[33m│\x1b[0m Release  1.2.3"), "{seen}");
        terminal.wait_echo_off();
        terminal.send("wrong");
        assert_eq!(terminal.wait("*****"), "*****");
        terminal.send("\r");
        seen += &terminal.wait("Try again, 2 tries left.");
        seen += &terminal.wait("Key password: ");
        terminal.wait_echo_off();
        // the last two are taken back
        terminal.send("correct horseXY");
        let stars = "*".repeat("correct horseXY".len());
        assert_eq!(terminal.wait(&stars), stars);
        terminal.send("\x7f\x7f\r");
        seen += &terminal.wait("Publish 1.2.3? [y/N] ");
        terminal.send("\r");
        seen += &terminal.wait("not published");
        let end = terminal.wait("end\r\n");
        assert!(end.contains("code 0"), "{end}");
        assert!(echoes(&end), "{end}");
        for password in ["wrong", "correct", "horse"] {
            assert!(!seen.contains(password), "{seen}");
        }
    }

    /// Runs `promptdemo` with `yes` lines on stdin and answers its question with `typed`.
    fn piped(name: &str, typed: &str) -> String {
        let dir = Scratch::new(name);
        let mut terminal = start_as(&dir, "printf 'y\\ny\\ny\\n' | \"$0\"", &[]);
        terminal.wait("Key password: ");
        terminal.wait_echo_off();
        terminal.send("correct horse\r");
        terminal.wait("Publish 1.2.3? [y/N] ");
        terminal.send(typed);
        terminal.wait("end\r\n")
    }

    #[test]
    fn a_pipe_on_stdin_leaves_the_asking_to_the_terminal() {
        let end = piped("prompt-piped", "yes\r");
        assert!(end.contains("\npublished"), "{end}");
        assert!(end.contains("code 0"), "{end}");
    }

    #[test]
    fn a_yes_in_the_pipe_answers_nothing() {
        let end = piped("prompt-piped-yes", "\r");
        assert!(end.contains("not published"), "{end}");
        assert!(end.contains("code 0"), "{end}");
    }

    #[test]
    fn without_a_controlling_terminal_nothing_is_asked() {
        if which("setsid").is_none() {
            eprintln!("skipped: setsid missing");
            return;
        }
        // stdin and stderr are still the pty, only the session has no terminal of its own
        let dir = Scratch::new("prompt-setsid");
        let mut terminal = start_as(&dir, "setsid -w \"$0\"", &[]);
        let end = terminal.wait("end\r\n");
        assert!(end.contains("Error: NoTerminal"), "{end}");
        assert!(end.contains("code 1"), "{end}");
        assert!(!end.contains("Key password"), "{end}");
    }

    #[test]
    fn ctrl_c_at_a_password_ends_it_with_the_echo_back_on() {
        let dir = Scratch::new("prompt-ctrl-c");
        let mut terminal = start(&dir, &[]);
        terminal.wait("Key password: ");
        terminal.wait_echo_off();
        terminal.send("abc");
        terminal.wait("***");
        terminal.send("\x03");
        let end = terminal.wait("end\r\n");
        assert!(end.contains("code 130"), "{end}");
        assert!(echoes(&end), "{end}");
    }

    #[test]
    fn no_color_leaves_the_frame_plain() {
        let dir = Scratch::new("prompt-plain");
        let mut terminal = start(&dir, &[("NO_COLOR", "1")]);
        let seen = terminal.wait("Key password: ");
        assert!(seen.contains("│ Release  1.2.3"), "{seen}");
        assert!(!seen.contains('\x1b'), "{seen}");
    }
}
