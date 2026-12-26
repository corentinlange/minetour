#!/usr/bin/env python3
"""Draws the police mod's 64x64 skins, in
both/police/assets/police/textures/entity/: the four officers
(officer_{1..4}.png), the delivery courier (courier.png), the four musicians
of the brass band (musician_{1..4}.png), the happening's six musicians in red
(happening_{1..6}.png), and gear.png, what they carry: the baton, the
courier's bag, the trumpet, the drum and its stick, the shako.

Written by hand, without libraries. Run it again after changing the drawing.
The layout is a player skin's (64x64, wide arms): every box of the model has its
six faces side by side from its corner on the texture, as `cube` places them.
The outer layer is transparent but for the cap and, for two of them, a vest.
gear.png holds the boxes of the mod's `gear_model` the same way.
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
# gear.png: the boxes of the mod's `gear_model`, where it puts them.
BAG = box_faces(0, 0, 10, 10, 7)
DRUM = box_faces(0, 17, 8, 6, 5)
TUBE = box_faces(34, 0, 1, 6, 1)
BELL = box_faces(38, 0, 3, 2, 3)
STICK = box_faces(50, 0, 1, 7, 1)
BATON = box_faces(54, 0, 1, 10, 1)  # along its length, its grip end at the top
SHAKO = box_faces(0, 32, 9, 7, 9)
PLUME = box_faces(40, 32, 2, 4, 2)
BATON_DARK, BATON_GRIP = (28, 28, 32, 255), (48, 46, 50, 255)
GREEN = (52, 168, 72, 255)
GREEN_DARK = (34, 118, 50, 255)
RED = (176, 32, 40, 255)
BRASS = (214, 170, 60, 255)
JEANS = (52, 58, 72, 255)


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


def paint(pixels, face, colour, rows=None):
    x0, y0, w, h = face
    for y in range(y0, y0 + h) if rows is None else (y0 + r for r in rows):
        for x in range(x0, x0 + w):
            pixels[y][x] = colour


def dress(pixels, top, bottom, cuffs, trousers, shoes, hands):
    """Clothes over an officer's drawing: the cap taken off, a jacket of
    `top` and `bottom` halves, sleeves ending in `cuffs`, trousers, shoes."""
    for name in ("top", *SIDES):
        paint(pixels, HAT[name], CLEAR)
    for name in ("top", "bottom", *SIDES):
        paint(pixels, BODY[name], top)
    for name in SIDES:
        paint(pixels, BODY[name], bottom, range(7, 11))
        paint(pixels, BODY[name], trousers, [11])
    for arm in (RIGHT_ARM, LEFT_ARM):
        for name in ("top", *SIDES):
            paint(pixels, arm[name], top)
        paint(pixels, arm["bottom"], hands)
        for name in SIDES:
            paint(pixels, arm[name], cuffs, [8, 9])
            paint(pixels, arm[name], hands, [10, 11])
    for leg in (RIGHT_LEG, LEFT_LEG):
        for name in ("top", *SIDES):
            paint(pixels, leg[name], trousers)
        paint(pixels, leg["bottom"], shoes)
        for name in SIDES:
            paint(pixels, leg[name], shoes, range(10, 12))


# The courier: a green and black jacket, a green cap, the straps of the bag
# on the chest. No brand, no logo.
COURIER = {"skin": (214, 168, 130), "hair": (60, 40, 28), "eyes": (60, 90, 60), "style": "short", "vest": False}


def draw_courier():
    pixels = draw(COURIER)
    skin = COURIER["skin"] + (255,)
    dress(pixels, GREEN, BLACK, BLACK, JEANS, WHITE, skin)
    x, y, _, _ = BODY["front"]
    for row in range(0, 11):
        pixels[y + row][x + 3] = shade(BLACK, 20)  # the zip
    for row in range(0, 8):
        pixels[y + row][x + 1] = BLACK
        pixels[y + row][x + 6] = BLACK  # the bag's straps
    paint(pixels, BODY["back"], BLACK, range(0, 9))
    for name in ("top", *SIDES):
        paint(pixels, HAT[name], GREEN, None if name == "top" else range(0, 3))
    paint(pixels, HAT["front"], GREEN_DARK, [3])  # the peak
    for leg in (RIGHT_LEG, LEFT_LEG):
        for name in SIDES:
            paint(pixels, leg[name], GREEN_DARK, [10])  # a stripe on the shoes
    return pixels


# The band: red or navy jackets with gold braid, white belts and gloves,
# trousers with a stripe. The shako is in gear.png; the hat layer holds its
# chin strap.
MUSICIANS = [
    {"skin": (232, 190, 160), "hair": (150, 100, 50), "eyes": (70, 110, 160), "style": "short", "vest": False, "jacket": RED},
    {"skin": (150, 100, 70), "hair": (30, 22, 18), "eyes": (60, 40, 26), "style": "bun", "vest": False, "jacket": NAVY},
    {"skin": (200, 150, 110), "hair": (90, 60, 40), "eyes": (80, 70, 50), "style": "beard", "vest": False, "jacket": RED},
    {"skin": (96, 64, 46), "hair": (20, 16, 14), "eyes": (46, 30, 20), "style": "ponytail", "vest": False, "jacket": NAVY},
]


def draw_musician(person):
    pixels = draw(person)
    jacket = person["jacket"]
    dress(pixels, jacket, jacket, GOLD, TROUSERS, BLACK, WHITE)
    x, y, _, _ = BODY["front"]
    for row in (2, 4, 6):
        for i in range(1, 7):
            pixels[y + row][x + i] = GOLD  # the braid across the chest
    for row in range(0, 10):
        pixels[y + row][x + (row * 7) // 9] = WHITE  # the cross-belt
    for name in SIDES:
        paint(pixels, BODY[name], WHITE, [9])  # the belt
    x, y, _, _ = BODY["front"]
    pixels[y + 9][x + 3] = BRASS
    pixels[y + 9][x + 4] = BRASS
    for arm in (RIGHT_ARM, LEFT_ARM):
        x, y, w, _ = arm["right"] if arm is RIGHT_ARM else arm["left"]
        for i in range(w):
            pixels[y][x + i] = GOLD  # the epaulettes
    for leg in (RIGHT_LEG, LEFT_LEG):
        x, y, w, _ = leg["right"] if leg is RIGHT_LEG else leg["left"]
        for row in range(0, 10):
            pixels[y + row][x + w // 2] = RED if jacket == NAVY else GOLD
    for name in ("right", "left"):
        x, y, w, _ = HAT[name]
        for row in range(4, 8):
            pixels[y + row][x + (w // 2)] = BLACK  # the chin strap
    return pixels


# The happening: bright red marching jackets with white braid across the
# chest and gold buttons, a white collar and cuffs, black trousers and shoes,
# a black peaked cap with a red band for some. Each their own face.
SCARLET = (204, 24, 36, 255)
SCARLET_DARK = (150, 14, 26, 255)
HAPPENING = [
    {"skin": (234, 192, 164), "hair": (60, 40, 26), "eyes": (70, 110, 160), "style": "short", "vest": False, "cap": True, "gloves": False},
    {"skin": (120, 80, 56), "hair": (22, 18, 16), "eyes": (52, 34, 24), "style": "bun", "vest": False, "cap": False, "gloves": True},
    {"skin": (222, 176, 140), "hair": (186, 140, 70), "eyes": (60, 100, 70), "style": "beard", "vest": False, "cap": True, "gloves": True},
    {"skin": (176, 124, 90), "hair": (40, 28, 22), "eyes": (70, 50, 30), "style": "ponytail", "vest": False, "cap": True, "gloves": False},
    {"skin": (92, 60, 42), "hair": (18, 14, 12), "eyes": (40, 26, 18), "style": "beard", "vest": False, "cap": False, "gloves": False},
    {"skin": (240, 206, 184), "hair": (150, 60, 34), "eyes": (80, 120, 150), "style": "ponytail", "vest": False, "cap": False, "gloves": True},
]


def draw_happening(person):
    pixels = draw(person)
    skin = person["skin"] + (255,)
    hands = WHITE if person["gloves"] else skin
    dress(pixels, SCARLET, SCARLET, WHITE, BLACK, BLACK, hands)
    x, y, w, _ = BODY["front"]
    for i in (2, 5):
        pixels[y][x + i] = WHITE  # the high collar
    for row in range(1, 10):
        pixels[y + row][x + 3] = SCARLET_DARK  # where the jacket closes
        pixels[y + row][x + 4] = SCARLET_DARK
    for row in (2, 4, 6, 8):
        for i in (1, 2, 5, 6):
            pixels[y + row][x + i] = WHITE  # the braid, side to side
        pixels[y + row][x + 3] = GOLD
        pixels[y + row][x + 4] = GOLD  # its buttons
    x, y, w, _ = BODY["back"]
    for i in range(w):
        pixels[y][x + i] = WHITE  # the collar, round the back
    for row in (3, 4):
        pixels[y + row][x + 3] = WHITE
        pixels[y + row][x + 4] = WHITE  # a knot of braid between the shoulders
    for name in SIDES:
        paint(pixels, BODY[name], SCARLET_DARK, [10])  # the jacket's hem
    for arm in (RIGHT_ARM, LEFT_ARM):
        paint(pixels, arm["top"], WHITE)
        x, y, w, _ = arm["right"] if arm is RIGHT_ARM else arm["left"]
        for i in range(w):
            pixels[y][x + i] = WHITE
            pixels[y + 1][x + i] = GOLD if i % 2 == 0 else WHITE  # the epaulette's fringe
        for name in SIDES:
            x, y, w, _ = arm[name]
            pixels[y + 7][x + 1] = GOLD  # a button on the cuff
    for leg in (RIGHT_LEG, LEFT_LEG):
        x, y, w, _ = leg["right"] if leg is RIGHT_LEG else leg["left"]
        for row in range(0, 10):
            pixels[y + row][x + w // 2] = SCARLET  # a red stripe down the side
    if person["cap"]:
        for name in ("top", *SIDES):
            paint(pixels, HAT[name], BLACK, None if name == "top" else range(0, 2))
        for name in SIDES:
            paint(pixels, HAT[name], SCARLET, [2])
        paint(pixels, HAT["front"], shade(BLACK, 14), [3])  # the peak
        x, y, _, _ = HAT["front"]
        pixels[y + 1][x + 3] = GOLD
        pixels[y + 1][x + 4] = GOLD  # a plain badge
    return pixels


def draw_gear():
    pixels = [[CLEAR] * SIZE for _ in range(SIZE)]

    def every(box, colour):
        for name in ("top", "bottom", *SIDES):
            paint(pixels, box[name], colour)

    def edges(face, colour):
        x0, y0, w, h = face
        for x in range(x0, x0 + w):
            pixels[y0][x] = colour
            pixels[y0 + h - 1][x] = colour
        for y in range(y0, y0 + h):
            pixels[y][x0] = colour
            pixels[y][x0 + w - 1] = colour

    # The courier's insulated bag: green, black edges, a reflective band.
    every(BAG, GREEN)
    for name in ("top", "bottom", *SIDES):
        edges(BAG[name], BLACK)
    for name in SIDES:
        paint(pixels, BAG[name], SILVER, [6])
    x, y, w, h = BAG["top"]
    for i in range(1, w - 1):
        pixels[y + 2][x + i] = GREEN_DARK  # the lid's seam

    # The drum: white shell, red hoops, a pale skin on top.
    every(DRUM, WHITE)
    for name in SIDES:
        paint(pixels, DRUM[name], RED, [0, 5])
        x, y, w, _ = DRUM[name]
        for i in range(0, w, 2):
            pixels[y + 2 + (i // 2) % 2][x + i] = GOLD  # the cords
    paint(pixels, DRUM["top"], (236, 226, 200, 255))

    every(TUBE, BRASS)
    every(BELL, shade(BRASS, 20))
    paint(pixels, BELL["bottom"], shade(BRASS, -60))  # the open bell
    every(STICK, (200, 170, 120, 255))
    paint(pixels, STICK["bottom"], WHITE)

    every(BATON, BATON_DARK)
    for name in SIDES:
        paint(pixels, BATON[name], BATON_GRIP, range(0, 4))
    paint(pixels, BATON["bottom"], shade(BATON_DARK, 25))

    # The shako: black, a gold band at the bottom, a badge in front.
    every(SHAKO, BLACK)
    for name in SIDES:
        paint(pixels, SHAKO[name], GOLD, [6])
    x, y, _, _ = SHAKO["front"]
    for row in (2, 3, 4):
        for i in (3, 4, 5):
            pixels[y + row][x + i] = GOLD
    every(PLUME, WHITE)
    paint(pixels, PLUME["top"], RED)
    for name in SIDES:
        paint(pixels, PLUME[name], RED, [0])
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
drawings = {f"officer_{n}": draw(officer) for n, officer in enumerate(OFFICERS, 1)}
drawings["courier"] = draw_courier()
for n, person in enumerate(MUSICIANS, 1):
    drawings[f"musician_{n}"] = draw_musician(person)
for n, person in enumerate(HAPPENING, 1):
    drawings[f"happening_{n}"] = draw_happening(person)
drawings["gear"] = draw_gear()
for name, pixels in drawings.items():
    path = out / f"{name}.png"
    path.write_bytes(png(pixels))
    print(path)
