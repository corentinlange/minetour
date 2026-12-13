#!/usr/bin/env python3
"""Draws the dice mod's textures:

    both/dice/assets/dice/textures/entity/die.png        the die's body, grey-white, tinted in game
    both/dice/assets/dice/textures/entity/die_pips.png   its pips, white on nothing, tinted in game
    both/dice/assets/dice/textures/item/die.png          the die's icon, body (tinted)
    both/dice/assets/dice/textures/item/die_pips.png     the die's icon, pips (tinted)
    both/dice/assets/dice/textures/item/cup.png          the cup

The entity textures are 64 by 32: the six faces of a 16-texel cube laid out as the
game lays out a box's net, each face a 16 by 16 square. A face's cell holds its number's
pips; `src/render.rs` checks in a test that each face of the model is on the cell drawn
here, and `src/orient.rs` says which number is on which side (1 on top, 6 below, 2 front,
5 back, 3 on the +x side, 4 on the -x side, as the model sees them).

Written by hand, without libraries. Run it again after changing the drawing.
"""
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEXTURES = ROOT / "both/dice/assets/dice/textures"

CLEAR = (0, 0, 0, 0)

# Where each number's face is on the 64 by 32 net, top left corner of its 16 by 16 cell.
CELLS = {1: (16, 0), 6: (32, 0), 4: (0, 16), 2: (16, 16), 3: (32, 16), 5: (48, 16)}

# Pip centres on a 16 by 16 face, in texels.
LEFT, MID, RIGHT = 4.0, 8.0, 12.0
PIPS = {
    1: [(MID, MID)],
    2: [(LEFT, LEFT), (RIGHT, RIGHT)],
    3: [(LEFT, LEFT), (MID, MID), (RIGHT, RIGHT)],
    4: [(LEFT, LEFT), (RIGHT, LEFT), (LEFT, RIGHT), (RIGHT, RIGHT)],
    5: [(LEFT, LEFT), (RIGHT, LEFT), (MID, MID), (LEFT, RIGHT), (RIGHT, RIGHT)],
    6: [(LEFT, LEFT), (RIGHT, LEFT), (LEFT, MID), (RIGHT, MID), (LEFT, RIGHT), (RIGHT, RIGHT)],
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


def grey(v):
    return (v, v, v, 255)


def disc(pixels, cx, cy, radius, colour, ox=0, oy=0):
    """A round pip: the texels whose centre is within `radius` of (cx, cy)."""
    for y in range(int(cy - radius) - 1, int(cy + radius) + 2):
        for x in range(int(cx - radius) - 1, int(cx + radius) + 2):
            if (x + 0.5 - cx) ** 2 + (y + 0.5 - cy) ** 2 <= radius * radius:
                pixels[oy + y][ox + x] = colour


def body_face(pixels, ox, oy):
    """An ivory face: lighter at the middle, darker round the edge, corners rounded off."""
    for y in range(16):
        for x in range(16):
            edge = min(x, y, 15 - x, 15 - y)
            corner = min(x, 15 - x) + min(y, 15 - y)
            shade = {0: 196, 1: 232}.get(edge, 255)
            if corner <= 1:
                shade = 150
            elif corner == 2:
                shade = min(shade, 205)
            pixels[oy + y][ox + x] = grey(shade)


def entity_textures():
    body = blank(64, 32)
    pips = blank(64, 32)
    for number, (ox, oy) in CELLS.items():
        body_face(body, ox, oy)
        for cx, cy in PIPS[number]:
            # A one is a bigger pip, as on dice you buy.
            disc(pips, cx, cy, 2.4 if number == 1 else 1.45, (255, 255, 255, 255), ox, oy)
    save(TEXTURES / "entity/die.png", body)
    save(TEXTURES / "entity/die_pips.png", pips)


def inside(poly, x, y):
    """Whether the point is in the convex polygon (points in order)."""
    sign = 0
    for i in range(len(poly)):
        (x1, y1), (x2, y2) = poly[i], poly[(i + 1) % len(poly)]
        cross = (x2 - x1) * (y - y1) - (y2 - y1) * (x - x1)
        if cross == 0:
            continue
        if sign == 0:
            sign = 1 if cross > 0 else -1
        elif (cross > 0) != (sign > 0):
            return False
    return True


def item_die():
    """The die seen from a corner: top, left and right faces, in three greys."""
    top = [(8, 1), (14, 4), (8, 7), (2, 4)]
    left = [(2, 4), (8, 7), (8, 14), (2, 11)]
    right = [(8, 7), (14, 4), (14, 11), (8, 14)]
    body = blank(16, 16)
    pips = blank(16, 16)
    for y in range(16):
        for x in range(16):
            px, py = x + 0.5, y + 0.5
            for poly, shade in ((top, 255), (left, 214), (right, 168)):
                if inside(poly, px, py):
                    body[y][x] = grey(shade)
    # The outline: the texels of the body with a clear neighbour.
    outline = []
    for y in range(16):
        for x in range(16):
            if body[y][x] == CLEAR:
                continue
            around = [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]
            if any(not (0 <= a < 16 and 0 <= b < 16) or body[b][a] == CLEAR for a, b in around):
                outline.append((x, y))
    for x, y in outline:
        body[y][x] = grey(96)
    # Pips: one on top, two on the left, three on the right.
    for x, y in [(7, 4), (8, 4)]:
        pips[y][x] = (255, 255, 255, 255)
    for x, y in [(4, 7), (6, 10)]:
        pips[y][x] = (255, 255, 255, 255)
    for x, y in [(10, 6), (11, 8), (12, 10)]:
        pips[y][x] = (255, 255, 255, 255)
    save(TEXTURES / "item/die.png", body)
    save(TEXTURES / "item/die_pips.png", pips)


def item_cup():
    """A leather cup, wider at the mouth, a die peeking out."""
    leather = [(150, 98, 54, 255), (126, 80, 43, 255), (101, 63, 33, 255)]
    outline = (64, 40, 22, 255)
    rim = (196, 140, 86, 255)
    pixels = blank(16, 16)
    for y in range(4, 15):
        # The sides draw in towards the base.
        inset = (y - 4) * 3 // 10
        for x in range(3 + inset, 13 - inset):
            shade = 0 if x < 7 else 1 if x < 11 - inset else 2
            pixels[y][x] = leather[shade]
        pixels[y][3 + inset] = outline
        pixels[y][12 - inset] = outline
    for x in range(5, 11):
        pixels[14][x] = outline
    # The mouth: a lighter rim round a dark opening.
    for x in range(3, 13):
        pixels[4][x] = rim
        pixels[5][x] = rim if x in (3, 12) else (46, 30, 18, 255)
    pixels[4][3] = pixels[4][12] = outline
    # A die's top corner out of the mouth.
    for x, y in [(6, 2), (7, 2), (8, 2), (6, 3), (7, 3), (8, 3)]:
        pixels[y][x] = (242, 237, 224, 255)
    pixels[3][7] = (27, 27, 31, 255)
    save(TEXTURES / "item/cup.png", pixels)
    # Drawn back as the throw charges, like a bow: down and to the side.
    for step in (1, 2):
        moved = blank(16, 16)
        for y in range(16):
            for x in range(16):
                if pixels[y][x][3] and 0 <= x - step < 16 and y + step < 16:
                    moved[y + step][x - step] = pixels[y][x]
        save(TEXTURES / f"item/cup_pull_{step}.png", moved)


if __name__ == "__main__":
    entity_textures()
    item_die()
    item_cup()
    print("dice textures written")
