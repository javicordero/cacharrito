# 05 · Anomaly's Rune ecosystem: lessons for Cacharrito

**Date:** 2026-12-11 · **Lens:** performance first · **Status:** research note

**Question:** what can Cacharrito (Rust + Rune terminal emulator, Arch/KDE/Wayland target) learn from Anomaly's other Rune applications?

## Method

- Explored `https://github.com/anomalyco` with the OpenCode Browser extension. The org lists **101 repositories** across 4 pages.
- Extracted every repository's name and language from the page DOM, shortlisted the Rust ones, then screened each root `Cargo.toml` for a `rune` dependency with blobless shallow clones.
- **11 repositories depend on Rune:** the framework (`rune`) plus 10 apps/libraries: `opencode-rune`, `anomaly-rune-ui`, `graft`, `hokum`, `clip`, `crypt`, `hex`, `spaceman`, `deadbolt`, `flicks`.
- Deep-read: `opencode-rune`, `hokum`, `graft`, `clip`, `anomaly-rune-ui`, `rune`. Manifest/tree survey: `crypt`, `hex`, `spaceman`, `deadbolt`, `flicks`.
- Clones were made outside the Cacharrito repo, under `%TEMP%\opencode\research\rune-lessons\ecosystem` (`--depth 1`).

## Inventory

| Repo | What it is | How it uses Rune | Code size (shallow checkout) | License |
| --- | --- | --- | --- | --- |
| `rune` | Native GPU UI framework | The engine: renderer, text, layout, springs, kit, headless tooling | 36 crates, 40 examples; ~2.6M `.rs` lines incl. `vendor/` | MIT |
| `opencode-rune` | OpenCode desktop client + embeddable session crates | Full native app; 64 workspace members, 18 JS plugins, 29 features, 31 crates, 7 apps | 2,333 `.rs` files, 645k lines, 84 MB | MIT |
| `anomaly-rune-ui` | Shared Anomaly UI components + showcase | Components on `rune`, `rune-headless`, `rune-kit` | 77 files, 20k lines | No license file (alpha, internal) |
| `graft` | GitHub Desktop rebuilt 1:1 | Complete desktop app | 22 files, 22.4k lines | MIT |
| `hokum` | Wayland notification/sound/Bluetooth control center | Service + click-through overlay + settings window in one process | 52 files, 26.7k lines | MIT |
| `clip` | Screen recorder | Desktop app: UI in Rune, video compositing through `wgpu` | 41 files, 7.3k lines | No license file in tree |
| `crypt` | Local-first mail client | Rune desktop + wasm web + `inbox-html-rune` | 21-crate workspace | No license at root |
| `hex` | Voice dictation | Rune settings/UI shell | Large workspace | MIT |
| `spaceman` | macOS tiling window manager | Rune menu-bar/agent host | 2-crate workspace | MIT |
| `deadbolt` | Secret manager | Rune desktop client of a running daemon | 20-crate workspace | MIT |
| `flicks` | Plex alternative | Rune desktop + web UI + player | 24-crate workspace | Mixed Apache-2.0/MIT |

The org's Rune repos span from 10k★ (`rune`, `hex`) and 2.7k★ (`opencode-rune`) down to small experiments (`graft`), so "Rune ecosystem" here means both production apps and internal alphas.

## 1. What a Rune app actually looks like in code

From `graft`, `hokum` and `clip`:

- Entry: `rune::App::new(AppSpec::new(...))` with `init`, `view`, `poll`, `setup`; builder options such as `.window_options()`, `.overlay()`, `.windowless()`, `.keep_running()`, `.titlebar()`, `.on_close()`, `.handle()`, then `.run()` / `.init(..)`.
- State is a plain struct. The view is `fn(&State, &mut Cx<State>) -> El`. `poll` returns `bool` ("needs redraw"). `Waker` wakes the UI from worker threads. `Tx` is the per-frame effect channel (`tx.instant()`, `tx.animated()`, `tx.scroll_to_y()`, `tx.wake_at_key()`).
- Overlays are a first-class window kind: `OverlaySpec::new(id, size)` + `OverlayOptions { placement, input: OverlayInput::Regions, keys: KeyPolicy::OnDemand, .. }` + `OverlayPlacement::Edge { edge, margin }`. Hokum draws its click-through notification cards and tray panel this way, with only card regions taking input.
- Headless is an app mode, not a test afterthought: `--snap`, `--scene`, `--tree`, `--frames`, `--script`, `--size`. Every app ships scenes; Rune's own docs recommend agents verify work this way.
- Cross-platform apps keep one shared `app.rs` and per-platform modules with identical names/signatures (`clip` has `capture.rs`, `capture_linux.rs`, `capture_windows.rs`, etc.).

## 2. Architecture lessons

- **Progressive disclosure / three-lane rule** (`opencode-rune`): Tier 1 Psychoscript JS plugins (0 ms Rust compile, hot reload), Tier 2 decoupled Rust feature crates, Tier 3 reusable crates, Tier 4 app shells. Pick the first lane that fits; do not grow the central `App`.
- **Kernel + slots**: `opencode-kernel` owns `StateSlots`/`Slot<T>`, overlay dispatcher, lifecycle scheduler and command registry. Feature state lives in slots, not in `struct App` (ratcheted at ≤ 94 fields).
- **Fine-grained boundaries**: feature entrypoints take `&mut dyn Host` instead of being generic, so leaf crates stay cached and `apps/desktop` compiles a thin adapter. The measured argument: a vtable call is ~1 ns against a multi-ms frame.
- **Explicit state machines**: `enum State` + `step(&mut State, Event) -> Effects`; no state encoded in bool combinations. Hokum's IME sync is a 3-state machine; opencode-rune's send/queue/drag/focus/dialog/update flows are all machines.
- **Structural ratchets**: ≤ 800-line files, ≤ 94 app fields, folder breadth, fixed dialog sizes, generated tables checked in CI, architecture layers checked from `cargo metadata`.
- **Unsafe policy**: `#![forbid(unsafe_code)]` in core and feature crates, with explicit FFI/GPU allowlists.
- **Design-system value type**: `anomaly-rune-ui` passes one `Paint` (kit + density metrics + fonts + colors + hairline width) through every component, so theme/density changes reach all components uniformly.
- **Two testing cultures coexist**: `anomaly-rune-ui` has normal unit tests and contrast invariants; `opencode-rune` has an explicit "zero automated tests, application code is truth" policy (verified by a guardrail script). Cacharrito should choose deliberately rather than copy either extreme.

## 3. Performance lessons (priority)

### 3.1 Frame loop and cadence (`opencode-rune`)

- Four-phase per-frame tick: **Ingest → Derive → React → Persist**, with named stages and `after` edges resolved once at startup (Kahn's algorithm), so registration order never changes execution order and there is no per-frame sorting.
- `PollMode::{Full, Quiet, Drag, SameFrame}`; ambient decorative loops are capped at 30 fps, while interactive spinners/scroll/drag are never throttled. Graft reports **0 ms idle draw**; opencode-rune targets 180 Hz frames while maintaining a ~200 MB active / ~100 MB idle memory budget.
- Polls are gated on **narrow structural stamps**, not coarse state hashes; background servers get a separate `per_server` sub-schedule. Window placement uses a callback (`on_window_placement`), not a 2 Hz poll.
- Keyed wakes (`wake_at_key` / `cancel_wake`) replace timers and polling loops.

### 3.2 Reactivity and retained islands

- Rune primitives in use: `Tracked<T>`, `region`, `tracked_reads`, `memo`, `memo::layout_with`, and `Selector` for equality early-cutoff.
- `RetainedRegion` is used **only for isolated high-frequency leaf islands** (live terminal grid, perf panel, edge slots), never around scroll/virtual/sticky/input containers.
- `features/terminal-surface/src/retained.rs` is the reference: the outer shell is projected through an `OuterShellStamp` + `Selector`, while the grid and scrollbar are two fixed-footprint `RetainedRegion`s spliced with `Tx::invalidate_region` (`CommitKind::Retained`) and **zero root `App::view()` calls**. Per-PTY-tick output, 2 Hz cursor blink and hover changes never dirty enclosing views or re-enter the JS plugin VM.
- IME alignment is deferred by a 150 ms settle state machine so high-frequency splices do not rebuild the whole shell.

### 3.3 Virtualization

- `El::virtual_rows(count, row_height, key_fn, build_fn)` plus `.virtual_rows_version(v)` to skip key re-collection when order is unchanged; `sticky` headers and two-viewport pre-jump remounts are part of the same system.
- `session-view` computes conservative row-height seeds instead of measuring everything: per-line floors strictly below real typography, 4 pt width buckets, O(1) cold estimates capped at 16 KiB scanned per row, and never keys historical rows on live transcript revisions.
- Rune's own `streaming_commit_bench` (3,000 keyed rows, 25 mounted, one row changing per frame) went from **169 → 118 allocations per commit (−30.2 %)**, −2.1 % requested bytes and 3.2–5.7 % better p50 after preserving keys and retaining the mounted-key set. The allocation count, not the timing, is the regression guard.

### 3.4 Terminal-specific lessons (most directly applicable to Cacharrito)

`opencode-rune/crates/terminal` embeds **Ghostty-VT** through FFI and `features/terminal-surface` renders it in Rune; this is the closest existing proof that a Rune terminal is viable.

- **PTY worker thread**, `std::sync::mpsc`, `rune_core::Waker`, and coalescing: `DirtyKind::Output` may coalesce under measured CPU pressure (`COALESCE_BUDGET`, `COALESCE_MAX_BYTES`), while `Immediate` input changes publish at once. VT parsing never runs on the UI thread.
- **Packed render data**: `RenderedCell` is **16 B** (down from ~40 B, −60 %) with a compile-time `size_of` assert; backgrounds and selection are run-length encoded once per row (`BgSpan`) instead of per cell; multi-codepoint graphemes live in the row's `text` and are referenced by a 4 B `Grapheme`.
- **Row cache + LRU** (`HashMap<u128, Arc<TerminalRow>>`), snapshot dirty state that distinguishes "only scrolled" from "content changed", and a reusable grapheme spill buffer.
- **Scrollback capped by bytes, not lines**: a line cap made Ghostty free and zero a page for each aged-out line, costing 59 % of feeding throughput (**69 MB/s vs 306 MB/s** with the byte cap alone). The byte budget is derived from columns/rows so 80–120 column panes keep ~10k lines at 7–10 MiB.
- **Session mounting policy**: active workspace + 4 MRU background workspaces stay mounted; hidden server-backed PTYs idle-detach after 90 s; the persisted cache is hash-only.
- Persistence uses `serialize_vt_capped(MAX_PERSIST_SCROLLBACK)` and a draft journal, so a crash does not lose the terminal.

### 3.5 Memory

- Explicit budget across OSes: **≤ 200 MB active, ~100 MB idle**, measured as Windows `Private WS`, Linux `RssAnon`, macOS `phys_footprint`.
- Allocator per OS: `std::alloc::System` (SegmentHeap) on Windows, System/libmalloc on macOS, **patched mimalloc v3.3 on Linux** (MADV_DONTNEED, 250 ms purge, 16 KiB initial commit, MADV_NOHUGEPAGE). They explicitly refuse glibc `System` on Linux because `malloc_trim` pauses break 180 Hz frames. Windows chose System because mimalloc used ~2.07× the private working set vs ~1.25×.
- 64-bit `const _: () = assert!(size_of::<T>() ...)` locks for hot structs. Rune itself locks `El == 160 B`, `Node == 144 B`, `Visual == 32 B`, `CompactStyle == 48 B`; opencode-rune locks terminal cells, model parts, timeline rows, etc.
- Bound every cache with byte caps, `shrink_to` hysteresis and active + rest eviction; share `Arc` metadata, intern strings, box cold fields.
- Rune's own trim cadence: soft trim after 30 s of sustained drawing, give-back after 10 s idle (1 s when pressed/low memory), full release on hidden windows, with GPU shader/pipeline caches kept warm across active work.
- Never add persistent backdrop blur on macOS Metal (it disables AFBC and pins tens of MiB of blit slabs); use it only for transient overlays.

### 3.2b Startup path

- **No Chromium at startup**: the CEF browser engine is an on-demand sidecar (~127–142 MB) fetched only when the browser pane is first opened; the office engine is fetched on the first `.docx/.xlsx/.pptx`.
- Launch is instrumented with named marks (`main.entered`, `window.create`, `gpu.adapter`, `renderer.ready`, `frame.first.presented`, `input.ready`, `content.live`) and benchmarked with `strobe` across `first`, `cold`, `warm`, `first-new-build` and content cases.
- Windowless launches skip GPU prewarm (`opens_at_launch()`). Graft reports 6–11 ms to first frame and 0.58 ms median frame CPU (author-stated, not reproduced here).
- On Windows, packaging is a **thin `.exe` + `.dll`**: Defender scans a new exe at 30–36 ms per MiB but not a library, so the app lives in the DLL beside a tiny loader. This is platform-specific but a strong packaging lesson.

### 3.2c Build performance

- Profile matrix in the root manifest: `dev` (2–4 GB, 1–3 min), `dev-fast` (debug=0, 64 CGU), `release-quick` (no LTO, 16 CGU), `release-thin`, `perf` (debug symbols, no fat LTO), `release` (fat LTO, 1 CGU, PGO; 10 GB RAM, 25–60 min).
- Dependencies build at `opt-level = 2`; `opt-level = 3` is reserved for frame-hot crates (Rune paint/text/image, parley, image decoders, search, memchr).
- `sccache`, `lld`/`wild` on Linux, rust-lld on Windows, `cargo-sweep`; dyn boundaries keep leaf crates cached; JS plugin hot reload avoids `rustc` entirely for UI work.

## 4. Packaging and distribution

- `opencode-rune`: dev-only channel, 18 targets, signed artifacts, AppImage/DEB/RPM on Linux, DMG on macOS, setup EXE on Windows.
- Delta updates (`ocpatch-v1`): bidiff/bipatch + Zstd against up to 4 prior releases, full-tree SHA-256 verification, discarded if ≥ 75 % of the target size, reconstructed in O(1) RAM, then OS code-signature verification; any failure falls back to the full archive.
- Lazy sidecars with trust pins (sha256 on Linux, Authenticode publisher on Windows, Developer ID team on macOS).
- `hokum`: AUR (`hokum-bin`), .deb/.rpm, Nix flake, systemd user unit and D-Bus activation; single config file edited by both the UI and hand, preserving comments.
- Installers are separate apps; per-user install and URL-scheme registration are handled in Rust.

## 5. UX lessons

- **Motion as tokens**: springs never bounce; exits run 20–27 % faster than entrances; popovers scale from the trigger corner; ⌘K has no motion; Reduce Motion collapses everything to a 0.15 s fade; pressed controls sink to 0.97.
- **Density profiles** proven by different apps (`Utility` from Hex/Spaceman, `Vault` from Deadbolt, `Workspace` for large windows), with compile-time invariant asserts.
- **Accessibility with taste**: focus rings only for keyboard (`Cx::keyboard_focus_only`), ARIA roles on custom widgets, contrast held to WCAG 2.1 *and* a Stevens floor, status colors kept ≥ ΔE 0.045 apart under simulated deuteranopia/protanopia.
- **Keyboard-first**: command palette with tiered fuzzy ranking, shortcut recorder with reserved-chord conflicts, on-demand key policy for overlays.
- **Internationalization is real**: opencode-rune ships 63 locales with RTL and compile-time validated keys.
- **Headless scenes double as living docs/storybook**, which is also how agents iterate without a display.

## 6. Maturity: what is real code vs intention

- `opencode-rune`: real, shipping dev builds, 645k lines, real perf harnesses. Its README's **"10–100× faster and lighter"** is a marketing claim with no published benchmark numbers; the launch/content benches and PGO A/B process are what actually substantiate performance discipline.
- `graft`: explicitly "an experiment... done in a single night and not polished at all" by an agent swarm. Its 31 MB binary / 6–11 ms first frame / 0.58 ms median frame CPU / 0 ms idle figures are author claims with no checked-in bench.
- `anomaly-rune-ui`: alpha internal kit, no license file, APIs break freely, but real code with tests.
- `hokum`, `clip`, `hex`, `spaceman`, `deadbolt`, `crypt`, `flicks`: real apps with real platform code and differing maturity; `crypt`, `clip` and `anomaly-rune-ui` lack a root license file.
- `rune` itself is pre-release: apps pin a `dev` git rev, and Rune does not take pull requests. This is the ecosystem's main risk for Cacharrito.

## 7. Recommendations for Cacharrito (prioritized)

| # | Recommendation | Source | Why it matters for a terminal |
| --- | --- | --- | --- |
| 1 | Keep the terminal grid in `RetainedRegion` islands with a `Selector`-cutoff shell; never wrap scroll/input in retained regions | `opencode-rune` | Streaming output can repaint without rebuilding the app |
| 2 | Parse VT on a worker thread; wake the UI with `Waker`; coalesce output but never input | `opencode-rune` | Keeps the UI thread at frame budget under `yes` or `cat bigfile` |
| 3 | Pack cells (16 B), RLE backgrounds, per-row `Arc` cache + LRU, byte-capped scrollback | `opencode-rune` | Memory and throughput scale with columns, not history lines |
| 4 | Use `virtual_rows` + `virtual_rows_version` with conservative height estimates | `rune` + `opencode-rune` | Scrollback and sidebar stay O(viewport) |
| 5 | Gate every poll on a narrow stamp; explicit cadence; aim for 0 draw at idle | `opencode-rune`, `graft` | A terminal must not burn a core while idle |
| 6 | Set a memory budget and lock hot struct sizes with `size_of` asserts now | `opencode-rune`, `rune` | Cheap insurance against terminal buffer bloat |
| 7 | Choose the allocator per OS and measure `RssAnon` on Linux | `opencode-rune` | glibc trim pauses are fatal at 180 Hz |
| 8 | Build a launch-mark + strobe bench before optimizing; PGO/LTO only in release, `dev-fast` for iteration | `opencode-rune` | Terminal startup is the first thing users feel |
| 9 | Ship Linux as AppImage/DEB/RPM (plus AUR/Nix); add systemd/D-Bus activation if a daemon; deltas later | `opencode-rune`, `hokum` | Arch/KDE users expect native packaging |
| 10 | Adopt a shared design kit (`Paint`, density profiles, motion tokens, contrast tests) | `anomaly-rune-ui` | One place to keep the terminal chrome coherent |
| 11 | Keep headless scenes (`--snap`, `--tree`, `--script`) from day one | whole ecosystem | Lets agents verify rendering without a display |
| 12 | Use a kernel + `StateSlots` + feature crates with `dyn` boundaries; do not grow the app struct | `opencode-rune` | Keeps compile times and frame cost flat as features land |
| 13 | Pin Rune by rev and expect to carry the `[patch.crates-io]` block for winit/wgpu-hal/naga/parley/accesskit | every app | There is no stable Rune release |

**Do not copy blindly:** the zero-tests policy (Cacharrito needs VT conformance tests), the 800-line cap as dogma, the Windows exe/DLL trick on other platforms, the JS plugin layer if it adds complexity without a Cacharrito use case, or README performance claims without local measurement.

## 8. Repositories checked without a Rune dependency

`totem`, `opentunnel`, `furiten`, `terminal-control`, `rift`, `opencode-pty`, `strobe` and `net-tools` have a root `Cargo.toml` with no `rune` dependency (screened with blobless clones). `psychoscript` has no root `Cargo.toml`, so its dependency was not confirmed; it is a confined JS runtime and not a Rune UI app in its description. Non-Rust repos (`opencode`, `models.dev`, `opentui`, `browse`, `nightmail`, `radiant`, `knobs`, `opencode-mobile`, `opencode-console-cli`, `opencode-drive`, `openmono`, `tear`, `transcribe.cpp`, `cef-builds`, `opencode-android`, `opencode-ai-sdk-provider`, the SST family, etc.) were out of scope because they cannot depend on Rune's Rust API. No repository in the task's known list was missing: `anomalyco/rune` and `anomalyco/opencode-rune` both cloned successfully.

## Provenance

Rune rev pins observed (they drift independently, which is itself the lesson): `opencode-rune` `037b0276…`, `crypt` `bc05f817…`, `hex` `ba590863…`, `spaceman` `dbe04be3…`, `deadbolt` `bf6616fc…`, `flicks` `e450c92b…`, `clip` `563be4fe…`. Every app pins its own rev and patches `winit`, `sctk-adwaita`, `parley_engine`, `wgpu-hal`, `naga` and AccessKit to the same rev, as Rune's README instructs.
