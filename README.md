# Mandao

**A native terminal emulator in Rust with a UI drawn by Rune.**

Mandao is project **#002** of _«nothing installed. time to build.»_ by Javier Cordero. It is
being developed with [Rune](https://github.com/anomalyco/rune), Anomaly's UI framework: one
Rust process, no Electron and no web runtime. The product target is Arch Linux + KDE Plasma 6 +
Wayland; Windows 11 + WSL2 Arch is the development host.

[Español](README.es.md) · [Documentation](docs/README.md) · [Architecture](docs/ARCHITECTURE.md) · [Plan](docs/PLAN.md)

## Status

> **Pre-alpha: early implementation.** The three-crate Cargo workspace exists (M0 done) and
> builds on Windows MSVC. The VT core, PTY/session layer and configuration are implemented
> (M1-M4, M8; M2/M3 acceptance suites still pending); the Rune UI draws a terminal surface
> backed by a real PTY, with reproducible scenes for headless captures (M5). Tabs/panes,
> settings, menus and the remaining UI work are still pending.

| Area | State |
|---|---|
| Architecture and ADRs | v1 architecture reconciled; `docs/ARCHITECTURE.md` + 4 ADRs |
| Implementation plan | `docs/PLAN.md` (M0-M13, parallel waves, release gate) |
| Code / workspace | Three-crate workspace (`mandao-core`, `mandao-config`, `mandao`); core, PTY/sessions, config and the Rune terminal surface implemented |
| Builds and tests | Builds on Windows MSVC and WSL2 Arch; `cargo test --workspace`, `cargo fmt --all --check` and `cargo clippy` pass on both (336 tests on Windows, 337 in WSL2 Arch, verified 2026-12-12) |
| Benchmarks | Dev-host baseline and harness only; no target-hardware numbers (see [docs/BENCHMARKS.md](docs/BENCHMARKS.md)) |
| License | **TBD** (open question Q2; MIT recommended) |
| Rune revision | Pinned to `037b027` by git; Q1 final confirmation pending |

## Pending

- Q1: final confirmation of the Rune revision and fork set (the workspace pins `037b027`).
- The project license is **Q2** (TBD; MIT recommended).
- Remaining implementation: M2/M3 acceptance suites, the rest of M6 (clipboard, selection, search UI), M7 (tabs/panes UI), M9 (settings) and M10 (menu/links), plus the M12 release gate.
- Validation on the real Arch Linux + KDE Plasma + Wayland machine (WSLg is not enough).
- Target-hardware benchmark data; the dev-host baseline is not a product measurement.

## What Mandao aims to be

- A terminal that replaces Kitty for daily work: correct VT emulation first, then latency, then features.
- A native Rust process whose entire UI (window, text, tabs, settings) is drawn by Rune.
- A bilingual UI (English default, Spanish available) with the "Ember & Ink" identity.
- Safe with untrusted output: OSC 52 reads denied, links never auto-open, payloads capped.

### Planned for v1

VT core and PTY; sessions, tabs and splits; scrollback; selection and clipboard; search;
basic Kitty keyboard support; mouse, focus and paste modes; OSC 7/8/52/133; TOML
configuration with themes and hot reload; English/Spanish UI; a basic Settings page; context
menu; desktop entry, icon and terminfo; install scripts and a PKGBUILD.

### Not planned for v1

Session daemon with attach/detach; command blocks; bidi/RTL; sixel or Kitty graphics;
plugins; multi-window; Windows as a product target; process resurrection.

## Build

Requirements and host setup are in [docs/BUILD.md](docs/BUILD.md). From the repository root:

```sh
cargo check -p mandao-core -p mandao-config
cargo check -p mandao
cargo test --workspace
cargo fmt --all --check
cargo clippy -- -D warnings
cargo deny check
```

The toolchain is pinned to Rust **1.99.1** (`rust-toolchain.toml`, edition 2024) and Rune is a
pinned git dependency with a matching `[patch.crates-io]` set; `Cargo.lock` is canonical.

## Run

`cargo run -p mandao` opens the Rune window with one terminal pane running your shell over a
real PTY. Headless captures use Rune's tooling (`--list-scenes`, `--snap --scene <name>`,
`--headless`). The rest of the CLI is planned; see [docs/USAGE.md](docs/USAGE.md) and
[docs/CONFIG.md](docs/CONFIG.md).

## Tests

`cargo test --workspace` passes on Windows MSVC: config, core library, VT integration
(including the Alacritty ref recordings), PTY integration and the mandao UI/i18n suites. The
plan requires it to pass on both Windows MSVC and WSL2 Arch, with deterministic tests that do
not need a desktop session; it now passes on both (336 tests on Windows MSVC and 337 in WSL2
Arch, verified 2026-12-12; the difference is platform-gated tests). Fuzzing and the rest of the
M12 harness are tracked in M12 of the plan.

## Repository structure

Current:

```text
mandao/
├─ crates/
│  ├─ mandao-core/      # VT, Unicode, OSC, PTY, sessions, input encoding (no Rune)
│  ├─ mandao-config/    # TOML schema, merge, themes, keybindings (no Rune)
│  └─ mandao/           # Rune UI, CLI and wiring
├─ assets/              # icons, desktop entry, terminfo, shell integration, themes
├─ packaging/arch/      # PKGBUILD template (unpublished)
├─ scripts/             # install/uninstall/bench helpers
└─ docs/                # architecture, ADRs, research, plan and user docs
```

Target layout (from the architecture; some directories are still to be created):

```text
mandao/
├─ crates/
│  ├─ mandao-core/      # VT, Unicode, OSC, PTY, sessions, input encoding (no Rune)
│  ├─ mandao-config/    # TOML schema, merge, themes, keybindings (no Rune)
│  └─ mandao/           # Rune UI, CLI and wiring
├─ locales/{en,es}/     # embedded message catalogs (target layout)
├─ assets/              # icons, desktop entry, terminfo, themes, shell integration
├─ packaging/arch/      # PKGBUILD
├─ scripts/             # install/uninstall/bench helpers
├─ tests/ · benches/
└─ docs/
```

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

- [Rune](https://github.com/anomalyco/rune) by Anomaly (MIT): the UI framework Mandao is built with. Mandao does not replace Rune.
- Terminals studied as references: Alacritty, kitty, Ghostty, WezTerm, Rio, foot and Konsole, plus their documentation and test suites.
- Rust libraries used or evaluated: `alacritty_terminal` (Apache-2.0), `portable-pty`, `vte`, `unicode-width`, `unicode-segmentation`, `serde`, `toml`, `toml_edit`, `notify`.

No source code was copied from these projects: their mechanisms and behaviour were studied
from source and documentation, and Mandao's implementation is its own code against documented
interfaces. See `docs/research/` for the per-project notes.