# Using Cacharrito

**Status:** the `cacharrito` binary runs (`cargo run -p cacharrito`) with tabs backed by a real
PTY each, a Rune tab bar and last-directory restore. Commands and behaviours marked *planned*
below are not implemented.

## Today

`cargo run -p cacharrito` opens the Rune window and starts your shell in one tab. Opening a
second tab shows the 32 px tab bar (`tab-bar = "auto"`); each tab has its own shell, state and
working directory, and new tabs inherit the active tab's directory. Cacharrito reopens in the
last working directory where it was closed (tracked from OSC 7 and, on Linux, `/proc`);
`--working-directory DIR` overrides it for that launch. Tab titles come from OSC 0/2, then the
directory name. The optional shell-integration snippets emit a clean title: the current folder
at the prompt (`~` in home, `/` at root) and the running command name while it executes.
Headless captures use Rune tooling in a debug build:
`cargo run -p cacharrito -- --scene terminal-daily --snap target/cacharrito-daily.png --size 720x290 --scale 1.5`.
Scenes `tabs-dark` and `tabs-light` show the tab bar in both bundled themes; narrow sizes
(`--size 360x220`) check truncation and scrolling. Standard release builds omit Rune tooling.
The desktop entry, icons, terminfo, shell integration and install scripts exist in the
repository (M11), but the package is unpublished and unvalidated on Arch.

## Command line

| Command | Purpose | State |
|---|---|---|
| `cacharrito` | Open a terminal window with one tab | Implemented (`cargo run -p cacharrito`) |
| `cacharrito --working-directory DIR` | Start in `DIR` (also `--working-directory=DIR`) | Implemented |
| `cacharrito -e <command>` | Run a command and exit with its status (needed by benchmarks) | Planned |
| `cacharrito --check-config` | Validate configuration: exit `0` valid, `2` invalid, `1` I/O error | Planned |
| `cacharrito --default-config` | Print the commented default configuration | Planned |
| `cacharrito --init-config` | Write an initial `config.toml` (never automatic) | Planned |
| `cacharrito --show-config` | Print effective values with their source (default/system/user/include/CLI) | Planned |
| `cacharrito --trace-latency=<file>` | Write key-to-present latency as CSV (benchmark instrumentation) | Planned |
| `cacharrito --help`, `cacharrito --version` | Standard help and version | Planned |

## Daily use

- Drag to select text. Ctrl+Shift+C copies only the selection; without one,
  the clipboard is left alone. Ctrl+Shift+V pastes. Ctrl+C goes to the shell.
- Scroll with the wheel or Shift+PageUp / Shift+PageDown. Typing or pasting
  returns to the live prompt. Ctrl+Plus, Ctrl+Minus and Ctrl+0 adjust the font.
- Tabs: `Ctrl+Shift+T` opens a tab, `Ctrl+Shift+W` closes the active tab, `Ctrl+Tab` /
  `Ctrl+Shift+Tab` and `Ctrl+PageDown` / `Ctrl+PageUp` cycle tabs. Click a tab to switch;
  click its × button (shown on the active or hovered tab) or middle-click it to close; click
  `+` to open one. Closing the last tab quits; a shell exiting closes its tab. Splits are not
  available yet.
- Cacharrito uses your existing shell. In Bash, press Tab to complete commands and paths
  and Up to recall previous commands. Inline suggestions depend on the shell. Keyboard focus
  stays on the terminal after clicking the tab bar.

## Configuration and language

- User config: `$XDG_CONFIG_HOME/cacharrito/config.toml` (usually `~/.config/cacharrito/config.toml`).
  Themes: `$XDG_CONFIG_HOME/cacharrito/themes/*.toml`.
- Session state: `$XDG_STATE_HOME/cacharrito/state.toml` stores only `last-cwd`
  (`schema-version = 1`, mode 0700/0600); corrupt, future or missing paths fall back silently.
- `general.working-directory` = `"last"` (default), `"home"` or `"inherit"`; the CLI path wins
  over explicit config, which wins over the stored last directory. Nothing in `config.toml` is
  created on first run; `--init-config` (planned) will write a starting file.
- `language = "auto" | "en" | "es"`: English is the default, Spanish is shipped.
  `auto` resolves `LC_ALL` → `LC_MESSAGES` → `LANG`.
- Directory tracking needs OSC 7 from the optional shell-integration snippets; on Linux the
  foreground process group's `/proc/<pgid>/cwd` is also used, and without either Cacharrito
  remembers the directory where the shell started. The snippets also emit clean folder and
  running-command titles (OSC 0); see [assets/shell-integration/README.md](../assets/shell-integration/README.md).
- See [CONFIG.md](CONFIG.md) and [KEYBINDINGS.md](KEYBINDINGS.md).

## TERM and terminfo

The repository ships a `cacharrito` terminfo entry (`assets/terminfo`). The UI currently
exports `TERM=xterm-256color`; using `TERM=cacharrito` when the entry is installed is pending.
`TERM_PROGRAM=cacharrito` and `COLORTERM=truecolor` are always set.

## Desktop integration

M11 assets exist: desktop entry `io.github.javicordero.Cacharrito.desktop` (final reverse-DNS
pending confirmation, Q2), hicolor icons, terminfo, shell integration, install/uninstall
scripts and an unpublished PKGBUILD template. They are not validated on Arch yet. For now,
launch the app from a terminal with `cargo run -p cacharrito`.

## Pending

- [x] First runnable build (M5): window, terminal surface and PTY.
- [x] Drag selection, copy/paste, scrollback and basic shortcuts.
- [x] Tabs (open/switch/close, visual bar, shortcuts, per-tab sessions), last-cwd restore and
  `--working-directory`; split panes remain deferred.
- [ ] Validate real usage on Arch + KDE Plasma + Wayland.
- [ ] Write install and usage notes from the real machine.
- [ ] Screenshots and a demo.