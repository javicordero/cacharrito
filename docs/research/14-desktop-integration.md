# Desktop integration: Wayland, KDE Plasma, packaging, shell

Research note for Cacharrito (native terminal emulator, Rust + Rune).
Target: Arch Linux, KDE Plasma 6, Wayland session. Host used for this note:
Windows; everything below is a specification/checklist, not a claim that Rune
already exposes these protocols.

Canonical identifiers used in this document:

- binary: `cacharrito`
- app id / desktop file / icon name: `org.example.Cacharrito` (placeholder;
  replace it with the final reverse-DNS id and keep it identical everywhere,
  including case)

## 1. Wayland protocols a terminal needs

Cacharrito is a Wayland client. Rune owns the `wl_display` connection, the
surface and the event loop; Cacharrito must not open a second Wayland connection
for integration features. If Rune does not expose a protocol, the fix is in
Rune or in a platform layer on top of Rune's handles, not a parallel
`wl_display_connect()`.

| Protocol (interfaces) | Terminal use | Priority | If unavailable |
|---|---|---|---|
| `xdg-shell` (`xdg_wm_base`, `xdg_surface`, `xdg_toplevel`, `xdg_popup`) | toplevel window, `app_id`, title, menus/context menus | P0 | cannot run as a normal window |
| `wl_seat`, `wl_keyboard`, `wl_pointer` | keyboard/IME focus, mouse, selection | P0 | no input |
| `wl_data_device_manager` (`wl_data_device`, `wl_data_source`, `wl_data_offer`) | clipboard and drag-and-drop | P0 | no clipboard/DnD |
| `wl_output` (+ `zxdg_output_manager_v1` when available) | scale, size, monitor name/position | P0/P1 | wrong placement or scale |
| `zxdg_decoration_manager_v1` | server-side vs client-side decorations | P1 on KDE | draw own decorations or none |
| `wp_fractional_scale_manager_v1` + `wp_viewporter` | fractional HiDPI (125%, 150%, ...) | P1 | integer scale only, blurry text |
| `zwp_text_input_manager_v3` | IME (CJK, dead keys, compose) | P1 | xkb compose only |
| `zwp_primary_selection_device_manager_v1` | middle-click paste / select-to-copy | P2 | no primary selection |
| `xdg_activation_v1` | raise/focus from a second instance or notification | P2 | focus stealing prevention may block |
| `zwp_idle_inhibit_manager_v1` | keep screen awake while a long command runs | P2 (opt-in) | screen may blank |
| `wp_cursor_shape_manager_v1` | I-beam/text cursor | P2 | load cursor theme manually |
| `xdg_toplevel_icon_manager_v1` | per-window icon | P3 | KWin uses the `.desktop` icon |
| `wp_presentation` | frame timing / latency | P3 | render with timer |
| `wp_single_pixel_buffer_manager_v1` | solid-color backgrounds | P3 | allocate a buffer |
| `zwp_keyboard_shortcuts_inhibit_manager_v1` | grab compositor shortcuts only if explicitly needed | P3 | compositor wins |
| `zwp_linux_dmabuf_v1` / `wl_drm` | GPU buffer sharing | renderer-dependent | software/shared memory |

Not needed by the terminal client:

- `zwp_input_method_v2`: that is the IME server side (fcitx5/ibus); clients
  use `text-input-v3`.
- `zwlr_layer_shell_v1`: only for panels/backgrounds, not a normal terminal
  window.
- `zwlr_data_control_manager_v1`: clipboard managers use it; a terminal
  uses `wl_data_device`.
- `xdg-desktop-portal` for clipboard: the portal is for settings,
  notifications and file pickers, not the clipboard data path.

### 1.1 Protocol notes

`xdg-shell`

- Set a stable `app_id` before the first commit. It must match the desktop
  file basename for KDE task-manager grouping and icon lookup.
- Update the title from OSC 0/2, but strip control characters and cap the
  length.
- Respond to `xdg_wm_base.ping` with `pong`; KWin may treat a non-responsive
  client as hung.
- Use `xdg_popup` for context menus so they are positioned correctly.

`zxdg_decoration_manager_v1`

- Create `zxdg_toplevel_decoration_v1`, call `set_mode` and handle the
  `configure` event. KWin can provide server-side decorations (Breeze
  titlebar); GNOME typically forces client-side.
- Never draw client-side decorations while the compositor configured
  server-side mode, or the window gets two titlebars.
- On KDE, server-side decorations match the desktop; a terminal with tabs may
  still prefer CSD plus an app-drawn tab strip. Make it configurable.

`wp_fractional_scale_v1` + `wp_viewporter`

- `preferred_scale` is in 120ths: 120 = 1.0, 150 = 1.25, 180 = 1.5.
- Render at `buffer_scale = ceil(preferred_scale / 120)` and set the viewport
  destination to the logical surface size. Without the viewport the surface
  is the wrong logical size.
- Compute cell metrics in physical pixels and derive logical coordinates by
  dividing by the fractional scale. Accumulated rounding is the main source
  of gaps between cells and misplaced cursors/IME popups.
- Test 125%, 150%, 175%, mixed-DPI monitors, and cursor position at the right
  and bottom edges.

`text-input-v3`

- `enable` on keyboard focus, `set_cursor_rectangle` in surface-local logical
  coordinates, then `commit`; render `preedit_string` with an underline and
  insert only `commit_string` into the PTY.
- The preedit must not be written to the shell. Reserve cells for it and keep
  the real cursor position unchanged until commit.
- KWin implements the compositor side of `text-input-v3` and talks to
  fcitx5/ibus. Verify with a CJK IME, dead keys and compose sequences.

Clipboard and primary selection

- Offer at least `text/plain;charset=utf-8`, `text/plain`, `UTF8_STRING` and
  `STRING`; prefer UTF-8 when pasting.
- A `wl_data_source` only exists while the app serves it. Keep serving until
  `cancelled`/`dnd_drop_performed`, and move large transfers off the UI thread
  (pipe fd) so a big copy does not freeze the terminal.
- Primary selection is a separate device (`zwp_primary_selection_*`); middle
  click pastes it. Some toolkits expose the older `gtk_primary_selection`
  protocol instead.
- Respect bracketed paste mode: wrap pasted text in `ESC[200~` / `ESC[201~`
  when the application enabled it.

Drag and drop

- `wl_data_device` handles both clipboard and DnD. Accept `text/uri-list`
  (percent-decoded file paths), `text/plain;charset=utf-8` and `text/plain`.
- Shell-quote paths before inserting them into the command line; never
  execute dropped content.
- Dragging a selection out of the terminal (`start_drag`) is optional.

Activation

- `xdg_activation_v1.get_activation_token` returns a token via the `done`
  event; call `activate(token, surface)` promptly (tokens are one-shot).
- Launchers pass `XDG_ACTIVATION_TOKEN` in the environment. Consume it for
  the first window and remove it from the shell's environment.
  `StartupNotify=true` in the desktop file is part of this handshake.
- KWin's focus-stealing prevention is the reason a second instance may open
  behind the current window without a token.

Idle inhibit

- Create `zwp_idle_inhibitor_v1` only while the user asked for it (for
  example "inhibit while a command is running" or a presentation). Destroy
  it when the condition ends; do not inhibit by default.

Toplevel icon

- `xdg_toplevel_icon_v1` is newer and compositor support varies. KWin's
  primary association mechanism is `app_id` -> desktop file -> `Icon=`.
  Implement the protocol only if Rune exposes it cheaply; the `.desktop`
  icon is the baseline.

Cursor

- `wp_cursor_shape_manager_v1` with the `text` shape is enough for the
  terminal grid. If the compositor lacks it, load the cursor theme with
  libwayland-cursor (`wl_cursor_theme_load`) and set `wl_pointer.set_cursor`.

## 2. KDE Plasma integration

### 2.1 Application identity and `.desktop`

Install path:

- user: `$XDG_DATA_HOME/applications/org.example.Cacharrito.desktop`
  (normally `~/.local/share/applications/`)
- system/package: `/usr/share/applications/org.example.Cacharrito.desktop`

Example:

```ini
[Desktop Entry]
Type=Application
Version=1.5
Name=Cacharrito
GenericName=Terminal Emulator
Comment=Native terminal emulator built with Rust and Rune
Exec=cacharrito
Icon=org.example.Cacharrito
Terminal=false
Categories=System;TerminalEmulator;
Keywords=terminal;console;shell;prompt;
StartupNotify=true
StartupWMClass=org.example.Cacharrito
Actions=NewWindow;

[Desktop Action NewWindow]
Name=New Window
Exec=cacharrito
```

Notes:

- `Terminal=false` means "this app is a GUI"; `Terminal=true` would mean
  "run this CLI inside a terminal", which is wrong here.
- The `.desktop` basename must equal the Wayland `app_id`. KWin uses
  `app_id` for grouping and icon lookup; `StartupWMClass` is the
  X11/XWayland hint, so keep it consistent rather than contradictory.
- `Path=` (optional) sets the launcher's working directory. Prefer an
  explicit `--working-directory` argument for "open terminal here".
- Validate with `desktop-file-validate org.example.Cacharrito.desktop`.
- Refresh caches: `update-desktop-database ~/.local/share/applications` and
  `kbuildsycoca6` (Plasma 6; `kbuildsycoca5` on Plasma 5). Plasma usually
  watches the directory, but a manual rebuild helps after packaging.

### 2.2 Icons

Use the hicolor theme; it is the fallback inherited by Breeze and every
other theme:

```
/usr/share/icons/hicolor/16x16/apps/org.example.Cacharrito.png
/usr/share/icons/hicolor/22x22/apps/org.example.Cacharrito.png
/usr/share/icons/hicolor/24x24/apps/org.example.Cacharrito.png
/usr/share/icons/hicolor/32x32/apps/org.example.Cacharrito.png
/usr/share/icons/hicolor/48x48/apps/org.example.Cacharrito.png
/usr/share/icons/hicolor/64x64/apps/org.example.Cacharrito.png
/usr/share/icons/hicolor/128x128/apps/org.example.Cacharrito.png
/usr/share/icons/hicolor/256x256/apps/org.example.Cacharrito.png
/usr/share/icons/hicolor/scalable/apps/org.example.Cacharrito.svg
```

- `Icon=` in the desktop file must equal the icon basename
  (`org.example.Cacharrito`).
- 22/24 px are used by panels, 32/48 px by the task manager, 128/256 px by
  the launcher. A scalable SVG plus a few PNG sizes is enough; do not ship a
  full icon theme and do not install into `breeze/`.
- `gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor` is optional
  (KDE reads the directories; skip it if hicolor has no `index.theme`).
- A monochrome `org.example.Cacharrito-symbolic` icon is optional for
  symbolic contexts.

### 2.3 Dark/light color scheme through the portal

Use `org.freedesktop.portal.Settings` on the session bus
(`org.freedesktop.portal.Desktop`, path `/org/freedesktop/portal/desktop`):

```sh
gdbus call --session --dest org.freedesktop.portal.Desktop \
  --object-path /org/freedesktop/portal/desktop \
  --method org.freedesktop.portal.Settings.Read \
  org.freedesktop.appearance color-scheme
# (uint32 1,)  -> 0 no preference, 1 prefer dark, 2 prefer light
```

- Also watch `SettingChanged(namespace, key, value)`.
- `org.freedesktop.appearance accent-color` (`(ddd)`, RGB 0..1) is optional;
  use it for chrome if desired, never to rewrite the ANSI palette.
- If the portal is unavailable, fall back to an explicit Cacharrito setting.
  A last-resort KDE-only fallback is
  `kreadconfig6 --file kdeglobals --group General --key ColorScheme`, but do
  not parse theme files.
- Policy: "follow system" may change window chrome and the default profile;
  the terminal's ANSI palette and contrast choices stay user-controlled.

### 2.4 Notifications

Use the freedesktop notification service (`org.freedesktop.Notifications`),
which Plasma implements:

```sh
notify-send -a Cacharrito -i org.example.Cacharrito -u normal "Cacharrito" "Build finished"
```

- `Notify(app_name, replaces_id, app_icon, summary, body, actions, hints,
  expire_timeout)`; useful hints: `desktop-entry` = `org.example.Cacharrito`,
  `urgency` (0/1/2), `category`.
- Use cases: bell (only if enabled), command finished while the window is
  unfocused (requires OSC 133 exit status), paste/clipboard failures.
- Rate-limit notifications and never let terminal output spam them. Plasma's
  "Do Not Disturb" mode handles suppression; do not bypass it.
- OSC 9/777 notification requests from applications are untrusted text:
  sanitize, rate-limit, and make them opt-in.

### 2.5 KDE detection

Only for optional behavior; do not fork the core terminal:

```sh
XDG_CURRENT_DESKTOP=KDE
KDE_FULL_SESSION=true
KDE_SESSION_VERSION=6
XDG_SESSION_TYPE=wayland
```

`XDG_CURRENT_DESKTOP` can contain a colon-separated list; parse it rather
than comparing the whole string.

## 3. Installation, uninstallation and packaging

### 3.1 Filesystem layout

| Item | User install | System/package install |
|---|---|---|
| binary | `~/.local/bin/cacharrito` or `~/.cargo/bin/cacharrito` | `/usr/bin/cacharrito` |
| desktop file | `~/.local/share/applications/org.example.Cacharrito.desktop` | `/usr/share/applications/org.example.Cacharrito.desktop` |
| icons | `~/.local/share/icons/hicolor/...` | `/usr/share/icons/hicolor/...` |
| terminfo | `~/.terminfo/c/cacharrito` | `/usr/share/terminfo/c/cacharrito` |
| shell integration | `~/.local/share/cacharrito/shell-integration/` | `/usr/share/cacharrito/shell-integration/` |
| config | `~/.config/cacharrito/` | defaults in `/etc/cacharrito/`, user config in XDG_CONFIG_HOME |

Respect `XDG_DATA_HOME`, `XDG_DATA_DIRS`, `XDG_CONFIG_HOME` and `DESTDIR`.

### 3.2 `cargo install`

```sh
cargo install --path . --locked
# or, without touching ~/.cargo/bin:
cargo install --path . --locked --root "$HOME/.local"
```

- Default binary goes to `~/.cargo/bin/cacharrito`; `--root ~/.local` puts it in
  `~/.local/bin/cacharrito`. Make sure that directory is in `PATH`.
- `cargo uninstall cacharrito` removes only the binary.
- `cargo install` does **not** install the desktop file, icons, terminfo or
  shell snippets. Pair it with `scripts/install-assets.sh`, or use the
  install script below.

### 3.3 Reproducible install/uninstall scripts

`scripts/install.sh` (user-local by default; `PREFIX=/usr DESTDIR=...` for
packaging):

```bash
#!/usr/bin/env bash
set -euo pipefail

repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
binary="${BINARY:-$repo_dir/target/release/cacharrito}"
prefix="${PREFIX:-$HOME/.local}"
datadir="${XDG_DATA_HOME:-$HOME/.local/share}"
bindir="${BINDIR:-$prefix/bin}"
app_id="org.example.Cacharrito"

[[ -x "$binary" ]] || { echo "build first: cargo build --release --locked" >&2; exit 1; }

install -Dm755 "$binary" "$bindir/cacharrito"
install -Dm644 "$repo_dir/assets/desktop/$app_id.desktop" \
  "$datadir/applications/$app_id.desktop"
install -Dm644 "$repo_dir/assets/icons/$app_id.svg" \
  "$datadir/icons/hicolor/scalable/apps/$app_id.svg"
for size in 16 22 24 32 48 64 128 256; do
  install -Dm644 "$repo_dir/assets/icons/${size}x${size}/$app_id.png" \
    "$datadir/icons/hicolor/${size}x${size}/apps/$app_id.png"
done

if command -v tic >/dev/null && [[ -f "$repo_dir/assets/terminfo/cacharrito.terminfo" ]]; then
  tic -x -o "${TERMINFO:-$HOME/.terminfo}" "$repo_dir/assets/terminfo/cacharrito.terminfo"
fi

command -v update-desktop-database >/dev/null && \
  update-desktop-database "$datadir/applications" || true
command -v gtk-update-icon-cache >/dev/null && \
  gtk-update-icon-cache -f -t "$datadir/icons/hicolor" || true
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 || true
```

`scripts/uninstall.sh`:

```bash
#!/usr/bin/env bash
set -euo pipefail

prefix="${PREFIX:-$HOME/.local}"
datadir="${XDG_DATA_HOME:-$HOME/.local/share}"
bindir="${BINDIR:-$prefix/bin}"
app_id="org.example.Cacharrito"

rm -f "$bindir/cacharrito"
rm -f "$datadir/applications/$app_id.desktop"
rm -f "$datadir/icons/hicolor/scalable/apps/$app_id.svg"
for size in 16 22 24 32 48 64 128 256; do
  rm -f "$datadir/icons/hicolor/${size}x${size}/apps/$app_id.png"
done
rm -f "${TERMINFO:-$HOME/.terminfo}/c/cacharrito"

command -v update-desktop-database >/dev/null && \
  update-desktop-database "$datadir/applications" || true
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 || true

# Never delete ~/.config/cacharrito unless the user explicitly asks:
# rm -rf "$HOME/.config/cacharrito"
```

Both scripts must be idempotent, must not use `sudo` internally, and must
leave user configuration alone.

### 3.4 Arch package / AUR

`PKGBUILD` sketch (fill dependencies from `ldd` on the built binary; do not
guess):

```bash
pkgname=cacharrito
pkgver=0.1.0
pkgrel=1
pkgdesc="Native terminal emulator built with Rust and Rune"
arch=('x86_64')
url="https://github.com/javicordero/cacharrito"
license=('MIT')
depends=('glibc' 'gcc-libs')   # replace/extend with actual linked libraries
makedepends=('cargo' 'rust' 'ncurses')
source=("$pkgname-$pkgver.tar.gz::$url/archive/v$pkgver.tar.gz")
sha256sums=('SKIP')            # replace with updpkgsums output

prepare() {
  cd "$pkgname-$pkgver"
  cargo fetch --locked
}

build() {
  cd "$pkgname-$pkgver"
  cargo build --release --frozen
}

check() {
  cd "$pkgname-$pkgver"
  cargo test --release --frozen
}

package() {
  cd "$pkgname-$pkgver"
  install -Dm755 target/release/cacharrito "$pkgdir/usr/bin/cacharrito"
  install -Dm644 assets/desktop/org.example.Cacharrito.desktop \
    "$pkgdir/usr/share/applications/org.example.Cacharrito.desktop"
  install -Dm644 assets/icons/org.example.Cacharrito.svg \
    "$pkgdir/usr/share/icons/hicolor/scalable/apps/org.example.Cacharrito.svg"
  for size in 16 22 24 32 48 64 128 256; do
    install -Dm644 "assets/icons/${size}x${size}/org.example.Cacharrito.png" \
      "$pkgdir/usr/share/icons/hicolor/${size}x${size}/apps/org.example.Cacharrito.png"
  done
  tic -x -o "$pkgdir/usr/share/terminfo" assets/terminfo/cacharrito.terminfo
  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}
```

- `makepkg -si`, `makepkg --printsrcinfo > .SRCINFO`, `namcap PKGBUILD
  cacharrito-*.pkg.tar.zst`, and a clean-chroot build (`devtools`, e.g.
  `extra-x86_64-build`) before publishing.
- Prefer `cargo fetch --locked` + `cargo build --release --frozen` over
  `cargo install` inside `package()`: `cargo install` ignores `$pkgdir`,
  may hit the network, and installs only the binary.
- Arch hooks from `desktop-file-utils` and `gtk-update-icon-cache` refresh
  the system desktop/icon caches on install; KDE's `kbuildsycoca6` usually
  runs in the user session.
- AUR names: `cacharrito` (source package) and optionally `cacharrito-bin`
  (prebuilt). `git clone ssh://aur@aur.archlinux.org/cacharrito.git`.

## 4. Shell integration

### 4.1 Default shell detection

Resolve the user's shell from the password database, not from the inherited
environment:

```c
struct passwd *pw = getpwuid(getuid());
const char *shell = (pw && pw->pw_shell && *pw->pw_shell) ? pw->pw_shell
                      : getenv("SHELL");
if (!shell || !*shell || access(shell, X_OK) != 0) shell = "/bin/sh";
/* also treat nologin/false as unavailable */
```

- `$SHELL` is only a fallback; it can be stale or inherited from another
  terminal.
- Honor `--shell <path>` and a config setting.
- Users change it with `chsh -s /usr/bin/zsh` (Arch keeps the entry in
  `/etc/passwd`).
- Spawn with `execvp(shell, argv)`. For a login shell, prefix `argv[0]` with
  `-` (`-bash`); default to a normal interactive shell.
- Do not override `PATH`, `LANG`, `LC_*` or `SSH_AUTH_SOCK`. Set only
  terminal-specific variables: `TERM`, `COLORTERM=truecolor`,
  `TERM_PROGRAM=cacharrito`, `TERM_PROGRAM_VERSION=<version>`.

### 4.2 Working directory inheritance

- Use `getcwd()` at startup; do not trust `$PWD` (it can be stale or
  symlink-resolved differently). Fall back to `$HOME` only if `getcwd()`
  fails.
- Add `--working-directory <path>` (and maybe `--workdir`): a desktop
  launcher starts in `$HOME` (or the `.desktop` `Path=`), but "open terminal
  here" must start in the file manager's directory.
- In single-instance mode, forward the cwd to the existing process over a
  local socket/DBus; otherwise the second window silently opens in the
  wrong directory.
- OSC 7 updates the cwd for new tabs/windows. Only chdir locally if the
  reported host matches the local hostname (or is empty); otherwise keep it
  as remote metadata.

### 4.3 Optional shell integration: OSC 7 and OSC 133

OSC 7 (current directory):

```
ESC ] 7 ; file://HOSTNAME/PATH ST
```

- `PATH` must be percent-encoded; use `ST` (`ESC \`) or `BEL`.
- Terminal uses it for new-tab inheritance, restore and optional title.

OSC 133 (semantic prompt marks):

| Mark | Meaning |
|---|---|
| `ESC ] 133 ; A ST` | prompt start |
| `ESC ] 133 ; B ST` | command start |
| `ESC ] 133 ; C ST` | command output start |
| `ESC ] 133 ; D ; <exit> ST` | command finished with exit status |

These enable prompt navigation, exit-status marks, "command finished"
notifications and scrollback annotations. They are optional and must be
opt-in: they modify the prompt and can conflict with themes.

Illustrative bash hooks:

```bash
__cacharrito_precmd() {
  local status=$?
  printf '\e]7;file://%s%s\e\\' "${HOSTNAME:-localhost}" "$PWD"
  printf '\e]133;D;%s\a\e]133;A\a' "$status"
}
PS0='\[\e]133;C\a\]'"$PS0"
PROMPT_COMMAND="__cacharrito_precmd${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
```

Zsh: `precmd` prints OSC 7 and `133;D;<status>` + `133;A`; `preexec` prints
`133;C`. Fish: hook `fish_prompt` (OSC 7), `fish_preexec` (`133;C`) and
`fish_postexec` (`133;D;$status`).

Ship these as sourceable files (`shell-integration/bash.sh`, `zsh.sh`,
`fish.fish`) and let the user add one line to their rc. Do not edit rc files
automatically; uninstall must leave them untouched.

Related sequences (implement deliberately):

- OSC 8: hyperlinks. Validate/allowlist schemes; do not open files silently.
- OSC 52: clipboard read/write. Allow writes only if enabled; never allow
  reads by default (exfiltration risk).
- OSC 9 / OSC 777: desktop notifications requested by the application.
  Sanitize, rate-limit, opt-in.

### 4.4 `TERM`, terminfo and remote sessions

- Ship a terminfo entry for `cacharrito`; install it to
  `~/.terminfo/c/cacharrito` or `/usr/share/terminfo/c/cacharrito`.
- Compile with `tic -x -o ~/.terminfo assets/terminfo/cacharrito.terminfo` and
  verify with `infocmp cacharrito`.
- Until the entry is installed, fall back to `TERM=xterm-256color` and warn;
  otherwise `clear`, colors, alt-screen and keypad sequences break.
- Remote SSH sessions often lack the `cacharrito` entry. Document
  `infocmp -x cacharrito | ssh host tic -x` or use `xterm-256color` for remote
  shells.
- Ensure UTF-8 locale handling (`wcwidth` for CJK/emoji) without forcing
  `LANG`.

## 5. What can be documented vs. what needs the real Arch machine

### 5.1 Reviewable offline

- Protocol matrix and required handlers (this document).
- `.desktop` content (`desktop-file-validate` runs on Linux).
- Icon names/layout and install paths.
- Install/uninstall scripts (`shellcheck`) and the `PKGBUILD` skeleton.
- OSC 7/133/52 parsing and unit tests; clipboard MIME negotiation logic.
- terminfo source (`tic` on any Linux with ncurses).
- Config schema and default keybindings.

### 5.2 Only validatable on Arch Linux + KDE Plasma + Wayland

| Area | Check |
|---|---|
| Wayland globals | `wayland-info` (package `wayland-utils`) lists `xdg_wm_base`, `zxdg_decoration_manager_v1`, `wp_fractional_scale_manager_v1`, `zwp_text_input_manager_v3`, `zwp_primary_selection_device_manager_v1`, `xdg_activation_v1`, `zwp_idle_inhibit_manager_v1`, ... |
| Fractional scaling | 100/125/150/175/200%, mixed monitors, cursor/IME popup alignment, no seams |
| IME | fcitx5 (or ibus) + CJK, dead keys, compose, preedit at the right/bottom edge; `fcitx5-diagnose` |
| Clipboard | Konsole, Kate, Firefox, Electron app, XWayland app; large copy; `wl-copy` / `wl-paste`, `--primary` |
| Drag-and-drop | Dolphin file, Kate text, Firefox text |
| Activation | Second instance from a terminal, notification click, focus-stealing prevention |
| Icons/menu | Kickoff, KRunner, task manager, Alt-Tab; after `kbuildsycoca6`; dark/light icon theme |
| Portal | Change Plasma color scheme/accent and observe `SettingChanged` |
| Notifications | Bell, command-finished, Do Not Disturb, icon |
| Packaging | User install, `pacman -U`, uninstall/reinstall, AUR clean chroot, `namcap` |
| Shell | bash/zsh/fish, passwd shell, `--working-directory`, OSC 7/133, SSH |
| Rendering | Fonts (Noto, JetBrains Mono), hinting, GPU driver, VRR/latency |

Useful commands:

```sh
wayland-info
gdbus call --session --dest org.freedesktop.portal.Desktop \
  --object-path /org/freedesktop/portal/desktop \
  --method org.freedesktop.portal.Settings.Read \
  org.freedesktop.appearance color-scheme
notify-send -a Cacharrito -i org.example.Cacharrito "Cacharrito" "Test"
wl-copy "hello" && wl-paste
wl-copy --primary "hello" && wl-paste --primary
desktop-file-validate ~/.local/share/applications/org.example.Cacharrito.desktop
kbuildsycoca6
fcitx5-diagnose
makepkg -si
namcap PKGBUILD cacharrito-*.pkg.tar.zst
```

### 5.3 Suggested test matrix

- Plasma 6 Wayland, single monitor 100% and 150%; then mixed 100% + 150%.
- fcitx5 with Chinese/Japanese; ibus as a second check.
- bash, zsh, fish; default shell from `/etc/passwd`; `--working-directory`.
- Clipboard across Konsole, Kate, Firefox, VS Code (Electron), an XWayland
  app; primary selection; 10 MB paste.
- DnD from Dolphin/Kate; path with spaces and non-ASCII.
- Install as user, then as package; uninstall; reinstall; launch from
  Kickoff and from a terminal.

## 6. Risks and recommendations

1. **Rune protocol coverage is the main architectural risk.** Audit what
   Rune exposes (toplevel handle, `app_id`, clipboard, DnD, fractional scale,
   IME, activation, idle inhibit) before promising features. Do not bypass
   Rune with a second Wayland connection.
2. **Fractional scaling is the highest visual risk.** Cell-grid rounding,
   cursor placement and IME popups must be tested at 125/150/175%.
3. **IME preedit must not reach the PTY.** Keep preedit in the renderer and
   only insert committed text.
4. **Clipboard ownership can freeze the UI.** Serve large transfers
   asynchronously and keep the data source alive.
5. **Identity mismatches are cheap to avoid and expensive to debug.**
   `app_id` = `.desktop` basename = `Icon=` name; keep case consistent.
6. **`cargo install` alone is not an installation.** Ship desktop, icons,
   terminfo and shell snippets with the install script or the Arch package.
7. **Missing terminfo breaks applications.** Always have the
   `xterm-256color` fallback and document remote SSH.
8. **Keep KDE specifics thin.** Core behavior should work on any Wayland
   compositor; KDE-only code belongs to the desktop file, portal fallback
   and notification hints.
9. **Treat terminal output as untrusted.** OSC 52, OSC 9/777 notifications
   and dropped paths need explicit gating.
10. **Do not advertise protocol support before testing it.** `wayland-info`
    shows what is advertised; only manual tests show what works.

Recommended order: (1) `xdg-shell` with correct `app_id`, `wl_data_device`,
fractional scale + viewporter; (2) `text-input-v3`, decoration;
(3) activation, primary selection, idle inhibit, cursor shape;
(4) toplevel icon; (5) packaging and shell integration; then a full pass on
the Arch/Plasma machine.

## References

- wayland-protocols: <https://gitlab.freedesktop.org/wayland/wayland-protocols>
  (`xdg-shell`, `xdg-decoration-unstable-v1`, `fractional-scale-v1`,
  `text-input-unstable-v3`, `primary-selection-unstable-v1`,
  `xdg-activation-v1`, `idle-inhibit-unstable-v1`, `xdg-toplevel-icon-v1`,
  `cursor-shape-v1`, `viewporter`)
- Wayland book: <https://wayland-book.com/>
- Desktop Entry Specification: <https://specifications.freedesktop.org/desktop-entry-spec/latest/>
- Icon Theme Specification: <https://specifications.freedesktop.org/icon-theme-spec/latest/>
- XDG Base Directory Specification: <https://specifications.freedesktop.org/basedir-spec/latest/>
- Desktop Notifications Specification: <https://specifications.freedesktop.org/notification-spec/latest/>
- xdg-desktop-portal Settings: <https://flatpak.github.io/xdg-desktop-portal/docs/>
- KDE developer documentation: <https://develop.kde.org/docs/>
- Arch Wiki: PKGBUILD, Rust package guidelines, KDE, Wayland
  (<https://wiki.archlinux.org/>)