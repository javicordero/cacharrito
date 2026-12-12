# Configuration

**Status:** the schema is **implemented in `mandao-config`** (M8): parsing, merging,
validation, themes, keybindings, XDG paths, saving and a hot-reload watcher exist and are
tested. The Settings UI (M9) and the CLI flags (`--check-config`, `--init-config`,
`--show-config`) are still pending. Items that remain design are marked *planned*. The document
reflects ADR 02 and `docs/research/12-ux-config-design.md`, with limits reconciled in
`docs/ARCHITECTURE.md`.

- Format: TOML 1.1 (`toml` + `serde` to read, `toml_edit` to write while preserving comments).
- One `config.toml` plus `themes/*.toml`; optional `[general] include` for extra files.
- Defaults are embedded in the binary. **Nothing is created on first run.**
- Unknown keys warn and are ignored; they never brick an older binary.

## Paths

```text
$XDG_CONFIG_HOME/mandao/config.toml        # user config (usually ~/.config/mandao)
$XDG_CONFIG_HOME/mandao/themes/*.toml      # user themes
$XDG_CONFIG_DIRS/mandao/config.toml        # system config (usually /etc/xdg/mandao)
$XDG_DATA_DIRS/mandao/themes/*.toml        # distro/bundled themes
$XDG_STATE_HOME/mandao/                    # window state, logs
$XDG_CACHE_HOME/mandao/                    # font/shader caches
%APPDATA%\mandao\config.toml               # Windows development host
```

Precedence, lowest to highest: **built-in defaults → system config → `[general] include` files
in order → user config → CLI flags**.

Merge semantics: tables merge recursively; scalars and arrays are replaced by the later file;
keybindings merge by chord.

## Example `config.toml` (proposed, fully commented)

```toml
# ~/.config/mandao/config.toml
schema-version = 1

[general]
include = []                  # optional extra TOML files, loaded in order
# shell is taken from $SHELL when omitted; a login shell is explicit:
# shell = "/bin/zsh --login"
working-directory = "inherit"  # inherit | home
confirm-close = "multiple"     # never | multiple | always
live-reload = true
scrollback = 10000            # lines; range 100-100000 (hard max), also byte-capped

[window]
padding = { x = 8, y = 8 }     # 0-64 px
opacity = 1.0                 # 0.0-1.0
decorations = "system"        # system | client | none
startup-mode = "windowed"     # windowed | maximized | fullscreen

[font]
family = "JetBrains Mono"     # preferred default; platform monospace when missing
size = 11.5                  # 6-72
line-height = 1.25
ligatures = false
fallback = ["Noto Sans Mono", "Noto Color Emoji"]

[ui]
language = "auto"            # auto | en | es
tab-bar = "auto"             # always | auto | never
theme = "auto"               # auto | theme name | absolute path
theme-dark = "mandao-ember-dark"
theme-light = "mandao-ember-light"
accent = "auto"              # auto | "#e86a33"

[keybindings]
"ctrl+shift+c" = "copy"
"ctrl+shift+v" = "paste"
"ctrl+shift+t" = "new-tab"
"ctrl+shift+w" = "close-tab"
"ctrl+shift+enter" = "split-right"
"ctrl+shift+alt+enter" = "split-down"
"ctrl+shift+p" = "command-palette"
"ctrl+shift+f" = "search"
"ctrl+shift+comma" = "reload-config"
```

`[[keybindings.rules]]` is reserved for future context-dependent bindings (key, mods, action,
when) without breaking the map form. See [KEYBINDINGS.md](KEYBINDINGS.md).

## Theme file (proposed)

Themes accept the Alacritty `[colors.*]` shape, so existing Alacritty themes work unchanged,
plus optional `[ui]` tokens:

```toml
schema-version = 1
name = "Ember Dark"
mode = "dark"                  # dark | light

[ui]
background = "#16130f"
surface = "#1e1a15"
text = "#efe7db"
accent = "#e86a33"

[colors.primary]
background = "#16130f"
foreground = "#efe7db"

[colors.cursor]
text = "#16130f"
cursor = "#e86a33"

[colors.selection]
text = "#fff8ee"
background = "#3a3128"

[colors.normal]
black = "#1c1916"
red = "#e05a47"
green = "#8aa65a"
yellow = "#d9a441"
blue = "#6f9cc4"
magenta = "#b07aa8"
cyan = "#64a8a0"
white = "#d8cfc2"

[colors.bright]
black = "#4a423a"
red = "#f07a66"
green = "#a6c473"
yellow = "#ecc365"
blue = "#8fb8dd"
magenta = "#c99ac1"
cyan = "#83c7bf"
white = "#f5ede2"
```

Missing `[ui]` tokens are derived from background, foreground and accent. Theme resolution:
user themes > system themes > bundled themes; an absolute path is allowed for experiments.
`theme = "auto"` follows the XDG portal `color-scheme`; the KDE accent is used for chrome only,
never to recolor the ANSI palette.

## Validation (planned)

`mandao --check-config` exits `0` (valid), `2` (invalid) or `1` (I/O). All diagnostics are
collected, not just the first.

| Check | Planned rule |
|---|---|
| `font.size` | 6-72 |
| `window.opacity` | 0.0-1.0 |
| `window.padding` | 0-64 |
| `general.scrollback` | 100-100000 (effective limit: min of lines, hard max and 64 MiB budget) |
| Key chords | no conflicts; every action id known |
| Theme | the named theme exists and is valid |
| Syntax | `file:line:column` with source snippet and caret |
| Unknown keys | warning, ignored |

A JSON Schema is generated from the schema spec (`mandao_config::schema::json_schema`);
publishing it for editor completion (Taplo/VS Code) is still pending.

## Hot reload (implemented in `mandao-config`; UI wiring pending)

1. The `HotReload` watcher polls the config and theme files (100 ms, backing off to 1 s
   while nothing changes) instead of using `notify`; editors save by rename, and content
   hashes ignore Mandao's own identical writes.
2. Debounce 250 ms; parse and validate on the watcher thread.
3. On error: keep the last-known-good config and expose a diagnostics banner (`file:line`).
4. Live: colors, theme, font, opacity, padding, keybindings, language, tab-bar.
   Restart-required: shell, decorations mode, renderer backend.

The Rune UI currently loads the configuration once at startup; applying reloads and drawing
the banner is pending.

## Language

`language = "auto" | "en" | "es"`. `auto` resolves `LC_ALL` → `LC_MESSAGES` → `LANG` on Linux;
on Windows it currently falls back to English (the UI can pass Rune's system languages later).
English is the default; Spanish ships from day one. Only UI chrome is translated; terminal
output, commands, paths, action ids and key names are not.

## Pending

- [x] Implement `mandao-config` (M8).
- [ ] Wire hot reload and the diagnostics banner into the Rune UI.
- [ ] Add the CLI flags (`--check-config`, `--default-config`, `--init-config`, `--show-config`).
- [ ] Publish the generated JSON Schema.
- [ ] Validate theme compatibility with more real Alacritty theme files.
- [ ] Confirm the final option list and defaults (Q3, Q5).