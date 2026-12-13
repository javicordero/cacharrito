# Cacharrito documentation

Index of the documentation in this repository (2026-12-11). Cacharrito is a native terminal
emulator in Rust with a Rune UI, targeting Arch Linux + KDE Plasma 6 + Wayland.

> **Status:** early implementation. The M0 workspace exists and builds; the terminal core,
> PTY/sessions and configuration are implemented (M1-M4, M8; M2/M3 acceptance suites still
> pending), and the Rune UI has a terminal surface with reproducible scenes (M5). Documents
> describe design and intent unless they say a behaviour is implemented. Each page has a
> **Status** and a **Pending** section.

## Canonical (Main-owned)

| Document | Content |
|---|---|
| [ARCHITECTURE.md](ARCHITECTURE.md) | v1 architecture, decisions D1-D18, risks H1-H5, open questions Q1-Q6, budgets |
| [PLAN.md](PLAN.md) | Milestones M0-M13, path ownership, acceptance criteria, waves, release gate |
| [architecture/](architecture/) | ADR 01 core/PTY, ADR 02 config/i18n/desktop, ADR 03 Rune UI/render, ADR 04 performance |
| [research/](research/) | Research reports 00-16 (terminals, Rune, performance, UX, Windows, desktop, VT) |

## User and contributor documentation

| Document | Content |
|---|---|
| [../README.md](../README.md) / [../README.es.md](../README.es.md) | Project overview, status, planned features, credits (EN/ES) |
| [../CONTRIBUTING.md](../CONTRIBUTING.md) | Conventions, crate structure, dependency policy, git flow |
| [BUILD.md](BUILD.md) | Windows and Arch/WSL setup, toolchain pin, Rune dependency |
| [USAGE.md](USAGE.md) | CLI, usage and current state |
| [CONFIG.md](CONFIG.md) | Configuration schema, reference and validation |
| [KEYBINDINGS.md](KEYBINDINGS.md) | Default key map and rules |
| [BENCHMARKS.md](BENCHMARKS.md) | Reproducible protocol, budgets and dev-host baseline |
| [TROUBLESHOOTING.md](TROUBLESHOOTING.md) | Known and expected environment problems |
| [ARCHITECTURE-LINKS.md](ARCHITECTURE-LINKS.md) | Index of architecture/research documents without duplicating them |

## Conventions

- English is the documentation language except `README.es.md`.
- Never claim a feature is implemented or a benchmark number exists without evidence.
- Performance numbers require the protocol in [BENCHMARKS.md](BENCHMARKS.md) and raw data.
- Architecture decisions live in `ARCHITECTURE.md`/ADRs; do not duplicate them in user docs.