# Desktop entry

`io.github.javicordero.Cacharrito.desktop` is the single desktop entry for Cacharrito.

- The basename, the Wayland `app_id` and `Icon=` are all `io.github.javicordero.Cacharrito`.
  Keep them identical (case included) or KWin will not group the window
  with its launcher icon.
- `Terminal=false` because Cacharrito is a GUI application, not a CLI that
  needs a terminal to run.
- No `MimeType=`: Cacharrito opens no document types. "Open terminal here"
  is handled with `--working-directory`, not a MIME association.
- `StartupWMClass` is kept equal to the app id. It is the X11/XWayland
  hint; on Wayland KWin uses `app_id`.
- Validate with `desktop-file-validate io.github.javicordero.Cacharrito.desktop`.
