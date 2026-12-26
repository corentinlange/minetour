#!/usr/bin/env python3
"""Draws the tents mod's textures, all 16 by 16:

    both/tents/assets/tents/textures/entity/fabric.png    the cloth, grey-white, tinted in game
    both/tents/assets/tents/textures/entity/band.png      the pale band, the cords and the pillows
    both/tents/assets/tents/textures/entity/pole.png      the poles' sleeves, the door's edging, the pegs
    both/tents/assets/tents/textures/entity/floor.png     the ground sheet
    both/tents/assets/tents/textures/entity/mat.png       the sleeping mats
    both/tents/assets/tents/textures/entity/lamp.png      the lamp
    both/tents/assets/tents/textures/item/bag.png         the folded tent's round bag, tinted in game
    both/tents/assets/tents/textures/item/bag_trim.png    its edge, zip and handle

Written by hand, without libraries. Run it again after changing the drawing.
"""
import random
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEXTURES = ROOT / "both/tents/assets/tents/textures"

SIZE = 16
CLEAR = (0, 0, 0, 0)


def png(pixels):
    raw = b"".join(b"\0" + b"".join(bytes(p) for p in row) for row in pixels)

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def save(name, pixel):
    path = TEXTURES / f"{name}.png"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(png([[pixel(x, y) for x in range(SIZE)] for y in range(SIZE)]))
    print(path.relative_to(ROOT))


def shade(rgb, by):
    return tuple(max(0, min(255, c + by)) for c in rgb) + (255,)


def grain(seed, spread):
    """The same speckle every run."""
    dice = random.Random(seed)
    return [[dice.choice(spread) for _ in range(SIZE)] for _ in range(SIZE)]


def fabric():
    speckle = grain(1, [0, 0, 0, -5, 4])

    def pixel(x, y):
        by = speckle[y][x]
        # A crease every half sprite, where two pieces of cloth meet.
        if x % 8 == 7:
            by -= 22
        if x % 8 == 0:
            by += 10
        # Ripstop: a faint grid.
        if y % 4 == 3:
            by -= 9
        return shade((236, 236, 236), by)

    save("entity/fabric", pixel)


def band():
    speckle = grain(2, [0, 0, -4, 3])

    def pixel(x, y):
        by = speckle[y][x]
        if x % 8 in (0, 7):
            by -= 26
        if y % 4 == 3:
            by -= 6
        return shade((224, 219, 203), by)

    save("entity/band", pixel)


def pole():
    speckle = grain(3, [0, 0, 5, -5])
    save("entity/pole", lambda x, y: shade((58, 62, 68), speckle[y][x] + (12 if y % 8 == 0 else 0)))


def floor():
    speckle = grain(4, [0, 0, 4, -4])
    save(
        "entity/floor",
        lambda x, y: shade((74, 80, 84), speckle[y][x] - (12 if (x + y) % 4 == 0 else 0)),
    )


def mat():
    speckle = grain(5, [0, 0, 3, -3])

    def pixel(x, y):
        by = speckle[y][x]
        # Ribs across, as on a foam mat.
        by += (8, 0, -14)[y % 3]
        if x in (0, 11):
            by -= 16
        return shade((86, 112, 158), by)

    save("entity/mat", pixel)


def lamp():
    # The box's faces take the first two by two or three texels.
    glow = [(255, 214, 120, 255), (255, 240, 184, 255)]
    save("entity/lamp", lambda x, y: glow[(x + y) % 2] if y else (96, 88, 74, 255))


def disc(x, y, radius):
    return (x - 7.5) ** 2 + (y - 7.5) ** 2 <= radius * radius


def bag():
    speckle = grain(6, [0, 0, -5, 4])

    def pixel(x, y):
        if not disc(x, y, 8.0):
            return CLEAR
        by = speckle[y][x]
        away = ((x - 7.5) ** 2 + (y - 7.5) ** 2) ** 0.5
        # The hoops coiled inside show through the cloth.
        if 5.2 <= away < 6.1 or 2.4 <= away < 3.2:
            by -= 24
        if x + y < 11 and away < 6.8:
            by += 10
        return shade((230, 230, 230), by)

    save("item/bag", pixel)


def bag_trim():
    dark, pale = (52, 56, 62, 255), (224, 219, 203, 255)

    def pixel(x, y):
        if disc(x, y, 8.0) and not disc(x, y, 7.1):
            return dark
        # The strap across, its buckle in the middle.
        if y in (7, 8) and disc(x, y, 7.1):
            if x in (7, 8):
                return (182, 186, 192, 255)
            return pale if y == 7 else (196, 190, 172, 255)
        return CLEAR

    save("item/bag_trim", pixel)


if __name__ == "__main__":
    for draw in (fabric, band, pole, floor, mat, lamp, bag, bag_trim):
        draw()
