# 07 · Session, tab and pane management

Research for Cacharrito v1. Reference implementations: **Zellij** (Rust, MIT) and **tmux** (C, ISC).
Both were cloned shallowly outside the repo and read at source level.

| Ref | Version / commit | Date | License | Status |
|---|---|---|---|---|
| zellij-org/zellij | 0.47.0, `13d020e` | 2026-12-11 | MIT (`LICENSE.md`, `Cargo.toml` `[workspace.package] license = "MIT"`) | Active |
| tmux/tmux | `next-3.9` (`configure.ac:3`), `9ffbc38` | 2026-12-11 | ISC (per-file header, e.g. `cmd-attach-session.c`) | Active |

Local paths: `C:\Users\Usuario\AppData\Local\Temp\opencode\research\session-mgmt\zellij` and `...\tmux`.
The Cacharrito repo currently has no commits, so this report is the only file written.

## 1. Data models

### 1.1 tmux

tmux is a client/server multiplexer. The hierarchy is defined in `tmux.h`:

- `struct session` (`tmux.h:1737`) owns a name, cwd, `struct winlinks windows`, `curw` (current winlink),
  `lastw` (last-window stack), `attached` (client count), options and environment.
- `struct winlink` (`tmux.h:1631`) is a per-session slot: `idx` → `struct window`. One window can be
  linked into several sessions (`struct window.references`, `winlinks` list).
- `struct window` (`tmux.h:1550`) owns `panes` (`TAILQ` of `window_pane`), `active` pane, `last_panes`,
  a z-index list, `layout_root` / `saved_layout_root` and geometry.
- `struct window_pane` (`tmux.h:1405`) is the leaf: PTY fd + bufferevent, `struct screen *screen`
  and `base`, `layout_cell`, `sx/sy/xoff/yoff`, flags (`PANE_FOCUSED`, `PANE_ZOOMED`, `PANE_ACTIVITY`, ...).
- `struct layout_cell` (`tmux.h:1700`) is the layout tree node: `enum layout_type`
  (`LAYOUT_LEFTRIGHT`, `LAYOUT_TOPBOTTOM`, `LAYOUT_WINDOWPANE`), children, `struct layout_geometry g`,
  and `wp` for a leaf.
- `struct session_group` keeps grouped sessions synchronized (`session_group_synchronize1`,
  `session.c:37`; `session_group_new`, `session.c:561`).

Layout operations live in `layout.c`: `layout_init` (:1042), `layout_set_size` (:202),
`layout_resize_pane` (:1299), `layout_resize_pane_grow/shrink` (:1325/:1366), `layout_split_pane` (:1693).
Predefined layouts are in `layout-set.c`: `layout_set_even_h`, `layout_set_even_v`,
`layout_set_main_h`, `layout_set_main_v`, `layout_set_tiled` (table at `layout-set.c:43`).

Everything user-facing is a command: `new-session` / `has-session` (`cmd-new-session.c:39/56`),
`attach-session` (`cmd-attach-session.c:37`), `detach-client` (`cmd-detach-client.c:33`),
`new-window` (`cmd-new-window.c:37`), `split-window` (`cmd-split-window.c:59`),
`select-pane` (`cmd-select-pane.c:32`), `resize-pane` (`cmd-resize-pane.c:40`), `select-layout`.

### 1.2 Zellij

Zellij is also client/server, but in Rust and with WASM plugins:

- `Screen` (`zellij-server/src/screen.rs:2073`) owns `tabs: BTreeMap<usize, Tab>` (:2079),
  pixel dimensions and client state.
- `Tab` (`zellij-server/src/tab/mod.rs:432`) owns `tiled_panes: TiledPanes`,
  `floating_panes: FloatingPanes`, `suppressed_panes`, stack lists, `viewport`, `display_area`,
  per-client `ModeInfo` and `next_stack_list_id`.
- `TiledPanes` (`zellij-server/src/panes/tiled_panes/mod.rs:73`) holds
  `panes: BTreeMap<PaneId, Box<dyn Pane>>`, `active_panes: ActivePanes`, `fullscreen_is_active`,
  `default_mode`, client display slots. `FloatingPanes`
  (`zellij-server/src/panes/floating_panes/mod.rs:40`) adds `desired_pane_positions` and `z_indices`.
- Pane implementations: `TerminalPane` (`panes/terminal_pane.rs`, one PTY pair per pane, see
  `docs/TERMINOLOGY.md`) and `PluginPane` (`panes/plugin_pane.rs`).
- Layout types (`zellij-utils/src/input/layout.rs`):
  - `Layout` (:740): `tabs: Vec<(Option<String>, TiledPaneLayout, Vec<FloatingPaneLayout>)>`,
    `focused_tab_index`, `template`, `swap_layouts`.
  - `TiledPaneLayout` (:922): recursive `children: Vec<TiledPaneLayout>`,
    `children_split_direction: SplitDirection`, `split_size: Option<SplitSize>`.
  - `FloatingPaneLayout` (:847): `x/y/width/height: Option<PercentOrFixed>`, `pinned`, `borderless`.
  - `SplitDirection { Horizontal, Vertical }` (:45).
- KDL is the config/layout language: `KdlLayoutParser`
  (`zellij-utils/src/kdl/kdl_layout_parser.rs:38`, `parse()` at :2596). Default layout asset:
  `zellij-utils/assets/layouts/default.kdl`.
- Runtime metadata: `SessionLayoutMetadata`
  (`zellij-server/src/session_layout_metadata.rs:21`), `TabLayoutMetadata` (:566),
  `PaneLayoutMetadata` (:576), `ClientMetadata` (:672).

## 2. Keyboard, modes and configurable bindings

### tmux

- **Prefix-key model**: option `prefix`, default `C-b` (`options-table.c:1085-1090`);
  `prefix-timeout` (`options-table.c:621`) and `repeat-time` control timing.
- **Key tables**: `struct key_table` / `struct key_binding` (`tmux.h:2596-2619`). Tables include
  `root`, `prefix`, `copy-mode`, `copy-mode-vi`; the `key-table` option defaults to `root`
  (`options-table.c:998`). Bindings are (`bind`/`unbind`, `cmd-bind-key.c`, `cmd-unbind-key.c`).
- Defaults in `key_bindings_init` (`key-bindings.c:383`): `%` split horizontal (:395),
  `"` split vertical (:392), `c` new window (:427), `n`/`p` next/prev window (:433/:436),
  arrows select pane (:450-453), `M-arrows` resize 5 cells (:469-470), `z` zoom (:445).
- A binding maps to a **command list** in the command queue, not to a fixed enum. Config is
  `.tmux.conf` processed by `source-file`, so the command language is the extension API.

### Zellij

- **Modal model**: `InputMode` (`zellij-utils/src/data.rs:1996`): `Normal`, `Locked`, `Resize`,
  `Pane`, `Tab`, `Scroll`, `EnterSearch`, `Search`, `RenameTab`, `RenamePane`, `Session`, `Move`, `Tmux`.
- **Keymap**: `Keybinds(pub HashMap<InputMode, HashMap<KeyWithModifier, Vec<Action>>>)`
  (`zellij-utils/src/input/keybinds.rs:11`); `Action` (`input/actions.rs:168`) includes `Resize`,
  `SwitchFocus`, `MoveFocus`, `NewPane`, `NewTab`, `GoToTab`, `CloseTab`, `SwitchToMode`.
- **Config in KDL**: `zellij-utils/assets/keybinds/default.kdl` and
  `zellij-utils/assets/config/default.kdl`; presets are embedded with
  `DEFAULT_KEYBIND_PRESET_ASSET` (`input/keybind_presets.rs:22`). Example from the default preset:
  `{primary} p` enters Pane mode, `{primary} t` enters Tab mode, `{primary} n` returns to Normal.

## 3. Persistence, detach and attach

### tmux

- The **server process** owns sessions, windows, panes and PTYs; a **client** is one terminal
  connection. `attach-session` binds the current terminal to a session
  (`cmd_attach_session`, `cmd-attach-session.c`); it refuses nesting when `$TMUX` is set.
- `detach-client` sets `CLIENT_EXIT`/`CLIENT_EXIT_DETACH`; `server_client_detach`
  (`server-client.c:596`) marks the client, and `session_detach` (`session.c:349`) decrements the
  session's attached count. Child programs keep running because the server and PTYs stay alive.
- Core tmux does **not** resurrect sessions after the server dies; only detach/attach while it lives
  (external plugins implement resurrection).

### Zellij

- One **server process per session**; clients connect over local IPC (`interprocess`):
  `SOCKET_DIR_ENV_KEY = "ZELLIJ_SOCKET_DIR"` (`zellij-utils/src/envs.rs:43`),
  `resolve_session_socket_path` (`sessions.rs:83`), `get_sessions` (`sessions.rs:147`),
  `session_exists` (:578), `kill_session` (:447).
- Attach logic lives in `src/commands.rs` (`attach_with_cli_client` :757,
  `session_resolution::resolve_attach` :931).
- Zellij also serializes layout state for **resurrection**:
  `GlobalLayoutManifest` / `TabLayoutManifest` / `PaneLayoutManifest` and
  `serialize_session_layout` (`zellij-utils/src/session_serialization.rs:16-50`);
  `ScreenInstruction::SerializeLayoutForResurrection`
  (`zellij-server/src/background_jobs.rs:428`) and `find_resurrectable_sessions` (:1293).
  This restores layout, cwd and pane commands, not the memory of running processes.

### What makes sense for Cacharrito

Cacharrito is a desktop terminal emulator on Arch/KDE/Wayland, not a multiplexer daemon. The valuable
parts are tabs, splits, focus and layout restore. tmux-style attach/detach only matters if a session
must outlive the window (SSH, remote work, persistent daemon). For v1 the recommendation is:

- **In scope**: tabs, split panes, focus per tab, resize, configurable keymap.
- **Out of scope for v1**: attach/detach protocol, session groups, floating/stacked panes, plugins.
- **Optional later**: save/restore layout (KDL or JSON) at app exit; full process resurrection would
  require a background daemon holding PTYs, which is a different product.

## 4. Reusable crates and ideas from Zellij (MIT)

Zellij's workspace crates are `zellij-utils`, `zellij-server`, `zellij-client`, `zellij-tile`,
`zellij-terminal` (`Cargo.toml` `[workspace] members`). They are internal crates, not a stable
library API; MIT allows reuse with attribution, but expect tight coupling to Zellij internals.

Reusable ideas (and the exact source to read):

- Layout model: `TiledPaneLayout` / `FloatingPaneLayout` / `SplitDirection` / `PercentOrFixed`
  in `zellij-utils/src/input/layout.rs`.
- Keybinding model: `Keybinds` + `Action` + `InputMode` in `zellij-utils/src/input/`.
- KDL layout parsing: `KdlLayoutParser` in `zellij-utils/src/kdl/kdl_layout_parser.rs`.
- Session restore: `SessionLayoutMetadata` and `session_serialization.rs`.
- Dependencies observed in `zellij-server/Cargo.toml`: `interprocess` (IPC), `kdl` (config),
  `nix` on Unix (PTY/process/term).

tmux contributes design ideas, not crates: the window/winlink indirection (a window can be shown in
several sessions), the layout tree, and "bindings are commands".

## 5. Proposed minimal model for Cacharrito v1

Conceptual Rust model (names are proposals, not existing Cacharrito APIs):

```rust
struct TerminalSession {
    id: SessionId,
    tabs: Vec<Tab>,
    active_tab: TabId,
}

struct Tab {
    id: TabId,
    title: String,
    root: LayoutNode,
    focus: PaneId,
}

enum LayoutNode {
    Leaf(PaneId),
    Split {
        axis: Axis,          // Horizontal | Vertical
        ratio: f32,          // 0.0..1.0, first child share
        first: Box<LayoutNode>,
        second: Box<LayoutNode>,
    },
}

struct Pane {
    id: PaneId,
    pty: PtyHandle,          // one PTY per terminal pane
    grid: Grid,
    title: String,
    cwd: Option<PathBuf>,
}
```

v1 behavior:

1. One process per window; no session daemon.
2. Tabs: new/close/switch/rename.
3. Binary splits per tab; close collapses the parent split and gives its space to the sibling.
4. Resize changes `ratio` of the focused split; terminal resize reflows the grid.
5. One focus per tab; focus moves to the nearest leaf in the requested direction.
6. Keymap: `HashMap<KeyChord, Action>` with an `Action` enum, so config can be added without
   changing the dispatch code. Prefer direct shortcuts (desktop terminal convention) over a tmux
   prefix; a single optional leader key can be added later.
7. Persist only layout + cwd on exit (v1.1), not running processes.

Platform note: the current host is Windows, the target is Linux/Wayland. PTY code must be Unix-only
(`nix`/openpty) behind `cfg`, with a ConPTY or mock implementation for development on Windows.
Rune owns the UI; PTY readers/writers and grid parsing should run off the UI thread and send
redraw events to it.

## 6. Risks

- **Scope creep**: tmux and Zellij each carry years of edge cases (zoom, floating, stacks, groups).
- **Key conflicts**: a prefix/leader steals keys from shells and readline; direct shortcuts can
  collide with KDE/Wayland global shortcuts.
- **Process lifecycle**: closing a pane must reap the child and close the PTY; layout restore cannot
  bring back running programs without a daemon.
- **Layout correctness**: resize/close on a deep split tree is the main source of bugs.
- **Cross-platform**: Windows development host has no Unix PTY; test on Arch/Wayland early.
- **Licensing**: copying Zellij code requires keeping the MIT notice; tmux code is ISC.

## 7. Source index

| Topic | File (repo-relative) |
|---|---|
| tmux structs | `tmux.h` (`window_pane` :1405, `window` :1550, `winlink` :1631, `layout_cell` :1700, `session` :1737, `key_table` :2609) |
| tmux layout | `layout.c`, `layout-set.c` |
| tmux sessions | `session.c`, `server-client.c`, `cmd-attach-session.c`, `cmd-detach-client.c` |
| tmux keys | `key-bindings.c`, `options-table.c`, `cmd-bind-key.c` |
| Zellij screen/tab | `zellij-server/src/screen.rs`, `zellij-server/src/tab/mod.rs` |
| Zellij panes | `zellij-server/src/panes/tiled_panes/`, `.../floating_panes/`, `terminal_pane.rs` |
| Zellij layout/keybinds | `zellij-utils/src/input/layout.rs`, `input/keybinds.rs`, `input/actions.rs`, `kdl/kdl_layout_parser.rs` |
| Zellij sessions/restore | `zellij-utils/src/sessions.rs`, `session_serialization.rs`, `zellij-server/src/session_layout_metadata.rs`, `background_jobs.rs` |