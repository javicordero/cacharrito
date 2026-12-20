<h1 align="center">Cacharrito</h1>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/terminal-dark.png">
    <img src="docs/assets/terminal.png" alt="Cacharrito" width="72">
  </picture>
</p>

<p align="center"><strong>Suggestions as you type. Two terminals in one tab.</strong></p>

<p align="center">Native terminal for Linux and Windows · Pre-alpha · Project #002 in <em>My PC, My Software</em></p>

<p align="center">
  <a href="https://github.com/javicordero/cacharrito/releases/tag/v0.1.0"><img alt="Linux · 0.1.0" src="https://img.shields.io/badge/Linux-0.1.0-23764A?style=flat-square&amp;labelColor=202025&amp;logo=linux&amp;logoColor=8FE0A5"></a>
  <a href="https://github.com/javicordero/cacharrito/releases/tag/v0.1.0"><img alt="Windows x64 · 0.1.0" src="https://img.shields.io/badge/Windows_x64-0.1.0-23764A?style=flat-square&amp;labelColor=202025&amp;logo=data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0iIzhGRTBBNSIgZD0iTTAgMy40NDkgNy43NSAyLjF2OS40NTFIME0xMC45NDkgOS42MDIgMjQgMHYxMS40SDEwLjk0OU0wIDEyLjZoNy43NXY5LjQ1MUwwIDIwLjY5OU0xMC45NDkgMTIuNkgyNFYyNGwtMTMuMDUxLTEuNjAxIi8%2BPC9zdmc%2B"></a>
  <a href="Cargo.toml"><img alt="Rust + Rune" src="https://img.shields.io/badge/Rust-Rune-23764A?style=flat-square&amp;labelColor=202025&amp;logo=rust&amp;logoColor=8FE0A5"></a>
  <a href="docs/PLAN.md"><img alt="Pre-alpha" src="https://img.shields.io/badge/Pre--alpha-23764A?style=flat-square&amp;labelColor=202025"></a><br>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/-@javicordero__dev-23764A?style=flat-square&amp;labelColor=202025&amp;logo=x&amp;logoColor=8FE0A5"></a>
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

<p align="center">
  <a href="#download-cacharrito-010">Download</a> · <a href="#my-pc-my-software">The project</a> · <a href="#install-with-ai">Install with AI</a> · <a href="https://github.com/javicordero/cacharrito/releases/tag/v0.1.0">Manual installation</a>
  · <a href="#shortcuts">Shortcuts</a> · <a href="#privacy-and-documentation">Documentation</a>
</p>

![Cacharrito in the dark theme, with the build, cacharrito and logs tabs open](docs/assets/app-tabs-dark-0.1.0.png)

**Suggestions as you type**
Your shell can suggest how to complete a command. Cacharrito runs your real shell in a PTY, forwards the keys its line editor expects and paints the result; it draws no suggestions of its own. See [shell integration](assets/shell-integration/README.md) for the optional ble.sh and pwsh notes.

**One tab, two terminals**
Each terminal works independently, and you can adjust the space it takes. `Ctrl+Shift+Enter` splits the focused pane to the right, dragging the divider resizes the panes, and `F6` / `Shift+F6` moves focus between them.

**Search the terminal**
Find text in the terminal output and jump from one match to another. `Ctrl+Shift+F` searches the scrollback (literal text); Enter goes to the next match, Shift+Enter to the previous one and Esc closes the search.

**Files and links**
Paths and links open from the terminal. `Ctrl+click` opens OSC 8 hyperlinks, `http://`/`https://` URLs, `file://` URLs and local paths (absolute, `~/...` or relative to the pane's directory); other schemes are never opened.

**Pick up where you left off**
When you reopen the terminal, you are back in the last folder you used. Cacharrito remembers the last working directory; `--working-directory DIR` overrides it for one launch.

**Tabs, themes and settings**
Open, switch, close and rename tabs, each with its own shell, and choose between the bundled themes (Cacharrito dark by default, Ember Dark and Ember Light). The gear button in the tab bar or `Ctrl+Comma` opens a separate settings window, which edits the TOML configuration through the same validated writer; `Ctrl+Shift+Comma` reloads it.

Drag over the output to select it, `Ctrl+Shift+C` copies it and `Ctrl+Shift+V` pastes. The wheel or `Shift+PageUp` / `Shift+PageDown` browses the scrollback, `Ctrl+Plus` / `Ctrl+Minus` / `Ctrl+0` change the font size and `F11` toggles fullscreen.

## Download Cacharrito 0.1.0

First public release, still pre-alpha (0.1.0, not 1.0). Linux artifacts are built on Ubuntu 24.04 (glibc 2.39 or later); the product target remains Arch Linux + KDE Plasma 6 + Wayland, whose validation on the real machine is still pending. On Windows 11 the installer is unsigned, so SmartScreen may warn.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/Cacharrito-0.1.0-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/cacharrito_0.1.0-1_amd64.deb) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/Cacharrito-0.1.0-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/Cacharrito-0.1.0-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/SHA256SUMS) · [Release notes](https://github.com/javicordero/cacharrito/releases/tag/v0.1.0)

The tarball and the Windows installer are managed installs: they can check for signed updates in the app. The .deb updates with your package manager and the AppImage by downloading the new file; your configuration is kept either way.

## My PC, My Software

I put Arch Linux and KDE Plasma on an old HP Pavilion and stopped just before installing my usual apps. Cacharrito is one of the tools I am building myself with Rust and [Rune](https://github.com/anomalyco/rune), the framework that draws its whole UI: a terminal core over a real PTY and a TOML configuration layer, in one native process with no Electron and no web runtime.

It is pre-alpha (workspace version `0.1.0`). The product target is Arch Linux + KDE Plasma 6 + Wayland; it also builds and runs on Windows 11 from source, with WSL2 Arch as the other development host.

[Explore My PC, My Software →](https://mypcmysoftware.com/en/)

## Install with AI

To build from source on Linux, paste this into an agent with terminal access. The repository is public (v0.1.0); Linux installation is not validated on the target machine yet.

```text
Build and install Cacharrito for my Linux user from the public
repository https://github.com/javicordero/cacharrito (v0.1.0).
Install the Arch dependencies listed in docs/BUILD.md: base-devel,
git, rustup, pkgconf, libxkbcommon, wayland, mesa,
vulkan-icd-loader, fontconfig, freetype2. Ask before using sudo.
Clone the repository if needed and, from its root, stop if any
step fails:
cargo build --release -p cacharrito
PREFIX="$HOME/.local" bash scripts/install.sh
Verify the executable and launcher:
test -x ~/.local/bin/cacharrito
test -f ~/.local/share/applications/io.github.javicordero.Cacharrito.desktop
Tell me how to launch it or what is missing.
```

## Manual installation

### Windows x64

[Download v0.1.0 (.exe)](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/Cacharrito-0.1.0-x64-setup.exe) and check the [SHA-256 checksum and installation notes](https://github.com/javicordero/cacharrito/releases/tag/v0.1.0) before running the unsigned installer. It installs per user, without administrator access, under `%LOCALAPPDATA%\Programs\cacharrito`; open Cacharrito from Start. Windows 11 is the test target. Managed installs can check for signed updates in the app (Settings).

<details>
<summary>Build the latest Windows version from source</summary>

Install Git, Rust for `x86_64-pc-windows-msvc`, Visual Studio Build Tools with the C++ workload and the Windows SDK. Then, from the repository root:

```powershell
git clone https://github.com/javicordero/cacharrito.git
cd cacharrito
cargo build --release -p cacharrito
.\target\release\cacharrito.exe
```

Debug builds with `cargo run -p cacharrito` may need a 64 MiB main-thread stack; see [docs/BUILD.md](docs/BUILD.md) and [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

</details>

### Arch Linux / WSL2 Arch

Download the [v0.1.0 Linux artifacts](https://github.com/javicordero/cacharrito/releases/tag/v0.1.0) (built on Ubuntu 24.04, glibc 2.39 or newer):

```bash
# Per-user tarball, no root:
tar -xzf Cacharrito-0.1.0-x86_64.tar.gz
PREFIX="$HOME/.local" bash Cacharrito-0.1.0-x86_64/install.sh
~/.local/bin/cacharrito

# Or Debian/Ubuntu package:
sudo apt install ./cacharrito_0.1.0-1_amd64.deb
cacharrito

# Or the AppImage (no install; it does not use the built-in updater):
chmod +x Cacharrito-0.1.0-x86_64.AppImage
./Cacharrito-0.1.0-x86_64.AppImage
```

To build from source instead, install the dependencies from [docs/BUILD.md](docs/BUILD.md) and build on the Linux
filesystem (for example `~/src/cacharrito`), **never on `/mnt/c`**. From the repository root:

```sh
cargo build --release -p cacharrito
PREFIX="$HOME/.local" bash scripts/install.sh
~/.local/bin/cacharrito
```

`scripts/install.sh` writes the binary, desktop entry, icons, terminfo and shell snippets
under `~/.local`; it never touches your Cacharrito configuration. To try the app without
installing it, run `cargo run -p cacharrito`, type `pwd` and press Enter.

<details>
<summary>Uninstall</summary>

`PREFIX="$HOME/.local" bash scripts/uninstall.sh` removes exactly the files installed by
`install.sh`. Your configuration in `~/.config/cacharrito` and your shell rc files stay untouched.

</details>

### Arch package

`packaging/arch/PKGBUILD` is an unpublished, unvalidated template. Do not install it as-is;
see [packaging/arch/README.md](packaging/arch/README.md).

## Shortcuts

Defaults, remappable in `config.toml`:

| Action | Default shortcut |
| --- | --- |
| Select text | Drag |
| Copy the selection | `Ctrl+Shift+C` |
| Paste | `Ctrl+Shift+V` |
| Open the link under the cursor | `Ctrl+click` |
| Split pane to the right | `Ctrl+Shift+Enter` |
| Close pane | `Ctrl+Shift+Backspace` |
| Next / previous pane | `F6` / `Shift+F6` |
| Search the scrollback | `Ctrl+Shift+F` |
| Browse history | Wheel, `Shift+PageUp` / `Shift+PageDown` |
| Toggle fullscreen | `F11` |
| Larger / smaller / default font | `Ctrl+Plus` / `Ctrl+Minus` / `Ctrl+0` |
| Reload configuration | `Ctrl+Shift+Comma` |
| Settings | `Ctrl+Comma` or the gear button |
| New tab | `Ctrl+Shift+T` |
| Close tab | `Ctrl+Shift+W` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab`, `Ctrl+PageDown` / `Ctrl+PageUp` |
| Quit | `Ctrl+Shift+Q` |

Tabs can also be clicked, closed with the tab's × button or a middle click, created with
the `+` button, and renamed by hand with a double-click (runtime-only; restarting the
app forgets manual names). Unbound keys go to the shell, and on KDE/Wayland the compositor may grab a
combination first. See [docs/KEYBINDINGS.md](docs/KEYBINDINGS.md).

## Privacy and documentation

Your configuration lives in `~/.config/cacharrito/config.toml` and the last working directory
in `$XDG_STATE_HOME/cacharrito/state.toml`; nothing is created on first run. The optional
[shell-integration snippets](assets/shell-integration/README.md) for bash, zsh, fish and pwsh
report the current directory (OSC 7) and a clean folder or running-command tab title; on Linux
the foreground process's directory (`/proc`) is used as well. The `cacharrito` terminfo entry
ships with the repository, but the UI still exports `TERM=xterm-256color`. The tab bar hides
with one tab (`tab-bar = "auto"`); `always` and `never` are also available. A command palette
and context menus are not in the UI yet. Updates are only driven from managed installs (the Windows installer and the per-user
tarball); the .deb updates with your package manager, the AppImage by replacing the file,
and source builds with `git pull` instead of showing a dead control.

**License: TBD.** The project license has not been decided yet (open question Q2), and no
license file exists in the repository, so do not assume permission to reuse the content.
Third-party projects studied or used keep their own licenses.

Built with [Rune](https://github.com/anomalyco/rune) by Anomaly (MIT), which Cacharrito does
not replace. Rust libraries used: `alacritty_terminal` (Apache-2.0), `portable-pty`,
`unicode-width`, `unicode-segmentation`, `serde`, `toml`, `toml_edit`, `thiserror`, `bitflags`
and `log`. Terminals studied as references: Alacritty, kitty, Ghostty, WezTerm, Rio, foot and
Konsole. No source code was copied from these projects; see `docs/research/` for the notes.

[All documentation](docs/README.md) · [Usage](docs/USAGE.md) · [Configuration](docs/CONFIG.md) · [Keybindings](docs/KEYBINDINGS.md) · [Building](docs/BUILD.md) · [Architecture](docs/ARCHITECTURE.md) · [Plan](docs/PLAN.md) · [Benchmarks](docs/BENCHMARKS.md)

---

<p align="center"><a href="https://github.com/javicordero"><strong>Javier Cordero</strong></a> · <a href="https://x.com/javicordero_dev">X</a> · <a href="https://www.linkedin.com/in/javier-cordero-toscano/\">LinkedIn</a></p>
