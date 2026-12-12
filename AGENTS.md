# AGENTS.md

Instructions for AI agents and automated workers in the Mandao repository. Humans should read
[CONTRIBUTING.md](CONTRIBUTING.md); this file adds the operational rules for agents.

## What this project is

Mandao is a native terminal emulator in Rust whose entire UI is drawn by
[Rune](https://github.com/anomalyco/rune), the UI framework by Anomaly. Product target: Arch
Linux + KDE Plasma 6 + Wayland. Development hosts: Windows 11 (MSVC) and WSL2 Arch.

Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/PLAN.md](docs/PLAN.md) and
[CONTRIBUTING.md](CONTRIBUTING.md) before changing anything.

## Shared desktop guidelines

Read `../rune-desktop-guidelines/README.md`, `../rune-desktop-guidelines/AGENTS.md`
and the relevant guides before working on Mandao. If the checkout is missing, use the
[private repository](https://github.com/javicordero/rune-desktop-guidelines).
For changes to Mandao's name, repository, visibility or visual identity, update only
`../rune-desktop-guidelines/paletas/mandao.md` among the app profiles. The web agent
adapts the icon for `/projects`. Check existing guidance before sharing technical findings.

## Hard rules

- **Never run `git add`, `git commit` or `git push` unless Javier explicitly authorizes it.**
  Leave changes in the working tree and report what changed.
- **Rune stays the UI layer.** Do not replace it, wrap it in another windowing stack, or add a
  second Wayland connection, wgpu, winit, vte or i18n engine.
- **Keep sibling repositories intact.** Work only inside this checkout, except for explicitly
  requested documentation in `../rune-desktop-guidelines/`. Do not edit Rune
  checkouts, other project repositories or shared toolchains on the same machine.
- **The license is TBD (Q2).** Do not add or change a license file, and do not assume reuse
  rights. Never fill in a license choice on Javier's behalf.
- **No Rune below the UI.** `mandao-core` and `mandao-config` must never depend on Rune,
  winit, wgpu or Wayland; only `mandao` may depend on Rune.
- **`Cargo.lock` is canonical.** Do not bump dependencies, the Rune pin or the toolchain
  outside an explicit task.
- **Do not clone Rune inside this repository.** Cargo fetches the pinned revision.
- **Documentation must be honest.** State what is implemented, what is design and what is
  pending validation on Arch/KDE. Never invent features or benchmark numbers.

## Layout

| Path | Contents |
|---|---|
| `crates/mandao-core/` | VT emulator wrapper, Unicode/width, input encoding, OSC, PTY, sessions (no Rune) |
| `crates/mandao-config/` | TOML schema, merge, validation, themes, keybindings, XDG paths, hot reload (no Rune) |
| `crates/mandao/` | Rune UI shell, i18n facade, CLI and wiring (the only Rune crate) |
| `assets/` | Icons, desktop entry, terminfo, shell integration, themes |
| `packaging/arch/` | PKGBUILD template (unpublished) |
| `scripts/` | Install/uninstall/bench helpers |
| `docs/` | Architecture, ADRs, research, plan and user docs |

## Build and test

The toolchain is pinned to **Rust 1.99.1** (`rust-toolchain.toml`), edition 2024, resolver 3.
Rune is a git dependency pinned to `037b027` with matching `[patch.crates-io]` entries.

### Windows 11 (PowerShell)

Prerequisites: Visual Studio Build Tools with the *Desktop development with C++* workload,
the Windows SDK and git.

```powershell
cargo check -p mandao-core -p mandao-config
cargo check -p mandao
cargo test --workspace
cargo fmt --all --check
cargo clippy -- -D warnings
cargo deny check
cargo run -p mandao
```

Debug Rune builds may need a 64 MiB main-thread stack. The linker flag is documented but
commented out in `.cargo/config.toml`; enable it only after reproducing the overflow (see
[docs/BUILD.md](docs/BUILD.md)).

### WSL2 Arch (and the target Arch machine)

Build on the Linux filesystem (for example `~/src/mandao`), **never on `/mnt/c`**. Install the
dependencies listed in [docs/BUILD.md](docs/BUILD.md), then run the same Cargo commands.

Rune builds are heavy: expect several minutes and 4.5-9 GB of RAM for a cold debug build.

## Current status

- M0 (workspace scaffold and interface freeze): **done**.
- M1 (core VT/damage), M4 (PTY/sessions) and M8 (config/themes/i18n): **implemented**.
- M2 (Unicode/input encoding) and M3 (OSC router): modules implemented with unit tests; the
  acceptance suites are still pending.
- M5: the Rune UI has a terminal surface backed by a real PTY, per-row memoization and
  reproducible scenes. Tabs/panes (M7), settings (M9) and menu/links (M10) are pending.
- `cargo test --workspace`, `cargo fmt --all --check` and `cargo clippy` pass on Windows MSVC and
  WSL2 Arch (336 tests on Windows, 337 in WSL2 Arch, verified 2026-12-12; the difference is
  platform-gated tests in paths and PTY).
- Open questions: Q1 (final Rune revision/fork confirmation) and Q2 (license) are Javier's.

## Documentation conventions

- English everywhere except `README.es.md`.
- Keep `README.md` and `README.es.md` in sync.
- Never claim a feature is implemented or a benchmark exists without evidence.
- Architecture decisions live in `docs/ARCHITECTURE.md`/ADRs; do not duplicate them in user
  docs.
