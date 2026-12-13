# ADR 02 · Configuration, i18n and desktop integration

- **Status:** accepted for v1 · **Date:** 2026-12-11
- **Project:** Cacharrito, native terminal emulator (Rust · UI: Rune)
- **Target:** Arch Linux + KDE Plasma 6 + Wayland
- **Research:** `08-rust-libraries`, `10-rune-ecosystem`, `12-ux-config-design`, `14-desktop-integration`

## Implementation status (2026-12-11)

| Area | Status |
|---|---|
| TOML schema, defaults, merge, validation, unknown keys | **Implemented** (`cacharrito-config`, M8) |
| XDG paths, includes, save with `toml_edit`, migrations | **Implemented** |
| JSON Schema | **Generated** from the schema spec; publishing pending |
| Themes (Alacritty colours + `[ui]`) | **Implemented**; only two Cacharrito themes plus an Alacritty example ship today |
| Keybindings map, chord parsing, action ids | **Implemented**; UI dispatch pending |
| Hot reload | **Implemented in `cacharrito-config`** (polling watcher); UI wiring and banner pending |
| i18n | **Implemented** as a Cacharrito `Messages` facade with embedded EN/ES catalogs; `rune-i18n` is not used |
| Settings UI | Pending (M9) |
| Desktop entry, icons, terminfo, shell integration, installers | Assets and scripts exist (M11); Arch validation pending |

## Context

Rune owns the window, the Wayland connection, text input, clipboard, notifications and an i18n runtime, but it offers no terminal configuration layer, desktop entry, icons, terminfo or shell integration. This ADR fixes those interfaces so the terminal core, the settings UI and packaging can be built independently.

## Decision summary

| # | Area | Decision |
|---|---|---|
| 1 | Config format | TOML 1.1 via `toml` 1.2 + `serde`; programmatic writes via `toml_edit` |
| 2 | Files | One `config.toml` plus `themes/*.toml`; optional `[general] include` |
| 3 | Paths | XDG Base Directory spec; never a hard-coded `~/.config` |
| 4 | Precedence | defaults → `/etc/xdg` → includes → user config → CLI |
| 5 | Defaults | Embedded in the binary; nothing is created on first run |
| 6 | Validation | Collect all diagnostics; unknown keys warn; `--check-config` exits 0/2/1 |
| 7 | Hot reload | Polling file watch, debounce, off-thread parse, last-known-good (UI apply pending) |
| 8 | Themes | Alacritty `[colors.*]` compatible + optional `[ui]`; paired light/dark |
| 9 | Keybindings | TOML map `"chord" = "action"`, merged over defaults |
| 10 | i18n | Cacharrito `Messages` facade over embedded EN/ES catalogs; `rune-i18n` evaluated but not used |
| 11 | Languages | English default, Spanish shipped; `language = "auto" \| "en" \| "es"` |
| 12 | Settings UI | File is canonical; the GUI edits basic options and saves with `toml_edit` |
| 13 | Identity | `io.github.javicordero.Cacharrito` for app_id, desktop entry and icon |
| 14 | Install | `~/.local/bin` + XDG data (packages: `/usr`); uninstall keeps config; PKGBUILD/AUR optional |
## 1. Configuration

### Format and schema

TOML is the only hand-edited format (Alacritty and Rio precedent). The schema starts small:

```toml
schema-version = 1

[general]
include = []
live-reload = true

[font]
family = "JetBrains Mono"
size = 11.5

[ui]
language = "auto"          # auto | en | es
theme = "auto"             # auto | name | /abs/path.toml
theme-dark = "cacharrito-ember-dark"
theme-light = "cacharrito-ember-light"

[keybindings]
"ctrl+shift+t" = "new-tab"
```

- `schema-version` is advisory: a newer file loads read-only and the Settings UI must not overwrite it. Unknown keys warn and are ignored, so an older binary is not bricked.
- Merge: tables merge recursively, scalars and arrays are replaced by the later source, keybindings merge by chord.
- Every option is a compatibility contract: add one only when it cannot be inferred.

### Paths (XDG)

| Purpose | Path |
|---|---|
| User config | `$XDG_CONFIG_HOME/cacharrito/config.toml` |
| User themes | `$XDG_CONFIG_HOME/cacharrito/themes/*.toml` |
| System config | `$XDG_CONFIG_DIRS/cacharrito/config.toml` (usually `/etc/xdg/cacharrito/`) |
| Bundled themes | `$XDG_DATA_DIRS/cacharrito/themes/*.toml` |
| State / cache | `$XDG_STATE_HOME/cacharrito/`, `$XDG_CACHE_HOME/cacharrito/` |
`XDG_CONFIG_HOME` defaults to `~/.config`, `XDG_CONFIG_DIRS` to `/etc/xdg`, `XDG_DATA_HOME` to `~/.local/share`, `XDG_DATA_DIRS` to `/usr/local/share:/usr/share`. The Windows development host uses `%APPDATA%\cacharrito\`.

### Defaults and `include`

- Defaults are compiled in (`serde` defaults). `cacharrito --default-config` prints a commented reference, `--init-config` writes it, `--show-config` lists effective values with their source (`default`, `system`, `include`, `user`, `cli`).
- `[general] include = ["path", ...]` loads in order after the system config and before `config.toml`. Paths are relative to the including file, `~` is expanded, depth is capped at 8 and cycles are errors. A missing include is an error, not a silent skip.

### Validation and errors

- Deserialize with `serde` (`#[serde(default)]`); unknown keys are collected by walking the `toml_edit` document against the declarative schema spec (no `serde_ignored` dependency).
- Syntax errors show `file:line:column`, a snippet and a caret (the `toml` crate keeps spans). Semantic checks (font 6–72, opacity 0–1, padding 0–64, scrollback 100–100 000, chord conflicts, unknown actions, missing themes) accumulate instead of stopping early.
- `cacharrito --check-config` exits `0` valid, `2` invalid, `1` I/O error (the exit code exists as `Loaded::exit_code`; the CLI flag is planned). CI and Settings will use it. The JSON Schema is generated from the schema spec (`cacharrito_config::schema::json_schema`, no `schemars`); the reference config starts with `#:schema` so Taplo and VS Code can complete keys once it is published.
- At startup an invalid user config never blocks the terminal: Cacharrito starts with the last good configuration (or defaults) and continues; the diagnostics banner is not drawn by the UI yet.

### Hot reload

1. Watch the config and theme files by polling metadata and content hashes (`notify` is not a dependency); editors save by rename and identical writes are ignored.
2. Debounce 250 ms.
3. Parse and validate on the watcher thread, then expose `ReloadEvent::Applied`/`Rejected` for the UI thread.
4. On error keep the running config and expose the diagnostics banner. The Rune UI does not consume reloads yet, so nothing crashes or silently falls back in the config crate; wiring the banner ("Open config", "Show log") is pending.
5. Live: colours, theme, font, opacity, padding, keybindings, language, tab-bar. Restart-required: shell, working directory, decorations, renderer. Manual `reload-config` and `SIGUSR1` are planned fallbacks.

## 2. Themes

- Theme files accept the Alacritty `[colors.primary|cursor|selection|normal|bright]` shape, an optional `[ui]` token table and `mode = "dark" | "light"`. Missing `[ui]` tokens are derived from background, foreground and accent, so Alacritty themes work unchanged.
- Resolution: absolute path > user > system > bundled. Three Cacharrito themes (Cacharrito Dark and Ember Dark/Light) plus an Alacritty example ship today; expanding the curated set, validating contrast (UI text ≥ 4.5:1) and `cacharrito --check-theme <file>` are pending.
- `theme = "auto"` follows the XDG portal `org.freedesktop.appearance` `color-scheme` (0 no preference, 1 dark, 2 light) and picks `theme-dark` or `theme-light`; an explicit name overrides it. Colours are never inverted algorithmically.
- The KDE accent is used for chrome only (portal `accent-color`, fallback `kdeglobals`), never to rewrite the ANSI palette. Terminal palette and UI chrome are separate token sets.

## 3. Keybindings

`[keybindings]` is a TOML map `"chord" = "action"`, merged over defaults by chord. Cacharrito parses chords: modifiers `ctrl`, `alt`, `shift`, `super` in that order, then a lowercase key name reported by Rune's keyboard events (`ctrl+shift+t`). Unknown actions are errors; binding a chord twice warns and the last definition wins. `[[keybindings.rules]]` with `key`, `mods`, `action` and `when` is the reserved extension for context bindings; the map stays valid.

## 4. i18n

- English is the default and source language; Spanish ships from day one. `[ui] language = "auto" | "en" | "es"`. `auto` resolves `LC_ALL` → `LC_MESSAGES` → `LANG` on Linux and the user locale on Windows; `es*` is Spanish, everything else English.
- Runtime: Cacharrito's own **`Messages`** facade (`crates/cacharrito/src/i18n`) with an enum of message ids and one Rust module per language. `rune-i18n` was evaluated but is not a dependency; no second i18n engine is used. Cacharrito owns locale detection, the facade and the catalogs.
- Layout today: `crates/cacharrito/src/i18n/{en,es}.rs`, embedded in the binary. The target layout is `locales/<lang>/<area>.<ext>` with areas `ui`, `settings`, `keybindings`, `errors`, `terminal` and keys `area.key`; a test-only override for pseudo-localisation is pending.
- Translate UI chrome only. Terminal output, commands, paths, action ids and key names are never translated. Use full messages with named placeholders, never concatenated fragments.
- `en` and `es` stay at parity, enforced by a test that fails on a missing key.

## 5. Settings UI

Hybrid: the file is canonical and the GUI is a friendly editor.

- Sections: Appearance (theme, light/dark/auto, font, size, opacity, padding, tab bar), Keybindings (searchable table, record chord, conflict detection), Language, Advanced (effective values, raw file, diagnostics). It edits only `config.toml`; included files and themes open in the user's editor.
- Save uses `toml_edit` (comments preserved), writes a temp file in the same directory, fsyncs and renames atomically, keeps one backup, and the content-hash watcher ignores its own write. The Settings UI (Revert/Reset) is pending (M9).
- Live preview, "requires restart" badges, inline `--check-config` diagnostics with line numbers, and "Open config file" as the escape hatch. A config with a newer `schema-version` opens read-only.

## 6. Desktop integration

### Identity

`io.github.javicordero.Cacharrito` is the single stable id, identical in case everywhere: Wayland `app_id`, `.desktop` basename, `Icon=`, `StartupWMClass`, notification `desktop-entry` hint and D-Bus name. It is frozen at the first public release; the final reverse-DNS form must match the published repository before then.

### Desktop entry

Installed at `~/.local/share/applications/io.github.javicordero.Cacharrito.desktop` (user) or `/usr/share/applications/...` (package): `Type=Application`, `Exec=cacharrito`, `Terminal=false`, `Icon=io.github.javicordero.Cacharrito`, `Categories=System;TerminalEmulator;`, `Keywords=terminal;console;shell;`, `StartupNotify=true`, `Actions=NewWindow`. `desktop-file-validate` runs in CI.

### Install layout

| Item | User install | Package |
|---|---|---|
| Binary | `~/.local/bin/cacharrito` | `/usr/bin/cacharrito` |
| Desktop entry | `~/.local/share/applications/` | `/usr/share/applications/` |
| Icons | `~/.local/share/icons/hicolor/` | `/usr/share/icons/hicolor/` |
| terminfo | `~/.terminfo/c/cacharrito` | `/usr/share/terminfo/c/cacharrito` |
| Shell integration | `~/.local/share/cacharrito/shell-integration/` | `/usr/share/cacharrito/shell-integration/` |
| Config | `$XDG_CONFIG_HOME/cacharrito/` | defaults in `/etc/xdg/cacharrito/` |
- Icons: hicolor scalable SVG, PNGs 16/22/24/32/48/64/128/256 and a symbolic variant. The mark is a lowercase `m` with a cursor block in the Ember & Ink palette.
- terminfo: ship a `cacharrito` entry compiled with `tic -x`; fall back to `TERM=xterm-256color` with a warning until installed. Document `infocmp -x cacharrito | ssh host tic -x` for remote shells.
- Shell integration: sourceable OSC 7/133 snippets for bash, zsh and fish. RC files are never edited; uninstall leaves them untouched.
- `scripts/install.sh` (default `PREFIX=$HOME/.local`, honours `DESTDIR` and `XDG_DATA_HOME`) and `scripts/uninstall.sh` are idempotent, never use `sudo` and never delete configuration. Refresh caches afterwards: `update-desktop-database`, optional `gtk-update-icon-cache`, `kbuildsycoca6`.

### Packaging (optional for v1)

Keep a `PKGBUILD` in `packaging/arch/` and publish `cacharrito` (source) and optionally `cacharrito-bin` to the AUR once the build is reproducible. `depends`/`makedepends` come from the real build and `ldd`, never guesses; use `cargo fetch --locked` plus `cargo build --release --frozen`; verify with `namcap` and a clean chroot. Rune's git pins and `[patch.crates-io]` forks must be vendored or mirrored.

## 7. What Rune integrates

| Concern | Owner |
|---|---|
| Window, Wayland connection, `app_id`, decorations | Rune |
| Text input/IME, clipboard, drag and drop | Rune |
| Notifications, tray, menus, file dialogs, single instance | Rune |
| i18n runtime | Cacharrito `Messages` facade; catalogs and locale negotiation are Cacharrito's |
| Preferences (`prefs`) | Insufficient: Cacharrito owns layered config, includes, hot reload, themes |
| `.desktop`, icons, terminfo, shell integration, PKGBUILD | Cacharrito |
Portal reads (`org.freedesktop.appearance`) use Rune's D-Bus integration when exposed, otherwise a small `zbus` platform module. Cacharrito never opens a second Wayland connection.

## Alternatives considered

| Alternative | Why rejected |
|---|---|
| JSON/YAML/INI/Lua config | No comments, weak typing, whitespace traps or config-as-code |
| Per-topic files (`colors.toml`, `keys.toml`) | More files to watch; `include` gives the same flexibility |
| GUI-canonical settings | Locks users in, destroys comments, cannot express everything |
| Native-only theme schema | Loses the existing Alacritty theme corpus |
| `rust-i18n`/Fluent as primary | Duplicates Rune's ICU4X runtime; kept only as fallback |
| Hard-coded paths or an implicit default file | Breaks XDG overrides, packaging and predictability |

## Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Rune pre-release churn | Build breaks | Pin one rev; isolate Rune behind the UI crate |
| `toml_edit` formatting changes, watcher storms | Trust in Settings UI, broken reload | Round-trip tests; directory watch, debounce, retry, last-known-good |
| Alacritty theme schema drift | Imported themes misrender | Accept a documented subset; ignore unknown keys |
| Missing terminfo on remote hosts | Broken clear/colors/alt-screen | `xterm-256color` fallback; document `infocmp \| ssh` |
| app_id mismatch | Wrong icon/grouping in KDE | One constant everywhere; CI check |
| Spanish strings longer than English | Clipped labels | Short strings, pseudo-localisation, flexible layout |
| Rune fork pins break AUR reproducibility | Package fails later | Vendor dependencies or mirror exact revs |
| Portal unavailable | No light/dark following | Explicit `theme-dark`/`theme-light` fallback |
## Acceptance criteria

- `cacharrito --check-config` returns 0/2/1 for valid/invalid/unreadable files and reports all errors.
- The `cacharrito-config` test suite covers valid, invalid and migrated files; themes round-trip through `toml_edit`.
- Editing theme or keybindings applies live within 1 s; an invalid save keeps the previous config and shows a banner with `file:line:column`.
- `cacharrito --show-config` attributes every value to its source; `--default-config` is valid.
- An Alacritty theme loads unchanged (tested); `--check-theme` contrast warnings are pending.
- `en` and `es` have identical key sets; no UI string is concatenated.
- `desktop-file-validate` passes; app_id, desktop basename and `Icon=` are identical. `install.sh` is idempotent and `uninstall.sh` leaves `~/.config/cacharrito` intact.

## Only validatable on real KDE Plasma / Wayland

- Portal `color-scheme`/`accent-color` reads and `SettingChanged` events after changing the Plasma theme or accent.
- KWin grouping, task manager icon, Alt-Tab entry and Kickoff/KRunner after `kbuildsycoca6`.
- Server-side decorations and the SSD/CSD switch; fractional scaling of the Settings UI.
- IME in Settings fields; clipboard and drag and drop in the dialog; notification appearance and Do Not Disturb.
- terminfo in real bash/zsh/fish sessions, OSC 7/133 integration and SSH fallback.
- `pacman -U` install/uninstall, AUR clean-chroot build and `namcap`.