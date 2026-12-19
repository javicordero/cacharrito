#!/usr/bin/env python3
"""Generates packaging/windows/cacharrito.ico from the official glyph.

Source of truth: assets/icons/io.github.javicordero.Cacharrito-36x32.png, the
byte-for-byte product master copy of the official 36x32 glyph (SHA-256
c54a7f9126f79423044994df68107593973202de84c794cb72bc87d30541eac9, see
assets/icons/README.md). The drawing is not recoloured or redrawn: it is
centred on a transparent square canvas and scaled with nearest neighbour to
each ICO size, the same treatment Capturador applies to its glyph.

Pure standard library (PNG decode/encode with zlib), so no Pillow is needed.
Idempotent: rewrites the file only if its bytes change.

Usage: python3 packaging/icons/build-windows-icon.py
"""

from __future__ import annotations

import hashlib
import struct
import zlib
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
SOURCE = REPO / "assets/icons/io.github.javicordero.Cacharrito-36x32.png"
SOURCE_SHA256 = "c54a7f9126f79423044994df68107593973202de84c794cb72bc87d30541eac9"
ICO = REPO / "packaging/windows/cacharrito.ico"
ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)


def decode_png_rgba(data: bytes) -> tuple[int, int, list[bytes]]:
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"{SOURCE}: not a PNG file")
    pos = 8
    idat = b""
    width = height = 0
    bit_depth = color_type = 0
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos:pos + 4])
        kind = data[pos + 4:pos + 8]
        chunk = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, bit_depth, color_type = struct.unpack(">IIBB", chunk[:10])
        elif kind == b"IDAT":
            idat += chunk
        elif kind == b"IEND":
            break
    if (bit_depth, color_type) != (8, 6):
        raise SystemExit(f"{SOURCE}: expected 8-bit RGBA PNG, got depth={bit_depth} type={color_type}")
    raw = zlib.decompress(idat)
    stride = width * 4
    rows: list[bytes] = []
    prev = bytearray(stride)
    offset = 0
    for _ in range(height):
        filter_type = raw[offset]
        offset += 1
        line = bytearray(raw[offset:offset + stride])
        offset += stride
        for i in range(stride):
            left = line[i - 4] if i >= 4 else 0
            up = prev[i]
            up_left = prev[i - 4] if i >= 4 else 0
            if filter_type == 0:
                value = line[i]
            elif filter_type == 1:
                value = (line[i] + left) & 0xFF
            elif filter_type == 2:
                value = (line[i] + up) & 0xFF
            elif filter_type == 3:
                value = (line[i] + (left + up) // 2) & 0xFF
            elif filter_type == 4:
                p = left + up - up_left
                pa, pb, pc = abs(p - left), abs(p - up), abs(p - up_left)
                predictor = left if (pa <= pb and pa <= pc) else (up if pb <= pc else up_left)
                value = (line[i] + predictor) & 0xFF
            else:
                raise SystemExit(f"{SOURCE}: unknown PNG filter {filter_type}")
            line[i] = value
        rows.append(bytes(line))
        prev = line
    return width, height, rows


def encode_png_rgba(width: int, height: int, rows: list[bytes]) -> bytes:
    def chunk(kind: bytes, payload: bytes) -> bytes:
        crc = zlib.crc32(kind + payload) & 0xFFFFFFFF
        return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    raw = b"".join(b"\x00" + row for row in rows)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr)
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def scaled_square(width: int, height: int, rows: list[bytes], size: int) -> bytes:
    scaled_height = max(1, round(size * height / width))
    offset_x = 0
    offset_y = (size - scaled_height) // 2
    canvas = [bytearray(size * 4) for _ in range(size)]
    for y in range(scaled_height):
        src_y = min(height - 1, y * height // scaled_height)
        src_row = rows[src_y]
        dst_row = canvas[offset_y + y]
        for x in range(size):
            src_x = min(width - 1, x * width // size)
            dst_row[x * 4:x * 4 + 4] = src_row[src_x * 4:src_x * 4 + 4]
    return encode_png_rgba(size, size, [bytes(row) for row in canvas])


def main() -> None:
    raw = SOURCE.read_bytes()
    digest = hashlib.sha256(raw).hexdigest()
    if digest != SOURCE_SHA256:
        raise SystemExit(f"{SOURCE}: SHA-256 {digest} != {SOURCE_SHA256}; "
                         "the product master is not the official glyph")
    width, height, rows = decode_png_rgba(raw)
    if (width, height) != (36, 32):
        raise SystemExit(f"{SOURCE}: expected 36x32, got {width}x{height}")
    images = [scaled_square(width, height, rows, size) for size in ICO_SIZES]
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = len(header) + 16 * len(images)
    entries = b""
    for size, png in zip(ICO_SIZES, images):
        dimension = 0 if size == 256 else size
        entries += struct.pack("<BBBBHHII", dimension, dimension, 0, 0, 1, 32, len(png), offset)
        offset += len(png)
    data = header + entries + b"".join(images)
    if ICO.is_file() and ICO.read_bytes() == data:
        print(f"{ICO}: unchanged")
        return
    ICO.parent.mkdir(parents=True, exist_ok=True)
    ICO.write_bytes(data)
    print(f"{ICO}: {len(data)} bytes, sizes {ICO_SIZES}")


if __name__ == "__main__":
    main()
