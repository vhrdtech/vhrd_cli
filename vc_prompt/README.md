# vc_prompt

What a CLI asks a person for, at the points where only a person can go on:

```text
╭─ Your turn: the key's password ─────────────────────────────────────────╮
│ The key signs the release. Its password opens it once.                  │
│                                                                         │
│ Release  1.2.3                                                          │
│ File     tool-1.2.3.bin                                                 │
╰─────────────────────────────────────────────────────────────────────────╯
❯ Key password: *************
```

- `Frame`: a yellow box that says what is asked and why, wrapped to the terminal.
- `Person::password`: a `*` per typed character, backspace works, Ctrl-C leaves the terminal in order. The password is wiped from memory when it is dropped.
- `password`: asks again after a wrong one, three times at most.
- `confirm`: a yes or no question; only `y` and `yes` are a yes.
- `Terminal` reads from the terminal the program was started at, never from stdin: a pipe may carry data there, and `yes |` answers nothing. `Terminal::new` refuses without a terminal. `Script` stands in for the person in tests.

Everything goes to stderr and stays in the scrollback. Colour follows `vc_ui`. The rules are in the CLI UX guide, [docs/ux-guide.md](../docs/ux-guide.md) section 9.
