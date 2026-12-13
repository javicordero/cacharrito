# 04. Threads, async, IPC and resource management in opencode-rune

Source: `https://github.com/anomalyco/opencode-rune`, cloned at `C:\Users\Usuario\AppData\Local\Temp\opencode\research\rune-lessons\concurrency\opencode-rune`
(HEAD `5352dcb`, 2026-12-12; history deepened to 3,200 commits for this report). Method: source
inspection plus `git log`/`git show` of the commits cited. I did not build or run the app. No network
failures; the shallow clone was deepened with `git fetch --deepen=3000 --filter=blob:none`.

Scope: concurrency, background work, IPC, and resource lifecycle. The terminal stack
(`crates/terminal`, `features/terminal-surface`) is the most relevant subsystem for Cacharrito and gets
the deepest treatment.

## 0. TL;DR for Cacharrito

- opencode-rune has **no async runtime**. No `tokio`, `async-std`, `smol`, `rayon` or `crossbeam`
  anywhere in the workspace manifests. Concurrency is OS threads, blocking sockets, `polling`,
  `std::sync::mpsc`, atomics and Rune's task pool (`rune::task::{spawn, spawn_after}`,
  `rune_core::task::idle`, `rune_core::Waker`).
- The UI thread never parses terminal output, never touches SQLite, and never blocks on a PTY. Each
  terminal is a **named worker thread** that reads, parses, publishes and serves commands; the UI
  only reads an `Arc<TerminalSnapshot>` and draws it.
- Backpressure is **UI-read-driven**: the worker extracts a new snapshot only after the UI read the
  previous one (`Handoff`: `READ`/`UNREAD`/`WANTED`), and coalesces output when measured UI lag
  exceeds a threshold. A hidden terminal costs one snapshot and then nothing.
- Everything long-lived sleeps in the kernel (channel, socket, poller, condvar) until work or a
  deadline arrives. Idle work is explicit state machines, not periodic timers.
- IPC is deliberately plain: HTTP + WebSocket (tungstenite) for the PTY, SSE over a shared poller,
  JSON-RPC over a loopback WebSocket for Drive, and in-process `mpsc` for storage/terminal workers.
- Teardown is `Drop`-driven and unwind-safe; the history contains real fixes for leaked poller
  registrations, a panic on `recv_timeout`, and unbounded mutex scopes.

## 1. Runtime model

### 1.1 No async executor owns the app

A grep over every workspace `Cargo.toml` finds no `tokio`, `async-std`, `smol`, `rayon`, `crossbeam`
or `flume`. The only async-ish dependencies are:

- `wasm-bindgen-futures` on `wasm32` (`crates/terminal`, `crates/opencode-kit`, `apps/desktop`),
- `futures-lite` / `async-io` behind `browser-pane`'s optional `engine` feature,
- Rune's own task pool, used as `rune::task::spawn`, `rune::task::spawn_after`,
  `rune_core::task::Queue`, `rune_core::task::idle`.

The consequence is a simple mental model: every background concern is either a **dedicated named
thread** with a channel, or a **Rune task** for short work. There is no hidden executor stealing
work, and every wait is explicit.

### 1.2 The UI-thread rule is explicit in the code

- `features/terminal-surface/src/persist/mod.rs`: "saves captured and written on a thread of their
  own ... The UI thread reads and writes nothing."
- `crates/terminal/src/pty.rs`: "Off-main-thread terminal session worker"; the UI holds
  `TerminalSession` handles only.
- `crates/opencode-storage/src/native/mod.rs`: reads at boot on the caller's thread, then "the
  connection then waits, untouched, until the first write starts the `opencode-storage` thread,
  which owns it from then on."
- `apps/desktop/src/session/pages/worker.rs`: page fetches run on shared pool threads, not the UI
  thread; results wake the UI with a `Waker`.

### 1.3 Threads are named and sized deliberately

Examples: `terminal-stream` and `terminal-persistent-pty` (`crates/terminal/src/pty.rs`),
`opencode-events-rune` with a 1 MiB stack (`sse_reactor/mod.rs`), `opencode-storage`
(`native/mod.rs`), `session-open-N` / `session-prefetch-N` with 1 MiB release / 2 MiB debug stacks
(`session/pages/worker/pool.rs`), plugin workers with 8 MiB stacks
(`opencode-plugin-runtime/src/tasks.rs`), `find-free` (`features/find/src/transcript_index.rs`),
`opencode-paths` (`crates/opencode-search/src/path_index.rs`), `drive-ui` and `drive-ui-socket`
(`crates/rune-drive/src/server.rs`). Named threads make traces and crash reports readable, and are
used for correctness in storage (writer re-entry detection by thread name).

### 1.4 Locking

Most locks are `std::sync::Mutex`, always recovered from poisoning with
`unwrap_or_else(PoisonError::into_inner)` rather than panicking a second time. The terminal crate
uses `parking_lot::Mutex` for the hot snapshot slot. There are no `RwLock`s in the hot PTY path;
contention is avoided by designing single-writer ownership instead (worker owns the emulator, UI
only reads the published snapshot).

## 2. Concurrency inventory

| Subsystem | Threads | Inbound | Shared state | Wake / outbound |
|---|---|---|---|---|
| Terminal stream worker (`crates/terminal/src/pty_worker.rs`) | 1 per terminal, `terminal-stream` | `mpsc::Receiver<WorkerCmd>` | `Arc<SharedState>`: `Mutex<Arc<TerminalSnapshot>>`, atomics, `Handoff` | `rune_core::Waker` |
| Persistent PTY worker (`crates/terminal/src/persistent_pty.rs`) | 1 per attachment, `terminal-persistent-pty` | WebSocket + `WorkerCmd` | same `SharedState` | `Waker`, binary input frames |
| SSE reactor (`crates/opencode-kit/src/client/sse_reactor/`) | 1 per process, `opencode-events-rune`, lazy | `polling::Poller` + global `REACTOR` | `HashMap<usize, ActiveSse>`, per-stream state | per-stream inbox + `Waker` |
| Storage writer (`crates/opencode-storage/src/native/mod.rs`) | 1 per process, `opencode-storage`, lazy | `mpsc::Sender<writer::Msg>` + `Mutex<Queue>` | SQLite connection owned by the thread | `done` callbacks / `sync_channel(1)` |
| Plugin workers (`opencode-plugin-runtime/src/tasks.rs`) | elastic `0..=4` | `Mutex<QueueInner>` + `Condvar` | job queue, pool state machine | Rune `Waker` |
| Session page workers (`apps/desktop/src/session/pages/worker/pool.rs`) | elastic 2 foreground + 1 background, `session-open-*` / `session-prefetch-*` | shared `Mutex<PoolState>` + `Condvar` | per-server queues | `Waker` |
| Browser stream mux (`opencode-kit/.../stream_mux/`) | per attachment + worker | binary WebSocket + `Condvar` | `MuxState`, per-stream windows | `MuxStream` reads |
| Drive IPC (`crates/rune-drive/src/server.rs`) | `drive-ui` + 1 per connection | WebSocket JSON-RPC | `mpsc<Msg>` to the UI | `sync_channel(1)` reply |

Two structural observations:

1. **One owner per mutable resource.** The emulator is owned by its worker; SQLite by its writer;
   the mux state by the mux lock. Other threads get messages or immutable snapshots, not `&mut`.
2. **Number of OS threads is treated as a resource** that must be bounded and returned: elastic
   pools retire to zero after 30 s idle; idle terminal attachments detach after 90 s.

## 3. The terminal path (core case study)

### 3.1 Data flow

```
 server / PTY ──WebSocket──┐
                           ▼
                 ┌──────────────────────────────┐        ┌──────────────────────────┐
 UI commands ───►│ worker thread                 │───────►│ Arc<TerminalSnapshot>     │──► UI draw
 (mpsc channel)  │  read → feed VT → publish     │  swap  │  (Mutex slot + Handoff)    │
                 │  owns VtCore, scrollback,     │        └──────────────────────────┘
                 │  search state, compression   │──────────── Waker ──► UI frame
                 └──────────────────────────────┘
```

The worker owns the `VtCore` (Ghostty VT). The UI only ever sees an immutable snapshot
(`TerminalSession::snapshot()` → `Arc<TerminalSnapshot>`), plus small atomics (`generation`,
`cursor`, `status`, `revealed`, `selected_text`, drained `VtEvent`s).

### 3.2 The worker loop

`run_stream_worker` (`crates/terminal/src/pty_worker.rs`) and `run_persistent_worker`
(`persistent_pty.rs`) share `Worker::step` logic:

- The thread sleeps on `rx.recv_timeout(deadline)`; the persistent variant sleeps on the socket
  **and** the channel together via `SocketWait` (a `polling::Poller`), with a deadline:
  `ws.wait(worker.unflushed, timeout)`.
- On wake it drains a burst: up to `COALESCE_BUDGET = 2 ms` or
  `COALESCE_MAX_BYTES = 256 KiB` of `WorkerCmd::Output`, merging queued `Resize` commands to the
  last one, then processes other commands (`try_recv`). This bounds a turn's parse work and avoids
  one snapshot per 4 KiB read.
- Interactive commands (key, paste, mouse, scroll, selection, theme, find) are applied
  immediately and marked `DirtyKind::Immediate`; streamed output is `DirtyKind::Output`.
- If more work is queued it loops with a zero timeout; otherwise it runs idle work
  (`screen.tick_idle`) and computes the next deadline from the publish machine, size debounce and
  idle compression. With nothing pending, `deadline()` is `None` and the thread blocks
  indefinitely: no periodic wakeups.

The persistent worker additionally multiplexes TLS/WebSocket reads and writes on the same
non-blocking socket. `WatchedSocket::wait(write, timeout)` switches interest to writable while a
frame is unflushed, so a full socket buffer never blocks the worker or the UI.

### 3.3 Publish handoff: UI-driven backpressure

`crates/terminal/src/publish.rs` is the most instructive piece for Cacharrito.

- `Handoff` is a single-slot state machine over atomics: `READ` (UI consumed the last snapshot),
  `UNREAD` (a snapshot waits), `WANTED` (it waits and the screen changed again). The worker calls
  `claim()`; it only extracts a snapshot when the UI has read the previous one.
- Consequence: the worker extracts **at most once per UI frame**, and a terminal nobody draws (a
  hidden tab, a minimized window) costs one extraction and then no allocations, no row building and
  no `Waker` calls, while output keeps being fed to the emulator.
- Lag is measured lock-free: `published_ns`/`read_ns` from the read side produce an EWMA
  (`lag_ema_us`, 3/4 decay) of publish-to-read latency, ignoring samples over
  `MAX_ACTIVE_LAG_US = 250 ms` (a hidden tab returning must not skew it).
- `PressureMode` has hysteresis: enters coalescing at `PRESSURE_ENTER_US = 18_000` (above a 60 Hz
  frame), exits at `12_000`. Under pressure, replaceable output snapshots coalesce into a
  `16..=33 ms` window (`MIN_COALESCE_WINDOW`/`MAX_COALESCE_WINDOW`), while ingestion continues
  unblocked and interactive changes stay immediate.
- `Publish` is an explicit machine: `Current`, `Behind { urgency }`, `Coalescing { until }`,
  `Held { since, urgency }`. `Urgency::{Immediate, Replaceable}` prevents streamed output from
  delaying a keystroke's echo.
- The foreground echo window (`FOREGROUND_ECHO_WINDOW = 150 ms`) disables coalescing right after
  keyboard/mouse/paste/interact input, so typing latency is never traded for throughput.
- A program holding a synchronized frame (`?2026`) is respected but bounded:
  `RENDER_HOLD_TIMEOUT = 1 s`. `Screen::feed` splits input at every `ESC[?2026l` so a batch ending
  mid-frame cannot leave the screen held (the comment cites the original 1 s stalls redrawing a
  full screen at 60 Hz).

### 3.4 Snapshot read path

`TerminalSession::snapshot()` swaps `read_at`, checks `Handoff::read`, and if the worker is behind
either nudges it or, when the tab had not been read for `SHOWN_AGAIN = 50 ms`, sends
`WorkerCmd::Show(reply)` and waits at most `SHOW_WAIT = 16 ms` for a fresh screen. That is a
deliberate, bounded UI-thread block so a returning tab paints the current screen instead of a stale
one. `peek()` exists for off-screen views and does not count as a read.

This is a useful pattern, but Cacharrito should treat the 16 ms block as an option with a hard budget,
not a default: the simpler contract is "return the last snapshot, wake the worker, paint next
frame".

### 3.5 Memory reclamation and idle work

`crates/terminal/src/compress.rs` is an explicit state machine (`Quiet`, `Waiting`, `Stepping`,
`CacheOnlyQuiet`, `CacheOnlyWaiting`) that runs Ghostty's incremental LZ4 scrollback compression and
`row_cache` trimming only after `IDLE_DELAY = 3 s` of quiet, one bounded step (~120 us) every
`STEP_INTERVAL = 20 ms`, at most `MAX_STEPS_PER_PASS = 1024` per pass. When a pass completes,
`deadline()` returns `None` and the thread sleeps with zero periodic wakeups. A history read
(formatter/selection) that may have decompressed pages re-arms the machine (`note_history_read`).

Scrollback is capped by bytes, not lines: `scrollback_max_bytes` in `crates/terminal/src/core.rs`
computes `rows * (8 + 8*cols)` with two Ghostty pages of slack, clamped to 80..=240 columns,
targeting ~10k lines at 80-120 columns instead of a flat 2 MiB/line ceiling. The comment records a
measured reason: a line cap made Ghostty free and zero a page on every oldest-line eviction, 59% of
feed time (69 MB/s vs 306 MB/s with the byte cap alone). `DEFAULT_SCROLLBACK_LINES` is 10,000 native
and 2,000 on `wasm32` (browser linear memory cannot reclaim idle pages).

`VtCore` also declares fields in teardown order so child resources free before parents on drop or
partial-init unwind (`core.rs` comment), and keeps an LRU `row_cache` of `Arc<TerminalRow>` keyed by
row identity.

### 3.6 Teardown and unwind safety

`TerminalSession` implements `Drop` and sends `WorkerCmd::Shutdown`; the worker returns, dropping
its emulator and socket. The socket registration is guarded by `WatchedSocket` (`inbox.rs`), which
deregisters the FD from the poller in `Drop` and in `close_blocking()` (which also restores blocking
mode and sends a clean close frame). This guard exists because of a real bug: `ca4ee471`
"fix(terminal): deregister persistent PTY socket on worker unwind (#2870)" replaced a
`watch(&TcpStream)` + manual `forget()` pair with the owning guard, so a panic can no longer leave a
closed FD registered in the poller.

The SSE reactor applies the same rule more strongly: `ReactorGuard::drop` detects unwind, closes
and deregisters every active, pending and stranded socket **first**, and refuses to call external
`Waker`s synchronously while panicking (it offloads them to `rune_core::task::spawn` to avoid a
double panic abort) (`sse_reactor/teardown.rs`).

### 3.7 Persistence and idle detach

- Capture: `SessionPersistHandle::capture(timeout)` sends `WorkerCmd::Persist(reply)` and waits on
  a `sync_channel`; the worker serializes at most `MAX_PERSIST_SCROLLBACK = 2_000` lines. The UI
  never serializes VT state.
- Scheduling: `features/terminal-surface/src/persist/schedule.rs` is a `SavePhase` machine
  (`Idle`, `Armed`, `Flushing`, `Writing`) with `SAVE_DELAY = 1 s` for structural changes and
  `TITLE_SAVE_DELAY = 60 s` / `TITLE_SAVE_COOLDOWN = 300 s` for passive title-only updates. A static
  `WRITING` mutex serializes writes so an older capture can never land after a newer one.
- Idle detach: `features/terminal-surface/src/idle_detach/mod.rs` keeps the active workspace plus
  `MAX_MOUNTED_BG_WORKSPACES = 4` LRU background workspaces mounted; colder server-backed PTYs
  release their `TerminalSession` (worker thread, WebSocket, `VtCore`, snapshot) after
  `IDLE_DETACH_SECS = 90 s`, flushing metadata first with a `FLUSH_TIMEOUT_SECS = 5 s` cap and a
  250 ms poll interval. Returning reattaches and replays from the server.

## 4. IPC surfaces

### 4.1 Persistent PTY: HTTP snapshot + ticket + WebSocket

Client side: `crates/opencode-kit/src/persistent_pty.rs`, worker in
`crates/terminal/src/persistent_pty.rs`, protocol machine in `connection.rs`.

- Restore: `GET /api/experimental/persistent-pty/:id/snapshot` returns `info` (`id`, `size`,
  `tail`, `head`, `status`, `cwd`, `command`...) plus a base64 VT `checkpoint`. If the server still
  keeps all output (`head == 0`) the client replays from offset 0 instead of trusting the
  checkpoint, because the checkpoint emulator is capped at 2 MiB.
- Attach: `POST .../connect-token` (header `x-opencode-ticket: 1`, 15 s timeout) mints a single-use
  ticket; the URL carries `ticket`, `cursor`, `attachment_id`, `role=observer|takeover`,
  `input_protocol=1`.
- Versioning: the server's `attached` message carries `inputProtocol`; `connection.rs` treats
  `protocol != Some(1)` as `Failure::Outdated` and shows "This server is too old for terminals;
  update OpenCode on it". Unknown control messages are ignored (`message()` returns `None`), which
  is the forward-compatible half of the contract.
- Control plane is JSON text frames: `attached`, `resized` (with a fresh checkpoint), `replay_complete`,
  `controller_changed`, `exited`, `title_changed`. Data plane is binary frames of raw PTY bytes.
- Input is a compact binary frame (`frame()`): 1 flag byte (input present), `cols` and `rows` as
  big-endian `u16`, then the encoded key/paste bytes. The server owns the canonical grid; the
  client takes sizes from `attached`/`resized` and drops the emulator's own query replies.
- Exited terminal: the server closes with WebSocket code `4404`; the client maps it to
  `Event::Exited` and shows "Terminal disconnected" only for other closes. Handling `Exited`
  while `Restoring` is documented as an intentional fix of an upstream bug
  (`connection.rs` comment).
- Backpressure/limits: the socket is non-blocking; when the OS buffer is full the write is retried
  on the next poll cycle (`unflushed`). Output is paced by the client's own reads (the worker stops
  reading when busy parsing/publishing), which lets TCP flow control push back on the server. The
  server keeps a bounded output buffer with `head`/`tail` offsets; a slow client can lose old bytes
  (`head` advances), which is why the snapshot has a checkpoint fallback.
- Lifecycle choice: **an attachment never reconnects**. On failure the mount machine creates a new
  attachment (new ticket, snapshot, replay) instead of retrying in place. This removes a whole
  class of states from the worker.

### 4.2 SSE event stream

`crates/opencode-kit/src/client/sse_reactor/` multiplexes every open `/api/event` stream of the
process onto one lazily started `polling` thread, which exits when zero streams remain. Limits:
`FRAME_LIMIT = 32 MiB` per SSE line (`sse/mod.rs`), `MAX_HEADER_BYTES = 16 KiB` and
`ERROR_BODY_LIMIT = 64 KiB` (`sse/dial.rs`), `READ_BUF_BYTES = 16 KiB`, `MAX_READS_PER_TURN = 32`
for fairness. Reconnect policy (`client/worker.rs`): `CONNECT_TIMEOUT = 2 s`, flat
`RECONNECT_DELAY_MS = 1 s`, `EVENTS_IDLE = 45 s`, and an auth-refusal ladder
`5 s → 15 s → 30 s → 60 s` interrupted by `wake_reconnects()` (Sign In, Online, NetworkChange).
Each stream carries an **epoch**; a newer epoch makes an older stream's late events `Closed`
instead of applied.

### 4.3 Multiplexed browser stream

`opencode-kit/src/client/browser_rpc/stream_mux/` is a binary WebSocket carrying many logical
streams. It is the most carefully bounded protocol in the repo:

- 10-byte frame header, `FRAME_DATA_CHUNK_BYTES = 16 KiB`, `MAX_FRAME_PAYLOAD_BYTES = 64 KiB`,
  `MAX_WS_FRAME_BYTES = payload + header + 1024`.
- Per-stream credit windows: `DEFAULT_CLIENT_STREAM_WINDOW_BYTES = 512 KiB` (max 4 MiB),
  credit batched; attachment-wide `MAX_ATTACHMENT_BUFFERED_BYTES = 8 MiB`,
  `MAX_WS_BUFFERED_BYTES = 256 KiB`, `MAX_STREAMS_PER_ATTACHMENT = 128`,
  `MAX_PENDING_CONNECTS_PER_ATTACHMENT = 32`.
- Fair round-robin over writable streams, explicit half-close (`OutboundFin::{None,Pending,Sent}`),
  and immediate `RESET` cancellation with a code and reason.
- Heartbeat every 25 s, dead after 60 s without hearing anything.
- `MAX_READS_PER_TURN = 64`, `MAX_WRITES_PER_TURN = 16` keep one busy stream from starving the rest.
- The socket worker polls with `polling`; stream readers wait on a `Condvar` with a 200 ms slice
  (`POLL_SLICE`) rather than busy-spinning.

### 4.4 Drive IPC (JSON-RPC over loopback WebSocket)

`crates/rune-drive/src/server.rs`: a `TcpListener` on the UI side, one accept thread `drive-ui`, one
thread per connection `drive-ui-socket`, and a `mpsc<Msg>` where `Msg::Call` carries the request and
a `SyncSender` for the reply. Requests are executed on the UI thread and answered in order. The
waker coalesces: an `AtomicBool` `pending.swap(true)` means any number of wake-ups become one
message until the host drains it. `no_browsers` refuses WebSocket upgrades that carry an `Origin`
header, so a web page on the machine cannot drive the app through the loopback port. Protocol is
JSON-RPC 2.0 with a `simulation.handshake` that lists `offeredVersions` and negotiates (`protocol.rs`).

One connection thread per client is fine for a developer/debug endpoint; it is not a pattern for a
terminal server with many clients.

### 4.5 In-process IPC

Storage and terminal workers use `std::sync::mpsc` with `Mutex<Queue>` for coalescing and
`sync_channel(1)` for request/reply. Two details worth copying:

- `Backend::claim_state_sync` (`opencode-storage/src/native/mod.rs`) sends a claim with an
  `AtomicU8` gate (`CLAIM_PENDING`/`RUNNING`/`CANCELLED`), waits `2 s`, and on timeout cancels
  **before** SQLite runs; if the gate already moved to `RUNNING` it waits for the reply instead of
  orphaning an in-flight transaction.
- The writer detects re-entry by thread name (`std::thread::current().name() == Some(WRITER_THREAD)`)
  and returns `Unavailable` instead of deadlocking on itself (`stores.rs:33`, `native/mod.rs:237`).

## 5. Lifecycle, cancellation, timeouts

### 5.1 Process supervision (sidecar)

`apps/desktop/src/workspace/servers/sidecar/`:

- Spawn detached: `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP` on Windows, `setsid()` in
  `pre_exec` on Unix, stdin/stdout null, stderr piped, `env_clear().envs(env)`, working directory
  moved to home so the install folder is free for updates (`process.rs`).
- Liveness: `kill(pid, 0)` on Unix, `OpenProcess(PROCESS_SYNCHRONIZE)` + zero-time
  `WaitForSingleObject` on Windows.
- Shutdown is graceful then forced, with explicit budgets (`service.rs`):
  `SHUTDOWN_DEADLINE_MS = 10_000`, `STOP_POLL_INTERVAL_MS = 50`,
  `QUIT_STOP_TIMEOUT_MS = 2_000`, `FORCE_STOP_TIMEOUT_MS = 500`. On Windows the graceful channel
  is `CTRL_BREAK_EVENT` with a `WM_CLOSE` fallback, serialized by a `CONSOLE_LOCK` because console
  attach/detach is process-wide.
- PTY survival across a server replacement: `pty_handoff.rs` asks the old server for a handoff
  ticket (`HANDOFF_TIMEOUT = 3 s`), publishes it atomically (nonce temp file + rename, 0600 on
  Unix) with an expiry (30 s default), passes it to the new server via `OPENCODE_PTY_HANDOFF`, and
  clears it on completion. Failure falls back to `/persistent-pty/shutdown` and a plain restart.

### 5.2 Cancellation and generation stamps

Cancellation is structural rather than a global token:

- `Drop` of a session handle sends `Shutdown`; `Drop` of `PathWorker`, `PoolHandle`,
  `TerminalSession` cancels its worker.
- Every asynchronous answer carries an epoch/generation/attempt: session page jobs (`epoch`),
  server health probes (`Attempt`), path index builds (`generation`), SSE streams (`epoch`),
  find results (`shape`), terminal `generation`. A stale reply is matched against the current id
  and dropped instead of applied.
- The mux has an explicit `AbortHandle` and `RESET` frames; the page pool requeues cancelled jobs
  and removes them from `active` before waking.

### 5.3 Timeouts observed

| Where | Timeout |
|---|---|
| SSE connect / reconnect / idle | 2 s / 1 s / 45 s (auth ladder 5-60 s) |
| Persistent PTY ticket request | 15 s (`terminal_connect_url`) |
| PTY handoff | 3 s |
| Storage synchronous reads/claims | 2 s |
| Server shutdown / quit stop / force stop | 10 s / 2 s / 500 ms |
| Terminal size debounce | 100 ms |
| Terminal show wait | 16 ms |
| Mux heartbeat / dead | 25 s / 60 s |
| Mux condvar slice | 200 ms |

There is no global watchdog: timeouts are per interaction and always paired with a fallback state
(`Unavailable`, `Failed`, retry, or a new attachment).

### 5.4 Memory accounting

Large caches expose `estimated_bytes()` (`PathIndex`, `Index`, `Results`, `Source`,
`PendingWorkspaceCapture`, terminal `worker_cache_bytes`), and the app publishes them to the perf
panel / memory budget. The pools shrink their queues (`QUEUE_SHRINK_THRESHOLD = 64` →
`QUEUE_SHRINK_TARGET = 16`) and workers run an optional idle heap collection callback
(`IDLE_COLLECT_DELAY = 2 s`, used for `mi_collect(true)`) before retiring.

## 6. How deadlocks and leaks are avoided (patterns in the code)

1. **Documented lock order.** `sse_reactor/mod.rs`: "Strict lock order: `REACTOR` -> `Stream::track`,
   and `WAITERS` -> `Stream::track`. `REACTOR` and `WAITERS` are never nested, and `Waker`
   callbacks always run with no locks held."
2. **Never call external code under a lock.** Wakers, callbacks and replies are sent after the
   guard is dropped (`let list = WAKERS.lock()...clone(); for w in list { w() }` in
   `sidecar/mod.rs`; `finish_detach` in idle detach).
3. **Single-owner mutable state.** Emulator in its worker, SQLite in its writer, mux in its lock.
4. **Re-entry detection.** Storage returns `Unavailable` if called from the writer thread.
5. **Poison recovery, not propagation.** `PoisonError::into_inner` at nearly every lock.
6. **Optional locks use `try_lock`.** Metrics/memory estimates never block (`cache_estimated_bytes`,
   `pending_estimated_bytes`).
7. **Bounded critical sections.** Commits `828b9fa2`, `fde5bd40`, `4d09c8ba` explicitly tighten
   mutex guard scopes and move callbacks/disk stats outside locks.
8. **Unwind-safe guards.** `WatchedSocket`, `ReactorGuard`, `PathWorker` drop, `PoolHandle` drop.
9. **No callbacks during panic unwind.** SSE teardown offloads waker notifications to a task when
   `std::thread::panicking()`.
10. **Bounded work per turn.** Read/write budgets, coalescing budgets, max steps per compression
    pass, max rows copied per frame in find.
11. **Wait with a slice, re-check state.** Condvar waits are `wait_timeout(..., POLL_SLICE)` loops
    with a predicate, never an unbounded wait on an external event.

## 7. Historical debt and fixes (evidence from git)

| Commit | Problem it fixed | Lesson for Cacharrito |
|---|---|---|
| `ca4ee471` | Poller registration leaked on worker unwind (manual `forget()` only on normal exit) | Own registrations with a `Drop` guard |
| `7beec371` | `recv_timeout` panic when flushing terminal saves on web close/pagehide | Know which target has threads; write synchronously where there is none |
| `f1518177` | A thread kept for the process just to save terminals | Use the task pool for short background work; retire threads |
| `bd5a2152` | PTY handoff timed out before Code Mode scripts finished saving | Size timeouts to the work, not to a generic request |
| `5f4795c4` | Multi-server caches, SSE invalidations, shell config and PTY `4404` leaked across servers | Key every cache/stream by server identity |
| `91f0031b` | One SSE stream per thread | Multiplex all streams on one poller reactor |
| `235c914a` | Fresh `polling::Events` allocation per wait; per-frame work when quiescent | Reuse wait buffers; gate polls on an explicit quiescence stamp |
| `5a5ab967` | Unbounded visual snapshot rate under CPU pressure | Measure consumer lag and coalesce only replaceable frames |
| `c5871e46` | Background PTY sessions stayed mounted forever | LRU-detach idle attachments, replay on return |
| `828b9fa2`, `fde5bd40`, `4d09c8ba` | Mutex guards held across callbacks, disk stats, formatting | Shorten guard scopes; move work out of locks |
| `eb4996e8` | Background SQLite pwrite amplification (~125 KB/s) | Coalesce writes, debounce index updates, avoid unchanged row rewrites |
| `b7658b72` | Sidecar children not reaped; pending session starts not cancelled | Reap children; cancel abandoned starts |
| `b1bb297c` | Subagent tree jobs/shells survived Stop | Cancel the whole descendant tree |
| `ad633dad` | Unwind-unsafe drop guards, FFI bool validity | Treat panic paths as first-class |
| `06e34c30`, `dcc7ac06` | Windows sidecar shutdown and process-tree kill were not clean | Graceful then forced, kill the tree, bound the wait |
| `4bb0869d` | Quit storage teardown unbounded | Bound teardown; keep a crash record |
| `d4d7604b` | Large screenshot-heavy session hung on a 32 MiB page cap | Raise/shrink limits adaptively; never hang on a size cap |
| `681d2b0f` | Prompt admission timeout looped for large images | Scale timeouts with body size |
| `416d853c` | One socket/thread per MCP client | Multiplex client sockets on one poller |
| `d72aa8ff`, `f2bef161`, `e8940e56` | Idle threads, per-event fan threads | Collapse fan-out threads; elastic pools; fast dormancy exits |

## 8. What Cacharrito should adopt, and what to avoid

### 8.1 Adopt

**Thread map (suggested starting point):**

| Concern | Model |
|---|---|
| PTY reader | One thread per session (or one poller thread for many PTYs) doing blocking reads; never the UI thread |
| VT parser | Same thread as the reader initially (parse after read, in bounded chunks); split only if profiling shows the parser starving reads |
| Snapshot handoff | Single `Mutex<Arc<Snapshot>>` slot + `READ/UNREAD/WANTED` atomics + `Waker`; UI reads, worker replaces |
| UI commands | `mpsc` channel into the worker; `Shutdown` on `Drop` |
| Search | Incremental index on a worker with latest-wins generation; search UI-owned rows in-frame up to a budget, the rest on the worker |
| Session storage | One writer thread owning the DB connection; coalesced queue; synchronous ops with timeout + cancellation gate; flush on quit |
| PTY/session persistence | Server-side PTY survives client detach; client restores from checkpoint + replay cursor; handoff ticket across server restarts |
| Process supervision | Detached spawn, expiring handoff record, graceful -> forced stop with explicit deadlines |
| Pools | Elastic, 30 s idle retirement, panic containment per worker |

Specific patterns with the strongest latency/robustness payoff:

1. **Parse off the UI thread and publish immutable snapshots.** The `SharedState` + `Handoff` design
   is directly reusable: one producer, many cheap readers, no lock held while drawing.
2. **Coalesce at the source, with a time and byte budget** (`2 ms` / `256 KiB`). This is the single
   cheapest defense against a `yes`-style firehose.
3. **Make backpressure observable and hysteretic** (`18 ms` enter, `12 ms` exit). Coalesce only
   replaceable frames; never delay keystroke echo (`150 ms` echo window).
4. **Never wake on a timer when idle.** Use deadlines derived from explicit state machines
   (`Publish::deadline`, `Compress::deadline`, `Sizing::deadline`) and block with no timeout when
   there is none. This is what keeps an idle terminal at 0% CPU.
5. **Bound scrollback by bytes computed from column width**, and reclaim idle pages incrementally
   after a quiet period. A line cap can turn eviction into a per-line page free.
6. **Detach idle attachments, don't keep them.** Active + 4 LRU with a 90 s cold timer is a good
   starting point; replay from the server on return.
7. **Capture/serialize VT state on the worker**, never the UI; debounce saves (1 s) and flush on
   close/quit.
8. **Use epochs for every async answer** (page fetch, search build, SSE stream, health probe). A
   stale reply must be dropped, not applied.
9. **Use a single poller thread for many sockets** if Cacharrito ever has several event streams; one
   thread per stream does not scale.
10. **Document lock order and keep callbacks out of locks.** The SSE reactor's comment is a model.
11. **Recover poisoned locks** (`PoisonError::into_inner`) in a UI app: a panicked worker should not
    cascade into the whole terminal.
12. **Name and size threads.** It costs nothing and makes `perf`/crash reports usable.

### 8.2 Avoid

1. **Unbounded command channels without coalescing.** `Inbox` is an unbounded `mpsc`; the worker
   bounds its *turn*, not the queue. A flood of `Write`/`Paste` commands can grow memory. Prefer a
   bounded channel or merge commands by kind at the sender.
2. **Blocking the UI thread on a worker reply, even briefly.** The 16 ms `Show` wait is a deliberate
   tradeoff; in Cacharrito keep it strictly optional and capped, and only for a returning tab.
3. **Sleeping on shared pool threads for retries.** The page worker requeues with `Backoff`
   instead; copy that.
4. **Reconnecting a socket inside its worker.** opencode-rune creates a new attachment instead.
   Fewer states, fewer bugs.
5. **One connection thread per client** (Drive's pattern) outside developer tooling.
6. **Holding a lock while formatting, allocating, waking or doing disk I/O.** The repo paid for this
   three times (`828b9fa2`, `fde5bd40`, `4d09c8ba`).
7. **Relying on thread names for correctness** (`WRITER_THREAD` re-entry check) unless the name is
   set by the same code that owns the thread; prefer explicit thread-local flags.
8. **Per-frame polling without a quiescence gate.** `235c914a` shows the cost of polling when
   nothing changed.
9. **A global unbounded output buffer.** The server's `head`/`tail` model with a checkpoint is the
   right shape: bounded storage plus a way to rebuild state.
10. **`mem::forget`-based registration cleanup.** It works until the path panics.

### 8.3 PTY reader specifics for Cacharrito

- Read into a reusable buffer (opencode-rune uses 16 KiB in the SSE reactor and tungstenite's own
  buffers in the PTY); avoid a `Vec` per chunk.
- Feed the parser in chunks and coalesce up to a budget before publishing; do not snapshot per
  read.
- Expose a monotonically increasing output sequence/byte count (`cursor` in `SharedState`) so
  search, selection and persistence can refer to a position without locking the emulator.
- Keep search state in the worker (`find.rs` uses Ghostty's own `find_set_needle` / `find_select`,
  so it follows reflow, resize, alternate screen and pruning). If Cacharrito rolls its own search,
  run it on the worker or on an immutable snapshot, never on the live emulator from the UI.
- Use the kernel for backpressure: stop reading when the bounded buffer is full; let the PTY's
  kernel buffer and the child block. Do not silently drop bytes.
- Treat the PTY as a process with a lifecycle: reap on exit, send `Shutdown` on `Drop`, deregister
  from the poller in a guard, and close with a bounded wait.

## 9. Bottom line

opencode-rune's concurrency is conservative and well-suited to Cacharrito: threads with clear owners,
channels for commands, atomics for the hot handoff, pollers for readiness, and explicit state
machines for every rate limit and lifecycle. Its best ideas are not frameworks but disciplines:
parse off the UI thread, publish immutable snapshots only when the UI has consumed the last one,
coalesce with measured pressure, sleep until a deadline, tag every async answer with a generation,
and make teardown unwind-safe. Its weak spots are unbounded command queues, occasional bounded
UI-thread waits, and a per-connection thread in the Drive endpoint, all avoidable in Cacharrito.