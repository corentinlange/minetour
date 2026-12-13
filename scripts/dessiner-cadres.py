#!/usr/bin/env python3
"""Draws the 16x16 textures of the frames mod in both/frames/assets/frames/textures/:

    block/frame_wood        a frame's edge: warm wood, its grain along it
    block/frame_back        the board behind a frame's picture
    block/tv_case           a television's case: dark plastic
    block/tv_stand          its stand and its wall bracket: dark metal
    block/projector_front   a projector's front: its lens
    block/projector_front_on  the same, lit: the lens glows
    block/projector_side    its sides: a light case with vents
    block/projector_top     its top and bottom
    block/white             plain white, tinted where a display is drawn
    item/frame              the frame's icon: a landscape in a frame
    item/tv                 the television's icon
    item/remote             the remote's icon

Written by hand, without libraries. Run it again after changing the drawing.
"""
import struct
import zlib
from pathlib import Path

SIZE = 16
CLEAR = (0, 0, 0, 0)
WHITE = (255, 255, 255, 255)
WOOD = (150, 98, 54, 255)
WOOD_LIGHT = (176, 122, 72, 255)
WOOD_DARK = (116, 72, 38, 255)
BOARD = (196, 178, 140, 255)
BOARD_DARK = (178, 160, 124, 255)
PLASTIC = (24, 25, 29, 255)
PLASTIC_LIGHT = (36, 38, 44, 255)
METAL = (58, 60, 66, 255)
METAL_LIGHT = (78, 81, 88, 255)
CASE = (206, 206, 200, 255)
CASE_LIGHT = (224, 224, 218, 255)
CASE_DARK = (168, 168, 162, 255)
VENT = (64, 66, 70, 255)
LENS_RING = (40, 42, 48, 255)
LENS = (70, 110, 160, 255)
LENS_SHINE = (170, 205, 240, 255)
GLOW = (255, 250, 222, 255)
GLOW_EDGE = (246, 216, 140, 255)
SKY = (120, 180, 230, 255)
SUN = (250, 220, 90, 255)
HILL = (80, 150, 70, 255)
HILL_DARK = (60, 120, 55, 255)
SCREEN = (20, 34, 58, 255)
SCREEN_SHINE = (44, 64, 98, 255)
RED = (200, 40, 40, 255)
BUTTON = (120, 124, 132, 255)


def blank(colour):
    return [[colour] * SIZE for _ in range(SIZE)]


def box(pixels, x0, y0, x1, y1, colour):
    for y in range(y0, y1):
        for x in range(x0, x1):
            pixels[y][x] = colour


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


# Wood: the grain in long uneven lines.
wood = blank(WOOD)
for y in range(SIZE):
    for x in range(SIZE):
        line = (y * 5 + (x // 4) * 3) % 7
        if line == 0:
            wood[y][x] = WOOD_DARK
        elif line == 3:
            wood[y][x] = WOOD_LIGHT

# The board behind a picture: plain, faint stripes.
back = blank(BOARD)
for y in range(0, SIZE, 4):
    box(back, 0, y, SIZE, y + 1, BOARD_DARK)

# A television's case: dark, a lighter speck here and there.
case = blank(PLASTIC)
for y in range(SIZE):
    for x in range(SIZE):
        if (x * 7 + y * 11) % 13 == 0:
            case[y][x] = PLASTIC_LIGHT

# Its stand: brushed dark metal.
stand = blank(METAL)
for y in range(1, SIZE, 3):
    box(stand, 0, y, SIZE, y + 1, METAL_LIGHT)

# A projector's case: light, darker at its edges.
def projector_case():
    pixels = blank(CASE)
    box(pixels, 0, 0, SIZE, 1, CASE_LIGHT)
    box(pixels, 0, 15, SIZE, 16, CASE_DARK)
    box(pixels, 0, 0, 1, SIZE, CASE_DARK)
    box(pixels, 15, 0, 16, SIZE, CASE_DARK)
    return pixels


# Its front: a round lens in a dark ring, a shine on it.
front = projector_case()
for y in range(SIZE):
    for x in range(SIZE):
        d = (x - 7.5) ** 2 + (y - 7.5) ** 2
        if d <= 30:
            front[y][x] = LENS
        elif d <= 42:
            front[y][x] = LENS_RING
front[5][6] = LENS_SHINE
front[5][7] = LENS_SHINE
front[6][5] = LENS_SHINE

# Lit: the lens glows, whiter at its centre.
front_on = [row[:] for row in front]
for y in range(SIZE):
    for x in range(SIZE):
        d = (x - 7.5) ** 2 + (y - 7.5) ** 2
        if d <= 12:
            front_on[y][x] = GLOW
        elif d <= 30:
            front_on[y][x] = GLOW_EDGE

# Its sides: vents in a row.
side = projector_case()
for x in range(3, 13, 2):
    box(side, x, 4, x + 1, 12, VENT)

# Its top: a small red light and a button.
top = projector_case()
box(top, 3, 3, 5, 5, RED)
box(top, 10, 10, 13, 12, BUTTON)

# Icons: a landscape in a frame, a television, a remote.
frame_item = blank(CLEAR)
box(frame_item, 1, 2, 15, 14, WOOD)
box(frame_item, 2, 3, 14, 13, SKY)
box(frame_item, 10, 4, 12, 6, SUN)
for x in range(2, 14):
    hill = 9 + abs(x - 6) // 2 - (1 if x > 9 else 0)
    box(frame_item, x, min(hill, 12), x + 1, 13, HILL if x % 3 else HILL_DARK)
box(frame_item, 1, 2, 15, 3, WOOD_LIGHT)
box(frame_item, 1, 13, 15, 14, WOOD_DARK)

tv_item = blank(CLEAR)
box(tv_item, 0, 2, 16, 12, PLASTIC)
box(tv_item, 1, 3, 15, 11, SCREEN)
for i in range(4):
    tv_item[4 + i][9 - i] = SCREEN_SHINE
box(tv_item, 7, 12, 9, 14, METAL)
box(tv_item, 4, 14, 12, 15, METAL_LIGHT)

remote_item = blank(CLEAR)
box(remote_item, 5, 1, 11, 15, PLASTIC_LIGHT)
box(remote_item, 6, 2, 10, 14, PLASTIC)
box(remote_item, 7, 3, 9, 5, RED)
for y in (7, 9, 11):
    box(remote_item, 6, y, 7, y + 1, BUTTON)
    box(remote_item, 9, y, 10, y + 1, BUTTON)

out = Path(__file__).parent.parent / "both/frames/assets/frames/textures"
for folder, name, pixels in [
    ("block", "frame_wood", wood),
    ("block", "frame_back", back),
    ("block", "tv_case", case),
    ("block", "tv_stand", stand),
    ("block", "projector_front", front),
    ("block", "projector_front_on", front_on),
    ("block", "projector_side", side),
    ("block", "projector_top", top),
    ("block", "white", blank(WHITE)),
    ("item", "frame", frame_item),
    ("item", "tv", tv_item),
    ("item", "remote", remote_item),
]:
    path = out / folder / f"{name}.png"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(png(pixels))
    print(path)
