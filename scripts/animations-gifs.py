#!/usr/bin/env python3
"""Draws the animations mod's poses without the game, to judge them: a GIF per
scene (three-quarter front and side by side, on a checkered floor with the
footprints of the feet), the dances on one board, and a web page to turn
around them. With ffmpeg, an MP4 per scene too.

    python3 scripts/animations-gifs.py POSES.json OUT

POSES.json is what both/animations writes (`scripts/animations-gifs.sh OUT`
runs both). Also prints what it measures in each scene: how fast a foot on
the ground slides, how far the arms go into the body, the jumps between
frames and at the loop, and where the dances bounce against the beat.
"""
import json
import math
import shutil
import subprocess
import sys
from pathlib import Path

PAGE = Path(__file__).resolve().with_name("animations-page.html")
PARTS = ["head", "body", "right_arm", "left_arm", "right_leg", "left_leg"]
# A player is drawn at 15/16, its feet 24 texels below the model's origin.
SCALE = 0.9375

# ---- The player's model ----

# Each part's box from its pivot (corner, size) in texels, as
# both/animations/src/model.rs builds them, and the height of the joint an arm
# or a leg bends at.
BOXES = {
    "head": ((-4, -8, -4), (8, 8, 8)),
    "body": ((-4, 0, -2), (8, 12, 4)),
    "right_arm": ((-3, -2, -2), (4, 12, 4)),
    "left_arm": ((-1, -2, -2), (4, 12, 4)),
    "right_leg": ((-2, 0, -2), (4, 12, 4)),
    "left_leg": ((-2, 0, -2), (4, 12, 4)),
}
JOINTS = {"right_arm": 4, "left_arm": 4, "right_leg": 6, "left_leg": 6}
# A plain skin of our own: the colors down each part (from y, to y, color).
BANDS = {
    "head": [(-8, -6, "hair"), (-6, 0, "skin")],
    "body": [(0, 12, "shirt")],
    "right_arm": [(-2, 2, "shirt"), (2, 10, "skin")],
    "left_arm": [(-2, 2, "sleeve"), (2, 10, "skin")],
    "right_leg": [(0, 9, "pants"), (9, 12, "shoes")],
    "left_leg": [(0, 9, "trousers"), (9, 12, "shoes")],
}
# Left and right differ a little, to tell them apart.
MATERIALS = {
    "skin": (196, 146, 108),
    "hair": (70, 46, 28),
    "shirt": (38, 150, 150),
    "sleeve": (26, 112, 124),
    "pants": (60, 72, 168),
    "trousers": (40, 46, 116),
    "shoes": (80, 80, 84),
    "white": (250, 250, 250),
    "eye": (60, 70, 170),
    "mouth": (120, 66, 50),
}
# Eyes and mouth on the face, (x from, x to, y from, y to, color).
FACE = [(-3, -2, -4, -3, "white"), (-2, -1, -4, -3, "eye"), (1, 2, -4, -3, "eye"),
        (2, 3, -4, -3, "white"), (-1, 1, -2, -1, "mouth")]


def turn(r):
    """`ModelPart`'s turn: about z, then y, then x (a 3x3 matrix)."""
    sx, cx = math.sin(r[0]), math.cos(r[0])
    sy, cy = math.sin(r[1]), math.cos(r[1])
    sz, cz = math.sin(r[2]), math.cos(r[2])
    return [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]


def apply(m, v):
    return [m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
            m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
            m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2]]


class Part:
    """A part posed: where a point of its box (texels, from its pivot) ends up
    in the world (blocks, +y up), its lower half bent as the mod bends it."""

    def __init__(self, name, pose, at):
        self.name = name
        self.pivot, self.m, self.bend = pose[0:3], turn(pose[3:6]), pose[6]
        self.at = at
        corner, size = BOXES[name]
        self.top, self.bottom = corner[1], corner[1] + size[1]
        self.joint = JOINTS.get(name)

    def bent(self, x, y, z):
        """`model.rs`'s `bent`: below the joint turned by the bend about x, on
        it by half. A point between the joint and an end lies on the face
        between them (the mod cuts the box only there)."""
        j = self.joint
        if j is None or y < j - 1e-3:
            return [x, y, z]
        if y > j + 1e-3 and y < self.bottom - 1e-3:
            a, b = self.bent(x, j, z), self.bent(x, self.bottom, z)
            k = (y - j) / (self.bottom - j)
            return [a[i] + (b[i] - a[i]) * k for i in range(3)]
        angle = self.bend if y > j + 1e-3 else self.bend / 2
        s, c = math.sin(angle), math.cos(angle)
        return [x, j + (y - j) * c - z * s, (y - j) * s + z * c]

    def world(self, x, y, z):
        p = apply(self.m, self.bent(x, y, z))
        mx, my, mz = (self.pivot[i] + p[i] for i in range(3))
        return (self.at[0] + SCALE * mx / 16, self.at[1] - SCALE * (my / 16 - 1.501),
                self.at[2] - SCALE * mz / 16)

    def quads(self):
        """The faces, as (four corners, color, center of the box they close)."""
        (x0, _, z0), (w, _, d) = BOXES[self.name]
        x1, z1 = x0 + w, z0 + d
        out = []
        cuts = sorted({b for band in BANDS[self.name] for b in band[:2]} | ({self.joint} - {None}))
        color = {}
        for y0, y1, c in BANDS[self.name]:
            for a, b in zip(cuts, cuts[1:]):
                if y0 <= a and b <= y1:
                    color[a] = c
        for a, b in zip(cuts, cuts[1:]):
            c = color[a]
            p = {(i, j, k): self.world((x0, x1)[i], (a, b)[j], (z0, z1)[k])
                 for i in (0, 1) for j in (0, 1) for k in (0, 1)}
            center = [sum(v[n] for v in p.values()) / 8 for n in range(3)]
            back = "hair" if self.name == "head" else c
            out += [
                ([p[0, 0, 0], p[1, 0, 0], p[1, 1, 0], p[0, 1, 0]], c, center),
                ([p[0, 0, 1], p[1, 0, 1], p[1, 1, 1], p[0, 1, 1]], back, center),
                ([p[0, 0, 0], p[0, 0, 1], p[0, 1, 1], p[0, 1, 0]], c, center),
                ([p[1, 0, 0], p[1, 0, 1], p[1, 1, 1], p[1, 1, 0]], c, center),
            ]
            if a == self.top:
                out.append(([p[0, 0, 0], p[1, 0, 0], p[1, 0, 1], p[0, 0, 1]], BANDS[self.name][0][2], center))
            if b == self.bottom:
                out.append(([p[0, 1, 0], p[1, 1, 0], p[1, 1, 1], p[0, 1, 1]], c, center))
        if self.name == "head":
            head = self.world(0, -4, 0)
            for fx0, fx1, fy0, fy1, c in FACE:
                out.append(([self.world(fx0, fy0, -4.05), self.world(fx1, fy0, -4.05),
                             self.world(fx1, fy1, -4.05), self.world(fx0, fy1, -4.05)], c, head))
        return out


def posed(frame):
    return [Part(name, frame["parts"][name]["pivot"] + frame["parts"][name]["turn"]
                 + [frame["parts"][name]["bend"]], frame["at"]) for name in PARTS]


# ---- Drawing ----

def unit(v):
    n = math.sqrt(sum(c * c for c in v)) or 1
    return [c / n for c in v]


# The game's two entity lights, 40 % ambient.
L0, L1 = unit((0.2, 1.0, -0.7)), unit((-0.2, 1.0, 0.7))
SHADES = 12
FIXED = {
    "sky": (196, 210, 226), "light": (128, 170, 98), "dark": (110, 150, 84), "shadow": (84, 110, 70),
    "text": (30, 30, 40), "bar": (232, 232, 236), "beat": (230, 90, 40), "off": (190, 190, 196),
    "right": (200, 40, 40), "left": (40, 60, 200), "line": (98, 134, 76),
}
COLORS = list(FIXED) + [f"{m}{s}" for m in MATERIALS for s in range(SHADES)]
INDEX = {name: i for i, name in enumerate(COLORS)}
CLEAR = 255
PALETTE = [FIXED[n] for n in FIXED] + [
    tuple(int(c * (0.4 + 0.6 * s / (SHADES - 1))) for c in MATERIALS[m]) for m in MATERIALS for s in range(SHADES)
]
PALETTE += [(0, 0, 0)] * (256 - len(PALETTE))


def shade(n):
    d = max(0.0, sum(a * b for a, b in zip(n, L0))) + max(0.0, sum(a * b for a, b in zip(n, L1)))
    return round(min(1.0, d) * (SHADES - 1))


class Camera:
    """An orthographic view turned `yaw` degrees about the player (0 in front
    of it, 90 on its right), raised `pitch`, `scale` pixels a block."""

    def __init__(self, yaw, pitch, scale, size, height):
        a, b = math.radians(yaw), math.radians(pitch)
        right = [math.cos(a), 0, -math.sin(a)]
        back = [math.sin(a), 0, math.cos(a)]
        up = [-back[0] * math.sin(b), math.cos(b), -back[2] * math.sin(b)]
        eye = [back[0] * math.cos(b), math.sin(b), back[2] * math.cos(b)]
        self.rows = [right, up, eye]
        self.scale, self.w, self.h = scale, size[0], size[1]
        # The player's feet stand this far up from the bottom.
        self.height = height

    def view(self, p, target):
        d = [p[0] - target[0], p[1], p[2] - target[2]]
        v = apply(self.rows, d)
        return (self.w / 2 + v[0] * self.scale, self.h - self.height - v[1] * self.scale, -v[2])

    def ground(self, sx, sy, target):
        """The floor's point at a pixel."""
        vx = (sx - self.w / 2) / self.scale
        vy = (self.h - self.height - sy) / self.scale
        r, u, e = self.rows
        # p = vx r + vy u + vz e, with p.y = 0.
        vz = -(vx * r[1] + vy * u[1]) / e[1]
        return (target[0] + vx * r[0] + vy * u[0] + vz * e[0], target[2] + vx * r[2] + vy * u[2] + vz * e[2])


class Canvas:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.px = bytearray([INDEX["sky"]]) * (w * h)
        self.depth = [math.inf] * (w * h)

    def polygon(self, pts, color):
        """A flat convex polygon of (x, y, depth), depth tested."""
        w = self.w
        (ax, ay, ad), (bx, by, bd), (cx, cy, cd) = pts[0], pts[1], pts[2]
        area = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay)
        if abs(area) < 1e-9:
            return
        # The depth's slope across and down the screen.
        ddx = ((bd - ad) * (cy - ay) - (cd - ad) * (by - ay)) / area
        ddy = ((cd - ad) * (bx - ax) - (bd - ad) * (cx - ax)) / area
        ys = [p[1] for p in pts]
        edges = list(zip(pts, pts[1:] + pts[:1]))
        px, depth = self.px, self.depth
        for y in range(max(0, math.ceil(min(ys) - 0.5)), min(self.h - 1, math.floor(max(ys) - 0.5)) + 1):
            sy = y + 0.5
            xs = [p[0] + (sy - p[1]) * (q[0] - p[0]) / (q[1] - p[1])
                  for p, q in edges if (p[1] <= sy) != (q[1] <= sy)]
            if len(xs) < 2:
                continue
            x0, x1 = max(0, math.ceil(min(xs) - 0.5)), min(w - 1, math.floor(max(xs) - 0.5))
            d = ad + (x0 + 0.5 - ax) * ddx + (sy - ay) * ddy
            row = y * w
            for i in range(row + x0, row + x1 + 1):
                if d < depth[i]:
                    depth[i] = d
                    px[i] = color
                d += ddx

    def dot(self, x, y, color, r=1):
        for j in range(int(y) - r + 1, int(y) + r):
            for i in range(int(x) - r + 1, int(x) + r):
                if 0 <= i < self.w and 0 <= j < self.h:
                    self.px[j * self.w + i] = color

    def text(self, s, x, y, color=INDEX["text"], scale=1):
        for ch in s.upper():
            glyph = FONT.get(ch, FONT[" "])
            for n, bit in enumerate(glyph):
                if bit == "1":
                    for dy in range(scale):
                        for dx in range(scale):
                            i, j = x + (n % 3) * scale + dx, y + (n // 3) * scale + dy
                            if 0 <= i < self.w and 0 <= j < self.h:
                                self.px[j * self.w + i] = color
            x += 4 * scale

    def paste(self, other, x, y):
        for j in range(other.h):
            self.px[(y + j) * self.w + x:(y + j) * self.w + x + other.w] = other.px[j * other.w:(j + 1) * other.w]


class Floor:
    """The checkered floor around the player (half-block squares), drawn once
    and slid under the camera as the player moves: the camera follows it."""

    def __init__(self, cam, radius=2.0):
        self.cam = cam
        # How far the pattern can slide, in pixels (it repeats every block).
        step = [cam.view(p, (0, 0, 0))[:2] for p in ((1, 0, 0), (0, 0, 1), (0, 0, 0))]
        self.mx = math.ceil(abs(step[0][0] - step[2][0]) + abs(step[1][0] - step[2][0])) + 1
        self.my = math.ceil(abs(step[0][1] - step[2][1]) + abs(step[1][1] - step[2][1])) + 1
        self.bw = cam.w + 2 * self.mx
        light, dark, line = INDEX["light"], INDEX["dark"], INDEX["line"]
        self.pattern = bytearray()
        for y in range(cam.h + 2 * self.my):
            for x in range(self.bw):
                gx, gz = cam.ground(x - self.mx + 0.5, y - self.my + 0.5, (0, 0, 0))
                fx, fz = gx % 1.0, gz % 1.0
                if min(fx, 1 - fx, fz, 1 - fz) * cam.scale < 0.6:
                    self.pattern.append(line)
                else:
                    self.pattern.append(light if (int(gx * 2) + int(gz * 2) + (gx < 0) + (gz < 0)) % 2 else dark)
        # Where the floor shows on screen, row by row: within `radius` blocks.
        self.spans = []
        for y in range(cam.h):
            xs = [x for x in range(cam.w)
                  if max(map(abs, cam.ground(x + 0.5, y + 0.5, (0, 0, 0)))) <= radius]
            self.spans.append((xs[0], xs[-1] + 1) if xs else None)

    def draw(self, canvas, target):
        cam = self.cam
        # The pattern under target is the one under (target mod 1) moved.
        o = cam.view((target[0] % 1.0, 0, target[2] % 1.0), (0, 0, 0))
        dx = round(o[0] - cam.w / 2)
        dy = round(o[1] - (cam.h - cam.height))
        for y, span in enumerate(self.spans):
            if span:
                src = (y + self.my + dy) * self.bw + self.mx + dx
                canvas.px[y * cam.w + span[0]:y * cam.w + span[1]] = self.pattern[src + span[0]:src + span[1]]


def render(frame, cam, floor, prints=()):
    """One view of a frame: floor, shadow, footprints, the player."""
    c = Canvas(cam.w, cam.h)
    target = frame["at"]
    floor.draw(c, target)
    # A shadow on the floor under the player, under everything else.
    ring = [cam.view((target[0] + 0.3 * math.cos(a), 0, target[2] + 0.3 * math.sin(a)), target)
            for a in (i / 16 * math.tau for i in range(16))]
    c.polygon([(x, y, 1e9) for x, y, _ in ring], INDEX["shadow"])
    for p, side in prints:
        x, y, _ = cam.view((p[0], 0, p[2]), target)
        c.dot(x, y, INDEX[side], 2)
    for part in posed(frame):
        for quad, color, center in part.quads():
            a, b, d = quad[0], quad[1], quad[3]
            n = unit([(b[1] - a[1]) * (d[2] - a[2]) - (b[2] - a[2]) * (d[1] - a[1]),
                      (b[2] - a[2]) * (d[0] - a[0]) - (b[0] - a[0]) * (d[2] - a[2]),
                      (b[0] - a[0]) * (d[1] - a[1]) - (b[1] - a[1]) * (d[0] - a[0])])
            mid = [sum(p[i] for p in quad) / 4 for i in range(3)]
            if sum(n[i] * (mid[i] - center[i]) for i in range(3)) < 0:
                n = [-v for v in n]
            if sum(n[i] * cam.rows[2][i] for i in range(3)) <= 0:
                continue
            c.polygon([cam.view(p, target) for p in quad], INDEX[f"{color}{shade(n)}"])
    return c


# ---- Measures ----

def feet(frame):
    """Each foot's sole corners in the world, right then left."""
    out = []
    for part in posed(frame)[4:]:
        (x0, y0, z0), (w, h, d) = BOXES[part.name]
        out.append([part.world(x, y0 + h, z) for x in (x0, x0 + w) for z in (z0, z0 + d)])
    return out


def footprints(frames):
    """Where a foot stands on the floor, frame by frame: (frame, point, side)."""
    out = []
    for f, frame in enumerate(frames):
        for sole, side in zip(feet(frame), ("right", "left")):
            low = min(sole, key=lambda p: p[1])
            if low[1] < 0.03:
                out.append((f, low, side))
    return out


def slide(frames, fps):
    """How fast a foot on the floor moves along it, in blocks a second, on
    average and at most (a planted foot doesn't), against the player's speed."""
    speeds = []
    for a, b in zip(frames, frames[1:]):
        for sa, sb in zip(feet(a), feet(b)):
            i = min(range(4), key=lambda k: sa[k][1])
            if sa[i][1] < 0.03 and sb[i][1] < 0.03:
                speeds.append(math.hypot(sb[i][0] - sa[i][0], sb[i][2] - sa[i][2]) * fps)
    moved = [math.hypot(b["at"][0] - a["at"][0], b["at"][2] - a["at"][2]) * fps for a, b in zip(frames, frames[1:])]
    return (sum(speeds) / len(speeds) if speeds else 0.0, max(speeds, default=0.0), sum(moved) / max(1, len(moved)))


def inside(part, point):
    """How deep `point` (world) is in `part`'s box (unbent), in texels; 0 out."""
    m = [(point[0] - part.at[0]) * 16 / SCALE,
         -((point[1] - part.at[1]) / SCALE - 1.501) * 16,
         -(point[2] - part.at[2]) * 16 / SCALE]
    local = [m[i] - part.pivot[i] for i in range(3)]
    # The turn's inverse is its transpose.
    local = [sum(part.m[k][i] * local[k] for k in range(3)) for i in range(3)]
    corner, size = BOXES[part.name]
    return max(0.0, min(min(local[i] - corner[i], corner[i] + size[i] - local[i]) for i in range(3)))


def through(frames):
    """How far the arms go into the body or the head, at most (texels), and
    in how many frames, for each arm: from the shoulder's pivot down (above
    it, the arm's end goes into the body as soon as it is raised, in the
    game's own model too)."""
    out = {}
    for arm in ("right_arm", "left_arm"):
        deepest, count = 0.0, 0
        for frame in frames:
            parts = {p.name: p for p in posed(frame)}
            a = parts[arm]
            (x0, y0, z0), (w, h, d) = BOXES[arm]
            pts = [a.world(x0 + w * i / 2, y0 + h * j / 6, z0 + d * k / 2)
                   for i in range(3) for j in range(2, 7) for k in range(3)]
            depth = max(inside(parts[o], p) for o in ("body", "head") for p in pts)
            deepest = max(deepest, depth)
            count += depth > 0.5
        out[arm] = (deepest, count)
    return out


def jumps(frames):
    """The largest turn of a part between two frames, the usual one, and the
    one from the last frame to the first (the loop), in degrees."""
    def angle(a, b):
        return abs((a - b + math.pi) % math.tau - math.pi)

    def change(a, b):
        return math.degrees(max(
            max(angle(a["parts"][n]["turn"][i], b["parts"][n]["turn"][i]) for i in range(3))
            + abs(a["parts"][n]["bend"] - b["parts"][n]["bend"]) for n in PARTS))
    steps = sorted(change(a, b) for a, b in zip(frames, frames[1:]))
    return steps[-1], steps[len(steps) // 2], change(frames[-1], frames[0])


def smoothness(frames, fps, loop):
    """How fast each bone turns at most (degrees a second) and how fast that
    changes (degrees a second squared), and the bone doing it: a jerk shows
    as a sharp change of speed. A dance's frames make a loop."""
    def angles(frame):
        out = {}
        for name, bone in frame["parts"].items():
            for i, r in enumerate(bone["rotation"]):
                out[f"{name}.{'xyz'[i]}"] = r
            if name.endswith(("arm", "leg")):
                out[f"{name}.bend"] = bone["bend"]
        return out
    seq = [angles(f) for f in frames]
    if loop:
        seq = seq + seq[:2]

    def diff(a, b):
        return {k: (b[k] - a[k] + math.pi) % math.tau - math.pi for k in a}
    speeds = [diff(a, b) for a, b in zip(seq, seq[1:])]
    accels = [{k: b[k] - a[k] for k in a} for a, b in zip(speeds, speeds[1:])]

    def most(steps, scale):
        value, bone = max((abs(v), k) for step in steps for k, v in step.items())
        return math.degrees(value) * scale, bone
    return most(speeds, fps), most(accels, fps * fps)


def bounce(frames):
    """Where in its beat a dance is lowest, on average (beats from the beat)."""
    lows = {}
    for frame in frames:
        beat = int(frame["beat"] + 1e-6)
        y = frame["parts"]["root"]["offset"][1]
        if beat not in lows or y > lows[beat][0]:
            lows[beat] = (y, frame["beat"] - beat)
    phases = [p if p < 0.5 else p - 1 for _, p in lows.values()]
    return sum(phases) / len(phases), max(phases), min(phases)


# ---- GIF ----

def lzw(pixels):
    """GIF's LZW, 8-bit codes."""
    out = bytearray()
    bits = count = 0
    size, next_code, table = 9, 258, {}

    def emit(code):
        nonlocal bits, count
        bits |= code << count
        count += size
        while count >= 8:
            out.append(bits & 255)
            bits >>= 8
            count -= 8

    emit(256)
    prefix = pixels[0]
    for p in pixels[1:]:
        key = prefix << 8 | p
        code = table.get(key)
        if code is not None:
            prefix = code
            continue
        emit(prefix)
        if next_code == 4096:
            emit(256)
            size, next_code, table = 9, 258, {}
        else:
            if next_code >= 1 << size:
                size += 1
            table[key] = next_code
            next_code += 1
        prefix = p
    emit(prefix)
    emit(257)
    if count:
        out.append(bits & 255)
    return bytes(out)


def write_gif(path, frames, w, h, fps):
    """Frames of palette indices; each frame only stores what changed."""
    out = bytearray(b"GIF89a")
    out += w.to_bytes(2, "little") + h.to_bytes(2, "little") + bytes([0xF7, 0, 0])
    out += bytes(v for color in PALETTE for v in color)
    out += b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00"
    previous = None
    for n, px in enumerate(frames):
        # Delays in hundredths, keeping time over the frames.
        delay = round((n + 1) * 100 / fps) - round(n * 100 / fps)
        x0, y0, x1, y1 = 0, 0, w, h
        if previous is not None:
            changed = [i for i in range(w * h) if px[i] != previous[i]] or [0]
            ys = [i // w for i in (changed[0], changed[-1])]
            xs = [i % w for i in changed]
            x0, x1, y0, y1 = min(xs), max(xs) + 1, ys[0], ys[1] + 1
        data = bytearray()
        for y in range(y0, y1):
            row = px[y * w + x0:y * w + x1]
            if previous is not None:
                old = previous[y * w + x0:y * w + x1]
                row = bytes(CLEAR if a == b else a for a, b in zip(row, old))
            data += row
        out += b"\x21\xf9\x04" + bytes([0x05 if previous is not None else 0x04]) + delay.to_bytes(2, "little")
        out += bytes([CLEAR, 0])
        out += b"\x2c" + b"".join(v.to_bytes(2, "little") for v in (x0, y0, x1 - x0, y1 - y0)) + b"\x00\x08"
        code = lzw(data)
        for i in range(0, len(code), 255):
            block = code[i:i + 255]
            out += bytes([len(block)]) + block
        out += b"\x00"
        previous = px
    out += b"\x3b"
    Path(path).write_bytes(out)


def write_mp4(path, frames, w, h, fps):
    """The same frames as an H.264 clip, if ffmpeg is there."""
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        return False
    lookup = [bytes(c) for c in PALETTE]
    rgb = b"".join(b"".join(lookup[i] for i in px) for px in frames)
    cmd = [ffmpeg, "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}",
           "-r", str(fps), "-i", "-", "-vf", "scale=iw*2:ih*2:flags=neighbor,pad=ceil(iw/2)*2:ceil(ih/2)*2",
           "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", "-movflags", "+faststart", str(path)]
    return subprocess.run(cmd, input=rgb).returncode == 0


# ---- Scenes ----

FONT = {
    "A": "010101111101101", "B": "110101110101110", "C": "011100100100011", "D": "110101101101110",
    "E": "111100110100111", "F": "111100110100100", "G": "011100101101011", "H": "101101111101101",
    "I": "111010010010111", "J": "001001001101010", "K": "101101110101101", "L": "100100100100111",
    "M": "101111111101101", "N": "110101101101101", "O": "010101101101010", "P": "110101110100100",
    "Q": "010101101110011", "R": "110101110101101", "S": "011100010001110", "T": "111010010010010",
    "U": "101101101101111", "V": "101101101101010", "W": "101101111111101", "X": "101101010101101",
    "Y": "101101010010010", "Z": "111001010100111", "0": "111101101101111", "1": "010110010010111",
    "2": "110001010100111", "3": "110001010001110", "4": "101101111001001", "5": "111100110001110",
    "6": "011100111101111", "7": "111001010010010", "8": "111101111101111", "9": "111101111001110",
    " ": "000000000000000", "-": "000000111000000", ".": "000000000000010", "/": "001001010100100",
    ":": "000010000010000",
}
VIEW = (210, 320)
BAR = 16


def cameras(frames, size):
    """The two views, scaled so the highest point of the scene shows."""
    top = max(p.world(0, BOXES[p.name][0][1], 0)[1] for f in frames[::3] for p in posed(f)[:1])
    scale = min(105, (size[1] - 40) / (top + 0.2))
    return [Camera(yaw, pitch, scale, size, 30) for yaw, pitch in ((-35, 16), (-90, 12))]


def beats(c, frame, x, y):
    """Eight squares, the beat's lit, bright just on it."""
    beat = frame["beat"]
    for i in range(8):
        on = int(beat) % 8 == i
        color = INDEX["beat"] if on and beat % 1 < 0.2 else INDEX["text"] if on else INDEX["off"]
        for j in range(6):
            for k in range(6):
                c.px[(y + j) * c.w + x + i * 8 + k] = color


def scene_frames(scene, fps):
    frames = scene["frames"]
    views = cameras(frames, VIEW)
    floors = [Floor(cam) for cam in views]
    prints = footprints(frames)
    w, h = 2 * VIEW[0] + 2, VIEW[1] + BAR
    out = []
    for f, frame in enumerate(frames):
        page = Canvas(w, h)
        page.px[:] = bytearray([INDEX["bar"]]) * (w * h)
        # The prints of the last second.
        recent = [(p, side) for g, p, side in prints if f - fps <= g <= f]
        for i, (cam, floor) in enumerate(zip(views, floors)):
            page.paste(render(frame, cam, floor, recent), i * (VIEW[0] + 2), BAR)
        page.text(scene["name"], 4, 5)
        page.text(f"{frame['t']:.2f} S", 4 + 4 * (len(scene["name"]) + 2), 5, INDEX["off"])
        if "beat" in frame:
            beats(page, frame, w - 68, 5)
        page.text("3/4", 4, h - 8)
        page.text("PROFIL", VIEW[0] + 6, h - 8)
        out.append(page.px)
    return out, w, h


def board(dances, fps, size=(130, 185)):
    """The dances side by side, six a row, three-quarter front."""
    cols = 6
    rows = (len(dances) + cols - 1) // cols
    w, h = cols * (size[0] + 2), rows * (size[1] + BAR)
    setups = []
    for scene in dances:
        cam = cameras(scene["frames"], size)[0]
        setups.append((scene, cam, Floor(cam, 1.2)))
    out = []
    # Every other frame: the board is big.
    for f in range(0, max(len(s["frames"]) for s in dances), 2):
        page = Canvas(w, h)
        page.px[:] = bytearray([INDEX["bar"]]) * (w * h)
        for n, (scene, cam, floor) in enumerate(setups):
            frame = scene["frames"][f % len(scene["frames"])]
            x, y = n % cols * (size[0] + 2), n // cols * (size[1] + BAR)
            page.paste(render(frame, cam, floor), x, y + BAR)
            page.text(scene["name"], x + 3, y + 5)
            beats(page, frame, x + size[0] - 66, y + 5)
        out.append(page.px)
    return out, w, h


def page(poses, path):
    """The web page, the poses in it."""
    scenes = []
    for s in poses["scenes"]:
        frames = []
        for f in s["frames"]:
            parts = [[round(v, 3) for v in f["parts"][n]["pivot"] + f["parts"][n]["turn"]] + [round(f["parts"][n]["bend"], 3)]
                     for n in PARTS]
            frames.append({"t": f["t"], "at": [round(v, 3) for v in f["at"]], "p": parts,
                           **({"beat": f["beat"]} if "beat" in f else {})})
        scenes.append({"name": s["name"], "dance": s.get("dance", False), "bpm": s.get("bpm"), "frames": frames})
    data = json.dumps({"fps": poses["fps"], "scenes": scenes}, separators=(",", ":"))
    html = PAGE.read_text().replace("/*POSES*/null", data)
    Path(path).write_text(html)


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    poses = json.loads(Path(sys.argv[1]).read_text())
    out = Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    fps = poses["fps"]
    page(poses, out / "animations.html")
    print(f"{out / 'animations.html'}")
    for scene in poses["scenes"]:
        frames = scene["frames"]
        pictures, w, h = scene_frames(scene, fps)
        write_gif(out / f"{scene['name']}.gif", pictures, w, h, fps)
        write_mp4(out / f"{scene['name']}.mp4", pictures, w, h, fps)
        mean, most, speed = slide(frames, fps)
        arms = through(frames)
        most_turn, usual, seam = jumps(frames)
        line = [f"{scene['name']:>13}: {len(frames)} frames"]
        if speed > 0.05:
            line.append(f"feet slide {mean:.2f} b/s (at most {most:.2f}) at {speed:.2f} b/s")
        line.append("arms in the body " + ", ".join(f"{d:.1f} px x{n}" for d, n in arms.values()))
        line.append(f"turns by frame at most {most_turn:.0f} deg (usually {usual:.0f}), loop {seam:.0f}")
        (speed_most, speed_bone), (accel_most, accel_bone) = smoothness(frames, fps, scene.get("dance"))
        line.append(f"turning at most {speed_most:.0f} deg/s ({speed_bone}), "
                    f"speeding up at most {accel_most / 1000:.0f}k deg/s2 ({accel_bone})")
        if scene.get("dance"):
            mean_phase, late, early = bounce(frames)
            line.append(f"lowest {mean_phase:+.2f} beat from the beat ({early:+.2f} to {late:+.2f})")
        print("; ".join(line))
    dances = [s for s in poses["scenes"] if s.get("dance")]
    if dances:
        pictures, w, h = board(dances, fps)
        write_gif(out / "danses.gif", pictures, w, h, fps / 2)


if __name__ == "__main__":
    main()
