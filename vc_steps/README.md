# vc_steps

The steps of a long run: a spinner with the elapsed time while a step works. Then one line with a mark, the result and the duration. The lines stay in the scrollback.

```text
✔ Read the key from the database (0.4 s)
⠹ Uploading the files 4s
```

- `Step::start` shows a spinner; `Step::start_with_output` leaves the terminal to a program that prints itself, such as a build.
- `done` and `failed` end a step. A step dropped by `?` leaves a failed line.
- Without a terminal there is no spinner: one line per step, for logs and agents. Colour follows `vc_ui`.

The rules are in the CLI UX guide, [docs/ux-guide.md](../docs/ux-guide.md) section 8. Tables and the deploy summary are planned (STEPS-1).
