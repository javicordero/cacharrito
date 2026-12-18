# AGENTS.md

Instructions for AI agents and automated workers in the Cacharrito repository. Humans should read
[CONTRIBUTING.md](CONTRIBUTING.md); this file adds the operational rules for agents.

## What this project is

Cacharrito is a native terminal emulator in Rust whose entire UI is drawn by
[Rune](https://github.com/anomalyco/rune), the UI framework by Anomaly. Product target: Arch
Linux + KDE Plasma 6 + Wayland. Development hosts: Windows 11 (MSVC) and WSL2 Arch.
Workspace version `0.0.1`, pre-alpha.

## Shared desktop guidelines

Read `../rune-desktop-guidelines/README.md` and `../rune-desktop-guidelines/AGENTS.md`
before working on Cacharrito, and apply `../rune-desktop-guidelines/PROMPT.md` to the scope of the
task. The guidelines checkout is private; if it is missing, ask Javier for access instead of
cloning it. Also read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md),
[docs/PLAN.md](docs/PLAN.md) and [CONTRIBUTING.md](CONTRIBUTING.md) before changing
anything.

## Method of work (from PROMPT.md)

1. **Understand the starting point.** Check the state of this repository, identify other
   agents' work in progress, and read the shared guides plus Cacharrito's architecture, plan and
   tests. Note the Rune revision, target platforms and critical flows.
2. **Audit and implement.** Walk real user flows end to end. Prioritise data loss, crashes and
   functional failures, then responsiveness, resource use and visual quality. Make small,
   verifiable changes; keep behaviour covered by tests.
3. **Investigate and contrast.** Check Rune's documentation and code at the pinned revision,
   and how other native applications solve the same problem. Prefer Rust and Rune
   capabilities when they cover the need with less complexity.
4. **Validate.** Run the project checks (`cargo fmt`, `cargo check`, `cargo clippy`,
   `cargo test`, `cargo deny`) and exercise the real executable when the harness can hide
   startup, stack, window or event differences. Review both themes, narrow windows, scaling
   and translations where relevant.
5. **Improve shared knowledge.** Ask what the next agent should do differently. Record
   reusable techniques, Rune limitations or discarded alternatives in the shared guide;
   correct `PROMPT.md` itself when the method is ambiguous or missing a check. Keep
   app-specific decisions in this repository.
6. **Publish and report.** Review the diff and `git diff --check`, commit only your files,
   and summarise problems, changes, tests, measurements and pending work.

## Repository map

| Path | Contents |
|---|---|
| `crates/cacharrito-core/` | VT engine over `alacritty_terminal`, Unicode/width, OSC 7/133, PTY, sessions/tabs, cwd fallback, input encoding. Never depends on Rune. |
| `crates/cacharrito-config/` | TOML schema, merge, validation, themes, keybindings, XDG paths, save, session state (`state.rs`) and hot-reload watcher. Never depends on Rune. |
| `crates/cacharrito/` | Rune UI (`ui/app.rs`, `ui/tabs.rs`, `ui/terminal.rs`, `ui/keys.rs`, `ui/scenes.rs`), i18n catalogs (EN/ES), CLI (`main.rs`, `cli.rs`). The only Rune crate. |
| `assets/` | Product icons (SVG and hicolor PNGs), desktop entry, terminfo, shell integration, bundled themes. |
| `docs/` | Architecture and ADRs, research, plan, user docs, performance artifacts. |
| `packaging/arch/` | Unpublished PKGBUILD template and its packaging notes. |
| `scripts/` | `install.sh`, `uninstall.sh`, `bench.sh`, `bench.ps1`, `rasterize-icons.sh`, baselines. |
| `.github/workflows/ci.yml` | CI: core/config on Windows and Linux, cacharrito on Windows, fmt/clippy, cargo-deny. |

## Architecture rules

- **Rune stays the UI layer.** Do not replace it, wrap it in another windowing stack, or add a
  second Wayland connection, wgpu, winit, vte or i18n engine. Rune owns window, GPU, text,
  input and the only Wayland connection.
- **No Rune below the UI.** `cacharrito-core` and `cacharrito-config` must never depend on Rune,
  winit, wgpu or Wayland; only `cacharrito` may depend on Rune. CI checks this with
  `cargo tree`.
- **Pinned toolchain and Rune.** Rust **1.99.1** (`rust-toolchain.toml`), edition 2024,
  resolver 3. Rune is pinned by git revision
  `037b02768f45a04c81775a2c343dbeda7373f67f` in `crates/cacharrito/Cargo.toml` plus the matching
  `[patch.crates-io]` set in the root `Cargo.toml`. Every Rune crate and patch moves
  together; Q1 (final revision/fork confirmation) is still open with Javier.
- **`Cargo.lock` is canonical.** Do not bump dependencies, the Rune pin or the toolchain
  outside an explicit task.
- **Do not clone Rune inside this repository.** Cargo fetches the pinned revision.
- **The license is TBD (Q2).** Do not add or change a license file, and never choose a
  license on Javier's behalf.
- **Keep sibling repositories intact.** Work only inside this checkout, except for explicitly
  requested documentation in `../rune-desktop-guidelines/`.

## Build and test

Arch/WSL dependencies (from `docs/BUILD.md`): `base-devel git rustup pkgconf libxkbcommon
wayland mesa vulkan-icd-loader fontconfig freetype2`. Windows needs Visual Studio Build
Tools with C++, the Windows SDK and the `x86_64-pc-windows-msvc` target.

```sh
cargo check -p cacharrito-core -p cacharrito-config
cargo check -p cacharrito
cargo test --workspace
cargo fmt --all --check
cargo clippy -- -D warnings
cargo deny check

cargo run -p cacharrito
```

Headless scenes in debug builds: `cargo run -p cacharrito -- --list-scenes`,
`cargo run -p cacharrito -- --snap --scene <name>` and `cargo run -p cacharrito -- --headless`.
Release builds omit Rune's tooling.

Build on the Linux filesystem (for example `~/src/cacharrito`), **never on `/mnt/c`**. Rune
debug builds are heavy: several minutes and 4.5-9 GB of RAM for a cold build. Windows
headless runs use a 64 MiB thread stack in `main.rs`; the linker-flag alternative is
documented but commented out in `.cargo/config.toml` until verified.

## Measurements

Follow `../rune-desktop-guidelines/rendimiento/README.md`. Cacharrito's web identifier is
`terminal` (from `../rune-desktop-guidelines/paletas/cacharrito.md`).

- Keep the reproducible test and raw samples here: `scripts/bench.sh`, `scripts/bench.ps1`,
  `docs/BENCHMARKS.md` and `docs/perf/`.
- Register only real series in `../rune-desktop-guidelines/rendimiento/terminal/<serie>.json`,
  with `"project": "terminal"`, date, revision, unit, method, conditions, bilingual labels
  and `samples` in run order. The web computes the median.
- Use `"machine": "pavilion-15-v1"` only for measurements on the reference laptop, verified
  as described in the catalog. In `environment`, state the real system, kernel and session.
- There is no target-hardware measurement yet and no series in the catalog. Never publish
  dev-host numbers as product results and never invent samples. Separate incompatible
  platforms and methods into different series.
- Announce created or updated series and the catalog commit to the web agent.

## Icons and README header

- The official glyph is `../rune-desktop-guidelines/iconos/terminal/icon.png` (published,
  36 × 32 px, RGBA, SHA-256
  `fc783fc0dc87d933047aee7d7b8599b52077bb300e3a5605763e70735e7edbbc`). The documentation
  copy is `docs/assets/terminal.png`, imported byte for byte; provenance is recorded in
  `docs/assets/README.md`.
- The product master is `assets/icons/io.github.javicordero.Cacharrito-36x32.png`, an
  identical byte-for-byte copy of the official glyph. `assets/icons/` holds the generated
  product icons for the window, desktop entry and packaging. Never edit them by hand: run
  `bash scripts/rasterize-icons.sh`, which verifies the master hash and derives the 16-512
  PNGs, scalable SVG and symbolic SVG (see `assets/icons/README.md`).
- Never recolour, resize or redraw the official glyph. The README header may use a
  presentation plate for one theme only: `docs/assets/terminal-dark.png` is the same glyph
  over the Ember Light background `#F4EFE6` because the plain icon fails WCAG 3:1 on GitHub's
  dark background (see `docs/assets/README.md`).
- When the web publishes a new `icon.png`, verify the hash, reimport both the documentation
  copy and the product master, regenerate the derivatives and update the recorded hashes.

## Palette profile

Maintain `../rune-desktop-guidelines/paletas/cacharrito.md` when Cacharrito's official name,
repository, visibility, web identifier or visual identity changes. Edit only that profile
among the app profiles; the web agent adapts the icon for `/projects`. The theme files in
`assets/themes/` are the source of truth for colours.

## Commits and publishing

- Small commits, one per logical change. Keep documentation commits separate from code
  commits.
- Never `git add`, `git commit` or `git push` unless Javier or the task explicitly
  authorizes it. Never push without an explicit request.
- Stage by path (`git add <file>`), never `git add -A`; never include another agent's
  files. Check `git status --short --branch` before and after.
- Run `git diff --check` before committing. Messages in English, imperative, following the
  prefixes already used in history (`docs:`, `perf:`, `fix(ci):`).
- Follow `CONTRIBUTING.md` for anything it covers, but do not edit it unless asked.

## Documentation

- English everywhere except `README.es.md`.
- Keep `README.md` and `README.es.md` in sync: same commands, scope, limits and links, with
  correct anchors in each language. Translate prose and alt text, not file names, arguments
  or real interface labels.
- Never claim a feature is implemented or a benchmark exists without evidence. Distinguish
  implemented, designed and pending validation.
- Architecture decisions live in `docs/ARCHITECTURE.md` and its ADRs; do not duplicate them
  in user docs.

## Shared learnings

When something is learned, record the **problem**, the **decision**, how it was **verified**
and its **limits**. Put app-specific decisions in this repository's docs; reusable Rune or
Rust techniques in the matching shared guide; method gaps in `PROMPT.md`; identity or
repository changes in the palette profile. Mention the Rune revision when an API depends on
it. Never publish local paths, private data or measurements without context.

## Current status

Pre-alpha. The three-crate workspace exists (M0 done); the VT core, PTY/sessions, tabs
(open/switch/close with a 32 px Rune bar and default shortcuts), last-cwd persistence
(`$XDG_STATE_HOME/cacharrito/state.toml`, `working-directory = "last"`), `--working-directory`
and configuration are implemented. Unicode/input and OSC acceptance suites (M2/M3), validation
on the real Arch + KDE machine and target-hardware measurements are pending. Split panes,
tab drag/reorder/rename, settings UI, search, command palette and context menus are deferred
per `docs/PLAN.md`. Q1 (Rune revision/fork set) and Q2 (license) are Javier's decisions.

## Linux desktop integration

Before adding or changing a Linux desktop integration, consult the catalog and candidates in `../rune-desktop-guidelines/arquitectura-linux.md` and review `../desktop-platform/README.md` ([public repository](https://github.com/javicordero/desktop-platform)). Reuse an existing contract or Rune API before duplicating code. Record shared needs in the guide; extract only when two consumers need the same contract. Keep builds independent of private access.
