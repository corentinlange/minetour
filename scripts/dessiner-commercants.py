#!/usr/bin/env python3
"""Draws the hub mod's shopkeepers, 64x64 player skins, in
both/hub/assets/hub/textures/entity/. Written by hand, without libraries: run
it again after changing the drawing.

`python3 scripts/dessiner-commercants.py --planche FILE.png` also writes them
side by side, seen from the front and from the back.
"""
import struct
import sys
import zlib
from pathlib import Path

SIZE = 64
CLEAR = (0, 0, 0, 0)


def hexa(code):
    return tuple(int(code[i:i + 2], 16) for i in (0, 2, 4)) + (255,)


def shade(colour, by):
    return tuple(max(0, min(255, c + by)) for c in colour[:3]) + (255,)


def box(u, v, w, h, d):
    """The faces of a box as (x, y, width, height) on the texture."""
    return {
        "top": (u + d, v, w, d), "bottom": (u + d + w, v, w, d),
        "right": (u, v + d, d, h), "front": (u + d, v + d, w, h),
        "left": (u + d + w, v + d, d, h), "back": (u + 2 * d + w, v + d, w, h),
    }


HEAD, HAT = box(0, 0, 8, 8, 8), box(32, 0, 8, 8, 8)
BODY, JACKET = box(16, 16, 8, 12, 4), box(16, 32, 8, 12, 4)
RIGHT_ARM, LEFT_ARM = box(40, 16, 4, 12, 4), box(32, 48, 4, 12, 4)
RIGHT_SLEEVE, LEFT_SLEEVE = box(40, 32, 4, 12, 4), box(48, 48, 4, 12, 4)
RIGHT_LEG, LEFT_LEG = box(0, 16, 4, 12, 4), box(16, 48, 4, 12, 4)
SIDES = ("right", "front", "left", "back")

BLACK, WHITE, GOLD = hexa("1c1b1f"), hexa("ecebe6"), hexa("dcb23c")
RED, WOOD, STEEL = hexa("b22a30"), hexa("6b4428"), hexa("9aa2ab")


class Skin:
    def __init__(self):
        self.pixels = [[CLEAR] * SIZE for _ in range(SIZE)]

    def fill(self, face, colour, rows=None, cols=None, grain=5):
        """Paints a face, lit from above, with a little weave."""
        x0, y0, w, h = face
        for r in range(h) if rows is None else rows:
            for c in range(w) if cols is None else cols:
                by = ((c * 7 + r * 13 + x0) % 3 - 1) * grain - (r * 8 // max(h, 1))
                self.pixels[y0 + r][x0 + c] = shade(colour, by) if grain else colour

    def dots(self, face, colour, *spots):
        for c, r in spots:
            self.pixels[face[1] + r][face[0] + c] = colour

    def around(self, part, colour, rows=None, grain=5):
        for side in SIDES:
            self.fill(part[side], colour, rows, grain=grain)


def base(skin, hair, eyes, top, trousers, shoes, cut="short", sleeves=10, beard=None):
    """Someone dressed simply: `sleeves` rows of the arms covered."""
    s = Skin()
    skin, hair, eyes = hexa(skin), hexa(hair), hexa(eyes)
    top, trousers, shoes = hexa(top), hexa(trousers), hexa(shoes)
    for face in HEAD.values():
        s.fill(face, skin, grain=2)
    if cut != "bald":
        long = {"short": 4, "bob": 7, "long": 8}[cut]
        s.fill(HEAD["top"], hair, grain=8)
        s.fill(HEAD["back"], hair, range(0, max(long, 6)), grain=8)
        for side, near in (("right", range(0, 6)), ("left", range(2, 8))):
            s.fill(HEAD[side], hair, range(0, 2), grain=8)
            s.fill(HEAD[side], hair, range(2, long), near, grain=8)
        s.fill(HEAD["front"], hair, [0], grain=8)
        s.dots(HEAD["front"], shade(hair, -6), (0, 1), (1, 1), (6, 1), (7, 1))
        if cut != "short":
            s.dots(HEAD["front"], hair, *[(c, r) for c in (0, 7) for r in range(1, long)])
    face = HEAD["front"]
    brow = hair if cut != "bald" else shade(skin, -60)
    s.dots(face, shade(brow, -12), (1, 3), (2, 3), (5, 3), (6, 3))
    s.dots(face, WHITE, (1, 4), (6, 4))
    s.dots(face, eyes, (2, 4), (5, 4))
    s.dots(face, shade(skin, -22), (3, 5), (4, 5))
    s.dots(face, hexa("a5524e"), (3, 6), (4, 6))
    if beard == "full":
        s.fill(face, hair, [7], grain=8)
        s.dots(face, hair, (0, 5), (7, 5), (0, 6), (1, 6), (2, 6), (5, 6), (6, 6), (7, 6))
        for side in ("right", "left"):
            s.fill(HEAD[side], hair, range(5, 8), grain=8)
    if beard == "moustache":
        s.dots(face, hair, (2, 5), (3, 5), (4, 5), (5, 5), (1, 6), (6, 6))
    s.fill(BODY["top"], top)
    s.fill(BODY["bottom"], trousers)
    s.around(BODY, top)
    s.around(BODY, trousers, [11])
    s.around(BODY, shade(shoes, -8), [10], grain=0)
    s.dots(BODY["front"], skin, (3, 0), (4, 0))
    for arm in (RIGHT_ARM, LEFT_ARM):
        s.fill(arm["top"], top)
        s.fill(arm["bottom"], skin, grain=2)
        s.around(arm, skin, grain=2)
        s.around(arm, top, range(0, sleeves))
        s.around(arm, shade(top, -22), [sleeves - 1], grain=0)
    for leg in (RIGHT_LEG, LEFT_LEG):
        s.fill(leg["top"], trousers)
        s.fill(leg["bottom"], shoes, grain=0)
        s.around(leg, trousers)
        s.around(leg, shoes, range(9, 12), grain=3)
    return s


def apron(s, colour, bib=True):
    colour = hexa(colour)
    s.fill(JACKET["front"], colour, range(2 if bib else 7, 12), range(1, 7))
    s.around(JACKET, shade(colour, -30), [7], grain=0)
    s.dots(JACKET["back"], shade(colour, -30), (2, 8), (5, 8), (2, 9), (5, 9))
    if bib:
        s.dots(JACKET["front"], shade(colour, -20), (1, 0), (1, 1), (6, 0), (6, 1))
    s.fill(JACKET["front"], shade(colour, -18), [9, 10], [2, 3, 4, 5], grain=0)


def vest(s, colour, open_=True, rows=range(0, 10)):
    colour = hexa(colour)
    for side in SIDES:
        s.fill(JACKET[side], colour, rows)
    s.fill(JACKET["top"], colour, [0, 3])
    if open_:
        for r in rows:
            s.dots(JACKET["front"], CLEAR, (3, r), (4, r))


def coat(s, colour):
    vest(s, colour, rows=range(0, 12))
    for sleeve in (RIGHT_SLEEVE, LEFT_SLEEVE):
        s.fill(sleeve["top"], hexa(colour))
        s.around(sleeve, hexa(colour), range(0, 10))
        s.around(sleeve, shade(hexa(colour), 26), [9], grain=0)


def cap(s, colour, band=None, peak=None, rows=3, brim=False):
    colour = hexa(colour)
    s.fill(HAT["top"], shade(colour, 8))
    s.around(HAT, colour, range(0, rows))
    if band:
        s.around(HAT, hexa(band), [rows - 1], grain=0)
    if peak:
        s.fill(HAT["front"], hexa(peak), [rows], grain=0)
    if brim:
        s.around(HAT, shade(colour, -20), [rows], grain=0)


def glasses(s, colour):
    colour = hexa(colour)
    s.dots(HAT["front"], colour, (0, 4), (3, 4), (4, 4), (7, 4), (1, 3), (2, 3), (5, 3), (6, 3),
           (1, 5), (2, 5), (5, 5), (6, 5))
    s.dots(HAT["right"], colour, (6, 4), (7, 4))
    s.dots(HAT["left"], colour, (0, 4), (1, 4))


def scarf(s, colour, end=5):
    colour = hexa(colour)
    s.around(JACKET, colour, [0, 1])
    s.fill(JACKET["front"], shade(colour, -14), range(2, end), [5, 6])


def bow(s, colour):
    s.dots(JACKET["front"], hexa(colour), (2, 0), (5, 0), (2, 1), (5, 1), (3, 1), (4, 1))


def headphones(s, colour):
    colour = hexa(colour)
    s.fill(HAT["top"], colour, [3, 4], grain=0)
    for side in ("right", "left"):
        s.fill(HAT[side], colour, range(0, 3), [3, 4], grain=0)
        s.fill(HAT[side], shade(colour, 30), range(3, 6), [2, 3, 4, 5], grain=0)


def luthier():
    s = base("e8b48f", "b8b0a8", "4a6a8c", "ecebe6", "4a3a2c", "3a261a", beard="moustache", sleeves=7)
    apron(s, "7a4a26")
    glasses(s, "dcb23c")
    s.dots(JACKET["front"], GOLD, (3, 4), (4, 4), (5, 3), (5, 4), (5, 5))  # a horn on the bib
    return s


def telephone():
    s = base("93603a", "241a16", "5a3a22", "2f7fc4", "2b2f3a", "ecebe6", cut="long")
    vest(s, "1f2937")
    headphones(s, "ecebe6")
    s.fill(JACKET["front"], hexa("7fe0ff"), [3, 4], [5, 6], grain=0)
    return s


def garagiste():
    s = base("d49a6e", "4a3020", "3c6a48", "35507a", "35507a", "241f1c", beard="full", sleeves=7)
    cap(s, "b22a30", peak="7a1c22")
    s.dots(HAT["front"], WHITE, (3, 1), (4, 1))
    for c in (1, 6):
        s.fill(BODY["front"], hexa("24385a"), range(0, 7), [c], grain=0)  # braces
    s.dots(BODY["front"], BLACK, (3, 6), (5, 8), (2, 8))  # oil
    s.dots(HEAD["front"], hexa("4a3a30"), (6, 5))
    s.dots(JACKET["front"], STEEL, (5, 3), (5, 4), (5, 5), (4, 3), (6, 3))  # a spanner
    return s


def cinema():
    s = base("f6cba8", "a0442a", "3c7a5a", "2a2030", "1c1b1f", "1c1b1f", cut="bob")
    coat(s, "7a1c2c")
    for r in range(1, 11, 2):
        s.dots(JACKET["front"], GOLD, (2, r), (5, r))
    cap(s, "7a1c2c", band="dcb23c", rows=2)
    return s


def croupier():
    s = base("b57a50", "1e1816", "2a5a3a", "ecebe6", "1c1b1f", "141416")
    vest(s, "1f6a44")
    bow(s, "b22a30")
    s.fill(HAT["front"], hexa("2f9a62"), [2, 3], grain=0)  # the visor
    for side in ("right", "left", "back"):
        s.fill(HAT[side], hexa("1f6a44"), [2], grain=0)
    s.dots(JACKET["front"], WHITE, (1, 6), (6, 6))
    for arm in (RIGHT_ARM, LEFT_ARM):
        s.around(arm, BLACK, [4], grain=0)
    return s


def barman():
    s = base("f0c09c", "6b4428", "4a6a8c", "c9762c", "3a3f4c", "2b1d14", cut="bald", beard="moustache", sleeves=6)
    for side in SIDES:
        s.fill(BODY[side], hexa("ecebe6"), range(1, 10, 2), grain=0)
    apron(s, "ecebe6", bib=False)
    s.fill(JACKET["right"], hexa("d8d0b8"), range(1, 6), grain=6)  # the cloth on the shoulder
    s.fill(HAT["back"], hexa("6b4428"), range(3, 6))
    for side, cols in (("right", range(0, 4)), ("left", range(4, 8))):
        s.fill(HAT[side], hexa("6b4428"), range(3, 6), cols)
    return s


def gendarme():
    s = base("e2b898", "3a2a1c", "466ea0", "5f8fc4", "1c2540", "141416", beard="moustache")
    cap(s, "1c2540", band="ecebe6", peak="101218")
    s.dots(HAT["front"], GOLD, (3, 1), (4, 1))
    vest(s, "1c2540")
    s.fill(JACKET["back"], WHITE, [3, 4], range(1, 7), grain=0)
    s.dots(JACKET["front"], GOLD, (5, 2), (6, 2), (5, 3), (6, 3))
    for arm in (RIGHT_ARM, LEFT_ARM):
        s.around(arm, GOLD, [1], grain=0)
    return s


def danse():
    s = base("6e4528", "2a1420", "3a2418", "d83a9a", "5a2a8c", "ecebe6", cut="long", sleeves=3)
    s.fill(HAT["top"], hexa("ffd23c"), [5, 6], grain=0)
    s.around(HAT, hexa("ffd23c"), [1], grain=0)
    for side in SIDES:
        for r in range(1, 9):
            s.dots(BODY[side], hexa("ffb0e0"), ((r * 3) % BODY[side][2], r))
    for arm in (RIGHT_ARM, LEFT_ARM):
        s.around(arm, hexa("38d0c8"), [8, 9], grain=0)
    for leg in (RIGHT_LEG, LEFT_LEG):
        s.around(leg, hexa("38d0c8"), range(6, 9))
    return s


def guide():
    s = base("d49a6e", "8a6a3a", "4a6a3a", "b89a62", "6a5a3a", "4a3020", beard="full", sleeves=7)
    cap(s, "8c6f42", band="4a3020", brim=True)
    scarf(s, "b8402a")
    s.dots(BODY["front"], shade(hexa("b89a62"), -30), (1, 4), (2, 4), (5, 4), (6, 4), (1, 5), (2, 5), (5, 5), (6, 5))
    for r in range(3, 10):
        s.dots(JACKET["front"], WOOD, (r - 2, r))  # the satchel's strap
    s.fill(JACKET["back"], WOOD, range(3, 10), range(1, 7))
    s.fill(JACKET["back"], shade(WOOD, 30), [5], range(1, 7), grain=0)
    return s


def crieur():
    s = base("ffe3cf", "e0b060", "3a6aa0", "f0ead8", "3a4a6a", "8a3a2a", cut="bob")
    vest(s, "d8562c")
    headphones(s, "26262c")
    s.dots(HAT["front"], BLACK, (0, 6), (1, 6), (2, 6))  # the headset's microphone
    s.dots(HAT["right"], BLACK, (6, 6), (7, 6))
    s.dots(JACKET["front"], WHITE, (5, 3), (6, 3), (6, 4))
    return s


def bucheron():
    s = base("e8b48f", "8c3a1c", "3c6a48", "a82a26", "34425c", "4a3020", cut="long")
    dark, light = hexa("5c1614"), hexa("cc4a3c")
    faces = [(BODY[side], 10) for side in SIDES]
    faces += [(arm[side], 10) for arm in (RIGHT_ARM, LEFT_ARM) for side in SIDES]
    for (x, y, w, h), rows in faces:
        for r in range(rows):
            for c in range(w):
                if r % 4 == 1 and c % 4 == 1:
                    s.dots((x, y, w, h), dark, (c, r))
                elif r % 4 == 1 or c % 4 == 1:
                    s.dots((x, y, w, h), shade(dark, 34), (c, r))
                elif r % 4 == 3 and c % 4 == 3:
                    s.dots((x, y, w, h), light, (c, r))
    s.dots(BODY["front"], hexa("e8b48f"), (3, 0), (4, 0))
    cap(s, "3c5a34", rows=3, band="58804c")
    for c in (1, 6):
        s.fill(JACKET["front"], WOOD, range(0, 10), [c], grain=0)
    return s


def changeur():
    s = base("f0d0b4", "e6e2da", "5a4a7a", "4a3a6a", "2a2438", "141416", beard="full")
    coat(s, "4a2f7a")
    cap(s, "2a1c48", band="dcb23c", brim=True)
    s.dots(HAT["front"], hexa("35c46a"), (3, 1), (4, 1))
    for r in range(1, 11, 3):
        s.dots(JACKET["front"], GOLD, (2, r), (5, r))
    s.dots(BODY["front"], GOLD, (3, 6), (4, 7))  # the watch chain
    glasses(s, "dcb23c")
    return s


def mairie():
    s = base("e8b48f", "5a5650", "3c5a7a", "ecebe6", "26304a", "1c1b1f", cut="bob")
    coat(s, "2c3a5c")
    s.fill(HAT["top"], hexa("5a5650"), range(4, 8), range(2, 6), grain=8)  # the bun
    s.fill(HAT["back"], hexa("5a5650"), range(0, 4), range(2, 6), grain=8)
    for r in range(12):
        # The sash, from the right shoulder to the left hip.
        for n, colour in enumerate((hexa("2a4fa8"), WHITE, RED)):
            c = r * 8 // 12 + n - 1
            if 0 <= c < 8:
                s.dots(JACKET["front"], colour, (c, r))
                s.dots(JACKET["back"], colour, (7 - c, r))
    glasses(s, "7a2f3a")
    return s


def png(rows):
    raw = b"".join(b"\0" + b"".join(bytes(p) for p in row) for row in rows)

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", len(rows[0]), len(rows), 8, 6, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def sheet(skins, zoom=8):
    """The skins seen flat, from the front above, from the back below."""
    ground = hexa("8aa0b4")
    rows = [[ground] * (len(skins) * 20) for _ in range(72)]

    def stick(pixels, face, x, y):
        fx, fy, w, h = face
        for r in range(h):
            for c in range(w):
                if pixels[fy + r][fx + c][3]:
                    rows[y + r][x + c] = pixels[fy + r][fx + c]

    for n, pixels in enumerate(skins):
        for side, y in (("front", 2), ("back", 38)):
            left, right = (4, 0) if side == "front" else (0, 4)
            arms = (0, 12) if side == "front" else (12, 0)
            x = n * 20 + 2
            for part, dx, dy in (
                (HEAD, 4, 0), (HAT, 4, 0), (BODY, 4, 8), (JACKET, 4, 8),
                (RIGHT_ARM, arms[0], 8), (LEFT_ARM, arms[1], 8),
                (RIGHT_SLEEVE, arms[0], 8), (LEFT_SLEEVE, arms[1], 8),
                (RIGHT_LEG, 4 + right, 20), (LEFT_LEG, 4 + left, 20),
            ):
                stick(pixels, part[side], x + dx, y + dy)
    return [[p for p in row for _ in range(zoom)] for row in rows for _ in range(zoom)]


KEEPERS = [luthier, telephone, garagiste, cinema, croupier, barman, gendarme, danse, guide, crieur,
           bucheron, changeur, mairie]
out = Path(__file__).parent.parent / "both/hub/assets/hub/textures/entity"
out.mkdir(parents=True, exist_ok=True)
skins = [keeper().pixels for keeper in KEEPERS]
for keeper, pixels in zip(KEEPERS, skins):
    (out / f"{keeper.__name__}.png").write_bytes(png(pixels))
if "--planche" in sys.argv:
    Path(sys.argv[sys.argv.index("--planche") + 1]).write_bytes(png(sheet(skins)))
