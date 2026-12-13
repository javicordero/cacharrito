#!/usr/bin/env bash
# Rasterize assets/icons/*.svg into the hicolor PNG sizes.
# Reproducible: same masters and sizes in, same PNGs out.
# Requires rsvg-convert (librsvg), inkscape or ImageMagick.
set -euo pipefail

APP_ID=io.github.javicordero.Cacharrito
SIZES=(16 22 24 32 48 64 128 256 512)
repo_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
icons="$repo_dir/assets/icons"

render() { # <src> <size> <dest>
  local src=$1 size=$2 dest=$3
  if command -v rsvg-convert >/dev/null 2>&1; then
    rsvg-convert -w "$size" -h "$size" -o "$dest" "$src"
  elif command -v inkscape >/dev/null 2>&1; then
    inkscape "$src" -w "$size" -h "$size" -o "$dest" >/dev/null 2>&1
  elif command -v magick >/dev/null 2>&1; then
    magick -background none -density 384 "$src" -resize "${size}x${size}" "$dest"
  else
    printf 'rasterize-icons.sh: need rsvg-convert, inkscape or ImageMagick\n' >&2
    exit 1
  fi
}

for size in "${SIZES[@]}"; do
  src="$icons/$APP_ID.svg"
  # 16 and 22 px use the simplified master (two stems + cursor).
  if (( size <= 22 )); then
    src="$icons/$APP_ID-small.svg"
  fi
  mkdir -p "$icons/${size}x${size}"
  render "$src" "$size" "$icons/${size}x${size}/$APP_ID.png"
  printf '  %sx%s/%s.png\n' "$size" "$size" "$APP_ID"
done
