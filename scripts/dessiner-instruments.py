#!/usr/bin/env python3
"""Draws the instruments mod's 32x32 item textures:
both/instruments/assets/instruments/textures/item/*.png.

Each instrument comes new, dented ("poqué") and very dented ("très poqué"),
and there are the drums' accessories, the bottle cap, the hat, the beer, and the
scores: the sheet (blank, old, and written), its wax seal in greys (the game
tints it in the tune's colour) and a small picture of each instrument to
put on it. Written by hand, without libraries: every
pixel is a material and a shade from 0 (the outline) to 4 (the shine), lit
from the top left. Run it again after changing a drawing.

    python3 scripts/dessiner-instruments.py [--apercu DIR]

--apercu also writes DIR/instruments-planche.png, every texture enlarged 8
times, and DIR/capsule.png and DIR/biere.png, the bottle cap and the beer
enlarged 16 times.
"""
import math
import random
import struct
import sys
import zlib
from pathlib import Path

SIZE = 32
OUT = Path(__file__).resolve().parent.parent / "both/instruments/assets/instruments/textures/item"

# Each material's five shades, dark to light.
PALETTES = {
    "brass": [(58, 34, 10), (128, 76, 20), (188, 128, 36), (226, 176, 62), (252, 226, 140)],
    "patina": [(30, 60, 50), (52, 104, 86), (78, 144, 118), (112, 178, 148), (160, 210, 180)],
    "silver": [(40, 42, 52), (96, 100, 112), (150, 156, 168), (200, 204, 214), (244, 246, 250)],
    "hole": [(12, 8, 6), (34, 24, 14), (58, 40, 20), (84, 58, 28), (110, 78, 38)],
    "black": [(10, 10, 12), (28, 28, 32), (48, 48, 56), (72, 72, 82), (110, 110, 120)],
    "head": [(90, 84, 70), (176, 166, 140), (214, 206, 184), (236, 230, 212), (250, 248, 240)],
    "red": [(60, 10, 14), (130, 24, 30), (180, 40, 44), (214, 66, 62), (240, 120, 110)],
    "blue": [(16, 20, 50), (34, 48, 110), (52, 74, 160), (80, 108, 196), (140, 170, 230)],
    "wood": [(50, 30, 16), (110, 70, 36), (150, 100, 54), (186, 134, 78), (220, 180, 120)],
    "felt": [(70, 70, 74), (150, 150, 156), (196, 196, 200), (224, 224, 228), (246, 246, 248)],
    "tape": [(60, 60, 60), (120, 120, 116), (160, 160, 152), (186, 186, 178), (210, 210, 200)],
    "green": [(14, 44, 20), (30, 92, 40), (46, 132, 58), (80, 172, 86), (150, 214, 150)],
    "white": [(80, 84, 90), (168, 172, 178), (212, 216, 220), (236, 238, 240), (252, 252, 252)],
    "glass": [(30, 18, 6), (74, 42, 12), (112, 66, 18), (150, 96, 34), (214, 170, 110)],
    "cap_red": [(70, 10, 12), (150, 26, 30), (196, 44, 44), (226, 76, 70), (248, 140, 128)],
    "paper": [(92, 72, 44), (196, 172, 128), (226, 208, 168), (240, 228, 196), (252, 246, 226)],
    "ink": [(24, 20, 18), (48, 40, 34), (70, 60, 50), (96, 84, 70), (120, 108, 92)],
    "old_paper": [(70, 46, 20), (156, 116, 62), (194, 156, 96), (216, 186, 126), (234, 212, 158)],
    "sepia": [(56, 34, 16), (90, 58, 30), (118, 82, 46), (144, 106, 64), (168, 130, 84)],
    "seal": [(60, 60, 60), (150, 150, 150), (196, 196, 196), (226, 226, 226), (250, 250, 250)],
}
METALS = {"brass", "silver", "red", "blue"}
LIGHT = (-0.7071, -0.7071)


class Canvas:
    def __init__(self):
        self.mat = [[None] * SIZE for _ in range(SIZE)]
        self.lvl = [[0] * SIZE for _ in range(SIZE)]

    def put(self, x, y, mat, level):
        if 0 <= x < SIZE and 0 <= y < SIZE:
            self.mat[y][x] = mat
            self.lvl[y][x] = max(0, min(4, level))

    def lit(self, x, y, mat, nx, ny, base=2.2, gain=1.7):
        """A pixel facing (nx, ny): lighter the more it faces the light."""
        shade = base + gain * (nx * LIGHT[0] + ny * LIGHT[1])
        self.put(x, y, mat, round(shade))

    def tube(self, points, radius, mat, end_radius=None, base=2.2):
        """A round tube along `points`, from `radius` to `end_radius` thick
        (or `radius` a list: one per point, for a bell's flare)."""
        if isinstance(radius, list):
            radii = radius
        else:
            end = radius if end_radius is None else end_radius
            lengths = [math.dist(a, b) for a, b in zip(points, points[1:])]
            total, done, radii = sum(lengths) or 1, 0, [radius]
            for length in lengths:
                done += length
                radii.append(radius + (end - radius) * done / total)
        for y in range(SIZE):
            for x in range(SIZE):
                px, py = x + 0.5, y + 0.5
                best = None
                for (ax, ay), (bx, by), ra, rb in zip(points, points[1:], radii, radii[1:]):
                    dx, dy = bx - ax, by - ay
                    length = math.hypot(dx, dy)
                    t = 0 if length == 0 else max(0, min(1, ((px - ax) * dx + (py - ay) * dy) / length**2))
                    cx, cy = ax + dx * t, ay + dy * t
                    r = ra + (rb - ra) * t
                    d = math.dist((px, py), (cx, cy))
                    if d <= r and (best is None or d / r < best[0]):
                        best = (d / r, (px - cx) / r, (py - cy) / r)
                if best:
                    self.lit(x, y, mat, best[1], best[2], base)

    def ellipse(self, cx, cy, rx, ry, mat, angle=0.0, base=2.2, gain=1.7, hollow=False, level=None):
        """A filled ellipse, domed (or hollow: lit from the other side)."""
        c, s = math.cos(angle), math.sin(angle)
        for y in range(SIZE):
            for x in range(SIZE):
                dx, dy = x + 0.5 - cx, y + 0.5 - cy
                u, v = (dx * c + dy * s) / rx, (-dx * s + dy * c) / ry
                if u * u + v * v > 1:
                    continue
                if level is not None:
                    self.put(x, y, mat, level)
                    continue
                nx, ny = u * c - v * s, u * s + v * c
                if hollow:
                    nx, ny = -nx, -ny
                self.lit(x, y, mat, nx, ny, base, gain)

    def box(self, x0, y0, x1, y1, mat, level):
        for y in range(y0, y1):
            for x in range(x0, x1):
                self.put(x, y, mat, level)

    def outline(self):
        """The silhouette's edge pixels get the darkest shade, as vanilla's items."""
        edge = []
        for y in range(SIZE):
            for x in range(SIZE):
                if self.mat[y][x] is None:
                    continue
                for nx, ny in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
                    if not (0 <= nx < SIZE and 0 <= ny < SIZE) or self.mat[ny][nx] is None:
                        edge.append((x, y))
                        break
        for x, y in edge:
            self.lvl[y][x] = 0

    def copy(self):
        other = Canvas()
        other.mat = [row[:] for row in self.mat]
        other.lvl = [row[:] for row in self.lvl]
        return other

    def rgba(self):
        rows = []
        for y in range(SIZE):
            row = []
            for x in range(SIZE):
                mat = self.mat[y][x]
                row.append((0, 0, 0, 0) if mat is None else PALETTES[mat][self.lvl[y][x]] + (255,))
            rows.append(row)
        return rows


def along(origin, a, b):
    """The point `a` along the diagonal (bottom left to top right) and `b` across it."""
    k = 0.7071
    return (origin[0] + (a + b) * k, origin[1] + (-a + b) * k)


# ---- The instruments ----


def bell(c, p, start, end, b, narrow, wide):
    """A bell's flare along the diagonal, from `start` to its rim at `end`."""
    steps = [start + (end - start) * k / 6 for k in range(7)]
    radii = [narrow + (wide - narrow) * (k / 6) ** 2.2 for k in range(7)]
    c.tube([p(a, b) for a in steps], radii, "brass")
    c.ellipse(*p(end, b), 1.1, wide + 0.4, "brass", angle=math.radians(45), base=3.0)


def trumpet():
    c = Canvas()
    o = (15.5, 16.5)
    p = lambda a, b: along(o, a, b)
    # The loop under the valves, the main pipe, then the bell.
    c.tube([p(1.5, 0.5), p(1, 4.5), p(-7, 4.5), p(-8.5, 1)], 1.3, "brass")
    c.tube([p(-14, 0), p(7, 0)], 1.4, "brass")
    bell(c, p, 6, 14.5, 0, 1.4, 5.2)
    c.tube([p(-16.5, 0), p(-13.5, 0)], 1.0, "silver", 1.5)
    # The valve casings and their buttons.
    for a in (-3.4, -1.0, 1.4):
        c.tube([p(a, -2.5), p(a, 3.5)], 1.2, "silver")
        c.tube([p(a, -3.2), p(a, -4.6)], 0.6, "silver")
        c.ellipse(*p(a, -5.0), 1.2, 1.2, "silver", base=3.0)
    c.outline()
    return c


def trombone():
    c = Canvas()
    o = (14.5, 17.5)
    p = lambda a, b: along(o, a, b)
    # The slide's two tubes and their bend, at the front.
    c.tube([p(-9, 2.5), p(13, 2.5)], 1.0, "brass")
    c.tube([p(-9, 5.5), p(13, 5.5)], 1.0, "brass")
    c.tube([p(13, 2.5), p(14.6, 3.2), p(14.6, 4.8), p(13, 5.5)], 1.0, "brass")
    for a in (-6.5, 10):
        c.tube([p(a, 2.5), p(a, 5.5)], 0.7, "silver")
    # The bell section, its bow over the shoulder and the bell.
    c.tube([p(-9, -3), p(-11.5, -1.5), p(-11.5, 4), p(-9, 5.5)], 1.1, "brass")
    c.tube([p(-9, -3), p(2, -3)], 1.2, "brass")
    c.tube([p(-4, -3), p(-4, 2.5)], 0.7, "silver")
    bell(c, p, 1, 11, -3, 1.2, 5.4)
    c.tube([p(-11, 2.5), p(-9.3, 2.5)], 0.9, "silver", 1.3)
    c.outline()
    return c


def euphonium():
    """Silver plated, as its model: brass on the bell's rim, the valves' caps
    and the slides' bends."""
    c = Canvas()
    # The bow at the bottom, the bell's pipe on the right growing up into the bell.
    c.tube([(11, 15), (11, 25), (13, 28), (17, 28.5), (20, 26)], 1.6, "silver", 2.2)
    c.tube([(20, 26), (21, 18), (22, 12)], 2.2, "silver", 3.0)
    c.ellipse(23.5, 7.5, 6.5, 5.5, "brass", angle=math.radians(-20))
    c.ellipse(23.7, 7.4, 5.6, 4.6, "silver", angle=math.radians(-20))
    c.ellipse(24.2, 6.0, 5.4, 2.5, "hole", angle=math.radians(-20), hollow=True)
    # A tuning loop on the left, its bend brass, the valves with their caps,
    # the leadpipe and mouthpiece.
    c.tube([(11, 19), (6, 19), (5, 23), (11, 23)], 1.0, "silver")
    c.tube([(6.2, 19.2), (5, 21), (6.2, 22.8)], 1.0, "brass")
    for x in (12.5, 15.2, 17.9):
        c.tube([(x, 13.5), (x, 22)], 1.2, "silver")
        c.tube([(x, 21.6), (x, 22.6)], 1.3, "brass")
        c.tube([(x, 13), (x, 11)], 0.6, "silver")
        c.ellipse(x, 10.6, 1.2, 1.0, "brass", base=3.0)
    c.tube([(11, 15), (9, 11), (6, 6)], 0.9, "silver")
    c.tube([(6, 6), (4, 3)], 0.9, "silver", 1.3)
    c.outline()
    return c


def sousaphone():
    c = Canvas()
    cx, cy, r = 12.5, 20.5, 8.5
    # The big loop around the player.
    ring = [(cx + r * math.cos(t / 16 * math.tau), cy + r * math.sin(t / 16 * math.tau)) for t in range(17)]
    c.tube(ring, 1.8, "brass")
    # The valves and the mouthpiece, low on the left.
    for x in (6.8, 9.5, 12.2):
        c.tube([(x, 20.5), (x, 26)], 1.2, "silver")
        c.ellipse(x, 19.6, 1.2, 1.0, "silver", base=3.0)
    c.tube([(6, 22), (2.5, 17)], 0.8, "silver", 1.2)
    # The bell, facing us, over the top of the loop.
    c.ellipse(21.5, 9.5, 9.5, 9.0, "brass", base=2.6)
    c.ellipse(21.5, 9.5, 7.6, 7.2, "brass", hollow=True, base=1.6, gain=1.3)
    c.ellipse(21.8, 9.8, 4.0, 3.8, "hole", hollow=True, base=1.6, gain=1.0)
    c.outline()
    return c


def alto_sax():
    c = Canvas()
    # The neck and mouthpiece, the body, the bow and the bell.
    c.tube([(14, 7), (11, 4.5), (7, 4)], 1.0, "brass")
    c.tube([(7, 4), (3.5, 4.2)], 1.0, "black", 1.2)
    c.tube([(14, 7), (15, 15), (16.5, 24)], 1.7, "brass", 2.6)
    c.tube([(16.5, 24), (18, 28), (22, 28.5), (24.5, 25)], 2.6, "brass", 3.0)
    c.tube([(24.5, 25), (25, 19), (25.5, 14)], 3.0, "brass", 4.2)
    c.ellipse(25.5, 11.5, 5.2, 2.6, "brass", base=2.8)
    c.ellipse(25.5, 11.3, 4.0, 1.6, "hole", hollow=True)
    # Its keys, pearls on silver, down the front.
    for x, y in ((14.1, 10), (14.6, 13.5), (15.2, 17), (15.7, 20.5), (20.5, 26.5)):
        c.ellipse(x - 1.2, y, 1.3, 1.3, "silver", base=2.6)
        c.put(int(x - 1.2), int(y), "head", 4)
    c.outline()
    return c


def snare_drum():
    c = Canvas()
    cx, top, rx, ry = 16, 16, 12.5, 4.5
    for o in range(10, -1, -1):
        mat = "silver" if o in (0, 1, 9, 10) else "red"
        # A cylinder: shaded across, by how far from the middle.
        for y in range(SIZE):
            for x in range(SIZE):
                dx, dy = (x + 0.5 - cx) / rx, (y + 0.5 - top - o) / ry
                if dx * dx + dy * dy <= 1:
                    c.lit(x, y, mat, dx, 0.3, base=2.0, gain=2.0)
    c.ellipse(cx, top, rx - 1, ry - 0.8, "head", base=3.0, gain=0.8)
    # The tension rods down the front.
    for t in (-0.75, -0.3, 0.15, 0.6):
        x = int(cx + rx * math.sin(t))
        y0 = int(top + ry * math.cos(t)) + 1
        for y in range(y0, y0 + 8):
            c.put(x, y, "silver", 3 if t < 0 else 2)
        c.put(x, y0 + 3, "silver", 4)
        c.put(x + 1, y0 + 3, "silver", 1)
    # Two sticks across, with their tips.
    c.tube([(4, 3), (20, 13)], 0.8, "wood")
    c.ellipse(4, 3, 1.4, 1.2, "wood", base=2.8)
    c.tube([(28, 3), (12, 13)], 0.8, "wood")
    c.ellipse(28, 3, 1.4, 1.2, "wood", base=2.8)
    c.outline()
    return c


def bass_drum():
    c = Canvas()
    cx, cy = 14, 16.5
    # The shell seen a little from the side, then the hoop and the front head.
    for depth in range(6, -1, -1):
        c.ellipse(cx + depth, cy, 9.5, 13, "blue", base=2.0 + depth * 0.1)
    c.ellipse(cx, cy, 10.5, 13.5, "wood", base=2.4)
    c.ellipse(cx, cy, 9, 11.8, "head", base=2.8, gain=0.7)
    c.ellipse(cx, cy, 6.2, 8.2, "red", level=2)
    c.ellipse(cx, cy, 5, 6.8, "head", base=2.9, gain=0.6)
    for t in range(8):
        a = t / 8 * math.tau + 0.4
        c.put(int(cx + 10 * math.cos(a)), int(cy + 12.8 * math.sin(a)), "silver", 4)
    # The beater: a stick and its felt ball.
    c.tube([(30, 30), (23, 21)], 0.8, "wood")
    c.ellipse(22, 19.5, 2.6, 2.6, "felt")
    c.outline()
    return c


# ---- The hand percussions ----


def tambourine():
    """A tambourine a little from above: its wooden frame, the skin, and
    the jingles in their slots round the side."""
    c = Canvas()
    cx, cy, rx, ry = 16, 14.5, 13, 9
    for depth in range(5, 0, -1):
        c.ellipse(cx, cy + depth, rx, ry, "wood", base=1.8)
    c.ellipse(cx, cy, rx, ry, "wood", base=2.8)
    c.ellipse(cx, cy, rx - 1.6, ry - 1.4, "head", base=3.0, gain=0.8)
    for k in range(5):
        a = math.pi * (0.12 + 0.76 * k / 4)
        x, y = cx + (rx - 0.5) * math.cos(a), cy + ry * math.sin(a) + 2.6
        c.ellipse(x, y, 1.9, 1.4, "hole", level=1)
        c.ellipse(x, y, 1.3, 1.0, "silver", base=3.0)
    c.outline()
    return c


def maracas():
    """Two painted maracas crossed, their wooden handles down."""
    c = Canvas()
    for (hx, hy), (bx, by), mat in (((24, 30), (19.5, 11), "green"), ((9, 30), (12, 12.5), "red")):
        c.tube([(hx, hy), (bx, by)], 1.2, "wood")
        c.ellipse(bx, by - 1, 6.2, 7.2, mat, base=2.4)
        # A white band round the gourd.
        for x in range(int(bx - 6), int(bx + 7)):
            y = int(by + 1.5 + 1.2 * math.sin((x - bx) / 2))
            if c.mat[y][x] == mat:
                c.put(x, y, "white", 3)
    c.outline()
    return c


def triangle():
    """A triangle hung from its cord, open at a corner, and its beater."""
    c = Canvas()
    c.tube([(15.2, 2), (15.2, 8)], 0.5, "tape")
    c.tube([(16.6, 9), (27, 28), (5, 28), (13.6, 10.4)], 1.1, "silver")
    c.tube([(31, 17), (27.5, 13.5)], 0.9, "black")
    c.tube([(27.5, 13.5), (20, 6)], 0.55, "silver")
    c.outline()
    return c


def claves():
    """Two rosewood claves, one across the other."""
    c = Canvas()
    for a, b in (((5, 27), (25, 7)), ((7, 9), (27, 25))):
        c.tube([a, b], 2.4, "wood", base=1.9)
        c.ellipse(*b, 2.2, 2.2, "wood", base=3.2)
    c.outline()
    return c


def guiro():
    """A ridged gourd along the diagonal, two holes in its back, and its scraper."""
    c = Canvas()
    o = (16, 15.5)
    p = lambda a, b: along(o, a, b)
    c.tube([p(-12, 0), p(-7, 0), p(5, 0), p(11, 0)], [2.4, 5.2, 5.6, 3.0], "wood", base=2.4)
    for y in range(SIZE):
        for x in range(SIZE):
            if c.mat[y][x] != "wood":
                continue
            a = ((x + 0.5 - o[0]) - (y + 0.5 - o[1])) * 0.7071
            if -9 < a < 9 and round(a * 1.4) % 2 == 0:
                c.lvl[y][x] = max(1, c.lvl[y][x] - 1)
    for a in (-4, 3):
        c.ellipse(*p(a, -2.5), 1.1, 1.1, "hole", level=1)
    c.tube([(5, 30), (20, 22)], 0.7, "wood", base=3.2)
    c.outline()
    return c


# ---- Added later ----


def sax_keys(c, keys):
    """Pearls on silver cups, down the front of a sax."""
    for x, y in keys:
        c.ellipse(x, y, 1.3, 1.3, "silver", base=2.6)
        c.put(int(x), int(y), "head", 4)


def tenor_sax():
    """The alto's shape, bigger, its neck with the tenor's hump before the
    mouthpiece."""
    c = Canvas()
    c.tube([(12.5, 9), (12.2, 5), (10, 2.6), (7, 3), (5.2, 4.4)], 1.0, "brass")
    c.tube([(5.2, 4.4), (2.2, 6.4)], 1.0, "black", 1.25)
    c.tube([(12.5, 9), (14, 17), (15.5, 24.5)], 1.8, "brass", 2.7)
    c.tube([(15.5, 24.5), (17, 28.6), (21.5, 29.2), (24.3, 26)], 2.7, "brass", 3.1)
    c.tube([(24.3, 26), (25, 20), (25.6, 15)], 3.1, "brass", 4.4)
    c.ellipse(25.6, 12.6, 5.4, 2.6, "brass", base=2.8)
    c.ellipse(25.6, 12.4, 4.2, 1.6, "hole", hollow=True)
    sax_keys(c, [(11.3, 12), (11.9, 15.5), (12.6, 19), (13.2, 22.5), (19.6, 27.6)])
    c.outline()
    return c


def baritone_sax():
    """A big body, the loop of its neck above it, the mouthpiece on the
    left and the bell up on the right."""
    c = Canvas()
    loop = [(10.5 + 3.2 * math.cos(t / 12 * math.tau), 6 + 3.2 * math.sin(t / 12 * math.tau)) for t in range(3, 16)]
    c.tube([(11, 13)] + loop[::-1][:1], 1.3, "brass")
    c.tube(loop, 1.1, "brass")
    c.tube([loop[0], (6, 9.5), (4.2, 10.2)], 1.0, "brass")
    c.tube([(4.2, 10.2), (1.8, 11)], 0.9, "black", 1.2)
    c.tube([(11, 13), (11.6, 20), (12.4, 26)], 2.2, "brass", 2.9)
    c.tube([(12.4, 26), (14, 29.6), (19.5, 30), (22.4, 27)], 2.9, "brass", 3.2)
    c.tube([(22.4, 27), (23.2, 22), (24, 17.5)], 3.2, "brass", 4.6)
    c.ellipse(24.2, 15, 5.8, 2.6, "brass", base=2.8)
    c.ellipse(24.2, 14.8, 4.5, 1.6, "hole", hollow=True)
    sax_keys(c, [(9.2, 16.5), (9.5, 20), (9.9, 23.5), (17.8, 28.7)])
    c.outline()
    return c


def mellophone():
    """A big trumpet: its round wrap behind the valves and a wide bell."""
    c = Canvas()
    o = (14.5, 17.5)
    p = lambda a, b: along(o, a, b)
    wrap = [p(-3 + 4.2 * math.cos(t / 12 * math.tau), 3.6 + 3.2 * math.sin(t / 12 * math.tau)) for t in range(13)]
    c.tube(wrap, 1.2, "brass")
    c.tube([p(-13, 0), p(4, 0)], 1.4, "brass")
    bell(c, p, 3, 14, 0, 1.5, 6.6)
    c.tube([p(-16, 0), p(-12.6, 0)], 1.0, "silver", 1.6)
    for a in (-5.6, -3.0, -0.4):
        c.tube([p(a, -2.6), p(a, 3)], 1.05, "silver")
        c.tube([p(a, -3.2), p(a, -4.6)], 0.6, "silver")
        c.ellipse(*p(a, -5.0), 1.2, 1.2, "silver", base=3.0)
    c.outline()
    return c


def flute():
    """A silver flute along the diagonal: the crown and the lip plate up on
    the right, its keys down its length, the foot down on the left."""
    c = Canvas()
    c.tube([(3, 29), (28.5, 3.5)], 1.45, "silver")
    c.tube([(27.5, 4.5), (30, 2)], 1.6, "silver", 1.6)
    # The lip plate and its hole, the joints' rings.
    c.ellipse(24, 8, 2.6, 1.7, "silver", angle=math.radians(-45), base=3.6)
    c.ellipse(24.4, 7.6, 1.3, 0.8, "hole", angle=math.radians(-45), level=0)
    for x in (21, 8):
        c.tube([(x + 0.5, 32 - x - 0.5), (x - 0.5, 32 - x + 0.5)], 1.75, "silver", base=3.0)
    # The keys, open rings on its top side.
    for k in range(6):
        x = 18.5 - 2.3 * k
        c.ellipse(x - 0.8, 32 - x - 1.6, 1.25, 1.25, "silver", level=4)
        c.put(int(x - 0.8), int(32 - x - 1.6), "hole", 1)
    c.outline()
    return c


def clarinet():
    """A black clarinet along the diagonal: its mouthpiece up on the right,
    the silver rings and keys, the bell down on the left."""
    c = Canvas()
    c.tube([(26.5, 5.5), (7, 25)], 1.4, "black")
    c.tube([(9, 23), (4.5, 27.5), (3, 29)], [1.5, 2.4, 3.2], "black")
    c.tube([(26.5, 5.5), (29.5, 2.5)], 1.3, "black", 0.8)
    for x in (26.2, 22, 15.5, 8.4):
        c.tube([(x + 0.4, 32 - x - 0.4), (x - 0.4, 32 - x + 0.4)], 1.55, "silver")
    for k in range(6):
        x = 20 - 2.2 * k
        c.ellipse(x - 1.2, 32 - x - 1.2, 0.8, 0.8, "silver", base=3.0)
    c.outline()
    return c


def marimba():
    """A carried marimba from the front, a little above: rosewood bars, the
    sharps behind on their rail and the naturals in front, shorter toward
    the high notes, the resonators hanging under them, and its two yarn
    mallets."""
    c = Canvas()
    # The resonators under the front rail, longer on the left.
    for k, x in enumerate(range(3, 29, 5)):
        c.box(x, 24, x + 3, 31 - k // 2, "silver", 2)
        c.box(x, 24, x + 1, 31 - k // 2, "silver", 3)
    c.box(1, 22, 31, 24, "black", 2)
    c.box(1, 22, 31, 23, "black", 3)
    # The sharps on their rail, then the naturals.
    c.box(3, 10, 29, 11, "black", 2)
    for k in (0, 1, 3, 4, 5):
        x = 4 + 4 * k
        top = 4 + k // 2
        c.box(x, top, x + 3, 10, "wood", 2)
        c.box(x, top, x + 3, top + 1, "wood", 3)
    for k in range(7):
        x = 2 + 4 * k
        top = 12 + k * 2 // 3
        c.box(x, top, x + 3, 22, "wood", 2)
        c.box(x, top, x + 3, top + 1, "wood", 4)
        c.box(x, top + 1, x + 1, 22, "wood", 3)
    # Two mallets from above, their yarn heads on the naturals.
    for top, head in (((8.5, 0.5), (10.5, 15)), ((23.5, 0.5), (21.5, 16))):
        c.tube([top, head], 0.65, "wood", base=3.6)
        c.ellipse(*head, 2.5, 2.2, "cap_red", base=2.6)
    c.outline()
    return c


INSTRUMENTS = {
    "trumpet": trumpet,
    "trombone": trombone,
    "euphonium": euphonium,
    "sousaphone": sousaphone,
    "alto_sax": alto_sax,
    "snare_drum": snare_drum,
    "bass_drum": bass_drum,
    "tambourine": tambourine,
    "maracas": maracas,
    "triangle": triangle,
    "claves": claves,
    "guiro": guiro,
    "tenor_sax": tenor_sax,
    "baritone_sax": baritone_sax,
    "mellophone": mellophone,
    "flute": flute,
    "clarinet": clarinet,
    "marimba": marimba,
}


# ---- The drums' accessories ----


def cymbal(c, cx, cy, rx, ry, base=2.4):
    """A cymbal a little from above: the disc, its bell, a lathe ring."""
    c.ellipse(cx, cy, rx, ry, "brass", base=base)
    c.ellipse(cx, cy, rx * 0.62, ry * 0.62, "brass", base=base + 0.4, gain=1.2)
    c.ellipse(cx, cy - 0.5, rx * 0.22, ry * 0.4, "brass", base=3.2)


def stand(c, x, top, bottom):
    c.tube([(x, top), (x, bottom)], 0.7, "silver")
    c.box(int(x) - 2, bottom - 2, int(x) + 3, bottom, "black", 2)


def cowbell():
    """A black cowbell, its mouth down, on its clamp."""
    c = Canvas()
    c.box(13, 3, 19, 7, "silver", 3)
    c.tube([(16, 8), (16, 25)], [3.6, 7.2], "black", base=2.4)
    c.ellipse(16, 25.5, 7.4, 2.4, "silver", base=2.6)
    c.ellipse(16, 25.5, 6.2, 1.5, "hole", hollow=True)
    c.outline()
    return c


def crash_cymbal():
    c = Canvas()
    stand(c, 16, 14, 31)
    cymbal(c, 16, 12, 14, 6)
    c.outline()
    return c


def ride_cymbal():
    c = Canvas()
    stand(c, 16, 16, 31)
    cymbal(c, 16, 13, 15.5, 7, base=2.0)
    c.outline()
    return c


def hi_hat():
    """Two cymbals face to face on their rod."""
    c = Canvas()
    stand(c, 16, 6, 31)
    cymbal(c, 16, 16, 12, 4.5)
    cymbal(c, 16, 11, 12, 4.5, base=2.8)
    c.tube([(16, 3), (16, 11)], 0.6, "silver")
    c.outline()
    return c


def splash_cymbal():
    c = Canvas()
    stand(c, 16, 16, 31)
    cymbal(c, 16, 14, 9.5, 4.5, base=2.7)
    c.outline()
    return c


def woodblock():
    """A block of wood with its slot."""
    c = Canvas()
    for depth in range(4, 0, -1):
        c.box(4 + depth, 10 + depth, 26 + depth, 22 + depth, "wood", 1)
    c.box(4, 10, 26, 22, "wood", 3)
    c.box(4, 10, 26, 11, "wood", 4)
    c.box(7, 15, 23, 17, "hole", 1)
    c.outline()
    return c


def jingle_ring():
    """A half ring of black plastic and its jingles."""
    c = Canvas()
    ring = [(16 + 12 * math.cos(t / 10 * math.pi), 9 + 13 * math.sin(t / 10 * math.pi)) for t in range(11)]
    c.tube(ring, 1.6, "black")
    for t in (1.5, 3.5, 5, 6.5, 8.5):
        a = t / 10 * math.pi
        c.ellipse(16 + 12 * math.cos(a), 9 + 13 * math.sin(a), 2.0, 1.5, "silver", base=3.0)
    c.outline()
    return c


def agogo():
    """Two bells, a big and a small, on one bent rod."""
    c = Canvas()
    c.tube([(9, 4), (9, 2), (23, 2), (23, 6)], 0.8, "silver")
    c.tube([(9, 5), (9, 28)], [1.5, 5.5], "silver", base=2.2)
    c.ellipse(9, 28, 5.5, 1.6, "hole", hollow=True)
    c.tube([(23, 7), (23, 24)], [1.4, 4.4], "silver", base=2.6)
    c.ellipse(23, 24, 4.4, 1.3, "hole", hollow=True)
    c.outline()
    return c


ACCESSORIES = {
    "cowbell": cowbell,
    "crash_cymbal": crash_cymbal,
    "ride_cymbal": ride_cymbal,
    "hi_hat": hi_hat,
    "splash_cymbal": splash_cymbal,
    "woodblock": woodblock,
    "jingle_ring": jingle_ring,
    "agogo": agogo,
}


# ---- Wear ----


def dented(base, name, heavy):
    """Dents in the metal (shadowed toward the light, lit away from it);
    heavily worn, green patina, nicks in the outline and torn drum heads."""
    c = base.copy()
    rand = random.Random(f"{name}-{heavy}")
    metal = [(x, y) for y in range(SIZE) for x in range(SIZE) if c.mat[y][x] in METALS and c.lvl[y][x] > 0]
    for _ in range(6 if heavy else 3):
        if not metal:
            break
        dx0, dy0 = rand.choice(metal)
        radius = rand.uniform(1.6, 2.4)
        for y in range(SIZE):
            for x in range(SIZE):
                if c.mat[y][x] not in METALS or c.lvl[y][x] == 0:
                    continue
                ox, oy = x - dx0, y - dy0
                d = math.hypot(ox, oy)
                if d > radius:
                    continue
                toward = ox * LIGHT[0] + oy * LIGHT[1]
                step = -2 if d < radius / 2 and toward >= 0 else -1 if toward >= 0 else 1
                c.lvl[y][x] = max(1, min(4, c.lvl[y][x] + step))
    heads = [(x, y) for y in range(SIZE) for x in range(SIZE) if c.mat[y][x] == "head" and c.lvl[y][x] > 0]
    for _ in range((3 if heavy else 1) if heads else 0):
        x, y = rand.choice(heads)
        for _ in range(rand.randint(4, 7)):
            if c.mat[y][x] == "head":
                c.mat[y][x], c.lvl[y][x] = "hole", 1
            x += rand.choice((-1, 0, 1))
            y += rand.choice((-1, 1))
            if not (0 <= x < SIZE and 0 <= y < SIZE):
                break
    if not heavy:
        return c
    if heads:
        x, y = rand.choice(heads)
        for i in range(-2, 3):
            for px, py in ((x + i, y + i), (x + i, y - i)):
                if 0 <= px < SIZE and 0 <= py < SIZE and c.mat[py][px] is not None:
                    c.mat[py][px], c.lvl[py][px] = "tape", 3 - (i == 0)
    for y in range(SIZE):
        for x in range(SIZE):
            if c.mat[y][x] == "brass" and 0 < c.lvl[y][x] <= 2 and rand.random() < 0.22:
                c.mat[y][x] = "patina"
    edge = [(x, y) for y in range(SIZE) for x in range(SIZE) if c.mat[y][x] in METALS and c.lvl[y][x] == 0]
    for x, y in rand.sample(edge, min(4, len(edge))):
        c.mat[y][x] = None
    c.outline()
    return c


# ---- The bottle cap ----


def bottle_cap():
    """A crown cap, tilted: its green top with a white ring and a red
    middle, and the crimped skirt under it."""
    c = Canvas()
    cx, cy, rx, ry = 16, 12.5, 11.5, 6.5
    angle = math.radians(-12)
    co, si = math.cos(angle), math.sin(angle)
    flutes = 21
    # The skirt, from its serrated bottom edge up, its flutes light and dark.
    for o in range(7, 0, -1):
        for y in range(SIZE):
            for x in range(SIZE):
                dx, dy = x + 0.5 - cx, y + 0.5 - cy - o
                u, v = (dx * co + dy * si) / rx, (-dx * si + dy * co) / ry
                if u * u + v * v > 1:
                    continue
                flute = int((math.atan2(v, u) / math.tau + 1) * flutes) % flutes
                if o == 7 and flute % 2:
                    continue
                facing = u * LIGHT[0] * 1.3 + 0.2
                level = round(2.0 + 1.4 * facing + (0.8 if flute % 2 else -0.6))
                c.put(x, y, "green", level)
    # The top, with its rolled lip, then the white ring and the red middle.
    for y in range(SIZE):
        for x in range(SIZE):
            dx, dy = x + 0.5 - cx, y + 0.5 - cy
            u, v = (dx * co + dy * si) / rx, (-dx * si + dy * co) / ry
            d = math.hypot(u, v)
            if d > 1:
                continue
            if d > 0.86:
                c.put(x, y, "green", 3 if (u + v) < 0 else 2)
            elif 0.5 < d < 0.7:
                c.put(x, y, "white", 3 if (u + v) < 0.2 else 2)
            elif d <= 0.32:
                c.put(x, y, "cap_red", 3 if (u + v) < 0 else 2)
            else:
                c.put(x, y, "green", 2)
    for x, y in ((9, 10), (10, 9), (11, 9)):
        c.put(x, y, "white", 4)
    c.outline()
    return c


def hat():
    """The hat held out for coins: a felt hat upside down, its brim up, two
    caps in the hollow."""
    c = Canvas()
    # The crown under the brim, round at the bottom, with its band.
    c.ellipse(16, 21, 10.5, 7.5, "wood", base=2.0)
    for x in range(6, 27):
        u = (x + 0.5 - 16) / 10.5
        if abs(u) < 1:
            low = int(21 + 2.6 * (1 - u * u) ** 0.5)
            for y in (low, low + 1):
                c.put(x, y, "cap_red", 3 if x < 11 else 1 if x > 20 else 2)
    # The brim, the hollow, then the caps lying in it.
    c.ellipse(16, 13.5, 15, 8.5, "wood", base=2.6, gain=1.2)
    c.ellipse(16, 13.5, 11, 5.5, "hole", base=2.0, hollow=True)
    for x, y in ((12, 14.5), (20, 13)):
        c.ellipse(x, y, 4.4, 3, "green", level=0)
        c.ellipse(x, y - 0.4, 3.6, 2.3, "green", base=2.8)
        c.ellipse(x, y - 0.4, 2.3, 1.4, "white", level=3)
        c.ellipse(x, y - 0.4, 1.1, 0.8, "cap_red", level=2)
    c.outline()
    return c


def beer():
    """A brown lager bottle, leaning a little: its cap, its long neck and a
    white label with a red band."""
    c = Canvas()
    lean = math.radians(14)
    top, bottom = (19.5, 2.5), (12.5, 30)
    axis = (bottom[0] - top[0], bottom[1] - top[1])
    length = math.hypot(*axis)
    ux, uy = axis[0] / length, axis[1] / length

    def at(t):
        return (top[0] + ux * t * length, top[1] + uy * t * length)

    # The body and shoulder, the neck, then the crown cap.
    c.tube([at(0.45), at(0.93)], 5.6, "glass")
    c.tube([at(0.3), at(0.45)], [2.0, 5.6], "glass")
    c.tube([at(0.06), at(0.3)], 1.9, "glass")
    c.ellipse(*at(0.03), 2.6, 1.6, "green", angle=lean, base=2.6)
    c.ellipse(*at(0.0), 2.2, 1.1, "green", angle=lean, base=3.2)
    # The label: white, a red band across it.
    for y in range(SIZE):
        for x in range(SIZE):
            t = ((x + 0.5 - top[0]) * ux + (y + 0.5 - top[1]) * uy) / length
            if c.mat[y][x] == "glass" and 0.58 < t < 0.82:
                side = (x + 0.5 - top[0]) * uy - (y + 0.5 - top[1]) * ux
                level = 3 if side > 1.5 else 2
                c.put(x, y, "cap_red" if 0.66 < t < 0.72 else "white", level)
    # A shine down the glass's lit side, above and below the label.
    for t in (0.14, 0.2, 0.26, 0.5, 0.54, 0.86, 0.9):
        x, y = at(t)
        offset = 1.0 if t < 0.3 else 3.6
        c.put(int(x - offset * uy), int(y + offset * ux), "white", 4)
    c.outline()
    return c


# ---- The scores ----


def score_sheet(written):
    """A sheet of music paper, its corner curled: five-line staves, and
    notes on them when written."""
    c = Canvas()
    for y in range(3, 29):
        for x in range(5, 27):
            # The bottom right corner curls up.
            if x + y > 50:
                continue
            c.put(x, y, "paper", 3 if (x + y) % 9 else 2)
    for x, y in ((25, 25), (24, 26), (25, 26), (26, 24)):
        c.put(x, y, "paper", 1)
    for top in (6, 15):
        for line in range(5):
            for x in range(7, 25):
                if x + top + 2 * line <= 48:
                    c.put(x, top + 2 * line, "ink", 4)
    if written:
        # A clef's stroke, then a few notes and their stems.
        for y in range(5, 15):
            c.put(8, y, "ink", 0)
        for y in range(14, 24):
            c.put(8, y, "ink", 0)
        for x, y in ((11, 9), (14, 7), (17, 10), (20, 8), (12, 18), (15, 20), (18, 17)):
            c.put(x, y, "ink", 0)
            c.put(x + 1, y, "ink", 0)
            for stem in range(1, 5):
                c.put(x + 1, y - stem, "ink", 1)
    c.outline()
    return c


def old_score():
    """A score found in an old house: the sheet yellowed, torn at its
    edges and stained, the staves faded, a few notes still there."""
    rng = random.Random(11)
    c = Canvas()
    for y in range(3, 29):
        for x in range(5, 27):
            if x + y > 50 or x + y < 11:
                continue
            ragged = x in (5, 26) or y in (3, 28)
            if ragged and rng.random() < 0.4:
                continue
            c.put(x, y, "old_paper", 3 if (x + y) % 7 else 2)
    for x, y in ((25, 25), (24, 26), (25, 26), (26, 24)):
        c.put(x, y, "old_paper", 1)
    for y in range(SIZE):
        for x in range(SIZE):
            if math.dist((x + 0.5, y + 0.5), (19.5, 21.5)) <= 3.6 and c.mat[y][x]:
                c.put(x, y, "old_paper", 2)
    for top in (6, 15):
        for line in range(5):
            y = top + 2 * line
            for x in range(7, 25):
                if x + y <= 48 and c.mat[y][x] and rng.random() > 0.1:
                    c.put(x, y, "sepia", 3)
    for x, y in ((10, 9), (13, 11), (17, 8), (21, 10), (11, 18), (15, 20), (19, 17)):
        c.put(x, y, "sepia", 0)
        c.put(x + 1, y, "sepia", 0)
        for stem in range(1, 4):
            c.put(x + 1, y - stem, "sepia", 1)
    c.outline()
    return c


def score_seal():
    """A round wax seal, in greys: the game tints it."""
    c = Canvas()
    c.ellipse(9.5, 24.5, 5.2, 5.2, "seal", base=2.4)
    for x, y in ((8, 23), (9, 23), (10, 24), (9, 25), (11, 26)):
        c.put(x, y, "seal", 1)
    c.outline()
    return c


def score_mark(rows):
    """An instrument's texture at half size, in the score's bottom right."""
    mark = [[(0, 0, 0, 0)] * SIZE for _ in range(SIZE)]
    for y in range(16):
        for x in range(16):
            block = [rows[2 * y + j][2 * x + i] for j in (0, 1) for i in (0, 1)]
            solid = [p for p in block if p[3]]
            if len(solid) < 2:
                continue
            colour = tuple(sum(p[k] for p in solid) // len(solid) for k in range(3))
            mark[y + 15][x + 15] = colour + (255,)
    return mark


# ---- Files ----


def png(rows):
    height, width = len(rows), len(rows[0])

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    raw = b"".join(b"\0" + bytes(v for px in row for v in px) for row in rows)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def enlarged(textures, columns, scale, gap=4):
    """A sheet of textures, enlarged, on the grey of an inventory slot."""
    cell = SIZE * scale + gap * 2
    rows_count = (len(textures) + columns - 1) // columns
    sheet = [[(139, 139, 139, 255)] * (cell * columns) for _ in range(cell * rows_count)]
    for n, rows in enumerate(textures):
        ox, oy = n % columns * cell + gap, n // columns * cell + gap
        for y in range(SIZE * scale):
            for x in range(SIZE * scale):
                px = rows[y // scale][x // scale]
                if px[3]:
                    sheet[oy + y][ox + x] = px
    return sheet


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    sheet = []
    for name, draw in INSTRUMENTS.items():
        new = draw()
        for suffix, canvas in (
            ("", new),
            ("_dented", dented(new, name, False)),
            ("_very_dented", dented(new, name, True)),
        ):
            rows = canvas.rgba()
            (OUT / f"{name}{suffix}.png").write_bytes(png(rows))
            sheet.append(rows)
    extras = []
    for name, draw in ACCESSORIES.items():
        rows = draw().rgba()
        (OUT / f"{name}.png").write_bytes(png(rows))
        extras.append(rows)
    cap = bottle_cap().rgba()
    (OUT / "bottle_cap.png").write_bytes(png(cap))
    headgear = hat().rgba()
    (OUT / "hat.png").write_bytes(png(headgear))
    bottle = beer().rgba()
    (OUT / "beer.png").write_bytes(png(bottle))
    blank = score_sheet(False).rgba()
    written = score_sheet(True).rgba()
    seal = score_seal().rgba()
    old = old_score().rgba()
    (OUT / "blank_score.png").write_bytes(png(blank))
    (OUT / "old_score.png").write_bytes(png(old))
    (OUT / "score.png").write_bytes(png(written))
    (OUT / "score_seal.png").write_bytes(png(seal))
    marks = []
    for name, draw in INSTRUMENTS.items():
        mark = score_mark(draw().rgba())
        (OUT / f"score_mark_{name}.png").write_bytes(png(mark))
        marks.append(mark)
    if "--apercu" in sys.argv:
        out = Path(sys.argv[sys.argv.index("--apercu") + 1])
        out.mkdir(parents=True, exist_ok=True)
        sheet += extras + [cap, bottle, headgear]
        (out / "instruments-planche.png").write_bytes(png(enlarged(sheet, 3, 8)))
        # The scores, their seal tinted red, each instrument on one.
        red = (176, 48, 42)
        scores = [blank, old]
        for mark in marks:
            layers = [written, [[(px[0] * red[0] // 255, px[1] * red[1] // 255, px[2] * red[2] // 255, px[3])
                                 for px in row] for row in seal], mark]
            scores.append([[next((l[y][x] for l in reversed(layers) if l[y][x][3]), (0, 0, 0, 0))
                            for x in range(SIZE)] for y in range(SIZE)])
        (out / "partitions.png").write_bytes(png(enlarged(scores, 4, 8)))
        (out / "capsule.png").write_bytes(png(enlarged([cap], 1, 16, 8)))
        (out / "biere.png").write_bytes(png(enlarged([bottle], 1, 16, 8)))


if __name__ == "__main__":
    main()
