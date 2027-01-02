#!/usr/bin/env python3
"""Draws what the police mod's officers throw:

    both/police/assets/police/textures/entity/missiles.png   the smoke canister and the stone, 32 by 32
    both/police/assets/police/textures/item/smoke.png        their icons, 16 by 16
    both/police/assets/police/textures/item/stone.png
    both/police/assets/police/textures/particle/fumes_*.png  three puffs of smoke, 16 by 16

The entity texture is the net of the boxes of `src/missile_look.rs`, each laid out as the game
lays out a box: the canister's two crossed boxes, 7 high, at (0, 0) and (10, 0), its cap at
(0, 12), the stone's two at (0, 20) and (14, 20).

Written by hand, without libraries. Run it again after changing the drawing.
"""
import math
import random
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEXTURES = ROOT / "both/police/assets/police/textures"

CLEAR = (0, 0, 0, 0)

# The canister's painted steel, from light to shadow, and its orange band.
STEEL = [(168, 174, 178, 255), (134, 140, 146, 255), (104, 110, 116, 255), (74, 78, 84, 255)]
ORANGE = [(250, 158, 60, 255), (232, 120, 32, 255), (190, 88, 20, 255)]
LETTERS = (40, 42, 46, 255)
HOLE = (30, 30, 32, 255)
# The stone's greys.
ROCK = [(150, 146, 140, 255), (128, 124, 119, 255), (106, 103, 99, 255), (86, 84, 81, 255)]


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


def blank(size):
    return [[CLEAR for _ in range(size)] for _ in range(size)]


def save(name, pixels):
    path = TEXTURES / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(png(len(pixels[0]), len(pixels), pixels))


def faces(u, v, w, h, d):
    """A box's six faces on its net: name, corner and size."""
    return [
        ("top", u + d, v, w, d),
        ("bottom", u + d + w, v, w, d),
        ("side", u, v + d, d, h),
        ("side", u + d, v + d, w, h),
        ("side", u + d + w, v + d, d, h),
        ("side", u + 2 * d + w, v + d, w, h),
    ]


def steel(x, y, w, h):
    """The canister's side: its rims, its band, a line of writing under it."""
    if y in (0, h - 1):
        return STEEL[3]
    if y in (1, 2):
        return ORANGE[0 if x == 0 else 1 if x < w - 1 else 2]
    if y == 4 and x == w // 2:
        return LETTERS
    return STEEL[0 if x == 0 else 1 if x < w - 1 else 2]


def rock(x, y):
    """Speckled, without a pattern one sees."""
    return ROCK[(x * 7 + y * 13 + x * y * 3 + (x * x + y) // 3) % 4]


def entity():
    pixels = blank(32)
    for u, size in [(0, (3, 7, 2)), (10, (2, 7, 3))]:
        for name, x0, y0, w, h in faces(u, 0, *size):
            for y in range(h):
                for x in range(w):
                    side = name == "side"
                    pixels[y0 + y][x0 + x] = steel(x, y, w, h) if side else STEEL[2]
    for name, x0, y0, w, h in faces(0, 12, 1, 2, 1):
        for y in range(h):
            for x in range(w):
                pixels[y0 + y][x0 + x] = HOLE if name == "top" else STEEL[3]
    for u, size in [(0, (4, 2, 3)), (14, (3, 3, 2))]:
        for name, x0, y0, w, h in faces(u, 20, *size):
            for y in range(h):
                for x in range(w):
                    dark = name == "bottom" or (name == "side" and y == h - 1)
                    pixels[y0 + y][x0 + x] = ROCK[3] if dark else rock(x0 + x, y0 + y)
    return pixels


def canister_icon():
    pixels = blank(16)
    for y in range(4, 15):
        for x in range(5, 11):
            shade = 0 if x == 6 else 1 if x < 9 else 2
            edge = x in (5, 10) or y in (4, 14)
            band = ORANGE[shade] if 6 <= y <= 8 else STEEL[shade]
            pixels[y][x] = STEEL[3] if edge else band
    for x in (7, 8):
        pixels[2][x] = HOLE
        pixels[3][x] = STEEL[2]
        pixels[11][x] = LETTERS
    return pixels


def stone_icon():
    rows = [(6, 10), (4, 11), (3, 12), (3, 13), (3, 13), (4, 13), (5, 12), (6, 10)]
    pixels = blank(16)
    for n, (left, right) in enumerate(rows):
        y = 4 + n
        for x in range(left, right):
            edge = x in (left, right - 1) or n in (0, len(rows) - 1)
            pixels[y][x] = ROCK[3] if edge and x + n > 7 else rock(x, y)
    return pixels


def puff(seed):
    """Round and lumpy, thinner at the edge, lit from above."""
    turn = random.Random(seed)
    lumps = [(8, 8, 5.2)]
    for k in range(6):
        way = math.tau * (k + turn.random()) / 6
        lumps.append((8 + 3.6 * math.cos(way), 8 + 3.6 * math.sin(way), turn.uniform(2.2, 3.6)))
    pixels = blank(16)
    for y in range(16):
        for x in range(16):
            deep = max(r - math.hypot(x + 0.5 - cx, y + 0.5 - cy) for cx, cy, r in lumps)
            if deep > 0:
                grey = 232 - 3 * y + turn.randrange(-5, 6)
                pixels[y][x] = (grey, grey, grey + 2, min(235, int(70 + 75 * deep)))
    return pixels


def main():
    save("entity/missiles.png", entity())
    save("item/smoke.png", canister_icon())
    save("item/stone.png", stone_icon())
    for n in range(3):
        save(f"particle/fumes_{n}.png", puff(n))


if __name__ == "__main__":
    main()
