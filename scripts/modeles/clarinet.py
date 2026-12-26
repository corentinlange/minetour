"""The clarinet's 3D model, texture and pose: see both/instruments/MODELES.md,
and trumpet.py for the reference.

A B-flat clarinet, 66 cm, 12 texels, of black grenadilla with silver keys:
the mouthpiece's tip at the lips, (8, 8, 8), the clarinet going down and
ahead from it, 40 degrees from the vertical, the bell at the bottom. The
left hand on the upper joint, the right on the lower; each presses its
keys (the parts) as the notes need them.
"""
import math
import random

from commun import wear as metal_wear
from tubes import reach, rounded, tube

NAME = "clarinet"
READY = True

SLANT = math.radians(40)
AXIS = (0.0, -math.cos(SLANT), math.sin(SLANT))
# Square to the axis, toward the front (away from the player): the keys.
FRONT = (0.0, math.sin(SLANT), math.cos(SLANT))
# The mouthpiece's tip, just in the lips.
TIP = (8, 8.1, 8.1)


def at(s, out=0.0, side=0.0):
    """The point `s` texels down the axis from the tip, `out` toward the
    front and `side` toward the player's left."""
    return [t + a * s + f * out + (side if i == 0 else 0) for i, (t, a, f) in enumerate(zip(TIP, AXIS, FRONT))]


def bar(m, s0, s1, size, mat="black", out=0.0, side=0.0, **kw):
    return tube(m, at(s0, out, side), at(s1, out, side), size, mat, up=FRONT, extend=0, **kw)


# The keys: the left hand's on the upper joint, the right's on the lower,
# and the low keys over the bell's joint.
KEYS = (((4.0, 4.8, 5.6), "left_keys"), ((7.6, 8.4, 9.2), "right_keys"), ((10.2,), "low_keys"))


def build(m):
    # The mouthpiece (its reed toward the player), the ligature, the barrel.
    bar(m, 0, 0.6, (0.6, 0.45))
    bar(m, 0.6, 1.6, 0.8)
    bar(m, 0.8, 1.2, 0.95, "silver")
    bar(m, 1.6, 2.7, 0.95)
    # The upper and lower joints, a silver ring at each joint.
    bar(m, 2.7, 2.95, 1.0, "silver")
    bar(m, 2.95, 6.6, 0.8)
    bar(m, 6.6, 6.85, 1.0, "silver")
    bar(m, 6.85, 10.4, 0.85)
    bar(m, 10.4, 10.65, 1.05, "silver")
    # The bell, flaring in two steps, its rim silver.
    bar(m, 10.65, 11.4, 1.15)
    bar(m, 11.4, 12.0, 1.55)
    bar(m, 12.0, 12.35, 1.95, "silver", paint=bell_end)
    # The key rods along the front, then the keys (the parts).
    bar(m, 3.2, 6.3, 0.22, "silver", out=0.45, side=0.25)
    bar(m, 7.1, 10.0, 0.22, "silver", out=0.47, side=-0.25)
    for keys, part in KEYS:
        for s in keys:
            bar(m, s - 0.22, s + 0.22, (0.55, 0.22), "silver", out=0.5, part=part)
    rounded(m)


def bell_end(t, rect, direction):
    """The bell's mouth, seen from below: a silver ring round the dark."""
    from commun import paint_face
    if direction != "south":
        return paint_face(t, rect, "silver", direction)
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            ring = x in (0, w - 1) or y in (0, h - 1)
            t.put(x0 + x, y0 + y, "silver" if ring else "hole", 3 if ring else 0)


def wear(t, heavy, seed):
    """The keys' dents; worn, scratches on the black wood, many when very worn."""
    c = metal_wear(t, heavy, seed)
    rand = random.Random(seed + "-wood")
    wood = [(x, y) for y in range(c.size) for x in range(c.size) if c.mat[y][x] == "black"]
    for _ in range(len(wood) // (7 if heavy else 18)):
        x, y = rand.choice(wood)
        c.lvl[y][x] = min(4, c.lvl[y][x] + 1)
    return c


# The fists round the joints, from behind and each side, so that the
# clarinet shows in front of them.
LEFT, _ = reach("left", at(5.0, -2.4, 0.7), "head")
RIGHT, _ = reach("right", at(8.6, -2.4, -0.7), "head")


def press(depth):
    return [round(-f * depth, 3) for f in FRONT]


# In the hand, at rest: held near the top, the bell down; in the first
# person, upright on the right.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [90, 0, 0], "translation": [0, 3, 3], "scale": [1, 1, 1]},
    "firstperson_righthand": {"rotation": [-20, 160, 10], "translation": [-3, 9, 0], "scale": [1, 1, 1]},
}
# In the first person, played: under the eyes, going down ahead.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [-4, 180, 0], "translation": [-9, 6, 6.7], "scale": [1, 1, 1]},
}
POSE = {
    "anchor": "head",
    # The notes come out of the bell.
    "notes_from": [[round(v, 2) for v in at(12.6)]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": True,
    # Not valves but fingers: the notes counted down from an open one, the
    # left hand's keys first, then the right's, then the low keys.
    "fingering": {
        "harmonics": [53, 60, 67, 74, 81, 88],
        "valves": [[], [1], [1], [1], [1, 2], [1, 2], [1, 2, 3]],
    },
    "arms": {
        "right": {"rest": RIGHT, "valve2": [-3, 0, 0], "sway": [1, 0, 0]},
        "left": {"rest": LEFT, "valve1": [-3, 0, 0], "sway": [1, 0, 0]},
    },
    "parts": {
        "left_keys": {"pivot": [8, 8, 8], "valve1": {"translation": press(0.12)}},
        "right_keys": {"pivot": [8, 8, 8], "valve2": {"translation": press(0.12)}},
        "low_keys": {"pivot": [8, 8, 8], "valve3": {"translation": press(0.12)}},
    },
}
