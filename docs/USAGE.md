# Using Mandao

**Status:** the `mandao` binary runs (`cargo run -p mandao`) with one terminal pane
backed by a real PTY. Commands and behaviours marked *planned* below are not implemented.

## Today

`cargo run -p mandao` opens the Rune window and starts your shell in one pane. Headless
captures use Rune's tooling: `--list-scenes`, `--snap --scene <name>` and `--headless`.
There is no argument parser of Mandao's own yet, so the planned flags in the table below are
not available. The desktop entry, icons, terminfo, shell integration and install scripts exist
in the repository (M11), but the package is unpublished and unvalidated on Arch.

## Planned command line

| Command | Purpose | State |
|---|---|---|
| `mandao` | Open a terminal window with one pane | Implemented (`cargo run -p mandao`) |
| `mandao -e <command>` | Run a command and exit with its status (needed by benchmarks) | Planned |
| `mandao --check-config` | Validate configuration: exit `0` valid, `2` invalid, `1` I/O error | Planned |
| `mandao --default-config` | Print the commented default configuration | Planned |
| `mandao --init-config` | Write an initial `config.toml` (never automatic) | Planned |
| `mandao --show-config` | Print effective values with their source (default/system/user/include/CLI) | Planned |
| `mandao --trace-latency=<file>` | Write key-to-present latency as CSV (benchmark instrumentation) | Planned |
| `mandao --help`, `mandao --version` | Standard help and version | Planned |

## Intended daily use

The list below is the v1 intent; today only the single pane, keyboard input and the core-side pieces are wired in the UI.

- One window with tabs and split panes; each pane is a real PTY running your shell.
- Tabs and panes: create, close, switch, reorder, rename, split horizontally/vertically,
  directional focus and resize.
- Scrollback, selection (cell/word/line/block), copy/paste, primary selection on Wayland.
- Search the scrollback (worker-backed, cancellable).
- Mouse, focus and bracketed-paste modes are forwarded to the running application; the Kitty
  keyboard protocol is supported when an application enables it.
- OSC 7 (cwd), OSC 8 (hyperlinks, never auto-opened), OSC 52 (copy-only, reads denied) and
  OSC 133 (shell integration) are handled by Mandao's OSC router; the UI actions that consume
  them (opening links, clipboard, prompt marks) are pending.
- Configuration and themes reload live; on error the last good configuration stays active
  with a banner.

## Configuration and language

- User config: `$XDG_CONFIG_HOME/mandao/config.toml` (usually `~/.config/mandao/config.toml`).
  Themes: `$XDG_CONFIG_HOME/mandao/themes/*.toml`.
- Nothing is created on first run; `--init-config` (planned) will write a starting file.
- `language = "auto" | "en" | "es"`: English is the default, Spanish is shipped.
  `auto` resolves `LC_ALL` → `LC_MESSAGES` → `LANG`.
- See [CONFIG.md](CONFIG.md) and [KEYBINDINGS.md](KEYBINDINGS.md).

## TERM and terminfo

The repository ships a `mandao` terminfo entry (`assets/terminfo`). The UI currently
exports `TERM=xterm-256color`; using `TERM=mandao` when the entry is installed is pending.
`TERM_PROGRAM=mandao` and `COLORTERM=truecolor` are always set.

## Desktop integration

M11 assets exist: desktop entry `io.github.javicordero.Mandao.desktop` (final reverse-DNS
pending confirmation, Q2), hicolor icons, terminfo, shell integration, install/uninstall
scripts and an unpublished PKGBUILD template. They are not validated on Arch yet. For now,
launch the app from a terminal with `cargo run -p mandao`.

## Pending

- [x] First runnable build (M5): window, terminal surface and PTY.
- [ ] Mandao's own CLI flags and keybinding/action dispatch.
- [ ] Tabs, splits, selection, search UI, clipboard, settings and context menu.
- [ ] Validate real usage on Arch + KDE Plasma + Wayland.
- [ ] Write install and usage notes from the real machine.
- [ ] Screenshots and a demo.