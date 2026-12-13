# Documentation assets

## Mandao header icon

- Official glyph: `rune-desktop-guidelines/iconos/terminal/icon.png`, published in the
  shared guide. Profile: `rune-desktop-guidelines/paletas/mandao.md`; icon registry:
  `rune-desktop-guidelines/iconos/terminal/README.md` (revision
  `2c22d16a8cbfe03e0a1c8ccd08b8ddb89cbd768a`).
- Dimensions: 36 × 32 px, 8-bit RGBA with transparency.

| File | What it is | SHA-256 |
|---|---|---|
| `terminal.png` | Byte-for-byte copy of the official `icon.png`. | `fc783fc0dc87d933047aee7d7b8599b52077bb300e3a5605763e70735e7edbbc` |
| `terminal-dark.png` | Presentation plate for the dark theme only: the same glyph over `#F4EFE6` (Ember Light background). Glyph colours and shape are unchanged. | `241357bb95c74f9bb894bc6dd2161766f9512c0494bad84a4473a1b1a65f92d4` |

The README header serves `terminal-dark.png` only under `prefers-color-scheme: dark` and
`terminal.png` otherwise. This is the documented contrast exception from the icon guide;
it does not apply to the light theme.

### Contrast (WCAG 1.4.11, 3:1 threshold)

Measured per pixel over the visible glyph area (660 of 1152 pixels have alpha > 0), with
the glyph composited over each background:

| Background | Median contrast | Area below 3:1 |
|---|---:|---:|
| GitHub dark `#0D1117` | 1.17:1 | 83.5% |
| GitHub light `#FFFFFF` | 16.22:1 | 16.5% |
| Plate `#F4EFE6` (used in dark theme) | 14.16:1 | 16.5% |

The plain icon fails on the dark background because its body is `#28282E`. The light
background passes. The plate is neutral, comes from the Mandao palette (Ember Light
background) and is never added by default in both themes.

These files are documentation only. Product icons (window, desktop entry, packaging) remain
in `assets/icons/`.
