# Product icons

Single source and derivatives. The drawing is the **official published icon** from the
Rune Desktop shared guidelines; it is not redesigned, recoloured or retouched pixel by pixel.

## Origin

- Master: `io.github.javicordero.Cacharrito-36x32.png`, 36 x 32 px, 8-bit RGBA PNG.
- Byte-for-byte copy of `projects/cacharrito/identity/icon.png` in `mypc-platform`
  (the same image published by the web in `public/projects/terminal.png`).
- SHA-256:
  `c54a7f9126f79423044994df68107593973202de84c794cb72bc87d30541eac9`.
- App profile and icon registry: `projects/cacharrito/identity/palette.md` and
  `projects/cacharrito/identity/README.md` in the shared guidelines.

No local path is needed to rebuild: the versioned master is the source of truth and the
script does not read the shared guidelines checkout.

## Generation

```sh
bash scripts/rasterize-icons.sh
```

Requires `python3` (standard library only; no Pillow or SVG rasterizer). The script:

1. Checks the SHA-256 and dimensions of the master and fails if either differs.
2. Centres the complete drawing on a square transparent canvas without cropping its margin,
   keeping the 36:32 aspect ratio.
3. Scales with **nearest-neighbour** sampling (no smoothing, no new colours) and writes the
   hicolor PNG sizes using a deterministic PNG encoder.
4. Writes the scalable SVG as the same pixel grid represented by crisp `<rect>` runs on a
   centred 36 x 36 canvas (no smoothing, no redrawing).
5. Writes the symbolic SVG from the same grid using only the foreground pixels of the
   official glyph (lights `#D4D4D8` and cursor `#2F9E63`) as `currentColor` over a
   transparent background, for KDE symbolic contexts.
6. Is idempotent: it only rewrites a file when its bytes change.

### Framing and scale by size

The original is 36 x 32. For each N x N canvas the width is exact at `N / 36`, the height is
`round(32 * N / 36)` and the drawing is centred with transparent padding. Standard hicolor
sizes (16, 22, 24, 32, 48, 64, 128, 256, 512) are not multiples of 36, so the exact fit with
nearest-neighbour sampling is used instead of truncating to the lower integer multiple.
The 256 px PNG is also embedded in the binary as the Rune window icon
(`rune::set_app_icon` in `crates/cacharrito/src/main.rs`).

## Versioned derivatives

| Path | Use |
|---|---|
| `assets/icons/io.github.javicordero.Cacharrito-36x32.png` | Official master (36 x 32 RGBA), used to regenerate every derivative |
| `assets/icons/<N>x<N>/io.github.javicordero.Cacharrito.png` | hicolor Linux icons (16, 22, 24, 32, 48, 64, 128, 256, 512) |
| `assets/icons/io.github.javicordero.Cacharrito.svg` | Scalable hicolor icon (same grid, crisp rects) |
| `assets/icons/io.github.javicordero.Cacharrito-symbolic.svg` | Monochrome KDE symbolic variant |
| `docs/assets/terminal.png` | Documentation copy for the README header (byte-identical to the master) |

The old hand-drawn `io.github.javicordero.Cacharrito-small.svg` and the previous ember
"m" icon set were removed when the official glyph was imported.

Do not edit the derivatives by hand: regenerate them from the master with the script.
