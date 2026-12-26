#!/usr/bin/env python3
"""Draws the beto mod's textures, 16 by 16 each:

    both/beto/assets/beto/textures/block/mixer_drum.png    the mixer's drum, orange with darker bands
    both/beto/assets/beto/textures/block/mixer_mouth.png   its mouth seen from above, Jacqueline inside
    both/beto/assets/beto/textures/block/mixer_metal.png   its stand, grey steel
    both/beto/assets/beto/textures/block/mixer_tyre.png    its wheels
    both/beto/assets/beto/textures/item/ecocup.png         the ecocup, light grey (tinted by its dye)
    both/beto/assets/beto/textures/item/ecocup_rim.png     its rim and inside, never tinted
    both/beto/assets/beto/textures/item/jacqueline.png     the Jacqueline in it, and a straw

The mixer's model (`models/block/concrete_mixer.json`) lets the game work out each face's
corner of the texture from where the face is; the mouth is the top of the neck, from 6 to 10
on both axes, so only that square of `mixer_mouth.png` shows.

Written by hand, without libraries. Run it again after changing the drawing.
"""
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEXTURES = ROOT / "both/beto/assets/beto/textures"

CLEAR = (0, 0, 0, 0)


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


def blank():
    return [[CLEAR for _ in range(16)] for _ in range(16)]


def filled(colour):
    return [[colour for _ in range(16)] for _ in range(16)]


def save(path, pixels):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(png(16, 16, pixels))


def shade(colour, factor):
    r, g, b, a = colour
    return (min(255, int(r * factor)), min(255, int(g * factor)), min(255, int(b * factor)), a)


def noise(x, y):
    """A fixed speckle, -1 to 1, so the steel and the paint aren't flat."""
    n = (x * 73856093) ^ (y * 19349663)
    return ((n >> 3) % 7 - 3) / 3


ORANGE = (238, 118, 22, 255)
STEEL = (128, 132, 138, 255)
RUBBER = (38, 38, 42, 255)
# Jacqueline: white wine and grenadine, a deep pink.
JACQUELINE = (226, 58, 104, 255)


def drum():
    pixels = filled(ORANGE)
    for y in range(16):
        for x in range(16):
            colour = shade(ORANGE, 1 + 0.04 * noise(x, y))
            # Two bands winding round the drum, as the blades inside show on a real one.
            if (x + y) % 8 in (0, 1):
                colour = shade(colour, 0.78)
            pixels[y][x] = colour
    # A worn edge at the top and bottom.
    for x in range(16):
        pixels[0][x] = shade(pixels[0][x], 0.85)
        pixels[15][x] = shade(pixels[15][x], 0.7)
    return pixels


def mouth():
    pixels = drum()
    rim = shade(ORANGE, 0.55)
    for y in range(6, 10):
        for x in range(6, 10):
            edge = x in (6, 9) or y in (6, 9)
            pixels[y][x] = rim if edge else shade(JACQUELINE, 1 + 0.06 * noise(x, y))
    return pixels


def metal():
    pixels = filled(STEEL)
    for y in range(16):
        for x in range(16):
            pixels[y][x] = shade(STEEL, 1 + 0.06 * noise(x, y))
    for i in range(16):
        pixels[i][0] = shade(STEEL, 1.2)
        pixels[i][15] = shade(STEEL, 0.75)
    return pixels


def tyre():
    pixels = filled(RUBBER)
    for y in range(16):
        for x in range(16):
            if (x + 2 * y) % 5 == 0:
                pixels[y][x] = shade(RUBBER, 1.6)
    return pixels


# The ecocup: a tumbler a little wider at the top, rows 2 to 14.
TOP, BOTTOM = 2, 14


def cup_span(y):
    """The columns the cup covers at row `y`, outline included."""
    narrow = (y - TOP) * 2 // (BOTTOM - TOP + 1)  # 0 at the top, 1 at the bottom
    return 3 + narrow, 12 - narrow


def ecocup():
    """The body, light grey so a dye tints it well; its outline darker."""
    pixels = blank()
    body = (232, 232, 232, 255)
    line = (150, 150, 150, 255)
    for y in range(TOP + 2, BOTTOM + 1):
        left, right = cup_span(y)
        for x in range(left, right + 1):
            if x in (left, right) or y == BOTTOM:
                pixels[y][x] = line
            elif x == left + 1:
                pixels[y][x] = (255, 255, 255, 255)  # light on the plastic
            elif x == right - 1:
                pixels[y][x] = shade(body, 0.86)
            else:
                pixels[y][x] = body
    # The ridges that make it an ecocup, and its logo.
    for x in range(cup_span(6)[0] + 1, cup_span(6)[1]):
        pixels[6][x] = shade(body, 0.9)
    for x in range(cup_span(12)[0] + 1, cup_span(12)[1]):
        pixels[12][x] = shade(body, 0.9)
    for y, x in ((8, 7), (8, 8), (9, 7), (9, 9), (10, 8)):
        pixels[y][x] = shade(body, 0.8)
    return pixels


def rim(inside):
    """The rim seen a little from above, and what is inside: never tinted."""
    pixels = blank()
    edge = (205, 205, 210, 255)
    left, right = cup_span(TOP)
    for x in range(left, right + 1):
        pixels[TOP][x] = edge
        pixels[TOP + 1][x] = edge if x in (left, right) else inside
    return pixels


def jacqueline():
    pixels = rim(shade(JACQUELINE, 1.0))
    # Foam at the brim, lighter.
    pixels[TOP + 1][6] = shade(JACQUELINE, 1.3)
    pixels[TOP + 1][9] = shade(JACQUELINE, 1.25)
    # A straw, red and white, leaning out on the right.
    for i, (x, y) in enumerate(((10, 3), (11, 2), (12, 1), (13, 0))):
        pixels[y][x] = (230, 40, 40, 255) if i % 2 == 0 else (250, 250, 250, 255)
    return pixels


if __name__ == "__main__":
    save(TEXTURES / "block/mixer_drum.png", drum())
    save(TEXTURES / "block/mixer_mouth.png", mouth())
    save(TEXTURES / "block/mixer_metal.png", metal())
    save(TEXTURES / "block/mixer_tyre.png", tyre())
    save(TEXTURES / "item/ecocup.png", ecocup())
    save(TEXTURES / "item/ecocup_rim.png", rim((120, 120, 125, 255)))
    save(TEXTURES / "item/jacqueline.png", jacqueline())
    print("beto textures written")
