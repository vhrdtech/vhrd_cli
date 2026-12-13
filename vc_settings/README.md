# vc_settings

Settings in layers for CLIs and apps: built-in defaults, files, environment variables and flags merged into one struct, with the origin of every value.

A serde struct with doc comments and a `Default` is the whole declaration. `vc_settings` reads its JSON Schema to merge the layers, find unknown keys and name the places:

```text
$ setdemo config show --origin
log = "full"  # system file /etc/setdemo/setdemo.toml:1
mcp.enabled = true  # flag --enable
mcp.port = 2  # environment SETDEMO_MCP_PORT
mcp.hosts = ["p"]  # project file /work/project/setdemo.toml:3
```

| Layer, the later wins | Where |
|---|---|
| default | the struct's `Default` |
| system file | `/etc/TOOL/TOOL.toml`, on Windows `%PROGRAMDATA%\TOOL\TOOL.toml` |
| user file | `~/.config/TOOL/TOOL.toml` or under `$XDG_CONFIG_HOME`, on Windows `%APPDATA%\TOOL\TOOL.toml` |
| project file | the nearest `TOOL.toml` in the current directory or above it, or the one `--config` names |
| environment | `TOOL_SECTION_KEY`, or the name given with `Tool::env`; an empty variable counts as not set |
| flag | what the CLI passes to `Layers::flag` |

- **Merging:** sections and maps merge key by key. A list, or an enum with data, is replaced whole.
- **Unknown keys** are skipped with one warning each. `Layers::check`, for `TOOL check`, finds them in every layer, and the bad values that a later layer hides.
- **Bad values:** `Layers::load` refuses them, for a CLI that exits 78. `Layers::resolve` leaves them out and names them, for an app that has to start.
- **`MustUnderstand<T>`** is a section for rights, approvals or secrets: used whole or held whole, and the code has to handle both. An unknown key, a bad value or an unreadable system or user file holds it. So does a project file that sets it.
- **`Secret<T>`** is a value that no output shows.
- **A settings page** reads `Tool::schema`: types, limits, choices, doc lines and defaults.
- **Changing a setting:** `Tool::edit_file` opens the file of one layer, `Edit::set`, `set_text` and `unset` change one key, and `Edit::save` writes it back. Comments, order and unknown keys stay. A change that brings a bad value or an unknown key is refused, and so is a save over a file that changed since it was read.
- **`--set KEY=VALUE`** goes to `Layers::flag_text`, which reads the text as a variable's. A flag for no setting is a bad value.

The crate prints nothing and knows neither clap nor a GUI. On wasm32, where there are no files, `Layers::text` takes the stored text and `Tool::edit` changes it. A file may have 256 KiB.

The crate docs have a `main` to start from, and [examples/setdemo.rs](examples/setdemo.rs) is a whole CLI. The rules are in the [CLI UX guide, section 10](../docs/ux-guide.md#10-configuration-and-environment). Its items in [FEATURES.md](../FEATURES.md): `CFG-1`, `CFG-2`.
