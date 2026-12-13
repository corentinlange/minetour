"""The sousaphone's 3D model, texture and pose (see both/instruments/MODELES.md
and trumpet.py).

Worn on the body: (8, 8, 8) is the top of the chest's front, +z ahead, +y
up, +x the player's left. The big loop goes round the torso, tilted: over
the left shoulder, under the right arm. From the shoulder the bell's neck
climbs behind the head's left side, and the bell (13.5 texels, 75 cm)
opens ahead above the head. The valves stand in front of the belly on the
right, under the right hand, the leadpipe climbs from them to the mouth.
"""
import math

from commun import paint_face

NAME = "sousaphone"
READY = True


def sub(a, b):
    return [x - y for x, y in zip(a, b)]


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def unit(a):
    n = math.sqrt(sum(x * x for x in a))
    return [x / n for x in a]


def tube(m, a, b, size, mat="brass", up=(0, 1, 0), extend=None, **kw):
    """A tube from point `a` to point `b`, `size` thick (or (width, height),
    the height toward `up`). Lengthened by half its width at each end (or
    by `extend`) so that the joints close."""
    w, h = (size, size) if isinstance(size, (int, float)) else size
    ahead = unit(sub(b, a))
    side = cross(up, ahead)
    if sum(x * x for x in side) < 1e-6:
        side = cross((0, 0, 1), ahead)
    right = unit(side)
    top = cross(ahead, right)
    # The element's turn, x then y then z: the columns of Rz Ry Rx are the
    # box's own axes once turned.
    rx = math.atan2(top[2], ahead[2])
    ry = -math.asin(max(-1.0, min(1.0, right[2])))
    rz = math.atan2(right[1], right[0])
    mid = [(x + y) / 2 for x, y in zip(a, b)]
    half = math.dist(a, b) / 2 + (w / 2 if extend is None else extend)
    frm = [mid[0] - w / 2, mid[1] - h / 2, mid[2] - half]
    to = [mid[0] + w / 2, mid[1] + h / 2, mid[2] + half]
    turn = [round(math.degrees(v), 2) for v in (rx, ry, rz)]
    rotation = None
    if any(abs(v) > 0.01 for v in turn):
        rotation = {"origin": [round(v, 3) for v in mid], "x": turn[0], "y": turn[1], "z": turn[2]}
    return m.box(frm, to, mat, rotation=rotation, **kw)


def path(m, points, sizes, mat="brass", up=(0, 1, 0)):
    """Tubes through `points`, each its own size."""
    for a, b, size in zip(points, points[1:], sizes):
        tube(m, a, b, size, mat, up=up)


# ---- Painting ----

def rim_face(t, rect, direction):
    """The bell's rim: bright on its front, plain elsewhere."""
    if direction != "south":
        return paint_face(t, rect, "brass", direction)
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            t.put(x0 + x, y0 + y, "brass", 4 if y == 0 else 3)


def bell_inside(t, rect, direction):
    """The dark inside of the bell, a lip of brass at its edge."""
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            ring = min(x, y, w - 1 - x, h - 1 - y)
            if ring == 0:
                t.put(x0 + x, y0 + y, "brass", 1)
            else:
                t.put(x0 + x, y0 + y, "hole", max(0, 3 - ring))


def button_top(t, rect, direction):
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            t.put(x0 + x, y0 + y, "head", 4 if x == 0 and y == 0 else 3)


# ---- The model ----

# The bell: its axis (x, y), its rim's front, and its rim's half width.
BELL = (8.5, 23.0)
BELL_FRONT = 13.4
BELL_HALF = 6.75
# The loop round the torso, tilted: its centre, its half widths along the
# tilted line (left shoulder to right hip) and ahead, and the tilt.
LOOP = (8.6, 3.5, 6.0)
LOOP_WIDE, LOOP_DEEP = 9.2, 6.8
TILT = math.radians(45)
# The loop's turn about the vertical: its high end back, its low end ahead.
TURN = math.radians(20)
# The valves' casings: x, and z of each.
VALVE_X = 3.0
VALVES_Z = (12.0, 13.2, 14.4)
VALVE_TOP = 2.6


def loop_point(t):
    """The loop's centre line: t = 0 on the left shoulder, pi/2 ahead."""
    cx, cy, cz = LOOP
    u = LOOP_WIDE * math.cos(t)
    dx, dz = u * math.cos(TILT), LOOP_DEEP * math.sin(t)
    return [cx + dx * math.cos(TURN) + dz * math.sin(TURN), cy + u * math.sin(TILT),
            cz - dx * math.sin(TURN) + dz * math.cos(TURN)]


def build(m):
    bx, by = BELL
    # The loop: ten tubes, thicker toward the shoulder where it climbs to the bell.
    normal = (-math.sin(TILT) * math.cos(TURN), math.cos(TILT), math.sin(TILT) * math.sin(TURN))
    n = 10
    points = [loop_point(-0.2 + 2 * math.pi * k / n) for k in range(n + 1)]
    sizes = [1.9, 1.8, 1.7, 1.6, 1.5, 1.4, 1.4, 1.5, 1.6, 1.8]
    path(m, points, sizes, up=normal)
    # The bell's neck, from the shoulder behind the head's left side up into the bell.
    path(m, [points[0], [15.4, 13.0, 2.4], [14.8, 17.5, 1.6], [12.2, 21.2, 1.4], [bx, by, 2.2]],
         [2.1, 2.3, 2.5, 2.8], up=(0, 0, 1))
    # The bell, flaring in steps toward the front.
    steps = ((3.0, 1.6, 4.2), (4.2, 4.2, 6.6), (5.6, 6.6, 8.6), (7.4, 8.6, 10.5), (9.4, 10.5, 12.5))
    for size, z0, z1 in steps:
        m.bar("z", (bx, by), z0, z1, size, "brass", skip=("south",))
    # The rim, an octagon: flat sides deeper inward, so that the dark inside
    # (a square) is hidden at its corners.
    z0, z1 = BELL_FRONT - 1.0, BELL_FRONT
    hole = BELL_HALF * 0.7
    side = 2 * BELL_HALF * math.tan(math.pi / 8)
    for k in range(8):
        a = k * math.pi / 4
        thick = BELL_HALF - hole + 0.05 if k % 2 == 0 else 1.4
        r = BELL_HALF - thick / 2
        c = (bx + r * math.cos(a), by + r * math.sin(a))
        along = (-math.sin(a), math.cos(a))
        p = [c[0] - along[0] * side / 2, c[1] - along[1] * side / 2, (z0 + z1) / 2]
        q = [c[0] + along[0] * side / 2, c[1] + along[1] * side / 2, (z0 + z1) / 2]
        # Its width in the rim's plane, its height toward the front.
        tube(m, p, q, (thick, z1 - z0), up=(0, 0, 1), extend=0.15 if k % 2 == 0 else 0.0, paint=rim_face)
    m.box((bx - hole, by - hole, BELL_FRONT - 0.9), (bx + hole, by + hole, BELL_FRONT - 0.8), "hole",
          skip=("down", "up", "north", "east", "west"), paint=bell_inside)

    # The valves, in front of the belly on the right, under the right hand.
    vx, top = VALVE_X, VALVE_TOP
    for k, z in enumerate(VALVES_Z, 1):
        m.box((vx - 0.65, top - 4.5, z - 0.65), (vx + 0.65, top, z + 0.65), "silver")
        part = f"valve{k}"
        m.bar("y", (vx, z), top, top + 0.5, 0.4, "silver", part=part)
        m.bar("y", (vx, z), top + 0.5, top + 0.8, 0.9, "head", part=part,
              paint=lambda t, r, d: button_top(t, r, d) if d == "up" else paint_face(t, r, "head", d))
    # The valves' slides, out to the right.
    for z, y in zip(VALVES_Z, (top - 1.2, top - 2.4, top - 3.6)):
        tube(m, [vx - 0.6, y, z], [vx - 1.9, y, z], 0.7)
    tube(m, [vx - 1.9, top - 1.2, VALVES_Z[0]], [vx - 1.9, top - 3.6, VALVES_Z[2]], 0.7, up=(-1, 0, 0))
    # Under the valves, the bow back into the loop.
    path(m, [[vx, top - 4.5, VALVES_Z[1]], [vx + 0.6, top - 5.2, 10.4], loop_point(2.55)], [1.3, 1.3])
    # The mouthpiece at the lips and the leadpipe's top, which follow the
    # head, and the leadpipe down to the valves.
    m.bar("z", (8, 9.5), 10.6, 11.2, 1.4, "silver", part="mouthpiece")
    m.bar("z", (8, 9.5), 11.2, 12.0, 0.8, "silver", part="mouthpiece")
    tube(m, [8, 9.5, 11.8], [7.2, 7.4, 13.2], 0.9, part="mouthpiece")
    path(m, [[7.2, 7.4, 13.2], [6.0, 4.6, 14.2], [vx + 0.6, top - 1.6, VALVES_Z[2]]], [0.9, 0.9])
    # Short numbers in the files.
    for b in m.boxes:
        b.frm = [round(v, 3) for v in b.frm]
        b.to = [round(v, 3) for v in b.to]


def seen_from(eye):
    """A first-person display that puts the camera at `eye` (texels, in
    the model), looking ahead: the right hand's place in the first person
    is (0.56, -0.52, -0.72) blocks from the camera, then turned half round."""
    x, y, z = eye
    return {"rotation": [0, 180, 0], "scale": [1, 1, 1],
            "translation": [round(-8.96 + x - 8, 2), round(8.32 - y + 8, 2), round(11.52 + z - 8, 2)]}


# A player wears it. Held by a mob or an armour stand, it is carried in
# front of them, smaller. In the first person, seen from a little above and
# behind the eyes: the bell's underside at the top of the screen, the
# mouthpiece and the leadpipe at the bottom.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [90, 180, 0], "translation": [-5.6, 4.5, -3.6], "scale": [0.6, 0.6, 0.6]},
    "firstperson_righthand": seen_from((8, 12.5, 4.5)),
}
DISPLAY_PLAYING = {"firstperson_righthand": DISPLAY["firstperson_righthand"]}
POSE = {
    "anchor": "body",
    # The notes come out of the bell, above the head.
    "notes_from": [[BELL[0], BELL[1] + 1, round(BELL_FRONT + 0.8, 2)]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    "worn_when_held": True,
    # A B-flat sousaphone: its open notes (concert MIDI), the valves as the trumpet's.
    "fingering": {
        "harmonics": [34, 41, 46, 50, 53, 56, 58, 62],
        "valves": [[], [2], [1], [1, 2], [2, 3], [1, 3], [1, 2, 3]],
    },
    # Played, it rocks a little from side to side and lifts with each
    # breath, about the shoulder it sits on.
    "moves": {"pivot": [12, 9, 6], "sway": {"rotation": [0, 0, 2.5]}, "beat": {"translation": [0, 0.3, 0]}},
    # The right hand on the valves, the left on the loop's front.
    "arms": {
        "right": {"rest": [-76, -8, 0], "beat": [3, 0, 0], "sway": [0, 0, -1.5]},
        "left": {"rest": [-50, 0, 0], "sway": [0, 0, -1.5]},
    },
    "parts": {
        # The mouthpiece stays at the lips, turning with the head as it plays.
        "mouthpiece": {"follows": "head"},
        "valve1": {"pivot": [8, 8, 8], "valve1": {"translation": [0, -0.5, 0]}},
        "valve2": {"pivot": [8, 8, 8], "valve2": {"translation": [0, -0.5, 0]}},
        "valve3": {"pivot": [8, 8, 8], "valve3": {"translation": [0, -0.5, 0]}},
    },
}
