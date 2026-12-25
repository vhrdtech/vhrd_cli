# vc_steps

The steps of a long run: a spinner with the elapsed time while a step works. Then one line with a mark, the result and the duration. The lines stay in the scrollback.

```text
✔ Read the key from the database (0.4 s)
⠹ Uploading the files 4s
⠹ Downloading app.tar.gz  ━━━━━━──────────────  23.4 MB of 72.8 MB, 350 KB/s, 2 min 21 s left
⠹ Downloading app.zip  ━━──────────────────  7.6 MB of 72.9 MB, no data for 20 s
```

- `Step::start` shows a spinner; `Step::start_with_output` leaves the terminal to a program that prints itself, such as a build.
- `done` and `failed` end a step. A step dropped by `?` leaves a failed line.
- `Bar::start` is a step with an amount: a bar, the bytes done of the total, the speed and the time left. After 10 s without a new byte it says how long nothing has come. `Bars` holds several at once, one line each.
- `Bytes` and `duration` write an amount of data and a time as people do.
- Without a terminal there is no spinner and no bar: one line per step, for logs and agents. A bar's step also says how far it is once a minute. Colour follows `vc_ui`.

The rules are in the CLI UX guide, [docs/ux-guide.md](../docs/ux-guide.md) section 8. Tables and the deploy summary are planned (STEPS-1).
