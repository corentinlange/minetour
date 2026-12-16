"""The flute's 3D model, texture and pose: see both/instruments/MODELES.md,
and trumpet.py for the reference.

A silver concert flute, 67 cm, 12 texels: the embouchure hole at the lips,
(8, 8, 8), the flute held out to the player's right (-x), a little ahead and
down. The crown's end passes the mouth by a texel on the left. Both hands
on it: the left near the mouth, its arm across the chest, the right out on
the right; each presses its keys (the parts) as the notes need them.
"""
import math

from euphonium import wear  # noqa: F401  (silver tarnished when very worn)
from tubes import reach, rounded, tube

NAME = "flute"
READY = True

# The tube's axis: through E (just under and ahead of the lips), toward D.
E = (8, 7.85, 8.45)
D = (-0.93, -0.17, 0.33)
# Up from the axis, square to it: where the keys and the lip plate are.
U = (-0.16, 0.985, 0.05)
SIZE = 0.65


def unit(v):
    n = math.sqrt(sum(c * c for c in v))
    return [c / n for c in v]


AXIS = unit(D)
UP = unit([u - sum(a * b for a, b in zip(U, AXIS)) * a for u, a in zip(U, AXIS)])


def at(s, lift=0.0):
    """The point `s` texels along the axis from E (toward the foot), lifted
    `lift` toward UP."""
    return [e + a * s + u * lift for e, a, u in zip(E, AXIS, UP)]


def bar(m, s0, s1, size, mat="silver", lift=0.0, **kw):
    return tube(m, at(s0, lift), at(s1, lift), size, mat, up=UP, extend=0, **kw)


# The keys: those of the left hand, of the right, and the foot's.
KEYS = (((2.9, 3.6, 4.3), "left_keys"), ((6.3, 7.0, 7.7), "right_keys"), ((9.6,), "low_keys"))


def build(m):
    # The crown, the head joint, the body and the foot, rings between.
    bar(m, -1.2, -0.9, 0.8)
    bar(m, -0.9, 2.2, SIZE)
    bar(m, 2.2, 2.55, 0.8)
    bar(m, 2.55, 9.0, SIZE)
    bar(m, 9.0, 9.3, 0.8)
    bar(m, 9.3, 10.8, SIZE)
    # The lip plate under the lips, its hole a little darker.
    tube(m, at(-0.35, 0.22), at(0.35, 0.22), (0.95, 0.3), "silver", up=UP, extend=0)
    # The key rod along the body, then the keys (the parts).
    bar(m, 2.75, 8.0, 0.25, lift=-0.4)
    for keys, part in KEYS:
        for s in keys:
            bar(m, s - 0.25, s + 0.25, (0.55, 0.25), lift=0.38, part=part)


# The fists: the left under the tube by its keys, the right under its own.
LEFT_AT = [a + b for a, b in zip(at(3.0), (0.6, -2.2, 0.2))]
RIGHT_AT = [a + b for a, b in zip(at(7.4), (0, -2.3, 0.2))]
LEFT, _ = reach("left", LEFT_AT, "head")
RIGHT, _ = reach("right", RIGHT_AT, "head")


def press(depth):
    return [round(-u * depth, 3) for u in UP]


# In the hand, at rest: along the forearm, the foot down ahead; in the
# first person, low on the right, across.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [0, 70, -60], "translation": [0, 2, 1], "scale": [1, 1, 1]},
    "firstperson_righthand": {"rotation": [0, 120, -25], "translation": [0, 7, 0], "scale": [1, 1, 1]},
}
# In the first person, played: under the eyes, out to the right.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [-4, 180, 0], "translation": [-9, 5, 6.7], "scale": [1, 1, 1]},
}
POSE = {
    "anchor": "head",
    # The notes come out of the foot's end.
    "notes_from": [[round(v, 2) for v in at(11.2)]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": True,
    # Not valves but fingers: the notes counted down from an open one, the
    # left hand's keys first, then the right's, then the foot's.
    "fingering": {
        "harmonics": [65, 72, 79, 86, 93, 100],
        "valves": [[], [1], [1], [1], [1, 2], [1, 2], [1, 2, 3]],
    },
    "arms": {
        "right": {"rest": RIGHT, "valve2": [-3, 0, 0], "sway": [1, 0, 0]},
        "left": {"rest": LEFT, "valve1": [-3, 0, 0], "sway": [1, 0, 0]},
    },
    "parts": {
        "left_keys": {"pivot": [8, 8, 8], "valve1": {"translation": press(0.15)}},
        "right_keys": {"pivot": [8, 8, 8], "valve2": {"translation": press(0.15)}},
        "low_keys": {"pivot": [8, 8, 8], "valve3": {"translation": press(0.15)}},
    },
}
