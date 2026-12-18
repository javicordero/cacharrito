<h1 align="center">Cacharrito</h1>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/terminal-dark.png">
    <img src="docs/assets/terminal.png" alt="Cacharrito" width="72">
  </picture>
</p>

<p align="center"><strong>A native terminal emulator in Rust, with its whole UI drawn by Rune.</strong></p>

<p align="center">Terminal for Arch Linux + KDE Plasma · Pre-alpha · Project #002 in <em>My PC, My Software</em></p>

<p align="center">
  <a href="scripts/install.sh"><img alt="Linux · Arch" src="https://img.shields.io/badge/Linux-Arch-23764A?style=flat-square&amp;labelColor=202025&amp;logo=linux&amp;logoColor=8FE0A5"></a>
  <a href="Cargo.toml"><img alt="Rust + Rune" src="https://img.shields.io/badge/Rust-Rune-23764A?style=flat-square&amp;labelColor=202025&amp;logo=rust&amp;logoColor=8FE0A5"></a>
  <a href="docs/PLAN.md"><img alt="Pre-alpha" src="https://img.shields.io/badge/Pre--alpha-23764A?style=flat-square&amp;labelColor=202025"></a>
  <a href="docs/ARCHITECTURE.md"><img alt="License: TBD" src="https://img.shields.io/badge/License-TBD-23764A?style=flat-square&amp;labelColor=202025"></a><br>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/-@javicordero__dev-23764A?style=flat-square&amp;labelColor=202025&amp;logo=x&amp;logoColor=8FE0A5"></a>
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

<p align="center">
  <a href="#my-pc-my-software">The project</a> · <a href="#install-with-ai">Install with AI</a> · <a href="#manual-installation">Manual installation</a>
  · <a href="#first-run">First run</a> · <a href="#highlights">Highlights</a> · <a href="#shortcuts">Shortcuts</a>
</p>

Cacharrito is a terminal emulator written in Rust: a terminal core over a real PTY, a TOML
configuration layer and a Rune interface. It is one native process, with no Electron and no
web runtime. The product target is Arch Linux + KDE Plasma 6 + Wayland; Windows 11 + WSL2
Arch is the development host. It is pre-alpha (workspace version `0.0.1`).

**Try it:** build the workspace, run `cargo run -p cacharrito`, type `pwd` and press Enter. The
shell prints the working directory in the terminal pane.

## My PC, My Software

I put Arch Linux and KDE Plasma on an old HP Pavilion and stopped just before installing my
usual apps. Cacharrito is one of the tools I am building myself with Rust and
[Rune](https://github.com/anomalyco/rune).

![My PC, My Software: the project laptop and seven project cards, with #002 Cacharrito highlighted in green](docs/assets/desktop-en.png)

### How would I document a build that takes a while?

| Project | One journal entry, step by step |
| :--- | :--- |
| `#002` **[Cacharrito](#first-run)** | **Run the build in the terminal.** |
| `#004` Chivato | Check which processes are using the CPU. |
| `#001` Capturador | Capture both windows and combine them into one image. |
| `#003` Cajonera | Move the PNG into the journal folder. |
| `#005` Papelillo | Write the explanation in Markdown. |
| `#000` My PC, My Software | Publish the entry in English and Spanish. |

## Install with AI

No release or Arch package is published yet, so there is nothing to download. The repository
is private: run this prompt on a machine that already has the checkout. Linux installation is
not validated on the target machine yet.

```text
Build and install Cacharrito for my Linux user from this checkout
(the repository is private; do not clone it from GitHub).
Install the Arch dependencies listed in docs/BUILD.md: base-devel,
git, rustup, pkgconf, libxkbcommon, wayland, mesa,
vulkan-icd-loader, fontconfig, freetype2. Ask before using sudo.
From the repository root, stop if any step fails:
cargo build --release -p cacharrito
PREFIX="$HOME/.local" bash scripts/install.sh
Verify the executable and launcher:
test -x ~/.local/bin/cacharrito
test -f ~/.local/share/applications/io.github.javicordero.Cacharrito.desktop
Tell me how to launch it or what is missing.
```

## Manual installation

### Arch Linux / WSL2 Arch

Install the dependencies from [docs/BUILD.md](docs/BUILD.md) and build on the Linux
filesystem (for example `~/src/cacharrito`), **never on `/mnt/c`**. From the repository root:

```sh
cargo build --release -p cacharrito
PREFIX="$HOME/.local" bash scripts/install.sh
~/.local/bin/cacharrito
```

`scripts/install.sh` writes the binary, desktop entry, icons, terminfo and shell snippets
under `~/.local`; it never touches your Cacharrito configuration. To try the app without
installing it, run `cargo run -p cacharrito`.

<details>
<summary>Uninstall</summary>

`PREFIX="$HOME/.local" bash scripts/uninstall.sh` removes exactly the files installed by
`install.sh`. Your configuration in `~/.config/cacharrito` and your shell rc files stay untouched.

</details>

<details>
<summary>Build on Windows 11</summary>

Install Git, Rust for `x86_64-pc-windows-msvc`, Visual Studio Build Tools with the C++
workload and the Windows SDK. Then, from the repository root:

```powershell
cargo run -p cacharrito
```

Debug Rune builds may need a 64 MiB main-thread stack; see
[docs/BUILD.md](docs/BUILD.md) and [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

</details>

### Arch package

`packaging/arch/PKGBUILD` is an unpublished, unvalidated template. Do not install it as-is;
see [packaging/arch/README.md](packaging/arch/README.md).

## First run

Run `cargo run -p cacharrito` (or the installed `cacharrito`) and type `pwd` in the terminal. Your
shell runs in a real PTY and prints the current directory. Cacharrito reopens in the last
working directory where it was closed; `--working-directory DIR` overrides it for one launch.
Drag over the output to select it, press `Ctrl+Shift+C` to copy it and `Ctrl+Shift+V` to paste it
back. The wheel or `Shift+PageUp` / `Shift+PageDown` browses the scrollback; typing returns to
the live prompt.

## Highlights

- **One native window.** Rune draws the terminal surface and owns the window, GPU and
  platform layer; the terminal core stays Rune-free.
- **Real PTY, real shell.** Cacharrito runs your shell; completion, suggestions and history stay
  with it.
- **Terminal basics.** Drag selection, copy and paste, scrollback, font zoom and fullscreen.
- **Tabs and last directory.** Open, switch and close tabs with their own shell and state; new
  tabs inherit the active directory and the next launch reopens the last one.
- **TOML configuration.** Themes, keybindings and XDG paths, with an English and a Spanish
  interface.
- **Bundled themes.** Cacharrito (dark, the default), Ember Dark and Ember Light.
  `theme = "auto"` currently picks the dark theme; system colour detection is pending.
- **Shell integration assets.** Optional OSC 7/133/0 snippets for bash, zsh, fish and pwsh, with
  clean folder and running-command tab titles.

Not yet in the UI: a command palette and context menus. The in-window settings panel (gear button in the tab bar or `Ctrl+Comma`) edits appearance, terminal, notifications, updates and the configuration file itself; saving goes through the same validated, comment-preserving writer as the config layer. On managed installs, a staged update shows as an "Update \u00b7 {version}" pill above the tab bar: clicking it installs and restarts once every pane is idle at a prompt, otherwise it stays pending until idle or quit. The `cacharrito` terminfo entry ships, but the UI still exports `TERM=xterm-256color`.
The tab bar auto-hides with one tab (`tab-bar = "auto"`); `always` and `never` are also
available. See [docs/PLAN.md](docs/PLAN.md).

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
| Browse history | Wheel, `Shift+PageUp` / `Shift+PageDown` |
| Toggle fullscreen | `F11` |
| Larger / smaller / default font | `Ctrl+Plus` / `Ctrl+Minus` / `Ctrl+0` |
| Reload configuration | `Ctrl+Shift+Comma` |
| Settings | `Ctrl+Comma` or the gear button |
| New tab | `Ctrl+Shift+T` |
| Close tab | `Ctrl+Shift+W` |
| Search the scrollback | `Ctrl+Shift+F` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab`, `Ctrl+PageDown` / `Ctrl+PageUp` |
| Quit | `Ctrl+Shift+Q` |

Tabs can also be clicked, closed with the tab's × button or a middle click, created with
the `+` button, and renamed by hand with a double-click (runtime-only; restarting the
app forgets manual names). Unbound keys go to the shell, and on KDE/Wayland the compositor may grab a
combination first. See [docs/KEYBINDINGS.md](docs/KEYBINDINGS.md).

## Documentation

| Document | What it covers |
|---|---|
| [docs/README.md](docs/README.md) | Index of all documentation |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | v1 architecture, decisions, budgets, risks |
| [docs/PLAN.md](docs/PLAN.md) | Milestones, ownership and acceptance criteria |
| [docs/BUILD.md](docs/BUILD.md) | Windows and Arch/WSL build instructions |
| [docs/USAGE.md](docs/USAGE.md) | CLI, usage and current state |
| [docs/CONFIG.md](docs/CONFIG.md) | Configuration schema, reference and validation |
| [docs/KEYBINDINGS.md](docs/KEYBINDINGS.md) | Default key map and rules |
| [docs/BENCHMARKS.md](docs/BENCHMARKS.md) | Reproducible benchmark protocol and dev-host baseline |
| [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) | Known and expected problems |
| [docs/ARCHITECTURE-LINKS.md](docs/ARCHITECTURE-LINKS.md) | Index of architecture and research documents |

## License

**TBD.** The project license has not been decided yet (open question Q2; MIT is the
recommended option in the architecture decisions). No license file exists in the repository
yet, so do not assume permission to reuse the content. Third-party projects studied or used
keep their own licenses.

## Credits

- [Rune](https://github.com/anomalyco/rune) by Anomaly (MIT): the UI framework Cacharrito is built
  with. Cacharrito does not replace Rune.
- Terminals studied as references: Alacritty, kitty, Ghostty, WezTerm, Rio, foot and Konsole,
  plus their documentation and test suites.
- Rust libraries used: `alacritty_terminal` (Apache-2.0), `portable-pty`, `unicode-width`,
  `unicode-segmentation`, `serde`, `toml`, `toml_edit`, `thiserror`, `bitflags` and `log`.

No source code was copied from these projects: their mechanisms and behaviour were studied
from source and documentation, and Cacharrito's implementation is its own code against documented
interfaces. See `docs/research/` for the per-project notes.

---

<p align="center"><a href="https://github.com/javicordero"><strong>Javier Cordero</strong></a> · <a href="https://x.com/javicordero_dev">X</a> · <a href="https://www.linkedin.com/in/javier-cordero-toscano/">LinkedIn</a></p>
