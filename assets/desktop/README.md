# Desktop entry

`io.github.javicordero.Mandao.desktop` is the single desktop entry for Mandao.

- The basename, the Wayland `app_id` and `Icon=` are all `io.github.javicordero.Mandao`.
  Keep them identical (case included) or KWin will not group the window
  with its launcher icon.
- `Terminal=false` because Mandao is a GUI application, not a CLI that
  needs a terminal to run.
- No `MimeType=`: Mandao opens no document types. "Open terminal here"
  is handled with `--working-directory`, not a MIME association.
- `StartupWMClass` is kept equal to the app id. It is the X11/XWayland
  hint; on Wayland KWin uses `app_id`.
- Validate with `desktop-file-validate io.github.javicordero.Mandao.desktop`.
