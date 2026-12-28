# AGENTS.md

Read `docs/ARCHITECTURE.md`, `docs/PLAN.md` and `CONTRIBUTING.md` before implementation. Keep themes in `assets/themes/` and reproducible measurements in `scripts/bench.sh`, `scripts/bench.ps1`, `docs/BENCHMARKS.md` and `docs/perf/`.

For shared work, consult `../mypc-engineering/AGENTS.md` · `../mypc-platform/projects/cacharrito/`. Keep builds independent of this private checkout.

Instructions for AI agents and automated workers in the Cacharrito repository. Humans should read
[CONTRIBUTING.md](CONTRIBUTING.md); this file adds the operational rules for agents.

## What this project is

Cacharrito is a native terminal emulator in Rust whose entire UI is drawn by
[Rune](https://github.com/anomalyco/rune), the UI framework by Anomaly. Product target: Arch
Linux + KDE Plasma 6 + Wayland. Development hosts: Windows 11 (MSVC) and WSL2 Arch.
Workspace version `1.0.7` (first public release: v0.1.0).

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
- **The license is MIT** (`LICENSE`), Javier's decision. Do not change it on his behalf.
- **Keep sibling repositories intact.** Work only inside this checkout, except for explicitly
  requested documentation in `../mypc-engineering/`.

## Updater rules (`vendor/rune-updater` and pill placement)

- **Automatic check timing and backoff.** `vendor/rune-updater/src/lib.rs` waits 3 s
  (`INITIAL_DELAY`) before the first automatic check, checks every 6 h (`CHECK_INTERVAL`) on
  success, retries failed `Action::Check` runs with short backoff
  (`RETRY_DELAYS = [5 * 60, 15 * 60, 60 * 60]`), and resets `failures = 0` and the delay to
  6 h when a check succeeds. Turning on `Action::Automatic(true)` while `ready().is_none()`
  enqueues `Action::Check` immediately.
- **Pill placement.** Always mount `rune_updater::pill!` (or Cacharrito's
  `update_pill_button` equivalent) inside a horizontal `row()` container in the top bar /
  titlebar / tab-strip (before `window_controls` or right-edge buttons) — never directly in
  the root `col()`, where it can overlap `integrated_titlebar` or push window chrome without
  accounting for its height. In Cacharrito, the pill mounts inside `tabs::view`'s `controls`
  `row()` (before the settings gear) or, when `tab-bar = "never"`, inside `update_pill_bar`
  whose `UPDATE_BAR_HEIGHT` is subtracted from `terminal_height`.
- **Memoization.** If a container holding the update pill is ever wrapped in `rune::memo(...)`,
  include `rune_updater::ready()` (plus any enabled/idle/pending condition) in the memo key so
  the pill appears automatically when a download completes. Currently neither `tabs::view` nor
  `update_pill_bar` is memoized.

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

## Icons and README header

- The official glyph is `../mypc-platform/projects/cacharrito/identity/icon.png` (published,
  36 × 32 px, RGBA, SHA-256
  `c54a7f9126f79423044994df68107593973202de84c794cb72bc87d30541eac9`). The documentation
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

## Commits and publishing

- **Protected GitHub Flow on `main`:** no direct pushes, no force-push, and no
  permanent `dev` branch. Every change starts on a short-lived branch or
  worktree from `origin/main` (`feat/...`, `fix/...`, `perf/...`,
  `refactor/...`, `docs/...`) and merges via Pull Request (Squash and merge or
  Rebase and merge; rebase onto `origin/main` instead of merging `main` back).
- After a PR is merged (GitHub auto-deletes the remote branch), remove the
  local worktree and branch immediately (`git worktree remove`, `git branch -d`,
  `git worktree prune`).
- Releases go through a release PR to `main` + annotated tag (`vX.Y.Z` or
  `vX.Y.Z-rc.N`). Urgent hotfixes use a temporary `release/X.Y` branch from the
  affected tag only when `main` already has unreleased changes, with a
  cherry-pick back to `main` and deletion afterwards.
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

## Current status

1.0.7. The three-crate workspace exists (M0 done); the VT core, PTY/sessions, tabs
(open/switch/close with a 32 px Rune bar and default shortcuts), split panes, scrollback
search, right-click context menus, the settings window over `rune-settings`, last-cwd
persistence (`$XDG_STATE_HOME/cacharrito/state.toml`, `working-directory = "last"`),
`--working-directory` and configuration are implemented. Unicode/input and OSC acceptance
suites (M2/M3), validation on the real Arch + KDE machine and target-hardware measurements
are pending. Tab drag/reorder and the command palette are deferred per `docs/PLAN.md`.
Q1 (Rune revision/fork set) is Javier's decision.
