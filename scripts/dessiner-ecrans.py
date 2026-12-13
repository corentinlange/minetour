#!/usr/bin/env python3
"""Draws the screen block's 16x16 textures in both/screens/assets/screens/textures/block/:

    screen_front.png   the front: a dark glass in a frame, what a screen shows
                       before its block entity draws on it (and from afar)
    screen_side.png    the sides and back: brushed grey metal
    white.png          plain white, tinted for each rectangle drawn on a screen

Written by hand, without libraries. Run it again after changing the drawing.
"""
import struct
import zlib
from pathlib import Path

SIZE = 16
FRAME = (11, 13, 18, 255)
GLASS = (16, 24, 40, 255)
GLASS_SHINE = (26, 36, 56, 255)
METAL = (92, 96, 106, 255)
METAL_LIGHT = (108, 112, 122, 255)
METAL_DARK = (74, 78, 88, 255)
WHITE = (255, 255, 255, 255)


def blank(colour):
    return [[colour] * SIZE for _ in range(SIZE)]


def box(pixels, x0, y0, x1, y1, colour):
    for y in range(y0, y1):
        for x in range(x0, x1):
            pixels[y][x] = colour


def png(rows):
    raw = b"".join(b"\0" + b"".join(bytes(p) for p in row) for row in rows)

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


# Front: the glass, a frame one pixel wide, a faint shine across a corner.
front = blank(FRAME)
box(front, 1, 1, 15, 15, GLASS)
for i in range(3, 8):
    front[i][14 - i] = GLASS_SHINE
    front[i + 1][14 - i] = GLASS_SHINE

# Sides: metal brushed in lines, darker at the edges.
side = blank(METAL)
for y in range(SIZE):
    if y % 3 == 1:
        box(side, 0, y, SIZE, y + 1, METAL_LIGHT)
box(side, 0, 0, SIZE, 1, METAL_DARK)
box(side, 0, 15, SIZE, 16, METAL_DARK)
box(side, 0, 0, 1, SIZE, METAL_DARK)
box(side, 15, 0, 16, SIZE, METAL_DARK)

out = Path(__file__).parent.parent / "both/screens/assets/screens/textures/block"
out.mkdir(parents=True, exist_ok=True)
for name, pixels in [("screen_front", front), ("screen_side", side), ("white", blank(WHITE))]:
    path = out / f"{name}.png"
    path.write_bytes(png(pixels))
    print(path)
