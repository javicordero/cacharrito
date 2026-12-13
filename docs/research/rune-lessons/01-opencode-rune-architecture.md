# opencode-rune: Architecture & Performance Lessons for Cacharrito

Source: `https://github.com/anomalyco/opencode-rune`, shallow clone at commit `5352dcb` (2026-12-12).
Method: source inspection plus `cargo metadata --no-deps` (cargo 1.99.1) on a Windows host. I did not
build or run the app (it needs the pinned `anomalyco/rune` git dependency and a very large build), so
every runtime number below is quoted from the repository's own docs/perf artifacts and is marked as
project-reported. Structural numbers (LOC, crates, dependency edges, file counts) are measured locally.

## 1. Workspace shape

`Cargo.toml` declares resolver 3, edition 2024, and **64 workspace members**: 5 apps, 29 features,
30 crates. Three crates are excluded from the workspace and built separately: `apps/browser-engine`,
`apps/office-engine`, `crates/office-preview`. `Cargo.lock` resolves 747 packages; the toolchain is
pinned to rustc 1.99.1 (`rust-toolchain.toml`).

Rust LOC measured across `apps/`, `crates/`, `features/` (2,330 files):

| Tier | Files | LOC | Notes |
|---|---:|---:|---|
| `apps/` | 911 | 256,890 | `apps/desktop` alone: 786 files, 214,657 LOC |
| `crates/` | 914 | 245,937 | `session-view` 60,234; `opencode-kit` 37,869; `browser-pane` 26,324; `opencode-plugin-runtime` 21,040 |
| `features/` | 505 | 140,881 | 29 crates; largest `settings` 16,689, smallest `tips` 465 |
| Total | 2,330 | 643,708 | ~598k excluding the three excluded sidecar crates |

Median workspace member: **3,120 LOC**. The distribution is deliberately wide and shallow: many
small leaf crates around a few large reusable ones. Longest internal dependency chain is 7
(e.g. `apps/desktop-library -> opencode-desktop -> feature -> session-view -> opencode-ui ->
opencode-kit -> net-trust -> ureq-web`). A feature crate has on average **6 internal dependencies**
and never depends on a sibling feature.

### Crate map (Tier 3 highlights)

- `crates/opencode-kernel`: 12 files, 2,629 LOC, only two dependencies (`rune`, `opencode-i18n`).
  It is the shell kernel: `StateSlots`, `OverlayStack/Dispatcher`, `LifecycleScheduler`,
  `CommandRegistry`, `Feature<S>`.
- `crates/opencode-ui`: design-system foundation (palette, themes, dialogs, scroller, popover,
  keymap, widgets). Forbids unsafe; zero `session-view` dependency.
- `crates/opencode-runtime`: headless explicit state machines (`machines/{fork,pages,queue,rewind,
  send_failed,send_reason,take_back}.rs`, `server_machine.rs`, `window/`).
- `crates/opencode-kit`: OpenCode HTTP/SSE/WS client, server discovery, and the session/transcript
  model. `client/`, `model/`, `path/`, `servers/`.
- `crates/opencode-servers`: multi-server shell machines and registry (zero UI/storage deps).
- `crates/opencode-storage`: SQLite persistence with write-behind, cache, journal, FTS search.
- `crates/session-view`: embeddable virtualized timeline built on `opencode-ui` and
  `opencode-runtime`.
- `crates/opencode-plugin-runtime` + `opencode-plugin-spec`: the Psychoscript JS plugin host
  primitives and the versioned contract (`contract.json`, 372,189 bytes).

## 2. Layers and boundaries

`ARCHITECTURE.md` defines a progressive-disclosure, three-lane model:

1. **`plugins/<id>/` (Lane A, default):** CommonJS "Psychoscript" JS plugins, hot-reloaded, zero Rust
   compile. 18 built-in plugins (`browser`, `terminal`, `ssh`, `wsl`, `updater`, `review`, `usage`...),
   split into a per-window half and a per-process app half, sharing `Contracts`, services and
   `ui.*` nodes.
2. **`features/<id>/` (Lane B):** Rust feature crates with zero cross-feature dependencies, an
   object-safe `&dyn *Host` boundary, and a thin adapter in `apps/desktop/src/{dialogs,surfaces,
   session,shell,workspace}`.
3. **`crates/<id>/` (Lane C):** reusable/embeddable libraries.

Dependencies flow strictly downward (`apps -> features -> crates`) and this is **machine-enforced**:
`scripts/guardrails/arch-check.mjs` (592 lines, invoked by `scripts/arch-check.sh`) walks the resolved
graph from `cargo metadata` and fails on upward edges, cycles, cross-feature edges, or core-crate
isolation violations (e.g. `opencode-ui` may not depend on `opencode-runtime`).

Where things live:

- **Native Rust:** rendering/UI primitives, terminal core, PTY, storage, HTTP/SSE, windowing,
  plugin VM, all state machines and models.
- **Rune (`rune`, `rune-kit`, `rune-core`...):** declarative element tree, layout/paint, text, knobs,
  reactivity (`Tracked`, `RetainedRegion`, `Selector`, `memo`), wallpaper/platform integration.
- **Psychoscript JS:** optional UI features, panels, dialogs, commands, provider integrations.

Extension points: `Feature::register` (slots, overlays, commands, scheduler systems, lifecycle
hooks), the plugin contract, and the embeddable crates (`session-view`, `opencode-code-view`,
`rune-parts`, `terminal`, `browser-pane`).

## 3. Design patterns

### Kernel registries instead of a growing App struct

`apps/desktop/src/app.rs` is capped at **94 effective fields** by a ratchet in the architecture check;
new state must go into `opencode_kernel::StateSlots` or a plugin. `StateSlots` (`crates/opencode-kernel/
src/slots.rs`) stores `rune::Tracked<T>` values behind static `Slot<T>` handles resolved to a dense
`Vec` index via an `AtomicUsize` (zero hashing on access, `get_two_mut`, `untracked`, `touch`).
Reading a slot inside `rune::region` subscribes exactly like a `Tracked<T>` field.

### Four-phase lifecycle scheduler

`apps/desktop/src/tick.rs` declares **14 named stages** across `Phase::{Ingest, Derive, React, Persist}`
(7/3/3/1). `LifecycleScheduler` resolves the stage/system DAG once at startup with Kahn's algorithm
(lexicographic tie-break, registration-order independent) and panics on duplicate names, missing
`after` targets, or cycles. Per-frame functions are stored as a flat struct-of-arrays for cache
density; `PerServer` variants run for parked server halves. This converts "call order by convention"
into a validated data structure.

### Explicit state machines everywhere

Policy (`AGENTS.md`): one `enum State` carrying only data valid per variant, one
`step(&mut State, Event) -> Effects`, and no I/O inside the transition. Examples:
`features/find/src/machine.rs`, `crates/opencode-runtime/src/machines/*`,
`crates/opencode-storage/src/machine/write_behind.rs` (write-behind is itself a state machine with
`Attempt` sequence numbers so stale write results are discarded).

### Overlays, keys and commands as data

`OverlayDispatcher` declares 10 visual layers, 4 key bands and 4 Escape bands in one module
(`apps/desktop/src/shell/overlays.rs`), pre-sorted at startup and validated for duplicate/backward
edges. `CommandRegistry` is a single registry merged into palette, `/slash` and shortcut catalog.
`CommandEntry` is a small `Copy` struct of function pointers (`run`, `enabled`, `titled`, `words`).

### Errors, config, storage

- **Errors:** hand-written domain enums, not `anyhow`/`thiserror` in the workspace. E.g.
  `opencode_kit::wire_error::{WireError, WireKind}` distinguishes unreachable / timeout / dropped /
  TLS / redirected / not-OpenCode / status / shape / too-large; `WriteTrouble` distinguishes
  `DiskFull` from other failures. The only `anyhow` dependency is in the excluded `office-preview`
  sidecar. UI-facing text is generated from the structured error.
- **Config:** `features/settings` uses static `const` row descriptors and handwritten codecs that
  preserve unknown fields and `Option<bool>` override absence, plus explicit legacy migrations.
  No reflection or proc-macro registration.
- **Storage:** one SQLite DB per process; reads from memory after a boot transaction; writes go
  behind (2 s coalescing for state/window frames, 5 s for documents, Tier 0 `synchronous = FULL`
  for outbox/trust); a draft journal survives a kill; flush hooks on hide/close/quit.
- **Testing:** deliberate policy of **zero automated tests** ("Application code is truth, tests are a
  poor replica"). Verification is by building and running `--fixture`, stories, or live. The
  architecture check enforces the absence of `#[test]`, test files and test directories. Stories
  and fixtures are explicitly not assertions. Contrast: the repo ships perf benches and 64-bit
  `size_of` assertions as compile-time checks.
- **Linux packaging:** `apps/desktop/scripts/package-linux.sh` builds AppImage/DEB/RPM on Ubuntu
  24.04: hicolor icons, a `.desktop` entry with `StartupWMClass` and a URL scheme, an AppArmor
  profile for the Chromium sandbox, glibc ceiling verification, `strip --strip-unneeded` followed by
  a `--unwind-check` run. There is **no PKGBUILD/AUR packaging in-tree**; Arch users would rely on
  the AppImage or downstream packaging.

## 4. Performance architecture

### Reactivity and frame work

- Fine-grained `Tracked` cells + `rune::region` subscriptions; `Tracked::untracked` for cross-session
  reads; `Selector`/stamp early cutoff so PTY output and cursor blink do not dirty enclosing views.
- `RetainedRegion` is restricted to isolated high-frequency leaf islands (live terminal grid,
  perf panel, plugin edge slots) and never wraps scroll/sticky/input containers.
- Virtualized timeline with row memoization keyed by hashes and bounded caches.
- Per-frame cadence modes (`PollMode::{Full, Quiet, Drag, SameFrame}`) and `BgServerCadence` gate
  background work; structural stamps replace hashing large state per token.

### Memory as a hard invariant

`docs/memory-and-performance.md` targets **<= 200 MB active / ~100 MB idle** private memory
(project target, not independently measured here). Mechanisms:

- 64-bit `const _: () = assert!(size_of::<T>() ...)` locks on hot types, e.g. `RenderedCell == 16`,
  `Grapheme == 4` (`crates/terminal/src/types.rs`, `grapheme.rs`), `SessionInfo == 136`,
  `RowSpec <= 64`.
- Boxed cold fields, interned strings, `Arc` sharing, zstd-packed off-viewport messages, explicit
  byte budgets and rest/active eviction with `shrink_to` hysteresis.
- Linux keeps a **patched mimalloc 3.3** (vendor patch: `MADV_DONTNEED`, 250 ms purge delay,
  16 KiB initial commit, `MADV_NOHUGEPAGE`), measures `RssAnon` rather than `VmRSS`, and trims C
  heaps (Mesa/GLib) off the UI thread at rest. Windows/macOS use the system allocator.
- Plugin VMs go dormant (at most one VM slept per sweep, 20 s cadence, 45 s cold threshold) and
  native chrome avoids waking them.

### Build and runtime profiles

Root `Cargo.toml` defines `dev`, `dev-fast`, `release-quick`, `release-thin`, `perf`, `release`.
Release uses **fat LTO + 1 codegen unit**; `opt-level = 3` is kept on frame-hot crates
(`rune`, `rune-paint`, `rune-text`, `parley_engine`, `opencode-search`, `memchr`...). Profile-guided
optimization data is checked in (`apps/desktop/pgo/*.profdata`) and Linux startup uses a
24,711-line function order file (`startup-order-linux.txt`) through `link-order-linux.sh` so the
first launch reads fewer exe pages.

### Project-reported measurements (quoted, not reproduced)

From `perf/tab-switch.md` (Mac, 1280x820 @2x, `perf` profile, 3 tabs x 480 messages):

- Warm tab switch: **41.53-43.32 ms -> 3.61-4.28 ms** (mean 42.46 -> 3.86 ms), against an 8 ms target.
- Allocations per switch: **~192,000 -> ~18,500**; allocated bytes **~50 MiB -> 4.9 MiB**.
- Cold transcript view mount: 46.57-51.46 ms -> 18.63-23.50 ms.
- Offline-copy encoding: 111.97 MiB -> 8.51 MiB allocated, 1.93-2.95 ms -> 0.20-0.26 ms.

The wins come from avoiding rebuilds and allocations (measured row heights, half-viewport overscan,
page pool, suffix encoder), not from micro-optimizations. The terminal path is the most relevant to
Cacharrito: `crates/terminal` (libghostty-vt FFI + PTY worker + snapshot publishing, 8,952 LOC) and
`features/terminal-surface` (grid paint, retained islands, idle detach, persistence, 11,118 LOC).

## 5. What Cacharrito should adopt

1. **Tiered, machine-checked workspace.** `crates/` (core, UI, terminal engine, storage) ->
   `features/` -> `apps/`, with an `arch-check` script over `cargo metadata`. This is the single
   highest-leverage maintainability lesson: it makes the intended layering executable instead of
   documentary.
2. **A tiny kernel crate.** Registries for state slots, overlays, lifecycle stages and commands let
   features plug in without editing central dispatch. Even a 2.6k-LOC kernel pays for itself.
3. **Explicit state machines** for terminal sessions, tabs/splits, connection/reconnect, update and
   input modes: `enum State` + `step(State, Event) -> Effects`, with timers as events.
4. **Object-safe host traits at crate boundaries** (`&dyn Host`), keeping generics only at Rune
   `El`/`Tx` callback edges. This keeps leaf crates cached and avoids re-monomorphizing feature code
   in the app crate.
5. **Fine-grained reactivity + a retained island only where it matters.** For Cacharrito: the terminal
   grid is the `RetainedRegion` leaf (with an ABA guard on the snapshot); chrome, tabs and settings
   stay ordinary declarative Rune. Size locks on `RenderedCell`/`Grapheme` are directly reusable.
6. **Memory invariants with measurement discipline:** a documented budget, `size_of` asserts, bounded
   caches with active/rest eviction, `RssAnon` on Linux, mimalloc with THP disabled, and off-thread
   C-heap trimming for Mesa/GLib.
7. **Write-behind persistence + journal** for drafts and window state; flush on hide/close/quit.
8. **A perf harness with fixtures and recorded before/after numbers** (strobe-style), plus a profile
   matrix. Adopt PGO/startup order only after a baseline exists.
9. **Packaging hygiene for Arch:** correct `.desktop` with `StartupWMClass`, hicolor icon set,
   URL scheme, AppArmor profile if any sandboxed child process is used, glibc baseline check, and
   `strip` + unwind self-check. Upstream has no PKGBUILD; Cacharrito should own its PKGBUILD and keep
   AppImage as a fallback, not the primary path.
10. **Cheap structural guardrails:** 800-line file cap, folder-shape rules, App-field ceiling,
    naming conventions, and a single `guardrails` entry point.

## 6. What Cacharrito should avoid or adapt

1. **The zero-tests policy.** It is a defensible choice for a fast-moving UI shell with strong
   runtime dogfooding, but Cacharrito's VT parser, state machines, persistence and input encoding need
   unit/property/golden tests. Keep fixtures and stories in addition, not instead.
2. **The 214k-LOC app shell.** Even with slots and a 94-field ratchet, `apps/desktop` is 786 files.
   Cacharrito should keep the binary crate thin from day one and push everything but wiring into crates.
3. **The plugin tier unless it is needed.** 18 JS plugins, a 372 KB contract and a plugin VM with
   dormancy sweeps is a large amount of machinery. Cacharrito's terminal hot path must stay native;
   a plugin layer is only justified for third-party UI integrations.
4. **wasm/desktop dual targeting.** `opencode-web` forces `cfg(target_arch = "wasm32")` branches
   across the workspace. Cacharrito targets Wayland only; skip that tax.
5. **Vendored allocator/linker patches** without measurements. The mimalloc and wgpu/winit patches
   are justified there by recorded numbers; Cacharrito should start with the default allocator and
   only patch after its own measurements.
6. **Dev-channel-only release cadence and team-scale governance.** The 94-field ratchet, 13
   guardrails and 18 plugins fit a large team; Cacharrito should start with a smaller subset and grow.

## 7. Bottom line for Cacharrito

opencode-rune demonstrates that a Rune terminal/desktop app can stay responsive by combining
(a) a wide, shallow, machine-checked crate graph, (b) a tiny registry kernel, (c) explicit state
machines, (d) fine-grained reactivity with one retained terminal island, and (e) memory budgets
enforced by measurement and compile-time locks. For Cacharrito the transferable core is
**`terminal` engine crate + `terminal-surface` feature + tiny kernel + explicit machines + measured
memory budgets**, while deliberately dropping the plugin VM, wasm target and test-free policy.
