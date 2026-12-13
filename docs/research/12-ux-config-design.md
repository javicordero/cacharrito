# 12 · Configuration formats and UX/visual design

**Status:** research · **Date:** 2026-12-11 · **Target:** Arch Linux + KDE Plasma + Wayland · **Scope:** config format, hot reload, XDG, validation, UI, typography, app icon, KDE integration, Cacharrito identity.

---

## 1. TL;DR

- **Use TOML** as the only hand-edited format: `serde` + `toml` for reading, `toml_edit` for any programmatic write (preserves comments), and a generated JSON Schema for editor completion.
- **One config file** (`config.toml`) plus **theme files** (`themes/*.toml`). Keep keybindings and language inside the main file; add an optional `include` list for people who want modular dotfiles.
- **Themes should accept the Alacritty `[colors.*]` table shape** (plus optional `[ui]` tokens). That gives Cacharrito thousands of existing themes for free and a familiar schema.
- **Hot reload must be last-known-good:** watch the config *directory*, debounce, parse off-thread, apply atomically, keep the old config on error and show a banner with `file:line`.
- **UI:** Ghostty's restraint (auto-hiding tab bar, no chrome) + Warp's discoverability (command palette), without Warp's block model. Focus is shown with a soft fill, not a blue outline.
- **Typography:** bundle one OFL mono font (JetBrains Mono) for deterministic cell metrics; use fontconfig only for fallback glyphs (CJK, emoji, symbols). Ligatures off by default.
- **Icon:** a bold, two-colour mark that survives 16 px; provide simplified 16–24 px and symbolic variants.
- **KDE:** server-side decorations by default, XDG portal for light/dark, KDE accent only for chrome (never for ANSI colours), system UI font for chrome, terminal font for the grid.
- **Identity:** warm "Ember & Ink" palette instead of the usual blue-purple terminal theme; lowercase wordmark + block cursor.

---

## 2. How leading terminals do configuration

### 2.1 Comparison

| Terminal | Format | Linux config path | Hot reload | Ships a default file? |
|---|---|---|---|---|
| Alacritty | TOML | `$XDG_CONFIG_HOME/alacritty/alacritty.toml` (also `/etc/alacritty/alacritty.toml`) | Yes, `live_config_reload` (default `true`) | No (does not create it) |
| WezTerm | Lua | `$XDG_CONFIG_HOME/wezterm/wezterm.lua` (also `~/.wezterm.lua`) | Yes: watches the file, plus `Ctrl+Shift+R` | No |
| kitty | custom `conf` | `$XDG_CONFIG_HOME/kitty/kitty.conf` | Yes: auto on save (`auto_reload_config`), manual reload, `SIGUSR1` | Yes, commented default created if missing |
| foot | INI-style | `$XDG_CONFIG_HOME/foot/foot.ini`, then `$XDG_CONFIG_DIRS/foot/foot.ini` | No full reload; `SIGUSR1`/`SIGUSR2` switch dark/light colour themes | Example installed to `/etc/xdg/foot/foot.ini` |
| Rio | TOML | `$RIO_CONFIG_HOME/config.toml` or `$XDG_CONFIG_HOME/rio/config.toml` | Yes (live config reload) | Embedded defaults |
| Ghostty | `key = value` | `$XDG_CONFIG_HOME/ghostty/config.ghostty` | Explicit `reload_config` action; repeatable `config-file` | No |
| **Cacharrito (proposed)** | **TOML** | **`$XDG_CONFIG_HOME/cacharrito/config.toml`** | **Watcher + last-known-good** | **`cacharrito --init-config` (explicit only)** |

### 2.2 Real examples

**Alacritty (TOML, `~/.config/alacritty/alacritty.toml`)**

```toml
[general]
import = ["~/.config/alacritty/themes/catppuccin-mocha.toml"]
live_config_reload = true

[window]
padding = { x = 8, y = 8 }
opacity = 0.96

[font]
size = 11.5

[font.normal]
family = "JetBrains Mono"
style = "Regular"

[colors.primary]
background = "#1e1e2e"
foreground = "#cdd6f4"
```

**WezTerm (Lua, `~/.config/wezterm/wezterm.lua`)**

```lua
local wezterm = require 'wezterm'
local config = wezterm.config_builder()

config.font = wezterm.font('JetBrains Mono')
config.font_size = 11.5
config.color_scheme = 'Catppuccin Mocha'
config.hide_tab_bar_if_only_one_tab = true

config.keys = {
  { key = 't', mods = 'CTRL|SHIFT', action = wezterm.action.SpawnTab 'CurrentPaneDomain' },
}

return config
```

**foot (INI-style, `~/.config/foot/foot.ini`)**

```ini
[main]
font=JetBrains Mono:size=11
pad=8x8
initial-color-theme=dark

[colors-dark]
background=1e1e2e
foreground=cdd6f4
regular0=45475a
regular1=f38ba8
regular2=a6e3a1

[colors-light]
background=eff1f5
foreground=4c4f69

[key-bindings]
copy=Control+Shift+c
paste=Control+Shift+v
```

**kitty (`~/.config/kitty/kitty.conf`)**

```conf
font_family JetBrains Mono
font_size 11.5
background #1e1e2e
foreground #cdd6f4
include ~/.config/kitty/theme.conf
map ctrl+shift+c copy_to_clipboard
map ctrl+shift+v paste_from_clipboard
map ctrl+shift+f5 load_config_file
```

**Rio (TOML, `~/.config/rio/config.toml`)**

```toml
[window]
opacity = 0.96
decorations = "Enabled"

[fonts]
family = "JetBrains Mono"
size = 12.0

[colors]
background = "#1e1e2e"
foreground = "#cdd6f4"

[[bindings.keys]]
key = "n"
with = "ctrl|shift"
action = "CreateWindow"
```

**Ghostty (`~/.config/ghostty/config.ghostty`)**

```conf
font-family = JetBrains Mono
font-size = 11.5
window-padding-x = 8
window-padding-y = 8
keybind = ctrl+shift+comma=reload_config
```

### 2.3 What each format is good at

| Format | Strengths | Weaknesses | Verdict for Cacharrito |
|---|---|---|---|
| **TOML** | Comments, explicit types, nested tables, arrays of tables, good Rust support (`toml`, `toml_edit`), spans for errors, JSON Schema ecosystem (Taplo) | Verbose for long arrays and keybinding tables; no anchors or expressions | **Recommended** |
| **Lua** | Full programming: conditionals, functions, modules, computed keymaps; WezTerm proves it scales | Config is code: harder to validate, sandbox and migrate; errors are stack traces; reload re-evaluates side effects (WezTerm docs warn about this) | Not for v1; revisit only for plugins |
| **INI / conf** | Simplest to edit and parse; great for flat options; foot/kitty show it works | No real nesting, weak typing, each app invents its dialect, includes need custom support | Too weak for themes + bindings + UI |
| **YAML** | Readable lists, anchors | Whitespace-sensitive, implicit typing ("Norway problem"), huge spec, Rust YAML crates have churned | Avoid |
| **JSON** | Strict, machine-friendly, every language | No comments, no trailing commas, painful by hand | Only for machine state (`state.json`, IPC) |
| **Ghostty `key=value`** | Minimal parser, very approachable | Flat namespace, custom validation, grows badly with many options | Too flat long-term |

**Verdict:** TOML. It is the format of Alacritty and Rio (the closest peers), it is Rust-native, and it can express `[font]`, `[colors.primary]`, `[[keybindings]]` and `[ui]` without inventing a dialect.

---

## 3. Recommended Cacharrito configuration

### 3.1 Files, precedence and XDG

```
$XDG_CONFIG_HOME/cacharrito/config.toml        # user config (canonical)
$XDG_CONFIG_HOME/cacharrito/themes/*.toml      # user themes
$XDG_DATA_DIRS/cacharrito/themes/*.toml        # distro/bundled themes
$XDG_STATE_HOME/cacharrito/                    # window state, logs
$XDG_CACHE_HOME/cacharrito/                    # font/shader caches
```

Precedence (lowest to highest): **built-in defaults → `/etc/xdg/cacharrito/config.toml` → files from `[general] include` in order → `config.toml` → CLI flags**.

Resolution follows the XDG Base Directory spec: `XDG_CONFIG_HOME` defaults to `~/.config`, `XDG_CONFIG_DIRS` to `/etc/xdg`, `XDG_DATA_HOME` to `~/.local/share`, `XDG_DATA_DIRS` to `/usr/local/share:/usr/share`. On the Windows dev host use `%APPDATA%\cacharrito\config.toml`; never hard-code paths.

Merge semantics (mirroring Alacritty's `import`): tables merge recursively, scalars are replaced by the later file, arrays replace (not append), and keybindings merge by key chord. Document this once and test it.

### 3.2 Main config example

```toml
# ~/.config/cacharrito/config.toml
schema-version = 1

[general]
include = []                  # optional extra TOML files, loaded in order
# shell is taken from $SHELL when omitted:
# shell = "/bin/zsh --login"
working-directory = "inherit"  # inherit | home
confirm-close = "multiple"     # never | multiple | always
live-reload = true
scrollback = 10000

[window]
padding = { x = 8, y = 8 }
opacity = 1.0
decorations = "system"        # system | client | none
startup-mode = "windowed"      # windowed | maximized | fullscreen

[font]
family = "JetBrains Mono"
size = 11.5
line-height = 1.25
ligatures = false
fallback = ["Noto Sans Mono", "Noto Color Emoji"]

[ui]
language = "auto"             # auto | en | es
tab-bar = "auto"              # always | auto | never
theme = "auto"                # auto | theme name
theme-dark = "cacharrito-ember-dark"
theme-light = "cacharrito-ember-light"
accent = "auto"               # auto | "#e86a33"

[keybindings]
"ctrl+shift+c" = "copy"
"ctrl+shift+v" = "paste"
"ctrl+shift+t" = "new-tab"
"ctrl+shift+w" = "close-tab"
"ctrl+shift+enter" = "split-right"
"ctrl+shift+p" = "command-palette"
"ctrl+shift+f" = "search"
"ctrl+shift+comma" = "reload-config"
```

Design notes:

- **Keybindings as a map** (`chord = "action"`) is the simplest 90 % case and merges cleanly over defaults. If modal/conditional bindings are ever needed, add `[[keybindings.rules]]` with `key`, `mods`, `action`, `when` without breaking the map.
- **No `command-palette-key` option**: it is a keybinding, not a UI setting.
- **`theme = "auto"`** follows the desktop's light/dark preference and uses `theme-dark` / `theme-light`. An explicit name overrides it. A theme file may also be an absolute path (useful for testing and for importing Alacritty themes).
- **Keep the option count small.** Every option is a compatibility contract. Ghostty's flat list is already huge; Cacharrito should start with the options above and add only what cannot be inferred.

### 3.3 Theme format (Alacritty-compatible)

```toml
# ~/.config/cacharrito/themes/ember-dark.toml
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

Rules:

- Accept the Alacritty `[colors.primary|cursor|selection|normal|bright]` shape. Derive missing `[ui]` tokens from background/foreground/accent so an Alacritty theme file works as-is.
- Theme name resolution: user themes > system themes > bundled themes. `theme = "/abs/path.toml"` is allowed for experiments.
- Ship 6–8 curated themes: Ember Dark/Light (default), Catppuccin Mocha/Latte, Gruvbox Dark/Light, Solarized Light/Dark.
- Validate themes (contrast warnings, missing ANSI slots) and expose `cacharrito --check-theme <file>`.

### 3.4 Language / i18n

```toml
[ui]
language = "auto"   # auto | en | es
```

- `auto` resolves `LC_ALL` → `LC_MESSAGES` → `LANG` on Linux; the user locale on Windows. `es*` → Spanish, everything else → English.
- Use Fluent (`.ftl`) with `fluent-bundle` + `unic-langid`; never concatenate translated fragments.
- Translate **UI chrome only** (menus, settings, palette, errors). Terminal output, commands and paths are never translated.
- Keep Spanish and English at parity; add a pseudo-localisation test (`[### ###]`) to catch clipped labels.
- Ship `en` and `es` from day one; the user is bilingual but Spanish-first.

### 3.5 Defaults, validation and compatibility

**Defaults**
- Embedded in the binary; `cacharrito --default-config` prints a fully commented reference (do not write it automatically).
- `cacharrito --show-config` prints effective values with their source (`default`, `system`, `user`, `include`, `cli`) like `ghostty +show-config`.
- Do not create files on first run. Offer `cacharrito --init-config` and a "Create config file" button in Settings.

**Validation**
- Deserialize with `serde` (`#[serde(default)]`) and collect **all** unknown keys with `serde_ignored`; warn, do not fail.
- Show `file:line:column` plus a source snippet and caret for syntax errors (the `toml` crate provides spans).
- Semantic checks after parsing: font size 6–72, opacity 0–1, padding 0–64, scrollback 100–1 000 000, key chord conflicts, unknown actions, theme existence. Accumulate errors instead of stopping at the first.
- `cacharrito --check-config` exits `0` (valid), `2` (invalid), `1` (I/O). Use it in CI and in the Settings UI.
- Generate a JSON Schema with `schemars` at build time, publish it, and start the default config with `#:schema https://.../cacharrito.schema.json` so Taplo/VS Code complete keys.

**Compatibility**
- `schema-version` is advisory: if the file is newer than the app, load in read-only mode and do not let the Settings UI overwrite it.
- Never repurpose a key. Rename with an alias + deprecation warning for two minor releases.
- Unknown keys warn and are ignored, so a newer config does not brick an older binary.
- Keep a `tests/config/` corpus of valid/invalid files with expected diagnostics; round-trip every theme.

### 3.6 Hot reload

Recommended behaviour:

1. Watch the **config directory** (not the file inode) with `notify`; editors save via rename, which breaks a file-only watch.
2. Debounce 250 ms; ignore events caused by Cacharrito's own writes (generation counter or content hash).
3. Parse and validate on a worker thread, then apply the new config atomically on the UI thread.
4. On error: keep the running config, show a dismissible banner (`config.toml:12: expected value`) with "Open config" and "Show log". Never crash or silently fall back.
5. Apply live: colours, theme, font family/size (rebuild the atlas), opacity, padding, keybindings, language, tab-bar mode. Mark restart-required: shell, decorations mode, renderer backend.
6. Add a manual `reload-config` action and `SIGUSR1` as a scriptable fallback (kitty precedent); `SIGUSR1`/`SIGUSR2` remain free for theme switching if desired.

---

## 4. UI design

### 4.1 Principles

1. **The terminal is the content; the chrome recedes.** No gradients or shadows on the terminal surface.
2. **One accent colour.** Use it for focus, selection and active states only.
3. **Focus is a soft fill, not a blue outline** (Javier's preference, Hex-style): 8 % accent fill + a 1 px accent border.
4. **4 px spacing grid**, 1 px separators, 6–8 px radii for floating surfaces, 0–4 px for terminal panes.
5. **Every state must be distinguishable in grayscale** (contrast, not colour alone).
6. **Motion is functional:** 120–160 ms ease-out, no bounce; respect reduced-motion settings.

### 4.2 Tab bar

Reference behaviour:

- **Ghostty:** minimal tab strip, hidden with a single tab, inline `+`, almost no chrome.
- **Warp:** discoverable tab actions, tab dropdown, command palette, but heavy block UI.
- **Tabby:** plugin-heavy toolbar and profile controls; powerful but busy.

Cacharrito proposal:

- Height 32 px, inside the window (not the KWin titlebar) by default. Auto-hide with one tab; `tab-bar = "always"` for people who want it.
- Tab widths 100–220 px, flexible; title from OSC 0/2, fallback to the cwd basename; tooltip shows the full title and process.
- Active tab: `surface` fill, primary text, 2 px accent bar at the bottom (a small Cacharrito signature). Inactive: transparent, muted text. Hover: `surface-hover`.
- Close button only on hover/active, 16 px icon in a 24 px hit area; middle-click closes; drag to reorder; `Ctrl+1..9` selects, `Ctrl+Tab` cycles.
- `+` button after the last tab; overflow chevron with a tab list; a bell dot for activity (never a permanent animation).
- No pill-shaped tabs, no per-tab shadows, no coloured per-tab themes.

### 4.3 Panes, separators and focus

- Separator: 1 px `border`. Active pane: 1 px accent at ~50 % opacity; inactive: `border`. No glow.
- Gap 0–2 px; the drag handle is a 6 px invisible hit area centred on the separator.
- While dragging a split, preview the target half with a 10 % accent overlay.
- No per-pane title bars (wasted rows); pane information lives in the tab tooltip.
- Focus policy: click-to-focus by default, optional focus-follows-mouse. Window-inactive state dims the tab bar and pane borders.
- Keyboard focus ring for widgets (palette, settings): 2 px accent outline with 2 px offset; never applied to the terminal grid.

State matrix:

| State | Fill | Border | Text |
|---|---|---|---|
| Active tab / pane | `surface` | accent 50 % | `text` |
| Inactive | transparent | `border` | `text-muted` |
| Hover | `surface-hover` | `border` | `text` |
| Pressed | accent 12 % | accent 50 % | `text` |
| Disabled | transparent | transparent | `text-muted` 40 % |

### 4.4 Context menu

Right-click on the terminal:

```
Copy                 Ctrl+Shift+C
Paste                Ctrl+Shift+V
Select All
──────────────────────────────
New Tab              Ctrl+Shift+T
Split Right          Ctrl+Shift+Enter
Split Down           Ctrl+Shift+Alt+Enter
Close Pane
──────────────────────────────
Find                 Ctrl+Shift+F
Open Settings…
Open Config File
```

- 240–280 px wide, 4 px padding, 8 px radius, 1 px border, shadow, 28 px item height, shortcut hints right-aligned.
- Disabled items when no selection; separators group verbs; no submenus deeper than one level.
- Keyboard navigable; Esc closes; position clamped to the screen; on Wayland use a proper popup grab.
- Right-click on a tab shows a tab menu (Rename, Duplicate, Move to New Window, Close).

### 4.5 Command palette

- `Ctrl+Shift+P`; centred overlay, 560 px wide, top 15 %, 8 px radius.
- Fuzzy search, grouped results (Actions, Themes, Settings, Tabs), keybinding hints on the right, recent commands first.
- Empty state shows the 6 most useful commands. Enter runs; arrows navigate; Esc closes.
- Commands: New Tab, Split, Close Pane/Tab, Search, Copy Mode, Toggle Light/Dark, Change Theme (live preview), Open Settings, Set Language, Reload Config, Quit.
- This is the discoverability layer that Ghostty lacks and Warp overdoes.

### 4.6 Search

- `Ctrl+Shift+F`; **overlay** in the top-right (420 px), so the grid never reflows.
- Input, previous/next, match count (`3/17`), case-sensitive, regex and whole-word toggles.
- All matches: accent at 20 %; active match: accent at 50 %; scroll to the active match; wrap-around.
- Search the scrollback asynchronously on a worker, chunked, cancellable, cap at ~10 000 matches; show progress only for very large buffers.
- Prefill with the current selection; Esc closes and restores the scroll position.

### 4.7 Settings UI

Hybrid model: **the file is canonical**, the GUI is a friendly editor.

- Sections: Appearance (theme, light/dark/auto, font, size, opacity, padding, tab bar), Keybindings (searchable table, record chord, conflict detection), Language, Advanced (raw file, effective values).
- Live preview; Save writes atomically with `toml_edit` (comments preserved), Revert discards, Reset restores defaults.
- Show "requires restart" badges; show `--check-config` diagnostics inline with line numbers.
- "Open config file" / "Open in editor" escape hatch for everything not exposed.
- Do not duplicate every option in the GUI. Basic options only; advanced users edit TOML.

### 4.8 Light/dark themes

- Default `theme = "auto"`: read the XDG portal `org.freedesktop.appearance` `color-scheme` (0 no preference, 1 dark, 2 light). KDE implements it.
- Never invert colours algorithmically: ship paired light/dark themes and validate contrast (UI text ≥ 4.5:1, large text ≥ 3:1).
- The terminal palette and the UI chrome switch together, but are separate token sets: a theme may have a dark terminal with a light chrome (rare) without breaking ANSI semantics.
- Keep `initial-color-theme` semantics available via explicit `theme = "..."` for users who want dark colours in a light desktop.

---

## 5. Typography

### 5.1 Legibility criteria for a terminal font

- Large x-height and open apertures (`a`, `e`, `s`, `c`) at 11–12 pt.
- Unambiguous `0/O`, `1/l/I`, `5/S`, `2/Z`, `rn/m`.
- Balanced braces/brackets and a clear `:`/`;`/`.` distinction.
- Box-drawing and block glyphs that connect seamlessly; Powerline/Nerd glyph coverage or a fallback plan.
- True italics and a bold that does not blur at small sizes.
- Good FreeType hinting (Linux), consistent advance width, and broad Unicode fallback.
- OFL/permissive licence and a reasonable file size (bundle at most regular/bold/italic/bold-italic).

Test string: `0O 1lI| 5S 2Z rn m {}[]() <> != => -> :: ;; ,, .. " ' ` ~ ^` plus `┌─┐│└─┘├┼┤` and Powerline separators.

### 5.2 Candidate fonts

| Font | Personality | Good for | Caveat |
|---|---|---|---|
| **JetBrains Mono** | Tall x-height, generous spacing, ligatures | Default; code and terminals | Rounded look; slightly wide |
| Cascadia Code | Friendly, Powerline glyphs, ligatures | Users coming from Windows Terminal | Has a no-ligature sibling (Cascadia Mono) |
| Iosevka | Narrow, highly customisable | Dense terminals, many columns | Narrow glyphs can hurt at 9–10 pt |
| Fira Code | Ligature-first, recognisable | Developers who love ligatures | Ligatures can break TUIs and cursor math |
| Hack | Classic, clean, no ligatures | Conservative setup | Less distinctive |
| IBM Plex Mono | Humanist, true italics | Editorial/dark themes | Wider; italics shift the eye |
| Source Code Pro | Neutral, well hinted | Cross-platform consistency | Generic feel |

### 5.3 Recommendation

- Default: **JetBrains Mono 11.5 pt, line-height 1.25**, padding 8 px, ligatures **off** (opt-in per font). Bundle it (OFL) so cell metrics are identical on every machine; use fontconfig only for missing glyphs.
- Expose `family`, `size`, `line-height`, `ligatures`, `fallback`; add a font picker with a live preview in Settings.
- Fallback chain: chosen mono → `Noto Sans Mono` → `Noto Sans Symbols 2` → `Noto Color Emoji` → fontconfig `monospace`.
- Test at 100 %, 125 % and 150 % scaling and on a 1080p screen with 80–120 columns.

---

## 6. Application icon

### 6.1 Constraints

- Must read at **16 px** in a taskbar/tray and at **22–24 px** in KDE.
- One silhouette, two colours, no text, no thin strokes, no gradients below 32 px.
- Test on Breeze dark/light and Layan backgrounds, and in the task switcher.

### 6.2 Three directions

1. **Prompt monogram (recommended):** a lowercase `m` built from three 2 px stems, the last stem replaced by a filled cursor block. It reads as both "cacharrito" and a prompt with a cursor. At 16 px use two stems + cursor.
2. **Double chevron + cursor:** `»` + block cursor = "send/execute". More dynamic, but risks looking like a generic "fast forward".
3. **Terminal tile with a warm notch:** rounded square with a negative-space prompt and an ember corner. Safe but closer to existing terminal icons.

### 6.3 Deliverables and identity

- Full-colour: SVG master + PNGs at 16/22/24/32/48/64/128/256/512.
- Symbolic/monochrome variant for KDE (`cacharrito-symbolic.svg`) using `currentColor`.
- Install to `hicolor/{scalable,16x16,...,symbolic}/apps/cacharrito.svg|png`.
- Palette: ink `#16130F`, ember `#E86A33`, paper `#FAF6EF`; no purple-blue gradient (generic terminal), no ghost (Ghostty), no arrow (Warp).
- Test matrix: 16 px on light, dark, and busy wallpapers; 32 px in KDE "About"; monochrome at 16 px.

---

## 7. KDE Plasma integration

### 7.1 Windowing and decorations

- **Default to server-side decorations (SSD)** so Breeze/Layan titlebars look native; offer `decorations = "client"` for a unified tab+titlebar and `"none"` for tiling users.
- If client-side (CSD): 32 px titlebar, 16 px buttons, honour KWin's button layout (`kwinrc`, `[org.kde.kdecoration2] ButtonsOnLeft/ButtonsOnRight`) and the active colour scheme.
- Wayland app id must match the `.desktop` file for icon grouping. Use `io.github.javicordero.Cacharrito` (reverse DNS, Flathub-friendly) and `io.github.javicordero.Cacharrito.desktop`.
- Do not rely on blur protocols; default opacity 1.0, treat blur as optional eye candy.

### 7.2 Colours, accent and light/dark

- Light/dark: XDG desktop portal `org.freedesktop.appearance color-scheme` (KDE implements it).
- Accent: read `~/.config/kdeglobals` `[Colors:Selection] BackgroundNormal` (fallback `[Colors:Window]`) when `accent = "auto"`; use it for focus/selection chrome only, **never** to recolor ANSI slots.
- `theme = "system"` may map chrome surfaces from `[Colors:Window]`/`[Colors:View]`, but keep the terminal palette from Cacharrito themes.
- Breeze: dense, mostly square, blue accent. Layan: darker, softer, rounded. Match radius and density to the active decoration when CSD; keep the terminal content unstyled by the theme.

### 7.3 Fonts and icons

- Chrome: the KDE UI font (Noto Sans on default KDE) via fontconfig. Grid: the terminal mono font. Never mix them inside one surface.
- Icons: symbolic, monochrome, 16/24 px, 1.5 px stroke, `currentColor`; fall back to a bundled Lucide-like set.
- Use KDE's icon theme when available (`breeze`, `breeze-dark`), else bundled.

### 7.4 Clipboard, notifications and DPI

- Support clipboard and PRIMARY selection (middle-click paste) on Wayland; KDE's clipboard manager then works normally.
- Bell/command-finished notifications via `org.freedesktop.Notifications` (KDE toast); keep `bell = "visual" | "notification" | "none"`.
- Fractional scaling: snap 1 px lines to physical pixels; test 125 %/150 %; use the compositor scale for the cell grid and the UI, not a fixed DPI.
- Drag & drop: text and file paths (quote paths with spaces).

---

## 8. Cacharrito visual identity

**Concept: "Ember & Ink"** — warm, direct, Latin; the opposite of the cold blue-purple terminal default.

Tokens (dark):

```
bg        #16130F    surface   #1E1A15    surface-hover #28231C
border    #332C24    text      #EFE7DB    text-muted    #A89C8C
accent    #E86A33    accent-hover #F07C46
success   #8AA65A    warning   #D9A441    danger        #E05A47
```

Light: `bg #FAF6EF`, `surface #FFFFFF`, `border #E4DBCC`, `text #1C1916`, `muted #6B6156`, `accent #C24E1F` (darker for contrast).

- **Wordmark:** lowercase `cacharrito` in a mono face, with a block cursor after it (`cacharrito▮`) as the lockup; the icon is the `m` mark.
- **Voice:** Spanish-first, bilingual UI, short labels, no exclamation marks, no AI-toy tone.
- **Motion:** 120–160 ms ease-out; no bounce; terminal content never animates.
- **Iconography:** 1.5 px stroke, rounded caps, monochrome.
- **Differentiation:** no purple gradient, no ghost, no arrow, no block-based output model. The accent bar under the active tab and the ember cursor are enough signature.

---

## 9. Risks and open questions

| Risk | Impact | Mitigation |
|---|---|---|
| Rune lacks popups, IME, portal or clipboard hooks | Context menu, settings, search blocked | Spike these first; fallbacks: palette-only actions, `zbus` for portals |
| Wayland CSD vs SSD mismatch | Visual inconsistency across KDE themes | SSD default; CSD optional with KDE metrics |
| Fractional scaling blurs 1 px lines | Cheap-looking UI at 125/150 % | Snap to physical pixels; test matrix |
| Partial config writes during save | Broken reload or lost settings | Watch directory, debounce, parse retry, last-known-good |
| Settings UI destroys comments | User trust and dotfile damage | `toml_edit`, atomic rename, one backup |
| Font fallback changes metrics | Misaligned grid | Bundle default font; fallback only for missing glyphs |
| Alacritty theme schema drift | Compatibility breaks | Accept a documented subset; ignore unknown keys |
| Translation length | Clipped labels | Short strings, pseudo-localisation, flexible layout |
| Icon illegible at 16 px | Weak first impression | Simplified small variant; test on real backgrounds |
| Option sprawl | Maintenance burden | Small opinionated surface; document defaults |

Open questions:

1. Tabs in the titlebar (CSD) or below it (SSD) by default?
2. Does Rune render real popup surfaces on Wayland, or do we fake menus in-window?
3. Bundle JetBrains Mono or depend on system fonts?
4. Is Alacritty theme compatibility worth the coupling, or should themes be native-only?
5. Settings GUI in v1, or file + `--check-config` first?
6. Accent: always Cacharrito ember, or follow KDE when available?

---

## 10. Sources

Inspected 2026-12-11:

- Alacritty: `extra/man/alacritty.5.scd` (TOML, XDG paths, `[general] import`, `live_config_reload`).
- WezTerm: `docs/config/files.md`, `docs/config/fonts.md` (Lua, watched config, `Ctrl+Shift+R`).
- kitty: `docs/conf.rst`, `kitty/options/definition.py` (`include`, auto reload, `SIGUSR1`).
- foot: `doc/foot.ini.5.scd`, `doc/foot.1.scd`, `foot.ini`, `themes/` (INI, XDG paths, theme signals).
- Rio: `extra/man/rio.5.scd`, `rio-bindings.5.scd`, `rio-backend/src/config/` (TOML, XDG, live reload).
- Ghostty: `src/config/Config.zig` (`config.ghostty`, themes dir, `reload_config`).
- XDG Base Directory Specification; XDG desktop portal `org.freedesktop.appearance`.