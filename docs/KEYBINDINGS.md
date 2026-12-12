# Keybindings

**Status:** the default map, chord parsing and action-id validation are implemented in
`mandao-config` (M8). The Rune UI does not dispatch these actions yet: it only encodes keys
into the PTY (M5). Mouse, paste and focus mapping are pending (M6).

Keybindings are a TOML map in `config.toml`, merged over the built-in defaults by chord:

```toml
[keybindings]
"ctrl+shift+c" = "copy"
```

## Built-in defaults

| Chord | Action id | Notes |
|---|---|---|
| `ctrl+shift+c` | `copy` | Copy the selection |
| `ctrl+shift+v` | `paste` | Paste from the clipboard |
| `ctrl+shift+t` | `new-tab` | New tab |
| `ctrl+shift+w` | `close-tab` | Close the current tab |
| `ctrl+tab` | `next-tab` | Next tab |
| `ctrl+shift+tab` | `previous-tab` | Previous tab |
| `ctrl+shift+enter` | `split-right` | Split the focused pane to the right |
| `ctrl+shift+o` | `split-down` | Split the focused pane downward |
| `ctrl+shift+x` | `close-pane` | Close the focused pane |
| `ctrl+shift+f` | `search` | Search the scrollback |
| `ctrl+shift+p` | `command-palette` | Command palette |
| `ctrl+shift+comma` | `reload-config` | Manual config reload |
| `f11` | `toggle-fullscreen` | Toggle fullscreen |
| `ctrl+plus` | `increase-font-size` | Larger font |
| `ctrl+minus` | `decrease-font-size` | Smaller font |
| `ctrl+0` | `reset-font-size` | Default font size |
| `ctrl+comma` | `open-settings` | Open Settings |
| `ctrl+shift+q` | `quit` | Quit Mandao |

The action ids are defined in `mandao_config::keybind::Action` and are stable; they are never
translated.

## Rules

- **Terminal first.** Any chord not bound to a Mandao action is encoded and sent to the PTY.
- **No plain character keys.** `f11` is the only single-key default; letters and Alt-only
  combinations are left to shells and full-screen apps.
- Chords are matched before encoding. When an application enables the Kitty keyboard protocol
  or `modifyOtherKeys`, unbound keys are encoded according to that protocol.
- Modifier names: `ctrl`, `alt`, `shift`, `super` (case-insensitive, joined with `+`).
- A chord may map to one action. Conflicts and unknown action ids are configuration
  diagnostics (`--check-config`, planned CLI).
- On KDE/Wayland, the compositor can grab some combinations first (for example
  `ctrl+alt+...`); check System Settings → Shortcuts if a chord never reaches Mandao.
- `[[keybindings.rules]]` is reserved for context-dependent bindings (`key`, `mods`, `action`,
  `when`) and does not break the map form.

## Pending

- [ ] Confirm the final default map with Javier.
- [ ] Dispatch actions in the UI (M6) and implement tab/pane actions (M7).
- [ ] Test conflicts against KWin shortcuts on Arch.
