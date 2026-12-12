#!/usr/bin/env python3
"""Draws the phone's 32x32 texture: both/smartphone/assets/smartphone/textures/item/smartphone.png.

Written by hand, without libraries. Run it again after changing the drawing.
The model (assets/smartphone/models/item/smartphone.json) counts in units of 2 pixels:

    front   0-12 x 0-26    the bezel, the screen (1-11 x 2-24) and the home button
    back   12-24 x 0-26    the lenses at 13-17 x 2-6, under the camera bump
    sides  24-26, 26-28    right and left edges
    top     0-12 x 26-28   bottom 12-24 x 26-28
    28-32 x 0-4            plain colours: buttons, the bump's sides, the glass's edges
"""
import struct
import zlib
from pathlib import Path

SIZE = 32
CLEAR = (0, 0, 0, 0)
BEZEL = (14, 14, 17, 255)
SPEAKER = (58, 60, 68, 255)
CAMERA = (40, 44, 60, 255)
BACK = (44, 46, 54, 255)
BACK_LIGHT = (54, 56, 66, 255)
EDGE = (96, 100, 112, 255)
EDGE_LIGHT = (128, 132, 146, 255)
BUTTON = (150, 154, 166, 255)
LENS = (12, 12, 16, 255)
LENS_RING = (82, 86, 98, 255)
LENS_SHINE = (120, 150, 210, 255)
FLASH = (250, 236, 180, 255)
LOGO = (120, 124, 136, 255)
WHITE = (240, 240, 246, 255)
HOME = (110, 114, 126, 255)

pixels = [[CLEAR] * SIZE for _ in range(SIZE)]


def put(x, y, colour):
    pixels[y][x] = colour


def box(x0, y0, x1, y1, colour):
    for y in range(y0, y1):
        for x in range(x0, x1):
            put(x, y, colour)


def mix(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3)) + (255,)


# Front: the bezel, then the screen, blue at the top to pink at the bottom,
# as the phone's own screen.
box(0, 0, 12, 26, BEZEL)
box(4, 1, 8, 2, SPEAKER)
put(9, 1, CAMERA)
top, bottom = (35, 62, 138), (192, 110, 126)
for y in range(2, 24):
    colour = mix(top, bottom, (y - 2) / 21)
    box(1, y, 11, y + 1, colour)
box(1, 2, 11, 3, (20, 30, 70, 255))  # status bar
for x in (2, 3, 5, 6):  # the time
    put(x, 5, WHITE)
put(4, 5, (200, 200, 210, 255))
apps = [(245, 124, 0), (30, 136, 229), (142, 36, 170), (67, 160, 71), (0, 137, 123), (229, 57, 53)]
for i, colour in enumerate(apps):
    x, y = 2 + (i % 3) * 3, 15 + (i // 3) * 4
    box(x, y, x + 2, y + 2, colour + (255,))
# A glint across the glass.
for i in range(5):
    put(7 + i // 2, 3 + i, mix(pixels[3 + i][7 + i // 2], (255, 255, 255), 0.35))
box(5, 24, 7, 25, HOME)

# Back: matte, a lighter band, the lenses and the flash, a logo.
box(12, 0, 24, 26, BACK)
box(12, 0, 24, 1, BACK_LIGHT)
box(13, 2, 17, 6, LENS_RING)
for x, y in ((13, 2), (15, 4)):
    put(x, y, LENS)
    put(x + 1, y, LENS)
    put(x, y + 1, LENS)
    put(x + 1, y + 1, LENS_SHINE)
put(15, 2, FLASH)
put(13, 4, (60, 64, 76, 255))
box(17, 12, 19, 14, LOGO)

# Edges, lit along their middle; top and bottom.
for x0 in (24, 26):
    box(x0, 0, x0 + 2, 26, EDGE)
    box(x0, 2, x0 + 1, 24, EDGE_LIGHT)
box(0, 26, 24, 28, EDGE)
box(4, 26, 8, 27, BEZEL)  # the charging port, at the bottom

# Plain colours.
box(28, 0, 30, 2, BUTTON)
box(30, 0, 32, 2, LENS_RING)
box(28, 2, 30, 4, BEZEL)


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


out = Path(__file__).parent.parent / "both/smartphone/assets/smartphone/textures/item/smartphone.png"
out.write_bytes(png(pixels))
print(out)
