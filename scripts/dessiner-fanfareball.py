#!/usr/bin/env python3
"""Draws the police mod's Fanfareball:

    both/police/assets/police/textures/entity/fanfareball.png   the ball thrown, 64 by 32
    both/police/assets/police/textures/item/fanfareball.png     its icon, 16 by 16

A brass ball girt with a red braid, a small trumpet bell standing out of one side.

The entity texture is the net of the model's four boxes (`src/ball_look.rs`), each laid out
as the game lays out a box: three crossed boxes, 8 long one way and 6 the others, at (0, 0),
(28, 0) and (0, 14), and the bell, 4 by 4 by 1, at (28, 14). Each side face has the braid
across its middle; the bell's front is a dark opening in a bright rim.

Written by hand, without libraries. Run it again after changing the drawing.
"""
import math
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEXTURES = ROOT / "both/police/assets/police/textures"

CLEAR = (0, 0, 0, 0)

# Brass, from its shine to its shadow.
SHINE = (255, 246, 196, 255)
LIGHT = (250, 214, 110, 255)
BRASS = (222, 170, 58, 255)
DARK = (170, 116, 32, 255)
SHADOW = (112, 72, 20, 255)
# The braid's red, its light and its shade.
RED_LIGHT = (232, 84, 74, 255)
RED = (190, 32, 38, 255)
RED_DARK = (124, 18, 24, 255)
# Inside the bell.
HOLLOW = (58, 34, 12, 255)
DEEP = (26, 14, 6, 255)

# The boxes: texture corner (u, v) and size (w along x, h along y, d along z).
BOXES = {
    "across": ((0, 0), (8, 6, 6)),
    "upright": ((28, 0), (6, 8, 6)),
    "lengthwise": ((0, 14), (6, 6, 8)),
    "bell": ((28, 14), (4, 4, 1)),
}


def png(width, height, pixels):
    raw = b"".join(
        b"\0" + b"".join(bytes(pixels[y][x]) for x in range(width)) for y in range(height)
    )

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def blank(width, height):
    return [[CLEAR for _ in range(width)] for _ in range(height)]


def save(path, pixels):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(png(len(pixels[0]), len(pixels), pixels))


def braid(x, row):
    """The braid's cord, two texels high, twisted: light and dark in turn."""
    if (x + row) % 2 == 0:
        return RED_LIGHT if row == 0 else RED
    return RED if row == 0 else RED_DARK


def cap(pixels, x0, y0, w, d):
    """A box's top or bottom: brass, brighter in the middle."""
    for y in range(d):
        for x in range(w):
            edge = min(x, y, w - 1 - x, d - 1 - y)
            pixels[y0 + y][x0 + x] = LIGHT if edge >= 2 else (BRASS if edge == 1 else DARK)


def side(pixels, x0, y0, w, h):
    """A box's side: brass shaded from top to bottom, the braid across its middle."""
    middle = h // 2 - 1
    for y in range(h):
        for x in range(w):
            if y in (middle, middle + 1):
                colour = braid(x0 + x, y - middle)
            elif y < middle - 1:
                colour = LIGHT
            elif y < middle:
                colour = BRASS
            elif y == h - 1:
                colour = SHADOW
            else:
                colour = DARK if y > middle + 2 else BRASS
            pixels[y0 + y][x0 + x] = colour


def box(pixels, name, front=None):
    """Paints a box's net; `front` paints its front face (-z, the north) instead."""
    (u, v), (w, h, d) = BOXES[name]
    cap(pixels, u + d, v, w, d)
    cap(pixels, u + d + w, v, w, d)
    faces = [(u, d), (u + d, w), (u + d + w, d), (u + 2 * d + w, w)]
    for n, (x0, width) in enumerate(faces):
        if n == 1 and front:
            front(pixels, x0, v + d, width, h)
        else:
            side(pixels, x0, v + d, width, h)


def flare(pixels, x0, y0, w, h):
    """Behind the bell: a bright ring of brass round it."""
    for y in range(h):
        for x in range(w):
            edge = min(x, y, w - 1 - x, h - 1 - y)
            pixels[y0 + y][x0 + x] = SHINE if edge == 0 else LIGHT


def opening(pixels, x0, y0, w, h):
    """The bell's mouth: a dark hollow in a bright rim."""
    for y in range(h):
        for x in range(w):
            edge = min(x, y, w - 1 - x, h - 1 - y)
            pixels[y0 + y][x0 + x] = SHINE if edge == 0 else DEEP


def bell_side(pixels, x0, y0, w, h):
    for y in range(h):
        for x in range(w):
            pixels[y0 + y][x0 + x] = LIGHT if y < h // 2 else BRASS


def entity():
    pixels = blank(64, 32)
    box(pixels, "across")
    box(pixels, "upright")
    box(pixels, "lengthwise", front=flare)
    (u, v), (w, h, d) = BOXES["bell"]
    for x0, width in [(u, d), (u + d + w, d), (u + 2 * d + w, w)]:
        bell_side(pixels, x0, v + d, width, h)
    cap(pixels, u + d, v, w, d)
    cap(pixels, u + d + w, v, w, d)
    opening(pixels, u + d, v + d, w, h)
    return pixels


def icon():
    """The ball as a disc lit from the top left, the braid across, the bell up on the right."""
    pixels = blank(16, 16)
    cx, cy, r = 7.5, 8.5, 6.6
    light = (-0.55, -0.65, 0.52)
    for y in range(16):
        for x in range(16):
            dx, dy = (x + 0.5 - cx) / r, (y + 0.5 - cy) / r
            d2 = dx * dx + dy * dy
            if d2 > 1.0:
                continue
            if math.sqrt(d2) > 1.0 - 1.1 / r:
                pixels[y][x] = SHADOW
                continue
            dz = math.sqrt(1.0 - d2)
            lit = dx * light[0] + dy * light[1] + dz * light[2]
            # The braid follows the ball's middle, bending with it.
            band = y + 0.5 - (cy + 0.6 * dz - 0.3)
            if -1.0 <= band < 1.0:
                pixels[y][x] = braid(x, 0 if band < 0 else 1)
                continue
            if lit > 0.95:
                colour = SHINE
            elif lit > 0.72:
                colour = LIGHT
            elif lit > 0.25:
                colour = BRASS
            elif lit > -0.1:
                colour = DARK
            else:
                colour = SHADOW
            pixels[y][x] = colour
    # The trumpet bell, up on the right: a dark hollow in a bright rim, outlined.
    bx, by = 10.0, 5.6
    for y in range(16):
        for x in range(16):
            d = math.hypot(x + 0.5 - bx, y + 0.5 - by)
            if d <= 0.8:
                pixels[y][x] = DEEP
            elif d <= 1.45:
                pixels[y][x] = HOLLOW
            elif d <= 2.2:
                pixels[y][x] = SHINE if y + 0.5 < by else LIGHT
            elif d <= 2.9 and pixels[y][x] != CLEAR:
                pixels[y][x] = DARK
    return pixels


def main():
    save(TEXTURES / "entity/fanfareball.png", entity())
    save(TEXTURES / "item/fanfareball.png", icon())


if __name__ == "__main__":
    main()
