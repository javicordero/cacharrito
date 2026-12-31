# Configuration

**Status:** the schema is **implemented in `cacharrito-config`** (M8): parsing, merging,
validation, themes, keybindings, XDG paths, saving, session state and a hot-reload watcher
exist and are tested. `cacharrito --working-directory DIR` is implemented. The in-window
settings panel (M9 MVP: gear button or `Ctrl+Comma`) edits the same file through the
validated, comment-preserving `save` path. The remaining CLI flags (`--check-config`,
`--init-config`, `--show-config`) are still pending. Items that remain design are marked *planned*. The document reflects ADR 02
and `docs/research/12-ux-config-design.md`, with limits reconciled in
`docs/ARCHITECTURE.md`.

- Format: TOML 1.1 (`toml` + `serde` to read, `toml_edit` to write while preserving comments).
- One `config.toml` plus `themes/*.toml`; optional `[general] include` for extra files.
- Defaults are embedded in the binary. **Nothing is created on first run.**
- Unknown keys warn and are ignored; they never brick an older binary.

## Paths

```text
$XDG_CONFIG_HOME/cacharrito/config.toml        # user config (usually ~/.config/cacharrito)
$XDG_CONFIG_HOME/cacharrito/themes/*.toml      # user themes
$XDG_CONFIG_DIRS/cacharrito/config.toml        # system config (usually /etc/xdg/cacharrito)
$XDG_DATA_DIRS/cacharrito/themes/*.toml        # distro/bundled themes
$XDG_STATE_HOME/cacharrito/state.toml          # last working directory (mode 0700/0600)
$XDG_CACHE_HOME/cacharrito/                    # font/shader caches
%APPDATA%\cacharrito\config.toml               # Windows development host
```

Precedence, lowest to highest: **built-in defaults → system config → `[general] include` files
in order → user config → CLI flags**.

### Windows paths

On Windows, without explicit XDG variables:

```text
%APPDATA%\cacharrito\config.toml      # user config (roaming)
%APPDATA%\cacharrito\themes\*.toml    # user themes
%LOCALAPPDATA%\cacharrito\state.toml  # last working directory
%LOCALAPPDATA%\cacharrito\            # cache
```

An explicit `XDG_CONFIG_HOME`, `XDG_STATE_HOME` or `XDG_CACHE_HOME` still wins when set
(useful for a portable setup). There is no `/etc/xdg` equivalent by default: system
config and data/theme dirs are read on Windows only when `XDG_CONFIG_DIRS` or
`XDG_DATA_DIRS` are set explicitly (split on the Windows path-list separator). With no
`%APPDATA%`, config falls back to `%USERPROFILE%\.config\cacharrito`. The 0700/0600
permissions on `state.toml` are Unix-only; on Windows the file relies on the user
profile ACLs.

Shell resolution on Windows when `[general] shell` is unset: `pwsh` on `PATH` (else
`%ProgramFiles%\PowerShell\7\pwsh.exe`), then Windows PowerShell, then `%COMSPEC%`
(`cmd`). Config values use Windows command-line quoting, so a program path with spaces
survives when the whole value is quoted; prefer TOML literal strings for backslashes:

```toml
# Any of these spellings work:
shell = "pwsh -NoLogo"
shell = '"C:\Program Files\PowerShell\7\pwsh.exe" -NoLogo'

Merge semantics: tables merge recursively; scalars and arrays are replaced by the later file;
keybindings merge by chord.

### Working directory and session state

- `general.working-directory` = `"last"` (default), `"home"` or `"inherit"`.
- Startup precedence: explicit `--working-directory DIR` (or `--working-directory=DIR`) >
explicit `home`/`inherit` config > the last saved directory (`last`) > current directory/home
fallback. A relative CLI path is resolved against the current process directory; an invalid
path exits with an error.
- `last-cwd` is stored in `$XDG_STATE_HOME/cacharrito/state.toml` (`schema-version = 1`),
written atomically when the focused cwd changes, tabs open/switch/close or the app quits. The
state directory is `0700` and the file `0600` on Unix. Missing, corrupt, future-schema or
unusable state is ignored and falls back without creating the target directory.
- New tabs inherit the active pane's working directory after checking `is_dir`.
- Directory sources include OSC 7, Windows OSC 9;9 and the foreground process group's
  `/proc/<pgid>/cwd` on Linux. The initial spawn directory is the fallback.
- On Windows, `general.powershell-cwd` defaults to `true`. Cacharrito loads a prompt hook
  for `pwsh` and `powershell` with no arguments or only `-NoLogo` and/or `-NoProfile`.
  It reports drive-letter filesystem paths. Set it to `false` to skip automatic setup
  in new panes. Explicit shell integrations can still report directories.
- On Windows, `general.cmd-cwd` defaults to `true`. For `cmd.exe` with no arguments
  or only `/D`, Cacharrito adds an OSC 9;9 prefix to the child process's `PROMPT`.
  The visible prompt is preserved. Custom startup commands (`/K` and `/C`) are left alone.
- The config watcher ignores `state.toml` even when `state_dir` and `config_dir` coincide.

## Example `config.toml` (proposed, fully commented)

```toml
# ~/.config/cacharrito/config.toml
schema-version = 1

[general]
include = []                  # optional extra TOML files, loaded in order
# Leave shell unset to use the platform default.
working-directory = "last"     # inherit | home | last
confirm-close = "multiple"     # never | multiple | always
live-reload = true
scrollback = 10000            # lines; range 100-100000 (hard max), also byte-capped

[window]
padding = { x = 16, y = 12 }     # 0-64 px
opacity = 1.0                 # 0.0-1.0
decorations = "system"        # system | client | none
startup-mode = "windowed"     # windowed | maximized | fullscreen

[font]
family = "JetBrains Mono"     # preferred default; platform monospace when missing
size = 14.0                  # 6-72
line-height = 1.35
ligatures = false
fallback = ["Noto Sans Mono", "Noto Color Emoji"]

[ui]
language = "auto"            # auto | en | es
tab-bar = "auto"             # always | auto (hide with one tab) | never
theme = "auto"               # auto | theme name | absolute path
theme-dark = "cacharrito-dark"
theme-light = "cacharrito-ember-light"
accent = "auto"              # auto | "#e86a33"

[notifications]
enabled = false               # mark tabs whose long commands finished unseen
after-seconds = 10            # minimum command duration (1-3600)
system = false                # reserved: system notifications are not implemented yet

[keybindings]
"ctrl+shift+c" = "copy"
"ctrl+shift+v" = "paste"
"ctrl+shift+t" = "new-tab"
"ctrl+shift+w" = "close-tab"
"ctrl+shift+f" = "search"
"ctrl+shift+enter" = "split-right"
"ctrl+shift+backspace" = "close-pane"
"ctrl+tab" = "next-tab"
"ctrl+shift+tab" = "previous-tab"
"ctrl+pagedown" = "next-tab"
"ctrl+pageup" = "previous-tab"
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
surface-hover = "#28231c"
border = "#332c24"
text = "#efe7db"
text-muted = "#a89c8c"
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

Missing `[ui]` tokens are derived from background, foreground and accent. An unknown `[ui]` key
is ignored with a warning on stderr. The old spellings `surface_hover` and `text_muted`, the only
ones that worked up to 1.0.8, still load with a deprecation warning; the hyphenated key wins when
a file has both. Theme resolution:
user themes > system themes > bundled themes; an absolute path is allowed for experiments.
`theme = "auto"` currently selects the dark theme (`cacharrito-dark` by default).
The Ember themes remain available. XDG portal colour-scheme detection is pending.

## Validation (planned)

`cacharrito --check-config` exits `0` (valid), `2` (invalid) or `1` (I/O). All diagnostics are
collected, not just the first.

| Check | Planned rule |
|---|---|
| `font.size` | 6-72 |
| `window.opacity` | 0.0-1.0 |
| `window.padding` | 0-64 |
| `general.scrollback` | 100-100000 (effective limit: min of lines, hard max and 64 MiB budget) |
| Key chords | no conflicts; every action id known |
| `notifications.after-seconds` | 1-3600 |
| Theme | the named theme exists and is valid |
| Syntax | `file:line:column` with source snippet and caret |
| Unknown keys | warning, ignored |

A JSON Schema is generated from the schema spec (`cacharrito_config::schema::json_schema`);
publishing it for editor completion (Taplo/VS Code) is still pending.

## Hot reload (implemented in `cacharrito-config`; UI wiring pending)

1. The `HotReload` watcher polls the config and theme files (100 ms, backing off to 1 s
   while nothing changes) instead of using `notify`; editors save by rename, and content
   hashes ignore Cacharrito's own identical writes.
2. Debounce 250 ms; parse and validate on the watcher thread.
3. On error: keep the last-known-good config and expose a diagnostics banner (`file:line`).
4. Live: colors, theme, font, opacity, padding, keybindings, language, tab-bar.
   Restart-required: decorations mode, renderer backend. The default shell applies to
   new tabs and panes as soon as it changes (the settings panel and hot reload both
   retarget future spawns); panes already open keep their shell.

The Rune UI applies settled reloads (theme, appearance, keybindings, language and tab-bar);
drawing the diagnostics banner is pending. Session state in `state.toml` is excluded from
the watcher and never goes through config validation or hot reload.

## Language

`language = "auto" | "en" | "es"`. `auto` resolves `LC_ALL` → `LC_MESSAGES` → `LANG` on Linux;
on Windows it currently falls back to English (the UI can pass Rune's system languages later).
English is the default; Spanish ships from day one. Only UI chrome is translated; terminal
output, commands, paths, action ids and key names are not.

## Pending

- [x] Implement `cacharrito-config` (M8).
- [ ] Draw the reload diagnostics banner in the Rune UI (valid reloads are applied).
- [x] In-window settings panel (M9 MVP) over the validated `save` path (pending real-machine validation).
- [ ] System notifications (`notifications.system` is recognised and saved, but inert; the in-app finished-tab mark works).
- [ ] Add the CLI flags (`--check-config`, `--default-config`, `--init-config`, `--show-config`).
- [ ] Publish the generated JSON Schema.
- [ ] Validate theme compatibility with more real Alacritty theme files.
- [ ] Confirm the final option list and defaults (Q3, Q5).
