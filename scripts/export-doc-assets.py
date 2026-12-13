#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Export crisp PNG copies of every Classic .bmp sprite sheet from examples/skins/walkit-classic.wsz
into docs/public/skinning/classic-sheets/ for visual zone diagrams in the Skinning Guide."""

import os
import struct
import zipfile
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WSZ = os.path.join(ROOT, "examples", "skins", "walkit-classic.wsz")
OUT_DIR = os.path.join(ROOT, "docs", "public", "skinning", "classic-sheets")


def decode_bmp_24(data: bytes):
    assert data[:2] == b"BM", "Not a BMP"
    pixel_offset = struct.unpack_from("<I", data, 10)[0]
    w, h = struct.unpack_from("<ii", data, 18)
    bpp = struct.unpack_from("<H", data, 28)[0]
    assert bpp == 24, f"Unsupported BMP bpp: {bpp}"
    top_down = h < 0
    h = abs(h)
    row_stride = ((w * 3) + 3) & ~3
    rows = []
    for y in range(h):
        src_y = y if top_down else (h - 1 - y)
        off = pixel_offset + src_y * row_stride
        row = bytearray()
        for x in range(w):
            b, g, r = data[off + x * 3 : off + x * 3 + 3]
            row.extend((r, g, b))
        rows.append(bytes(row))
    return w, h, rows


def encode_png_rgb(w: int, h: int, rows: list[bytes]) -> bytes:
    def chunk(tag: bytes, payload: bytes) -> bytes:
        crc = zlib.crc32(tag + payload) & 0xFFFFFFFF
        return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", crc)

    raw = b"".join(b"\x00" + row for row in rows)
    ihdr = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def main():
    os.makedirs(OUT_DIR, exist_ok=True)
    count = 0
    with zipfile.ZipFile(WSZ) as zf:
        for name in sorted(zf.namelist()):
            if not name.lower().endswith(".bmp"):
                continue
            w, h, rows = decode_bmp_24(zf.read(name))
            stem = os.path.splitext(os.path.basename(name))[0].lower()
            out_path = os.path.join(OUT_DIR, f"{stem}.png")
            png = encode_png_rgb(w, h, rows)
            with open(out_path, "wb") as f:
                f.write(png)
            print(f"  {stem}.png  {w}x{h}  ({len(png)} B)")
            count += 1
    print(f"Exported {count} classic sheet PNGs to {OUT_DIR}")


if __name__ == "__main__":
    main()
