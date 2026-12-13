#!/usr/bin/env python3
"""Draws the villages mod's people, in both/villages/assets/villages/textures/entity/:
layers the client lays on a player's model (64x64 skin, wide arms) one over
the other, each tinted with the person's colour (see src/look.rs):

- peau.png: the skin, on the model's inner boxes, light grey with the face;
- haut_{0..3}.png: tops (t-shirt, long sleeves, jumper, jacket);
- bas_{0..2}.png: bottoms (trousers, shorts, rolled-up trousers);
- cheveux_{0..4}.png: hair (short, long, bun, bald with a crown, curly);
- chaussures.png: shoes, not tinted;
- uniforme.png: the officers' uniform and cap, not tinted;
- matraque.png: the baton (the mod's `baton_model`).

Clothes, hair and shoes are on the outer boxes only, and never two of them on
the same texel of a box they share (they would flicker). Grey levels give the
shading: the tint multiplies them.

Written by hand, without libraries. Run it again after changing the drawing.
"""
import struct
import zlib
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "both/villages/assets/villages/textures/entity"
SIZE = 64
CLEAR = (0, 0, 0, 0)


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


HEAD, HAT = box_faces(0, 0, 8, 8, 8), box_faces(32, 0, 8, 8, 8)
BODY, JACKET = box_faces(16, 16, 8, 12, 4), box_faces(16, 32, 8, 12, 4)
RIGHT_ARM, RIGHT_SLEEVE = box_faces(40, 16, 4, 12, 4), box_faces(40, 32, 4, 12, 4)
LEFT_ARM, LEFT_SLEEVE = box_faces(32, 48, 4, 12, 4), box_faces(48, 48, 4, 12, 4)
RIGHT_LEG, RIGHT_TROUSER = box_faces(0, 16, 4, 12, 4), box_faces(0, 32, 4, 12, 4)
LEFT_LEG, LEFT_TROUSER = box_faces(16, 48, 4, 12, 4), box_faces(0, 48, 4, 12, 4)
SIDES = ("right", "front", "left", "back")
ALL = ("top", "bottom") + SIDES
SLEEVES = (RIGHT_SLEEVE, LEFT_SLEEVE)
TROUSERS = (RIGHT_TROUSER, LEFT_TROUSER)
# Shoes take the last rows of a trouser box; bottoms stop above them.
SHOE_ROWS = 2


def grey(level, alpha=255):
    return (level, level, level, alpha)


class Image:
    def __init__(self, size=SIZE):
        self.size = size
        self.px = [[CLEAR] * size for _ in range(size)]

    def fill(self, rect, colour, rows=None):
        """Fills a face, or only its rows from `rows[0]` to before `rows[1]`."""
        x, y, w, h = rect
        first, last = rows if rows else (0, h)
        for j in range(max(0, first), min(h, last)):
            for i in range(w):
                self.px[y + j][x + i] = colour(i, j) if callable(colour) else colour

    def faces(self, box, names, colour, rows=None):
        for name in names:
            self.fill(box[name], colour, rows)

    def dot(self, x, y, colour):
        self.px[y][x] = colour

    def save(self, path):
        raw = b"".join(b"\x00" + b"".join(struct.pack("4B", *p) for p in row) for row in self.px)

        def chunk(kind, data):
            body = kind + data
            return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

        header = struct.pack(">IIBBBBB", self.size, self.size, 8, 6, 0, 0, 0)
        png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
        png += chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
        path.write_bytes(png)


def lit(level, i, j, w, h):
    """A little shading: lighter top, darker sides and bottom."""
    return grey(max(0, min(255, level - (j * 18) // max(h, 1) - (6 if i in (0, w - 1) else 0))))


def skin():
    img = Image()
    tone = lambda i, j: grey(236 - (j * 10) // 12)
    for box in (HEAD, BODY, RIGHT_ARM, LEFT_ARM, RIGHT_LEG, LEFT_LEG):
        img.faces(box, ALL, tone)
    x, y, _, _ = HEAD["front"]
    # Eyes (white, then the iris toward the nose), brows, nose, mouth.
    for ex, iris in ((1, 2), (5, 5)):
        img.dot(x + ex, y + 4, grey(255))
        img.dot(x + ex + 1, y + 4, grey(255))
        img.dot(x + iris, y + 4, (52, 40, 32, 255))
        img.dot(x + ex, y + 3, grey(150))
        img.dot(x + ex + 1, y + 3, grey(150))
    img.dot(x + 3, y + 5, grey(205))
    img.dot(x + 4, y + 5, grey(205))
    for mx in range(3, 5):
        img.dot(x + mx, y + 6, (150, 96, 92, 255))
    return img


def tops():
    out = []
    # 0: a t-shirt, short sleeves.
    img = Image()
    img.faces(JACKET, ALL, lambda i, j: lit(236, i, j, 8, 12))
    for sleeve in SLEEVES:
        img.faces(sleeve, SIDES, lambda i, j: lit(236, i, j, 4, 4), (0, 4))
        img.faces(sleeve, ("top",), grey(236))
    img.fill(JACKET["front"], grey(200), (0, 1))
    out.append(img)
    # 1: long sleeves, a stripe across.
    img = Image()
    stripe = lambda i, j: grey(170) if j in (5, 6) else lit(236, i, j, 8, 12)
    img.faces(JACKET, ALL, stripe)
    for sleeve in SLEEVES:
        img.faces(sleeve, SIDES + ("top",), lambda i, j: lit(236, i, j, 4, 12), (0, 11))
    out.append(img)
    # 2: a jumper, ribbed at the waist and cuffs, a round neck.
    img = Image()
    rib = lambda i, j: grey(196 if i % 2 else 214) if j >= 10 else lit(236, i, j, 8, 12)
    img.faces(JACKET, ALL, rib)
    for sleeve in SLEEVES:
        cuff = lambda i, j: grey(200) if j >= 9 else lit(236, i, j, 4, 12)
        img.faces(sleeve, SIDES + ("top",), cuff, (0, 11))
    x, y, _, _ = JACKET["front"]
    for i in range(2, 6):
        img.dot(x + i, y, grey(180))
    out.append(img)
    # 3: an open jacket over a white shirt, buttons, pockets.
    img = Image()
    img.faces(JACKET, ALL, lambda i, j: lit(236, i, j, 8, 12))
    x, y, _, _ = JACKET["front"]
    for j in range(0, 12):
        img.dot(x + 3, y + j, grey(150))
        img.dot(x + 4, y + j, grey(255) if j < 7 else grey(150))
    for j in range(0, 3):
        for i in range(2, 6):
            img.dot(x + i, y + j, grey(255) if i in (3, 4) else grey(170))
    for px in (1, 6):
        img.dot(x + px, y + 8, grey(160))
    for sleeve in SLEEVES:
        img.faces(sleeve, SIDES + ("top",), lambda i, j: lit(236, i, j, 4, 12), (0, 11))
    out.append(img)
    return out


def bottoms():
    out = []
    legs = 12 - SHOE_ROWS
    # 0: trousers, a belt line on the body is the top's business.
    img = Image()
    for t in TROUSERS:
        img.faces(t, SIDES, lambda i, j: lit(236, i, j, 4, legs), (0, legs))
        img.faces(t, ("top",), grey(236))
    out.append(img)
    # 1: shorts.
    img = Image()
    for t in TROUSERS:
        img.faces(t, SIDES, lambda i, j: lit(236, i, j, 4, 5), (0, 5))
        img.faces(t, ("top",), grey(236))
    out.append(img)
    # 2: rolled-up trousers: a lighter cuff.
    img = Image()
    for t in TROUSERS:
        img.faces(t, SIDES, lambda i, j: grey(255) if j >= 7 else lit(226, i, j, 4, 8), (0, 8))
        img.faces(t, ("top",), grey(226))
    out.append(img)
    return out


def shoes():
    img = Image()
    brown, sole = (70, 48, 34, 255), (36, 28, 24, 255)
    for t in TROUSERS:
        img.faces(t, SIDES, lambda i, j: sole if j == 11 else brown, (12 - SHOE_ROWS, 12))
        img.faces(t, ("bottom",), sole)
    return img


def hairs():
    out = []
    hair = lambda i, j: grey(236 - ((i * 7 + j * 13) % 5) * 10)

    # 0: short.
    img = Image()
    img.faces(HAT, ("top",), hair)
    img.faces(HAT, ("right", "left"), hair, (0, 3))
    img.faces(HAT, ("back",), hair, (0, 5))
    img.faces(HAT, ("front",), hair, (0, 1))
    out.append(img)
    # 1: long, to the shoulders, a fringe.
    img = Image()
    img.faces(HAT, ("top",), hair)
    img.faces(HAT, ("back",), hair)
    for name in ("right", "left"):
        img.fill(HAT[name], hair)
        # The face's side stays clear but at the cheek's edge.
        x, y, w, h = HAT[name]
        for j in range(3, 8):
            for i in range(w):
                if (name == "right" and i >= w - 2) or (name == "left" and i <= 1):
                    img.dot(x + i, y + j, CLEAR)
    img.faces(HAT, ("front",), hair, (0, 2))
    x, y, _, _ = HAT["front"]
    for i in (0, 7):
        for j in range(2, 7):
            img.dot(x + i, y + j, hair(i, j))
    out.append(img)
    # 2: a bun: short all round, gathered high at the back.
    img = Image()
    img.faces(HAT, ("top",), hair)
    img.faces(HAT, ("right", "left"), hair, (0, 3))
    img.faces(HAT, ("back",), hair, (0, 6))
    img.faces(HAT, ("front",), hair, (0, 1))
    x, y, _, _ = HAT["back"]
    for i in range(2, 6):
        for j in range(1, 4):
            img.dot(x + i, y + j, grey(196))
    out.append(img)
    # 3: bald on top, a crown of hair round the back and sides.
    img = Image()
    img.faces(HAT, ("right", "left"), hair, (2, 5))
    img.faces(HAT, ("back",), hair, (2, 6))
    out.append(img)
    # 4: curly: uneven edges, top and sides.
    img = Image()
    curl = lambda i, j: grey(236 if (i + j) % 2 else 190)
    img.faces(HAT, ("top",), curl)
    for name, rows in (("right", 4), ("left", 4), ("back", 6), ("front", 1)):
        x, y, w, h = HAT[name]
        for i in range(w):
            for j in range(rows + (i % 2)):
                img.dot(x + i, y + j, curl(i, j))
    out.append(img)
    return out


def uniform():
    img = Image()
    navy, light, dark = (27, 39, 74, 255), (40, 56, 100, 255), (17, 24, 46, 255)
    trousers, boot = (20, 26, 44, 255), (24, 22, 22, 255)
    silver, gold, white = (196, 202, 212, 255), (222, 184, 74, 255), (236, 238, 242, 255)
    img.faces(JACKET, ALL, lambda i, j: navy if j < 9 else (dark if j == 9 else navy))
    x, y, _, _ = JACKET["front"]
    for j in range(0, 9):
        img.dot(x + 4, y + j, light)
    img.dot(x + 1, y + 2, silver)
    img.dot(x + 2, y + 2, silver)
    img.dot(x + 6, y + 2, gold)
    for i in range(8):
        img.dot(x + i, y + 9, (16, 16, 18, 255))
    for sleeve in SLEEVES:
        img.faces(sleeve, SIDES + ("top",), lambda i, j: navy if j != 2 else white, (0, 11))
    for t in TROUSERS:
        img.faces(t, SIDES, lambda i, j: boot if j >= 10 else trousers)
        img.faces(t, ("top",), trousers)
        img.faces(t, ("bottom",), boot)
    # The cap: crown and peak, a band round it, the badge.
    img.faces(HAT, ("top",), navy)
    img.faces(HAT, SIDES, lambda i, j: navy if j < 2 else (dark if j == 2 else CLEAR), (0, 3))
    x, y, _, _ = HAT["front"]
    img.dot(x + 3, y + 1, gold)
    img.dot(x + 4, y + 1, gold)
    return img


def baton():
    img = Image()
    faces = box_faces(0, 0, 1, 10, 1)
    dark, grip = (28, 28, 32, 255), (60, 58, 62, 255)
    for name in SIDES:
        img.fill(faces[name], lambda i, j: grip if j >= 7 else dark)
    img.fill(faces["top"], dark)
    img.fill(faces["bottom"], grip)
    return img


def check_no_overlap(layers):
    """Two layers on the same texel of the outer boxes would flicker."""
    seen = {}
    for name, img in layers:
        for y in range(SIZE):
            for x in range(SIZE):
                if not img.px[y][x][3]:
                    continue
                clash = seen.setdefault((x, y), name)
                # Two of a kind (two tops) are never worn together.
                if clash.split("_")[0] != name.split("_")[0]:
                    raise SystemExit(f"{name} and {clash} share the texel {x},{y}")


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    layers = [("peau", skin()), ("chaussures", shoes())]
    layers += [(f"haut_{n}", img) for n, img in enumerate(tops())]
    layers += [(f"bas_{n}", img) for n, img in enumerate(bottoms())]
    layers += [(f"cheveux_{n}", img) for n, img in enumerate(hairs())]
    check_no_overlap(layers)
    layers += [("uniforme", uniform()), ("matraque", baton())]
    for name, img in layers:
        img.save(OUT / f"{name}.png")
        print(OUT / f"{name}.png")


if __name__ == "__main__":
    main()
