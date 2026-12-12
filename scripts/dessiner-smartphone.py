#!/usr/bin/env python3
"""Draws the phone's 16x16 texture: both/smartphone/assets/smartphone/textures/item/smartphone.png.

Written by hand, without libraries. Run it again after changing the drawing.
The model (assets/smartphone/models/item/smartphone.json) reads:
front 0-6 x 0-12, back 6-12 x 0-12, sides 12-14, top 0-6 x 12, bottom 0-6 x 13.
"""
import struct
import zlib
from pathlib import Path

# One letter per pixel, see COLOURS. "." is transparent.
DRAWING = """
kkkkkkkkkkkkee..
khsskkbbbbccee..
kssssklbbbbbee..
kssttkbbbbbbee..
kstttkbbbbbbee..
ktttukbbbbbbee..
ktuuukbbbbbbee..
kuuuvkbbbbbbee..
kuuvvkbbbmbbee..
kuvvvkbbbbbbee..
kvvvvkbbbbbbee..
kkkkkkbbbbbbee..
eeeeee..........
eeeeee..........
................
................
"""

COLOURS = {
    ".": (0, 0, 0, 0),
    "k": (14, 14, 17, 255),     # bezel
    "h": (70, 72, 80, 255),     # front camera
    "s": (44, 64, 140, 255),    # screen, top to bottom
    "t": (92, 84, 150, 255),
    "u": (166, 108, 134, 255),
    "v": (230, 140, 108, 255),
    "b": (46, 48, 56, 255),     # back
    "l": (22, 22, 26, 255),     # lens
    "c": (60, 62, 72, 255),     # lens ring
    "m": (110, 114, 126, 255),  # logo
    "e": (88, 92, 102, 255),    # edges
}


def png(rows):
    height, width = len(rows), len(rows[0])
    raw = b"".join(b"\0" + b"".join(bytes(COLOURS[c]) for c in row) for row in rows)

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


rows = DRAWING.strip().splitlines()
assert len(rows) == 16 and all(len(r) == 16 for r in rows)
out = Path(__file__).parent.parent / "both/smartphone/assets/smartphone/textures/item/smartphone.png"
out.write_bytes(png(rows))
print(out)
