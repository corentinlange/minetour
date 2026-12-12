#!/usr/bin/env python3
"""Draws the four police officers' 64x64 skins:
both/police/assets/police/textures/entity/officer_{1..4}.png.

Written by hand, without libraries. Run it again after changing the drawing.
The layout is a player skin's (64x64, wide arms): every box of the model has its
six faces side by side from its corner on the texture, as `cube` places them.
The outer layer is transparent but for the cap and, for two of them, a vest.
"""
import struct
import zlib
from pathlib import Path

SIZE = 64
CLEAR = (0, 0, 0, 0)

NAVY = (27, 39, 74, 255)
NAVY_LIGHT = (40, 56, 100, 255)
NAVY_DARK = (17, 24, 46, 255)
TROUSERS = (20, 26, 44, 255)
VEST = (14, 18, 30, 255)
BLACK = (16, 16, 18, 255)
BOOT = (24, 22, 22, 255)
SILVER = (196, 202, 212, 255)
GOLD = (222, 184, 74, 255)
WHITE = (236, 238, 242, 255)
SKY = (120, 160, 214, 255)
RADIO = (44, 44, 48, 255)
EYE_WHITE = (240, 240, 240, 255)


def box_faces(u, v, w, h, d):
    """The faces of a box of w x h x d texels whose texture starts at (u, v),
    as (x, y, width, height): top, bottom, right, front, left, back."""
    return {
        "top": (u + d, v, w, d),
        "bottom": (u + d + w, v, w, d),
        "right": (u, v + d, d, h),
        "front": (u + d, v + d, w, h),
        "left": (u + d + w, v + d, d, h),
        "back": (u + d + w + d, v + d, w, h),
    }


# The model's boxes: base layer, then outer layer.
HEAD, HAT = box_faces(0, 0, 8, 8, 8), box_faces(32, 0, 8, 8, 8)
BODY, JACKET = box_faces(16, 16, 8, 12, 4), box_faces(16, 32, 8, 12, 4)
RIGHT_ARM, LEFT_ARM = box_faces(40, 16, 4, 12, 4), box_faces(32, 48, 4, 12, 4)
RIGHT_LEG, LEFT_LEG = box_faces(0, 16, 4, 12, 4), box_faces(16, 48, 4, 12, 4)
SIDES = ("right", "front", "left", "back")


def shade(colour, by):
    return tuple(max(0, min(255, c + by)) for c in colour[:3]) + (255,)


# Who they are: skin, hair, eyes, a hair style, and whether they wear a vest.
OFFICERS = [
    {"skin": (226, 184, 152), "hair": (92, 62, 38), "eyes": (70, 110, 160), "style": "short", "vest": False},
    {"skin": (186, 132, 96), "hair": (34, 24, 20), "eyes": (82, 56, 36), "style": "bun", "vest": True},
    {"skin": (112, 74, 52), "hair": (24, 20, 18), "eyes": (50, 34, 24), "style": "beard", "vest": False},
    {"skin": (238, 200, 176), "hair": (178, 82, 40), "eyes": (64, 120, 80), "style": "ponytail", "vest": True},
]


def draw(officer):
    pixels = [[CLEAR] * SIZE for _ in range(SIZE)]

    def put(x, y, colour):
        pixels[y][x] = colour

    def fill(face, colour, rows=None):
        x0, y0, w, h = face
        for y in range(y0, y0 + h) if rows is None else (y0 + r for r in rows):
            for x in range(x0, x0 + w):
                put(x, y, colour)

    skin = officer["skin"] + (255,)
    hair = officer["hair"] + (255,)
    skin_dark = shade(skin, -24)

    # Head: skin all round, hair on top and the back, sides at the top.
    for name in ("top", "bottom", *SIDES):
        fill(HEAD[name], skin)
    fill(HEAD["top"], hair)
    fill(HEAD["back"], hair, range(0, 6))
    for name in ("right", "left"):
        fill(HEAD[name], hair, range(0, 3))
        x, y, w, _ = HEAD[name]
        put(x + (w - 2 if name == "right" else 1), y + 4, skin_dark)  # the ear
    style = officer["style"]
    if style in ("bun", "ponytail"):
        fill(HEAD["back"], hair, range(6, 8))
        for name in ("right", "left"):
            fill(HEAD[name], hair, range(3, 6))
    x, y, _, _ = HEAD["front"]
    for i in range(8):
        put(x + i, y + 1, hair)  # the fringe under the cap
    for i in (1, 2, 5, 6):
        put(x + i, y + 3, shade(hair, -10))  # eyebrows
    for ex in (1, 5):
        put(x + ex, y + 4, EYE_WHITE)
        put(x + ex + 1, y + 4, officer["eyes"] + (255,))
    put(x + 3, y + 5, skin_dark)
    put(x + 4, y + 5, skin_dark)  # the nose's shadow
    mouth = (150, 70, 70, 255) if style in ("bun", "ponytail") else shade(skin, -50)
    for i in (3, 4):
        put(x + i, y + 6, mouth)
    if style == "beard":
        beard = shade(hair, 12)
        for i in range(8):
            put(x + i, y + 7, beard)
        for i in (0, 1, 2, 5, 6, 7):
            put(x + i, y + 6, beard)
        for name in ("right", "left"):
            fill(HEAD[name], beard, range(5, 8))
        fill(HEAD["bottom"], beard)

    # The cap, on the outer layer: navy crown, a silver band, a black peak.
    for name in ("top", *SIDES):
        fill(HAT[name], NAVY if name != "top" else NAVY_LIGHT, None if name == "top" else range(0, 3))
    for name in SIDES:
        fill(HAT[name], SILVER, [2])
    fill(HAT["front"], BLACK, [3])
    x, y, _, _ = HAT["front"]
    put(x + 3, y + 1, GOLD)
    put(x + 4, y + 1, GOLD)  # the cap badge
    if style == "ponytail":
        x, y, w, _ = HAT["back"]
        for i in range(3, 5):
            for row in range(3, 8):
                put(x + i, y + row, hair)  # hair out under the cap

    # Body: a navy shirt, collar, badge, belt.
    for name in ("top", "bottom", *SIDES):
        fill(BODY[name], NAVY)
    fill(BODY["top"], skin, [1, 2])
    x, y, w, h = BODY["front"]
    for i in (3, 4):
        put(x + i, y, skin)  # the open collar
    put(x + 2, y, NAVY_LIGHT)
    put(x + 5, y, NAVY_LIGHT)
    for row in range(1, 10):
        put(x + 3 + row % 2, y + row, NAVY_DARK)  # buttons down the front
    put(x + 5, y + 2, GOLD)
    put(x + 6, y + 2, GOLD)
    put(x + 5, y + 3, shade(GOLD, -40))
    put(x + 6, y + 3, shade(GOLD, -40))  # the badge, over the heart
    put(x + 1, y + 2, NAVY_LIGHT)
    put(x + 2, y + 2, NAVY_LIGHT)  # a pocket
    for name in SIDES:
        fill(BODY[name], BLACK, [10])
    put(x + 3, y + 10, SILVER)
    put(x + 4, y + 10, SILVER)  # the buckle
    fill(BODY["front"], TROUSERS, [11])
    fill(BODY["back"], TROUSERS, [11])
    for name in ("right", "left"):
        fill(BODY[name], TROUSERS, [11])

    # Arms: long sleeves, a sky-blue patch on the shoulder, the hands.
    for arm in (RIGHT_ARM, LEFT_ARM):
        for name in ("top", *SIDES):
            fill(arm[name], NAVY)
        fill(arm["bottom"], skin)
        for name in SIDES:
            fill(arm[name], skin, [10, 11])
            fill(arm[name], NAVY_DARK, [9])
        outside = arm["right"] if arm is RIGHT_ARM else arm["left"]
        x, y, _, _ = outside
        for i in (1, 2):
            put(x + i, y + 1, SKY)
            put(x + i, y + 2, SKY)
    x, y, _, _ = LEFT_ARM["front"]
    put(x + 1, y, RADIO)
    put(x + 2, y, RADIO)  # the radio on the left shoulder
    put(x + 1, y + 1, RADIO)

    # Legs: trousers with a thin stripe, boots.
    for leg in (RIGHT_LEG, LEFT_LEG):
        for name in ("top", *SIDES):
            fill(leg[name], TROUSERS)
        fill(leg["bottom"], BOOT)
        for name in SIDES:
            fill(leg[name], BOOT, range(9, 12))
            fill(leg[name], shade(BOOT, 20), [9])
        outside = leg["right"] if leg is RIGHT_LEG else leg["left"]
        x, y, w, _ = outside
        for row in range(0, 9):
            put(x + w // 2, y + row, SKY)
        if leg is RIGHT_LEG:
            put(x + 1, y + 1, BLACK)
            put(x + 1, y + 2, BLACK)  # the holster
            put(x + 2, y + 2, BLACK)

    # A dark vest on the outer layer, a white band on its back.
    if officer["vest"]:
        for name in SIDES:
            fill(JACKET[name], VEST, range(0, 9))
        fill(JACKET["top"], VEST, [0, 3])
        fill(JACKET["back"], WHITE, [3, 4])
        x, y, _, _ = JACKET["front"]
        for i in (2, 5):
            put(x + i, y + 4, shade(VEST, 30))  # pouches
            put(x + i, y + 5, shade(VEST, 30))
        put(x + 5, y + 2, GOLD)
        put(x + 6, y + 2, GOLD)
    return pixels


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


out = Path(__file__).parent.parent / "both/police/assets/police/textures/entity"
for n, officer in enumerate(OFFICERS, 1):
    path = out / f"officer_{n}.png"
    path.write_bytes(png(draw(officer)))
    print(path)
