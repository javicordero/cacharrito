# Using Cacharrito

**Status:** the `cacharrito` binary runs (`cargo run -p cacharrito`) with one terminal pane
backed by a real PTY. Commands and behaviours marked *planned* below are not implemented.

## Today

`cargo run -p cacharrito` opens the Rune window and starts your shell in one pane. Headless
captures use Rune tooling in a debug build: `cargo run -p cacharrito -- --scene terminal-daily --snap target/cacharrito-daily.png --size 720x290 --scale 1.5`.
This renders a scripted transcript. Standard release builds omit Rune tooling.
There is no argument parser of Cacharrito's own yet, so the planned flags in the table below are
not available. The desktop entry, icons, terminfo, shell integration and install scripts exist
in the repository (M11), but the package is unpublished and unvalidated on Arch.

## Planned command line

| Command | Purpose | State |
|---|---|---|
| `cacharrito` | Open a terminal window with one pane | Implemented (`cargo run -p cacharrito`) |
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
- Cacharrito uses your existing shell. In Bash, press Tab to complete commands and paths
  and Up to recall previous commands. Inline suggestions depend on the shell.

## Configuration and language

- User config: `$XDG_CONFIG_HOME/cacharrito/config.toml` (usually `~/.config/cacharrito/config.toml`).
  Themes: `$XDG_CONFIG_HOME/cacharrito/themes/*.toml`.
- Nothing is created on first run; `--init-config` (planned) will write a starting file.
- `language = "auto" | "en" | "es"`: English is the default, Spanish is shipped.
  `auto` resolves `LC_ALL` → `LC_MESSAGES` → `LANG`.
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
- [ ] Validate real usage on Arch + KDE Plasma + Wayland.
- [ ] Write install and usage notes from the real machine.
- [ ] Screenshots and a demo.