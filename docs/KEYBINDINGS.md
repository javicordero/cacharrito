# Keybindings

The Rune UI handles the defaults below. Drag to select and use the wheel or
Shift+PageUp / Shift+PageDown to browse history. Plain Tab and arrow keys still go
to the shell for completion and history; only the chords below are consumed by the UI.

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
| `ctrl+shift+t` | `new-tab` | Open a tab in the active tab's directory |
| `ctrl+shift+w` | `close-tab` | Close the active tab immediately |
| `ctrl+shift+f` | `search` | Search the scrollback (literal text; Enter = next match, Shift+Enter = previous, Esc = close) |
| `ctrl+shift+enter` | `split-right` | Split the focused pane to the right (side by side) |
| `ctrl+shift+backspace` | `close-pane` | Close the focused pane (closes the tab when it is the last pane) |
| `f6` | `focus-next-pane` | Focus the next pane in the tab |
| `shift+f6` | `focus-previous-pane` | Focus the previous pane in the tab |
| `ctrl+tab` | `next-tab` | Next tab |
| `ctrl+shift+tab` | `previous-tab` | Previous tab |
| `ctrl+pagedown` | `next-tab` | Next tab (Page Down) |
| `ctrl+pageup` | `previous-tab` | Previous tab (Page Up) |
| `ctrl+shift+comma` | `reload-config` | Manual config reload |
| `ctrl+comma` | `open-settings` | Toggle the settings panel |
| `f11` | `toggle-fullscreen` | Toggle fullscreen |
| `ctrl+plus` | `increase-font-size` | Larger font |
| `ctrl+minus` | `decrease-font-size` | Smaller font |
| `ctrl+0` | `reset-font-size` | Default font size |
| `ctrl+shift+q` | `quit` | Quit Cacharrito |

The action ids are defined in `cacharrito_config::keybind::Action` and are stable; they are never
translated.

## Rules

- **Terminal first.** A chord bound to a Cacharrito action is consumed and never reaches the PTY; every other key (including plain Tab and arrows) is encoded and sent to the shell. Two history shortcuts (`Shift+PageUp`/`Shift+PageDown`) are handled directly by the UI.
- **No plain character keys.** `f11` is the only single-key default; letters and Alt-only
  combinations are left to shells and full-screen apps.
- Chords are matched before encoding. When an application enables the Kitty keyboard protocol
  or `modifyOtherKeys`, unbound keys are encoded according to that protocol.
- Modifier names: `ctrl`, `alt`, `shift`, `super` (case-insensitive, joined with `+`).
- A chord may map to one action. Conflicts and unknown action ids are configuration
  diagnostics (`--check-config`, planned CLI).
- On KDE/Wayland, the compositor can grab some combinations first (for example
  `ctrl+alt+...` or `Ctrl+Tab`); check System Settings → Shortcuts if a chord never reaches Cacharrito.
- Each keybinding can be overridden in `[keybindings]`; the map entries replace the defaults by chord.
- `[[keybindings.rules]]` is reserved for context-dependent bindings (`key`, `mods`, `action`,
  `when`) and does not break the map form.

## Pending

- [ ] Confirm the final default map with Javier.
- [ ] Test conflicts against KWin shortcuts on Arch.
