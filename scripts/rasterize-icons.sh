#!/usr/bin/env bash
# Build Cacharrito product icons from the official published glyph.
# Reproducible: the single master is
# assets/icons/io.github.javicordero.Cacharrito-36x32.png, a byte-for-byte copy of
# mypc-platform/projects/cacharrito/identity/icon.png (verified by SHA-256 below).
# Generates the hicolor PNGs at 16..512 px (nearest-neighbour on a centred square
# transparent canvas), the scalable SVG (the same pixel grid as crisp rects) and the
# symbolic monochrome SVG (same grid, foreground pixels as currentColor).
# Requires python3 (standard library only). Idempotent: only changed files are rewritten.
set -euo pipefail

APP_ID=io.github.javicordero.Cacharrito
repo_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
icons="$repo_dir/assets/icons"

if ! command -v python3 >/dev/null 2>&1; then
  printf 'rasterize-icons.sh: need python3\n' >&2
  exit 1
fi

python3 - "$icons" "$APP_ID" <<'PY'
from __future__ import annotations

import hashlib
import struct
import sys
import zlib
from pathlib import Path

icons = Path(sys.argv[1])
app_id = sys.argv[2]
SOURCE = icons / f"{app_id}-36x32.png"
SOURCE_SHA256 = "c54a7f9126f79423044994df68107593973202de84c794cb72bc87d30541eac9"
SOURCE_SIZE = (36, 32)
SIZES = (16, 22, 24, 32, 48, 64, 128, 256, 512)
SVG_SIZE = 36
# Light lines, prompt and cursor of the official glyph become currentColor in the
# symbolic variant; the dark body/screen and transparent background are omitted.
SYMBOLIC_COLORS = {(0xD4, 0xD4, 0xD8), (0x2F, 0x9E, 0x63)}


def read_png(data: bytes) -> tuple[int, int, list[bytes]]:
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        sys.exit(f"{SOURCE}: not a PNG")
    i = 8
    idat = []
    width = height = bit_depth = color_type = interlace = None
    while i < len(data):
        length = struct.unpack(">I", data[i : i + 4])[0]
        kind = data[i + 4 : i + 8]
        chunk = data[i + 8 : i + 8 + length]
        i += 12 + length
        if kind == b"IHDR":
            width, height, bit_depth, color_type, _, _, interlace = struct.unpack(
                ">IIBBBBB", chunk
            )
        elif kind == b"IDAT":
            idat.append(chunk)
        elif kind == b"IEND":
            break
    if (bit_depth, color_type, interlace) != (8, 6, 0):
        sys.exit(f"{SOURCE}: expected 8-bit RGBA non-interlaced PNG")
    raw = zlib.decompress(b"".join(idat))
    stride = width * 4
    rows: list[bytes] = []
    prev = bytearray(stride)
    pos = 0
    for _ in range(height):
        filter_type = raw[pos]
        pos += 1
        line = bytearray(raw[pos : pos + stride])
        pos += stride
        for x in range(stride):
            a = line[x - 4] if x >= 4 else 0
            b = prev[x]
            c = prev[x - 4] if x >= 4 else 0
            if filter_type == 1:
                line[x] = (line[x] + a) & 255
            elif filter_type == 2:
                line[x] = (line[x] + b) & 255
            elif filter_type == 3:
                line[x] = (line[x] + ((a + b) >> 1)) & 255
            elif filter_type == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[x] = (line[x] + pred) & 255
            elif filter_type != 0:
                sys.exit(f"{SOURCE}: unsupported PNG filter {filter_type}")
        rows.append(bytes(line))
        prev = line
    return width, height, rows


def png_bytes(width: int, height: int, rows: list[bytes]) -> bytes:
    def chunk(kind: bytes, payload: bytes) -> bytes:
        return (
            struct.pack(">I", len(payload))
            + kind
            + payload
            + struct.pack(">I", zlib.crc32(kind + payload) & 0xFFFFFFFF)
        )

    raw = b"".join(b"\x00" + row for row in rows)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def square(source_rows: list[bytes], sw: int, sh: int, size: int) -> list[bytes]:
    """Centre the complete source on a size x size transparent canvas and scale it
    with nearest-neighbour sampling, keeping the 36:32 aspect ratio."""
    dw = size
    dh = max(1, round(sh * size / sw))
    if dh > size:
        dw = max(1, round(sw * size / sh))
        dh = size
    ox = (size - dw) // 2
    oy = (size - dh) // 2
    out = [bytearray(b"\x00" * (size * 4)) for _ in range(size)]
    for y in range(dh):
        sy = min(sh - 1, int((y + 0.5) * sh / dh))
        src = source_rows[sy]
        row = out[oy + y]
        for x in range(dw):
            sx = min(sw - 1, int((x + 0.5) * sw / dw))
            row[(ox + x) * 4 : (ox + x + 1) * 4] = src[sx * 4 : sx * 4 + 4]
    return [bytes(row) for row in out]


def svg_rects(
    source_rows: list[bytes],
    sw: int,
    sh: int,
    size: int,
    symbolic: bool,
) -> str:
    """Represent the source pixel grid on the square SVG canvas as crisp rects."""
    ox = (size - sw) // 2
    oy = (size - sh) // 2
    title = "Cacharrito (symbolic)" if symbolic else "Cacharrito"
    desc = (
        "Monochrome variant of the official glyph using currentColor for KDE symbolic contexts."
        if symbolic
        else "Official Cacharrito glyph: pixel-art terminal window with prompt and cursor."
    )
    lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" '
        f'viewBox="0 0 {size} {size}" shape-rendering="crispEdges" role="img" '
        f'aria-label="{app_id.split(".")[-1]}">',
        f"  <title>{title}</title>",
        f"  <desc>{desc}</desc>",
    ]
    for y in range(sh):
        row = source_rows[y]
        x = 0
        while x < sw:
            o = x * 4
            r, g, b, a = row[o : o + 4]
            keep = a != 0 and (not symbolic or (r, g, b) in SYMBOLIC_COLORS)
            if not keep:
                x += 1
                continue
            run = 1
            while x + run < sw:
                o2 = (x + run) * 4
                px = row[o2 : o2 + 4]
                rgb = (px[0], px[1], px[2])
                if symbolic:
                    same = px[3] != 0 and rgb in SYMBOLIC_COLORS
                else:
                    same = px[3] == a and rgb == (r, g, b)
                if not same:
                    break
                run += 1
            if symbolic:
                fill = 'fill="currentColor"'
            else:
                opacity = "" if a == 255 else f' fill-opacity="{a / 255:.3f}"'
                fill = f'fill="#{r:02X}{g:02X}{b:02X}"{opacity}'
            lines.append(
                f'  <rect x="{ox + x}" y="{oy + y}" width="{run}" height="1" {fill}/>'
            )
            x += run
    lines.append("</svg>")
    return "\n".join(lines) + "\n"


def write(path: Path, data: bytes) -> bool:
    if path.exists() and path.read_bytes() == data:
        return False
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return True


def main() -> None:
    raw = SOURCE.read_bytes()
    digest = hashlib.sha256(raw).hexdigest()
    if digest != SOURCE_SHA256:
        sys.exit(
            f"{SOURCE}: SHA-256 {digest} != {SOURCE_SHA256}; "
            "the official icon changed or this is not the published copy"
        )
    sw, sh, rows = read_png(raw)
    if (sw, sh) != SOURCE_SIZE:
        sys.exit(f"{SOURCE}: expected {SOURCE_SIZE}, got {(sw, sh)}")
    print(f"master: {SOURCE.relative_to(icons.parent.parent)} ({sw}x{sh}, SHA-256 verified)")

    changed = 0
    for size in SIZES:
        path = icons / f"{size}x{size}" / f"{app_id}.png"
        changed += write(path, png_bytes(size, size, square(rows, sw, sh, size)))

    changed += write(
        icons / f"{app_id}.svg", svg_rects(rows, sw, sh, SVG_SIZE, False).encode("utf-8")
    )
    changed += write(
        icons / f"{app_id}-symbolic.svg",
        svg_rects(rows, sw, sh, SVG_SIZE, True).encode("utf-8"),
    )
    print(f"{changed} file(s) updated; the rest were already up to date")


if __name__ == "__main__":
    main()
PY
