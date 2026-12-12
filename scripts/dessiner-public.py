#!/usr/bin/env python3
"""Draws the 64x64 skins of the instruments mod's audience, in
both/instruments/assets/instruments/textures/entity/listener_{1..6}.png:
six people in everyday clothes, no logos.

Written by hand, without libraries, the way scripts/dessiner-policiers.py
draws the police mod's people. Run it again after changing the drawing.
The layout is a player skin's (64x64, wide arms): every box of the model
has its six faces side by side from its corner on the texture. The outer
layer holds a cap, a hood or a skirt's hem.

    python3 scripts/dessiner-public.py [--apercu DIR]

--apercu also writes DIR/public.png, each skin's front, enlarged.
"""
import struct
import sys
import zlib
from pathlib import Path

SIZE = 64
CLEAR = (0, 0, 0, 0)
EYE_WHITE = (240, 240, 240, 255)


def box_faces(u, v, w, h, d):
    """The faces of a box of w x h x d texels whose texture starts at (u, v),
    as (x, y, width, height)."""
    return {
        "top": (u + d, v, w, d),
        "bottom": (u + d + w, v, w, d),
        "right": (u, v + d, d, h),
        "front": (u + d, v + d, w, h),
        "left": (u + d + w, v + d, d, h),
        "back": (u + d + w + d, v + d, w, h),
    }


HEAD, HAT = box_faces(0, 0, 8, 8, 8), box_faces(32, 0, 8, 8, 8)
BODY, JACKET = box_faces(16, 16, 8, 12, 4), box_faces(16, 32, 8, 12, 4)
RIGHT_ARM, LEFT_ARM = box_faces(40, 16, 4, 12, 4), box_faces(32, 48, 4, 12, 4)
RIGHT_LEG, LEFT_LEG = box_faces(0, 16, 4, 12, 4), box_faces(16, 48, 4, 12, 4)
RIGHT_SLEEVE, LEFT_SLEEVE = box_faces(40, 32, 4, 12, 4), box_faces(48, 48, 4, 12, 4)
RIGHT_TROUSER, LEFT_TROUSER = box_faces(0, 32, 4, 12, 4), box_faces(0, 48, 4, 12, 4)
SIDES = ("right", "front", "left", "back")
ALL = ("top", "bottom", *SIDES)


def shade(colour, by):
    return tuple(max(0, min(255, c + by)) for c in colour[:3]) + (255,)


def rgb(*c):
    return tuple(c) + (255,)


# Who they are, and what they wear: a top (with sleeves to `sleeve`
# texels: 12 long, 4 short), trousers or a skirt, shoes, and a hat or a hood.
PEOPLE = [
    {"skin": rgb(232, 190, 160), "hair": rgb(196, 150, 80), "eyes": rgb(70, 110, 160), "style": "long",
     "top": rgb(236, 120, 60), "sleeve": 4, "legs": rgb(60, 80, 130), "skirt": False, "shoes": rgb(240, 240, 240),
     "hat": None, "print": rgb(250, 220, 120)},
    {"skin": rgb(150, 100, 70), "hair": rgb(30, 22, 18), "eyes": rgb(60, 40, 26), "style": "short",
     "top": rgb(70, 140, 90), "sleeve": 12, "legs": rgb(48, 48, 56), "skirt": False, "shoes": rgb(90, 60, 40),
     "hat": rgb(200, 60, 50), "print": None},
    {"skin": rgb(238, 200, 176), "hair": rgb(178, 82, 40), "eyes": rgb(64, 120, 80), "style": "bun",
     "top": rgb(240, 236, 226), "sleeve": 4, "legs": rgb(170, 60, 110), "skirt": True, "shoes": rgb(40, 40, 46),
     "hat": None, "print": rgb(170, 60, 110)},
    {"skin": rgb(96, 64, 46), "hair": rgb(20, 16, 14), "eyes": rgb(46, 30, 20), "style": "beard",
     "top": rgb(110, 116, 128), "sleeve": 12, "legs": rgb(52, 58, 72), "skirt": False, "shoes": rgb(230, 230, 230),
     "hat": "hood", "print": None},
    {"skin": rgb(214, 168, 130), "hair": rgb(92, 62, 38), "eyes": rgb(80, 70, 50), "style": "short",
     "top": rgb(250, 210, 70), "sleeve": 4, "legs": rgb(150, 120, 80), "skirt": False, "shoes": rgb(120, 70, 40),
     "hat": rgb(60, 90, 160), "print": None},
    {"skin": rgb(186, 132, 96), "hair": rgb(60, 40, 28), "eyes": rgb(82, 56, 36), "style": "long",
     "top": rgb(120, 90, 170), "sleeve": 12, "legs": rgb(36, 40, 60), "skirt": False, "shoes": rgb(200, 60, 60),
     "hat": None, "print": rgb(240, 240, 250)},
]


def draw(p):
    pixels = [[CLEAR] * SIZE for _ in range(SIZE)]

    def put(x, y, colour):
        pixels[y][x] = colour

    def fill(face, colour, rows=None):
        x0, y0, w, h = face
        for y in range(y0, y0 + h) if rows is None else (y0 + r for r in rows):
            for x in range(x0, x0 + w):
                put(x, y, colour)

    skin, hair = p["skin"], p["hair"]
    skin_dark = shade(skin, -24)

    # The head: hair on top, at the back and the sides; a face.
    for name in ALL:
        fill(HEAD[name], skin)
    fill(HEAD["top"], hair)
    fill(HEAD["back"], hair, range(0, 6))
    for name in ("right", "left"):
        fill(HEAD[name], hair, range(0, 3))
        x, y, w, _ = HEAD[name]
        put(x + (w - 2 if name == "right" else 1), y + 4, skin_dark)
    style = p["style"]
    if style in ("long", "bun"):
        fill(HEAD["back"], hair)
        for name in ("right", "left"):
            fill(HEAD[name], hair, range(0, 7 if style == "long" else 5))
    x, y, _, _ = HEAD["front"]
    for i in range(8):
        put(x + i, y, hair)
        put(x + i, y + 1, hair if i not in (3, 4) or style != "long" else skin)
    if style == "long":
        for row in range(2, 7):
            put(x, y + row, hair)
            put(x + 7, y + row, hair)
    for i in (1, 2, 5, 6):
        put(x + i, y + 3, shade(hair, -10))
    for ex in (1, 5):
        put(x + ex, y + 4, EYE_WHITE)
        put(x + ex + 1, y + 4, p["eyes"])
    put(x + 3, y + 5, skin_dark)
    put(x + 4, y + 5, skin_dark)
    for i in (3, 4):
        put(x + i, y + 6, shade(skin, -50))
    if style == "beard":
        beard = shade(hair, 12)
        for i in range(8):
            put(x + i, y + 7, beard)
        for i in (0, 1, 2, 5, 6, 7):
            put(x + i, y + 6, beard)
        for name in ("right", "left"):
            fill(HEAD[name], beard, range(5, 8))
        fill(HEAD["bottom"], beard)
    if style == "bun":
        x, y, w, _ = HAT["back"]
        for i in (3, 4):
            for row in (1, 2):
                put(x + i, y + row, hair)  # the bun, on the outer layer
        x, y, w, _ = HAT["top"]
        for i in (3, 4):
            for row in (5, 6):
                put(x + i, y + row, hair)

    # A cap of `hat`'s colour, or a hood of the top's.
    hat = p["hat"]
    if hat == "hood":
        hood = shade(p["top"], -12)
        for name in ("top", "right", "left", "back"):
            fill(HAT[name], hood)
        fill(HAT["front"], hood, [0])
        for name in ("right", "left"):
            x, y, w, h = HAT[name]
            for row in range(1, 8):
                put(x + (0 if name == "left" else w - 1), y + row, CLEAR)
    elif hat:
        for name in ("top", *SIDES):
            fill(HAT[name], hat if name != "top" else shade(hat, 16), None if name == "top" else range(0, 3))
        fill(HAT["front"], shade(hat, -30), [3])  # the peak

    # The top: the body and its sleeves, the hands.
    top = p["top"]
    for name in ALL:
        fill(BODY[name], top)
    fill(BODY["top"], skin, [1, 2])
    x, y, w, h = BODY["front"]
    for i in (3, 4):
        put(x + i, y, skin)  # the neck
    if p["print"]:
        # Two stripes round the chest.
        for name in SIDES:
            fill(BODY[name], p["print"], [3, 5])
    for name in SIDES:
        fill(BODY[name], shade(top, -20), [10 if p["skirt"] else 11])
    if hat == "hood":
        x, y, w, h = BODY["front"]
        for i in range(2, 6):
            put(x + i, y + 7, shade(top, -25))  # the pocket
            put(x + i, y + 8, shade(top, -25))
        put(x + 3, y + 1, (230, 230, 230, 255))
        put(x + 4, y + 1, (230, 230, 230, 255))  # the strings
    for arm in (RIGHT_ARM, LEFT_ARM):
        for name in ALL:
            fill(arm[name], skin)
        fill(arm["top"], top)
        for name in SIDES:
            fill(arm[name], top, range(0, p["sleeve"] if p["sleeve"] < 12 else 10))
            fill(arm[name], shade(top, -18), [p["sleeve"] - 1 if p["sleeve"] < 12 else 9])

    # Trousers or a skirt, and shoes.
    legs = p["legs"]
    for leg in (RIGHT_LEG, LEFT_LEG):
        for name in ALL:
            fill(leg[name], legs)
        if p["skirt"]:
            for name in SIDES:
                fill(leg[name], skin, range(5, 10))
        fill(leg["bottom"], p["shoes"])
        for name in SIDES:
            fill(leg[name], p["shoes"], range(10, 12))
        x, y, w, _ = leg["front"]
        put(x + 1, y + 10, shade(p["shoes"], 30))
    if p["skirt"]:
        # The skirt's hem stands off the legs, on the outer layer.
        for pants in (RIGHT_TROUSER, LEFT_TROUSER):
            for name in SIDES:
                fill(pants[name], legs, range(0, 5))
                fill(pants[name], shade(legs, -25), [4])
    for name in SIDES:
        fill(BODY[name], legs if p["skirt"] else shade(top, -20), [11])
    return pixels


def png(rows):
    height, width = len(rows), len(rows[0])
    raw = b"".join(b"\0" + b"".join(bytes(px) for px in row) for row in rows)

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def front(pixels):
    """A skin's front, as a 16x32 picture: head, body, arms, legs."""
    view = [[(139, 139, 139, 255)] * 16 for _ in range(32)]

    def paste(face, at, outer=None):
        x0, y0, w, h = face
        for y in range(h):
            for x in range(w):
                view[at[1] + y][at[0] + x] = pixels[y0 + y][x0 + x]
        if outer:
            x0, y0, _, _ = outer
            for y in range(h):
                for x in range(w):
                    px = pixels[y0 + y][x0 + x]
                    if px[3]:
                        view[at[1] + y][at[0] + x] = px

    paste(HEAD["front"], (4, 0), HAT["front"])
    paste(BODY["front"], (4, 8), JACKET["front"])
    paste(RIGHT_ARM["front"], (0, 8), RIGHT_SLEEVE["front"])
    paste(LEFT_ARM["front"], (12, 8), LEFT_SLEEVE["front"])
    paste(RIGHT_LEG["front"], (4, 20), RIGHT_TROUSER["front"])
    paste(LEFT_LEG["front"], (8, 20), LEFT_TROUSER["front"])
    return view


def main():
    out = Path(__file__).resolve().parent.parent / "both/instruments/assets/instruments/textures/entity"
    out.mkdir(parents=True, exist_ok=True)
    skins = [draw(p) for p in PEOPLE]
    for n, pixels in enumerate(skins, 1):
        (out / f"listener_{n}.png").write_bytes(png(pixels))
    if "--apercu" in sys.argv:
        scale = 8
        views = [front(s) for s in skins]
        sheet = [[(139, 139, 139, 255)] * (len(views) * 18 * scale) for _ in range(32 * scale)]
        for n, view in enumerate(views):
            for y in range(32 * scale):
                for x in range(16 * scale):
                    sheet[y][n * 18 * scale + x] = view[y // scale][x // scale]
        where = Path(sys.argv[sys.argv.index("--apercu") + 1])
        where.mkdir(parents=True, exist_ok=True)
        (where / "public.png").write_bytes(png(sheet))


if __name__ == "__main__":
    main()
