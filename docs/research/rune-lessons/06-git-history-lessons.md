# Git History Lessons for Cacharrito: `opencode-rune` and `rune`

Source: `https://github.com/anomalyco/opencode-rune` (`dev` @ `5352dcb00`) and
`https://github.com/anomalyco/rune` (`dev` @ `e96b0bc6d`), cloned with full history on
2026-12-12 into a scratch directory (never inside the Cacharrito repo).

Method: `git log`, `shortlog`, `--name-only` churn counts, tag/branch inventories, full-message
greps for perf/revert/leak/deadlock/platform terms, and inspection of the pin manifests,
`AGENTS.md`, `README.md`, `CHANGELOG.md`, `PLAN.md` and `docs/` at the pinned revisions. No build
was run, so runtime numbers are quoted from the repositories' own commit messages or docs.

## 1. Snapshot

| | opencode-rune | rune |
|---|---|---|
| Public history starts | 2026-10-26 (`4bfc72c4f`) | 2026-10-22 (`484b76675`) |
| HEAD in this clone | 2026-12-12 (`5352dcb00`) | 2026-12-12 (`e96b0bc6d`) |
| Commits | 4,697 | 6,138 |
| Commits/day | ~100 | ~120 |
| Author identities | 18 | 21 |
| Top author | Luke Parker 3,778 (80%) | Luke Parker 3,717 (61%) |
| Second author | Kit Langton 789 (17%) | Kit Langton 2,024 (33%) |
| Tags | 77 (`v0.0.0-dev-488` .. `-590`) | 0 |
| Remote branches | 244 | 790 |
| Root commits | 1 (`4bfc72c4f`) | 1 (`484b76675`) |

Both repositories have a **single root commit**: Rune's first commit is literally "Rune" and
already contains the workspace; opencode-rune's first commit is "Seer: fresh start as a Rune app,
with the OpenCode client moved from rune/examples/opencode (cce775da)". There is no older history
to mine, and Rune tags nothing. Everything below describes the last seven weeks, not the origin of
either project.

Weekly commit counts (`%Y-W%V`):

| Week | opencode-rune | rune |
|---|---:|---:|
| 2026-W43 (Oct 19-25) | - | 710 |
| 2026-W44 | 467 | 732 |
| 2026-W45 | 354 | 283 |
| 2026-W46 | 796 | 732 |
| 2026-W47 | 831 | 291 |
| 2026-W48 | 705 | 1,101 |
| 2026-W49 | 636 | 736 |
| 2026-W50 (Dec 7-12) | 908 | 1,553 |

Two people produce 94-97% of all commits. This is not a community project with a broad bus
factor; it is a pair of very fast developers plus bots and a few contributors. Plan Cacharrito's
dependency risk accordingly: Rune is effectively "two main authors' velocity".

## 2. Release and pinning model

### Rune

- `README.md`: "Rune is pre-release. Pin a rev of `dev`; `dev` is never rewritten." There is no
  semver, no tag, and no stable branch: a git `rev` is the supported integration.
- `CHANGELOG.md` header: "Rune has no releases yet; consumers pin `dev` revs. This lists changes
  that can move an app's output without a code change (goldens, layout, input), newest first, with
  the rev that introduced each." A Rune bump can change rendering or input semantics without any
  API change.
- Depending on Rune requires more than one pin: `[patch.crates-io]` entries for `winit`,
  `sctk-adwaita`, `parley_engine`, `wgpu-hal`, `naga` (and path deps for the AccessKit adapters and
  `tiny-skia-path`) must use the same URL and rev as Rune itself, because Cargo does not inherit
  patches from a dependency. Rune ships `scripts/check_rune_pins.py` to enforce one URL/rev, the
  exact patch list, and one locked source.
- `0.0.0-dev.N` snapshots of `rune-ui` are published to crates.io, but consumers still need the
  matching patch block.

### opencode-rune

- The root `Cargo.toml` pins ~20 `anomalyco/rune` lines (the `rune` crate plus `rune-core`,
  `rune-text`, `rune-kit`, `rune-mermaid`, `rune-theme-opencode`, `rune-fx`, `rune-i18n`,
  `procwatch`, `rune-knobs`, `rune-mac`, `rune-notify`, `rune-perf-monitor`, `rune-register`,
  `rune-psychoscript`, `wgpu-hal`, `winit`, `sctk-adwaita`, `accesskit_windows`, ...) to **one rev**.
  `AGENTS.md`: "Keep every `anomalyco/rune` dependency and patch on the same rev (enforced by
  `scripts/arch-check.sh`); pin only revs on Rune's `dev` branch and land upstream fixes in
  `anomalyco/rune` first (convention)."
- Pin churn measured from the manifest history: **569 distinct Rune revs** on the `rune = { git =
  ... }` line between 2026-10-26 and 2026-12-12 (~12/day; peak 43 on 2026-11-12), and 670 commits
  mentioning pin/bump/repin.
- Releases are dev-only (`docs/releasing.md`): checked every six hours, built when app files
  changed, 18 targets, signed, with `ocpatch-v1` binary deltas. 77 tags between 2026-11-24 and
  2026-12-12 (about four a day), version `v0.0.0-dev-488` to `-590` with gaps.

The cadence is not a model for Cacharrito: opencode-rune and Rune are co-developed by the same
organization, and the framework's authors can land a fix upstream in hours. A downstream product
cannot absorb 12 revs/day; it needs a deliberate cadence and a verification matrix (section 6).

## 3. Performance work: what the history says works

- **PGO is a first-class investment** (56 `perf(pgo)` commits). `b2e624ab8` (2026-11-12) reports
  24-27% less CPU per frame on the same scripted workload, first frame 191 -> 158 ms and input
  ready 215 -> 189 ms; Windows x64 PGO adds 14-22% on top, fat LTO 5-8%; a release build takes
  25-60 min and ~10 GB per rustc.
- **PGO is welded to the Rune rev.** `68ca98a46` (2026-11-19) treats a profile trained at another
  Rune rev as stale; `041252a93` (2026-11-23) adds `pgo-rekey` to move counts onto new symbol
  names; `fd94c1448` (2026-12-09) falls back to `mode=off` on pin mismatch. Every pin bump is a
  PGO maintenance event.
- **Launch time is the second big cluster** (28 `perf(launch)` commits, most on 2026-11-23):
  building the first frame once, painting from saved state, mapping exe pages in parallel, pushing
  plugin starts past the first frame. These are directly applicable to a terminal's cold start.
- **Memory work is run as campaigns** ("Wave 26/34/37/38" in pin messages; Rune's "Wave C2.3",
  "Wave 7e", "BP-R*" batches). It is planned engineering, not ad-hoc fixes.
- Concrete wins worth reading: `9f22e9c71` (2026-11-12) made terminal output 4.4x faster
  (100 MB of 80-column lines: 1,447,929 us at 69 MB/s -> 326,398 us at 306 MB/s) by capping
  scrollback in bytes instead of lines (Ghostty zeroed a page per aged-out line) and fixing
  256-colour palette handling.
- Concrete regressions: `906498b7e` (2026-12-11, #5618) removed a 22x frame-time and allocation
  regression on multi-segment translucent polylines introduced by CPU stroke expansion;
  `e6beda393` (2026-12-10, #5446) showed that forcing 2 Metal drawables on 60 Hz macOS windows made
  `nextDrawable()` stall 11-14 ms and dropped trackpad scrolling to 30 Hz (fix: keep 3 drawables).

## 4. Regressions, reverts and hotfixes

| Date | Commit | What happened | Lesson |
|---|---|---|---|
| 2026-10-26 | `2a06d432b` | Revert "sends fly up from the composer (#71)" (#73), one day after it landed | Motion experiments are cheap to add and cheap to remove; keep them behind a knob |
| 2026-10-27 | `db7602a06` | `Cargo.lock` matched to the Rune pin "so --locked metadata works and the desktop bundles again (#129)" | Commit the lock with every pin bump |
| 2026-11-03 | `ae19eaab7`, `6f0b73559` | Timeline linear fade reverted, then restored the same day "on a fixed Rune pin (#322)" | A product revert may really be a framework bug: fix/pin first, retry after |
| 2026-11-12 | `87f7a578f` | Windows CI ran out of memory/time with fat LTO; moved to Blacksmith 16 vCPU / 56 GB | Budget release-profile hardware early |
| 2026-11-12 | `40277e746` | Tab-switch freeze: MCP close joined its socket thread on the UI thread (446-780 ms per switch); fixed by closing on its own thread, no frame >58 ms | Never join or block on the UI thread |
| 2026-11-16 | `f0b631983` | Rune pin reverted because upstream #1078 merged without running its existing Windows tests: "the release build must not ship a Rune change Windows never tested" | Verify every pin on your own target platforms |
| 2026-11-16 | `b22a25212` | Windows bundle update reverted until the non-TxF filesystem fallback (ReFS, exFAT/FAT32, network shares) was proven | Do not ship an installer whose fallback is unproven |
| 2026-11-17 | `9cc215871`, `775518717` | Page downloads reverted, then restored the next day because the revert "went to dev against the owner's decision to keep it and fix it on top" | A revert is a decision that needs the owner's agreement |
| 2026-11-18 | `b4c396efb` | Storage "piece A" taken back after an independent review found two data-loss paths (launch during quit; TRUNCATE checkpoint at `synchronous = OFF` plus power cut) | Durability beats speed; review persistence changes for crash/power-cut cases |
| 2026-11-19 | `32a4b66fb` | Memoized views showed stale content: a region root key was overwritten and some inputs were untracked | Memo keys must include every input |
| 2026-11-21/22 | `b76cc0a55`, `f60b3980c` | Browser engine-message wake (#640) reverted because back/forward returned before their DevTools history events; re-landed after the settle logic was fixed (#706, #696) | A faster wake can violate ordering; re-land only after the real fix |
| 2026-11-22 | `16fe89bc0` | Revert #768: a 640-wide screenshot took 452 ms median vs 283 ms before the engine scaled it | Measure features; revert when slower |
| 2026-11-23 | `2befcf8ff` | Metal aborted-submission record reverted (#1656): "no longer needed" | Remove diagnostics/workarounds once their cause is gone |
| 2026-11-29 | `60ccdb938` | Win32 GDI DIB out-of-bounds writes, FFI unwinds, COM/DLL leaks (r537) | Clamp dimensions, RAII for every handle, `catch_unwind` around COM callbacks |
| 2026-12-03 | `17d8d97a7`, `57a52b818` | Justified text added and fully removed the same day (#2396), keeping old settings JSON parseable | Delete features completely, but keep settings compatibility |
| 2026-12-03 | `19b1420f3`, `52571c50f` | Slack-style titlebar back/forward buttons added and reverted (#2379) | UI experiments churn; do not build on unproven chrome |
| 2026-12-08 | `6b6584574` | `page_reclaim_on_free = 1` reverted and the OS heap opted into SegmentHeap (#2685) | Memory policy is empirical, not ideological |
| 2026-12-09 | `fd94c1448` | PGO falls back to `mode=off` on Rune pin mismatch | Tooling must fail safe, not mis-optimize |
| 2026-12-10 | `9c28d170c` | Rune deadlock batch: lift lock/borrow guards out of `if let` headers, defer drops outside locks (#5501) | Never hold a guard across a callback, syscall or heavy drop |
| 2026-12-11 | `906498b7e` | 22x regression on multi-segment translucent polylines, eliminated with an O(N) ribbon path (#5618) | Every perf feature needs a benchmark guard |

## 5. Architecture decisions that were reversed

- **Scripting engine: Luau -> Psychoscript.** Rune replaced C++ Luau (`mlua`) with pure-Rust
  `rune-psychoscript` on 2026-12-02 (`7e6567fd6`, #3362) and stripped the leftovers the next day
  (`24332dc90`, #3367). opencode-rune did the same end-to-end the same day (`2f475d31a`, #1913:
  "replace Luau with upstream Psychoscript across runtime, host, spec, and all 17 built-in
  plugins"), then switched from its local copy to upstream Rune (`61ed2fb0e`, #2247). Lesson: the
  scripting layer is the most volatile layer; keep it at the edge of the app and behind one
  contract.
- **Justified text** was added (`17d8d97a7`) and removed (`57a52b818`) on 2026-12-03.
- **Slack-style history buttons** (`19b1420f3`) were reverted (`52571c50f`).
- **Timeline linear fade** was reverted (`ae19eaab7`) and restored on a fixed Rune pin
  (`6f0b73559`).
- **macOS linker flavor `ld64.lld`** was reverted (`aee52f7cc`, r397): it ran a bare `lld` only
  one Mac had.
- **Windows memory policy** (`page_reclaim_on_free`) was reverted (`6b6584574`).
- **The repo itself was re-scoped**: it starts as the Seer app and was extracted as a standalone
  OpenCode (Rune) workspace on 2026-11-04 (`ee22d207e`). Reusable crates (`session-view`,
  `opencode-ui`, `opencode-kit`, `rune-parts`) were then designed for embedding by other Rune apps
  (`AGENTS.md` tier rules).

## 6. Churn and API-instability signals

Top files by number of commits touching them:

| opencode-rune | touches | | rune | touches |
|---|---:|---|---|---:|
| `Cargo.lock` | 796 | | `crates/rune/src/runtime.rs` | 697 |
| `Cargo.toml` | 689 | | `crates/rune/README.md` | 575 |
| `docs/upstream-sync/ledger.json` | 615 | | `crates/rune/src/lib.rs` | 544 |
| `docs/upstream-sync/ledger.md` | 607 | | `crates/rune/src/el.rs` | 429 |
| `apps/desktop/src/main.rs` | 405 | | `CHANGELOG.md` | 378 |
| `apps/desktop/src/view.rs` | 215 | | `crates/rune/src/window.rs` | 356 |
| `crates/session-view/src/timeline/mod.rs` | 143 | | `crates/rune/src/overlay.rs` | 264 |
| `crates/opencode-i18n/locales/rune/en.json` | 141 | | `crates/rune/src/render.rs` | 240 |
| `apps/desktop/Cargo.toml` | 136 | | `crates/rune/src/app.rs` | 228 |
| `apps/desktop/src/motion_gate/scenarios.rs` | 130 | | `crates/rune/Cargo.toml` | 223 |

- In opencode-rune, dependency/pin churn dominates everything else. The upstream-sync ledger is a
  deliberate artifact for tracking a moving TypeScript upstream: 578 rows on 2026-12-11 (406
  "have it", 165 not applicable, 1 differs on purpose, 2 partly, 4 missing).
- In Rune, the unstable surface is the public API core: `runtime.rs`, `lib.rs`, `el.rs`,
  `window.rs`, `overlay.rs`. Pin Rune; do not fork those files.
- **Breaking changes are explicit but frequent**: 10 commits declare one with `!:` in the subject,
  all on 2026-12-09 (`d7b65cc8e` retires `El::on_press_tx`; `2ef70bb0a` retires legacy `Stream`,
  `StreamRuns`, `syntax::highlight`; `37a9ab19d` replaces signed clip radius with `ClipCurve`;
  `58491c2b8` bounded dynamic owned icons; `7817f5331` unifies diff; `821bf527f`
  `Credentials::delete` returns bool; `65384ff41` folds window/overlay option types;
  `d09807922` unifies press handlers).
- Rune runs continuous hardening in review rounds: 379 commits carry an `(rNNN)` tag.
- **Wayland is not stabilizing.** Commits mentioning Wayland: 10 in October, 91 in November,
  133 in December 1-12. Examples: fcitx5 focus preservation (`5d318ed90`), native `wl_data_device`
  over XWayland (`4e491b204`), explicit `frame_latency(1)` with Fifo (`24bc72871`), key-repeat
  scoping in vendored winit (CHANGELOG, #3158), touchpad momentum (#898). For a KDE Wayland
  terminal this is the main risk area.

## 7. Lessons for Cacharrito

### 7.1 How to pin Rune

1. **Pin an exact `dev` rev, never a branch.** `dev` is never rewritten, so a rev is reproducible.
   Record rev, date, feature list and test status in `docs/rune-pin.md`.
2. **Pin every `anomalyco/rune` dependency and `[patch.crates-io]` fork to the same URL and rev.**
   Copy the patch block from Rune's root `Cargo.toml` at that rev; run Rune's
   `scripts/check_rune_pins.py` in CI (`--rune-manifest`, `--manifest`, `--lock`).
3. **Commit `Cargo.lock` with each bump and build `--locked`.** A stale lock broke
   opencode-rune's bundling once (`db7602a06`).
4. **Keep an explicit feature list per target.** opencode-rune had to restore `hunspell` for
   Linux/web (`9e4d8eafa`).
5. **Run Cacharrito's own smoke matrix before accepting a bump**: cold start/first frame, IME
   (fcitx5 composition and candidate window), clipboard (regular + primary), fractional scaling
   (1.25/1.5), frame pacing at 120/165 Hz, scroll, resize, opacity, multi-window. Upstream CI can
   miss your platform (`f0b631983`).
6. **Bump in batches on a cadence** (weekly, or when a needed fix lands), not per upstream commit.
   Record adopted and skipped changes. opencode-rune's `docs/upstream-sync/ledger.md` is the heavy
   version of this idea; a lightweight `RUNE-PIN.md` with "rev, fixes adopted, tests run" is enough
   for Cacharrito.
7. **Re-run benchmarks and golden UI tests after every bump.** Rune's changelog explicitly warns
   that a bump can move output without a code change.
8. **If PGO is adopted, key profiles by Rune rev and fail safe to `mode=off`** (`fd94c1448`), or
   defer PGO until the pin cadence is low.

### 7.2 Patterns to avoid (each backed by a commit above)

- Holding a `MutexGuard`/`RefMut` across callbacks, syscalls, I/O or heavy drops
  (`9c28d170c`; codified in opencode-rune's `AGENTS.md`).
- Joining threads or doing socket teardown on the UI thread (`40277e746`).
- Unbounded caches and interning: `Key::intern` leaks (`a51590385`, Rune `d7fbaf2a4`), `owns_redraw`
  (`cf5abd799`), per-window scenes (`b5d05e926`), Mach rights and Win32 job handles
  (`ef94903e1`), residual `Tracked` regions (`d0377c9bb`).
- Memo keys that miss untracked inputs (`32a4b66fb`).
- Shipping unproven fallbacks (`b22a25212`) or unverified pins (`f0b631983`).
- Persistence changes without crash/power-cut analysis (`b4c396efb`).
- Trusting a faster wake without an ordering guarantee (`b76cc0a55` -> `f60b3980c`).
- Optimizing by eye: the screenshot feature was 60% slower and got reverted (`16fe89bc0`).

### 7.3 Engineering process worth copying

- **Conventional commits whose body states the problem, the measurement and the test.** Rune has
  587 `perf` commits and opencode-rune 519; many bodies carry before/after numbers. This is why
  the archaeology above is possible at all.
- **Changelog fragments per change** (`rune/changelog/unreleased/<date>-<slug>.md`) plus a curated
  `CHANGELOG.md`.
- **Guardrail scripts over prose**: `arch-check.sh` (single Rune rev, crate layers, file-size
  caps, `struct App` field cap), `tables-check.sh`, contract codegen with `--check`.
- **Compile-time `size_of` locks** on hot structs (documented in
  `docs/memory-and-performance.md`), e.g. `RenderedCell == 16`, `Message <= 168`, `El == 160`.
- **Measure OS-native private memory** (Windows `Private WS`, Linux `RssAnon`, macOS
  `phys_footprint`), never fake wins with `EmptyWorkingSet`. Their budget is <=200 MB active /
  ~100 MB idle.
- **Write down perf budgets** like Rune's `PLAN.md`: first frame p50 <=150 ms, input->present at
  120 Hz p95 <=16.7 ms, at rest 0 animation ticks / 0 GPU submissions / <=50 MiB.

### 7.4 KDE Wayland specifics to plan for

- **IME**: Rune fixed fcitx5 preservation across focus changes (`5d318ed90`), Wayland IME
  (`6974465c`), and winit text-input lifetime issues. A terminal lives on IME.
- **Clipboard**: native `wl_data_device` vs XWayland (`4e491b204`), primary selection
  (`dacf5d89`), copy/paste bridging (`651a4585c`, `d396ad6a5`).
- **Frame pacing**: explicit `frame_latency`, Fifo handling (`24bc72871`), partial frames
  (`73a372dd`), 165 Hz pacing (`0cde155857`).
- **Idle wakes**: the vendored winit key-repeat bug that woke an idle app ~25 times/s (Rune
  CHANGELOG, #3158) is exactly the class of bug a terminal must not ship; test at-rest CPU.
- **Decorations**: `sctk-adwaita` is forked for `content_corner_radius`; window controls on
  Wayland are a moving target (`da3edd752`, `affe876fc`).
- **Fractional scale**: many pixel-snapping fixes; keep 1.25/1.5 in the test matrix.

## 8. Commits worth reading

| Why | Commit |
|---|---|
| Pin policy and Rune integration | Rune `README.md`; opencode-rune `AGENTS.md` L20; `scripts/check_rune_pins.py` |
| PGO payoff and coupling | `b2e624ab8`, `68ca98a46`, `041252a93`, `fd94c1448` |
| Pin rollback after missing platform tests | `f0b631983` |
| UI freeze from joining a thread | `40277e746` |
| Data-loss review of storage | `b4c396efb` |
| Memo staleness | `32a4b66fb` |
| Revert/re-land after ordering fix | `b76cc0a55`, `f60b3980c` |
| Perf regression reverted | `16fe89bc0` |
| Terminal throughput win | `9f22e9c71` |
| 22x regression fixed | Rune `906498b7e` |
| Deadlock class fixed | Rune `9c28d170c` |
| Frame pacing / drawable count | Rune `e6beda393` |
| Win32 GDI/COM leaks | Rune `60ccdb938` |
| Luau -> Psychoscript | Rune `7e6567fd6`; opencode-rune `2f475d31a`, `61ed2fb0e` |

## 9. Limits

- No build or run was performed in this pass; runtime claims are the repositories' own.
- Public history is a seven-week import with one root commit each; Rune has no tags, so release
  archaeology beyond `v0.0.0-dev-488` is impossible here.
- Commit dates are as recorded in the clone; a few entries read 2026-12-12 while the session date
  is 2026-12-11, which is a time-zone effect.
- Author identity is split across emails (e.g. Luke Parker appears twice, Dax several times), so
  the author table counts identities, not people.