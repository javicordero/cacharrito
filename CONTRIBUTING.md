# Contributing to Cacharrito

Cacharrito is a native terminal emulator in Rust whose UI is drawn by Rune. It is project #002
of «My PC, My Software» by Javier Cordero, targeting Arch Linux + KDE Plasma 6
+ Wayland.

## Status

The M0 workspace exists: three crates, the pinned toolchain and a Rune UI shell. The terminal
core, PTY/sessions and configuration are implemented (M1-M4, M8; M2/M3 acceptance suites still
pending), and the Rune UI draws a terminal surface backed by a real PTY with reproducible
scenes (M5). Tabs/panes, settings, menus and the rest of the UI are still pending, so the
conventions below apply to all new work. The rules are the ones agreed in `docs/PLAN.md`.

## Before you start

1. Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the v1 architecture, decisions
   (D1-D18), risks (H1-H5) and open questions (Q1-Q6).
2. Read [docs/PLAN.md](docs/PLAN.md) for milestones, path ownership and acceptance criteria.
3. Check the milestone you are working on: each milestone owns a set of paths exclusively.

## Language conventions

- The app UI is **English by default**; Spanish is shipped from day one. Both catalogs must
  stay at parity (a test enforces it).
- Code, identifiers, comments, commit messages and documents are written in **English**,
  except `README.es.md` and any Spanish translation explicitly requested.
- User-facing strings live in the embedded catalogs (`crates/cacharrito/src/i18n/en.rs` and
  `es.rs`) and go through the `Messages` facade. A `locales/<lang>/` tree is the target
  layout, not the current one. Never concatenate translated fragments, and never translate
  terminal output, commands, paths, action ids or key names.

## Rust conventions

- Toolchain **1.99.1** (`rust-toolchain.toml`), edition 2024, resolver 3. Do not bump it in a
  feature branch; dependency and toolchain changes belong to M0 or an explicit Main task.
- `cargo fmt` before every change; CI runs `cargo fmt --all --check`.
- `cargo clippy -- -D warnings` must be clean; warnings are errors.
- Every milestone must pass, on **Windows MSVC and WSL2 Arch**:
  `cargo check -p <crate>`, `cargo test -p <crate>`, `cargo fmt --all --check` and
  `cargo clippy -- -D warnings`.
- Prefer clear ownership over clever lifetimes: IDs are generation-tagged newtypes in maps,
  never process-global singletons.

## Crate structure

| Crate | Role | May depend on Rune? |
|---|---|---|
| `cacharrito-core` | VT emulator wrapper, Unicode/width, input encoding, OSC router, PTY, sessions | **No** |
| `cacharrito-config` | TOML schema, merge, validation, themes, keybindings, XDG paths, hot reload | **No** |
| `cacharrito` | Rune UI (terminal surface today; tabs, panes, settings, menu, links pending), i18n facade, CLI, wiring | Yes (only crate) |

Dependencies point downward only. `cacharrito-core` and `cacharrito-config` must never depend on
Rune, winit, wgpu or Wayland; CI checks the dependency tree.

## Dependency policy

- **One of each:** never add a second `wgpu`, `winit`, `vte`, i18n engine or windowing stack.
  Rune owns the window, GPU, text and platform layer and is not substituted.
- `Cargo.lock` is committed and canonical; only M0 (or an explicit Main task) changes pins.
- `deny.toml` allows MIT, Apache-2.0, BSD-3-Clause, CC0-1.0 and Unicode-3.0 (ICU4X).
  GPL/AGPL code is not allowed in Cacharrito.
- Adopt mechanisms, not implementations. Do not copy code from other terminals (kitty and
  Konsole are GPL; Alacritty is Apache-2.0; Rune is MIT). Read the license before pasting
  anything.

## Tests

- Tests must be deterministic and must not require a desktop session for unit tests; use the
  mock PTY on Windows unless the milestone is explicitly about ConPTY.
- Add tests with the change: ref recordings for VT behaviour, property tests for invariants,
  golden sequences for input encoding, headless snapshots for UI.
- Never retry until green. A flaky test is a bug.
- Performance and memory claims need M12's protocol and raw data; "no number without a
  report" (see [docs/BENCHMARKS.md](docs/BENCHMARKS.md)).

## Git flow

- **Do not run `git add`, `git commit` or `git push` in the Cacharrito repository until Javier
  explicitly authorizes it.** Prepare changes and leave them in the working tree.
- One owner per path: a worker edits only its milestone's paths. Touching another
  milestone's files is a merge conflict by definition.
- Interface changes go through Main (M0 contract).

## Documentation ownership

- Main owns `docs/ARCHITECTURE.md`, `docs/PLAN.md`, `docs/architecture/**` and
  `docs/research/**`. Do not edit them.
- Contributors may edit `README.md`, `README.es.md`, `CONTRIBUTING.md` and the rest of
  `docs/` (build, usage, config, keybindings, benchmarks, troubleshooting).
- Documentation must state what is implemented, what is design and what is pending
  validation on Arch/KDE. Do not invent features or benchmark results.

## Configuration compatibility

- `schema-version` is advisory: a newer file is loaded read-only and never overwritten.
- Never repurpose a key. Rename with an alias plus a deprecation warning for two minor releases.
- Unknown keys warn and are ignored so a newer config does not brick an older binary.

## Security

Terminal output is untrusted. OSC 52 reads are denied, OSC 52 writes are copy-only and
focus-gated, links never auto-open (scheme allowlist), and payloads are capped. Any feature
that parses child output must respect those rules.

## Proposing changes

Open an issue or discussion in the Cacharrito repository (once published) or talk to Javier
directly. For architecture changes, write an ADR under `docs/architecture/` only if Main asks
for it; otherwise raise the question first.

## License

Cacharrito's license is **TBD** (open question Q2; MIT recommended). Contributions cannot be
formally licensed until that decision is made; ask Javier before contributing substantial
code.