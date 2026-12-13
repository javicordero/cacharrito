# Keybindings

The Rune UI handles the defaults below. Drag to select and use the wheel or
Shift+PageUp / Shift+PageDown to browse history. Tab and arrow keys go to the
shell for completion and history. Tab management has no default shortcuts.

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
| `ctrl+shift+comma` | `reload-config` | Manual config reload |
| `f11` | `toggle-fullscreen` | Toggle fullscreen |
| `ctrl+plus` | `increase-font-size` | Larger font |
| `ctrl+minus` | `decrease-font-size` | Smaller font |
| `ctrl+0` | `reset-font-size` | Default font size |
| `ctrl+shift+q` | `quit` | Quit Cacharrito |

The action ids are defined in `cacharrito_config::keybind::Action` and are stable; they are never
translated.

## Rules

- **Terminal first.** Except for the two history shortcuts, any chord not bound to a Cacharrito action is encoded and sent to the PTY.
- **No plain character keys.** `f11` is the only single-key default; letters and Alt-only
  combinations are left to shells and full-screen apps.
- Chords are matched before encoding. When an application enables the Kitty keyboard protocol
  or `modifyOtherKeys`, unbound keys are encoded according to that protocol.
- Modifier names: `ctrl`, `alt`, `shift`, `super` (case-insensitive, joined with `+`).
- A chord may map to one action. Conflicts and unknown action ids are configuration
  diagnostics (`--check-config`, planned CLI).
- On KDE/Wayland, the compositor can grab some combinations first (for example
  `ctrl+alt+...`); check System Settings → Shortcuts if a chord never reaches Cacharrito.
- `[[keybindings.rules]]` is reserved for context-dependent bindings (`key`, `mods`, `action`,
  `when`) and does not break the map form.

## Pending

- [ ] Confirm the final default map with Javier.
- [ ] Test conflicts against KWin shortcuts on Arch.
