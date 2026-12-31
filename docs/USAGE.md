# Using Cacharrito

**Status:** the `cacharrito` binary runs (`cargo run -p cacharrito`) with tabs backed by a real
PTY each, a Rune tab bar and last-directory restore. Commands and behaviours marked *planned*
below are not implemented.

## Today

`cargo run -p cacharrito` opens the Rune window and starts your shell in one tab. Opening a
second tab shows the 32 px tab bar (`tab-bar = "auto"`); each tab has its own shell, state and
working directory, and new tabs inherit the active tab's directory. Cacharrito reopens in the
last working directory where it was closed (OSC 7, Windows OSC 9;9 or Linux `/proc`);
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
- `Ctrl+Shift+F` searches the scrollback (literal text): type to find, Enter
  jumps to the next match, Shift+Enter to the previous one, and Esc closes
  the search and returns to the live prompt. Keys typed while the search
  bar is open never reach the shell.
- `Ctrl+click` opens a link under the cursor and nothing else: OSC 8
  hyperlinks (shown underlined) and plain-text `http://`/`https://` URLs
  open with the system handler, `file://` URLs and local paths (absolute,
  `~/...`, or relative to the pane's directory) with the default
  application. Other schemes (`javascript:`, `data:`, ...) are never
  opened. A plain click still selects text, and Ctrl+click never sends
  anything to the shell.
- Splits: `Ctrl+Shift+Enter` splits the focused pane in half to the right,
  with its own shell starting in the same directory. Click a pane to focus
  it, or use `F6` / `Shift+F6` to cycle focus; typing always goes to the
  focused pane. Drag the divider between panes to resize them (the new
  size applies when you release). `Ctrl+Shift+Backspace` closes the
  focused pane; when a shell exits, only its pane closes and its space
  goes to the sibling, so the tab and window stay open. The tab label
  follows the focused pane. `split-down` exists as a bindable action
  (no default chord).
- Settings: click the gear button at the right end of the tab bar (or press
  `Ctrl+Comma`) to open the in-window settings panel, in the style of Capturador:
  a sidebar (Appearance, Terminal, Notifications, Updates, Configuration file) and
  rows with the value on the right. `Tab` moves between the sidebar and the rows,
  arrows change values, `Esc` closes back to the terminal. Every change is
  validated first and saved to `config.toml` preserving comments (one backup); an
  invalid value shows the diagnostics in the panel and writes nothing. Theme,
  language, font size and the notification switches apply at once; the default
  shell applies to new tabs and panes (open panes keep theirs); decorations and
  startup mode still need a restart. A file with a newer `schema-version` opens
  read-only: the panel explains and refuses to save. **Close** is the panel's
  main button, filled with the theme accent; the other buttons use a quieter
  fill. The Updates section drives the shared `rune-updater` only on managed
  installs; source builds explain the
  `git pull` path instead of showing a dead control. On a managed install with
  a staged update, a compact localized pill with a down-arrow and "Update"
  sits next to the settings gear in the tab bar (no dismiss button; the
  version only appears in the pill's help text): clicking it installs the
  signed update and restarts once every pane is back at a prompt; while a
  command is still running it stays as "Pending", installs on quit if the
  app is closed first, and
  restarts as soon as all panes go idle.
- Finished-command marks: with `notifications.enabled` (default off), a tab whose
  command ran at least `notifications.after-seconds` (default 10 s, timed with the
  OSC 133 `C`/`D` marks from the shell snippets) and finished while hidden shows
  an accent dot; entering the tab clears it. `notifications.system` is reserved
  and currently has no effect: system notifications come in a later phase.
- Tabs can be renamed by hand: double-click a tab in the tab bar, type
  the new name, and press Enter (Esc cancels). A manual name overrides
  the shell-provided title and the directory name, in the tab itself and
  in the window title, and it survives pane switches inside a split and
  config hot-reloads. Confirming an empty name clears it and returns to
  the automatic title. Manual names live only in memory: they are lost
  when the app restarts.
- Tabs: `Ctrl+Shift+T` opens a tab, `Ctrl+Shift+W` closes the active tab, `Ctrl+Tab` /
  `Ctrl+Shift+Tab` and `Ctrl+PageDown` / `Ctrl+PageUp` cycle tabs. Click a tab to switch;
  click its × button (shown on the active or hovered tab) or middle-click it to close; click
  `+` to open one. Closing the last tab quits; a shell exiting closes its pane (and its tab
  when it was the last pane).
- Cacharrito uses your existing shell. In Bash, press Tab to complete commands and paths
  and Up to recall previous commands. Inline suggestions depend on the shell. Keyboard focus
  stays on the terminal after clicking the tab bar.
- Suggestions are shell-side only (no terminal-side ghost): with Bash, ble.sh is the
  opt-in line editor if you already installed it yourself; with pwsh, the optional
  pwsh.ps1 snippet enables PSReadLine Predictive IntelliSense (HistoryAndPlugin,
  inline view) only when TERM_PROGRAM=cacharrito. Keys to accept (Right/Ctrl+f,
  Alt+Right for a word in ble.sh) are forwarded as modified xterm sequences. In
  ble.sh, `ble-face auto_complete=fg=244` after the attach line (only when
  `TERM_PROGRAM=cacharrito`) makes the ghost muted grey on the default background
  instead of ble.sh's light default block, and binding Tab/C-i in ble.sh's
  `auto_complete` keymap lets Tab accept a visible suggestion while Tab without
  one still opens completion (verified in a PTY on Arch Linux); the pwsh side is
  **pending validation on the real Arch machine (E3b)**. See
  [assets/shell-integration/README.md](../assets/shell-integration/README.md).

## Windows

Windows 11 is a supported development host and a secondary, usable target (the primary
target remains Arch + KDE + Wayland). There is no installer yet: build from source with
`cargo run -p cacharrito` in PowerShell, or copy `target\release\cacharrito.exe` anywhere
and run it directly (unsigned, so SmartScreen may warn). See
[BUILD.md](BUILD.md#running-on-windows-from-source) for prerequisites and the manual
Windows smoke checklist.

- The default shell is `pwsh` when installed, otherwise Windows PowerShell, otherwise
  `%COMSPEC%` (`cmd`). Set `[general] shell` to override it, e.g.
  `shell = '"C:\Program Files\PowerShell\7\pwsh.exe" -NoLogo'`.
- User config lives in `%APPDATA%\cacharrito\config.toml`; last-directory state in
  `%LOCALAPPDATA%\cacharrito\state.toml`. The configuration file is optional.
- Copy/paste are Ctrl+Shift+C / Ctrl+Shift+V, as everywhere. Right-click does not paste,
  and Alt+Space belongs to the Windows system menu. Ctrl+C still goes to the shell.
- If JetBrains Mono is not installed, the grid falls back to Cascadia Mono, then Consolas.
- `language = "auto"` cannot see the Windows UI language and starts in English; set
  `language = "es"` for Spanish.
- Interactive PowerShell reports the current local folder at each prompt. After `cd`,
  wait for the next prompt. New tabs and the next launch use that folder by default.
  Cacharrito leaves `$PROFILE` and PSReadLine settings untouched. Set
  `powershell-cwd = false` under `[general]` to disable the hook for future shells.
- Interactive `cmd.exe` also reports the current folder automatically. Cacharrito
  prefixes the session's `PROMPT` with an invisible directory report. Set
  `cmd-cwd = false` under `[general]` to disable it. Replacing `PROMPT` during the
  session removes the report.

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
- Directory tracking accepts OSC 7 and Windows OSC 9;9. Linux also uses the foreground
  process group's `/proc/<pgid>/cwd`. Without a directory report Cacharrito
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
  `--working-directory`; split panes side by side in a tab.
- [ ] Validate real usage on Arch + KDE Plasma + Wayland.
- [ ] Write install and usage notes from the real machine.
- [x] Screenshots (`docs/assets/app-*.png`, headless scenes).
- [ ] A demo video is still pending.
