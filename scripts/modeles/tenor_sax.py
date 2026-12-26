"""The tenor sax's 3D model, texture and pose: see both/instruments/MODELES.md,
and alto_sax.py, which it follows.

About 80 cm, 15 texels: the alto a quarter bigger, its neck with the tenor's
crook: up from the body, a hump, then down a little into the mouthpiece. It
is drawn upright (see tubes.Upright) and laid as it hangs on its strap at
the player's right, more aslant than the alto, the bell by the right hip.
"""
import math

from alto_sax import bell_top, painted, pearl, rope
from tubes import Upright, reach

NAME = "tenor_sax"
READY = True

# Where the mouth is from the chest's anchor (8, 8, 8): 2 texels up, 2 ahead.
MOUTH = (8, 10, 10.1)
TILT = (12, -22, -24)

# The neck: each bend's angle up from -z (toward the player) and length;
# the mouthpiece goes on in the line of the last.
NECK_ROOT = (0, 0.9, 0)
NECK = ((78, 1.2), (40, 1.3), (6, 1.4), (-14, 1.0))
MOUTHPIECE = 2.1

# The body, a cone in three steps: top, bottom and width of each.
BODY = ((0.2, -4.2, 1.3), (-4.2, -8.6, 1.55), (-8.6, -12.9, 1.8))
# The bow's middle, the bell's axis (z) and its rim's height.
BOW_Y = -12.7
BELL_Z = 3.9


def bends():
    """Each bend of the neck and the mouthpiece, upright: (start, angle,
    length), and the mouthpiece's tip."""
    p, out = list(NECK_ROOT), []
    for angle, length in NECK + ((NECK[-1][0], MOUTHPIECE),):
        out.append((p, angle, length))
        a = math.radians(angle)
        p = [p[0], p[1] + length * math.sin(a), p[2] - length * math.cos(a)]
    return out, p


SAX = Upright(TILT, bends()[1], MOUTH)


def half(y):
    """The body's half width at a height, upright."""
    return next(size / 2 for top, bottom, size in BODY if bottom <= y <= top)


# The keys the hands press: the left hand's stack and the right's (top,
# bottom, the pearls), upright.
STACKS = ((-1.0, -4.6, (-1.5, -2.7, -3.9), "left_keys"),
          (-5.6, -9.4, (-6.1, -7.3, -8.5), "right_keys"))


def build(m):
    up, bar = SAX.box, SAX.bar
    for top, bottom, size in BODY:
        bar(m, "y", (0, 0), bottom, top, size, "brass")
    # The bow, and the bell rising from it, flaring forward.
    bar(m, "z", (0, BOW_Y), -0.4, BELL_Z + 0.4, 2.1, "brass")
    bar(m, "y", (0, BELL_Z), BOW_Y - 0.2, -8.2, 2.3, "brass")
    bar(m, "y", (0, BELL_Z), -8.2, -6.5, 2.8, "brass")
    flare = ("x", 25, [0, -6.5, BELL_Z])
    bar(m, "y", (0, BELL_Z), -6.5, -5.4, 3.6, "brass", flare, skip=("up",))
    bar(m, "y", (0, BELL_Z), -5.4, -4.8, 5.0, "brass", flare, paint=painted(bell_top, "up"))
    # The neck: its socket, its bends, the octave key along it; the
    # mouthpiece and its ligature, which follow the head.
    bar(m, "y", (0, 0), 0.2, 1.0, 1.3, "silver")
    *neck, mouthpiece = bends()[0]
    for p, angle, length in neck:
        bar(m, "z", (0, p[1]), p[2] - length, p[2] + 0.35, 0.8, "brass", ("x", angle, p))
    p, angle, length = neck[1]
    bar(m, "z", (0, p[1] + 0.55), p[2] - 1.2, p[2] - 0.1, 0.3, "silver", ("x", angle, p))
    p, angle, length = mouthpiece
    turn = ("x", angle, p)
    bar(m, "z", (0, p[1]), p[2] - 1.3, p[2], 1.0, "black", turn, part="mouthpiece")
    bar(m, "z", (0, p[1]), p[2] - length, p[2] - 1.3, (0.9, 0.65), "black", turn, part="mouthpiece")
    bar(m, "z", (0, p[1]), p[2] - 1.0, p[2] - 0.55, 1.15, "silver", turn, part="mouthpiece")
    # Keys: a stack for each hand on the left side with its pearls, the
    # pads' cups on the right, a rod at the back, the low keys on the bell.
    for top, bottom, pearls, part in STACKS:
        x = half(top)
        up(m, (x, bottom, -0.5), (x + 0.2, top, 0.5), "silver")
        for k in pearls:
            up(m, (x + 0.2, k - 0.3, -0.3), (x + 0.5, k + 0.3, 0.3), "head", part=part, paint=pearl)
    for y in (-2.4, -5.8, -9.8):
        x = half(y)
        up(m, (-x - 0.25, y - 0.5, -0.5), (-x, y + 0.5, 0.5), "silver")
    bar(m, "y", (-0.25, -0.9), -10.4, -0.6, 0.3, "silver")
    up(m, (1.1, -9.6, 2.9), (1.3, -8.0, 4.5), "silver")
    up(m, (1.3, -9.4, 3.1), (1.6, -8.2, 4.3), "silver", part="low_keys")
    # The strap's ring at the back, the strap up round the neck (drawn while
    # it is worn, following the body).
    bar(m, "z", (0, -2.3), -1.2, -0.6, 0.5, "silver")
    ring = SAX.laid((0, -2.3, -1.1))
    for x in (6.6, 9.4):
        rope(m, ring, (x, 8.4, 7.3), 0.35, "black", part="strap")


def key(stack):
    """The middle pearl of a stack, laid, a little out on the player's side."""
    top, bottom, pearls, _ = STACKS[stack]
    x = half(top)
    return SAX.laid((x + 1.2, pearls[1], 0))


RIGHT, _ = reach("right", key(1))
LEFT, _ = reach("left", key(0))

# Held: in the third person hanging on its strap as when played, a little
# lower; in the first person upright on the right, the bell toward the eye.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [72, 180, 0], "translation": [-6, 1.5, 9.8], "scale": [1, 1, 1]},
    "firstperson_righthand": {"rotation": [0, -20, -10], "translation": [3, 6, -9], "scale": [0.85, 0.85, 0.85]},
}
# Played, in the first person: the mouthpiece and the crook at the bottom
# of the screen, the bell beside them.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [25, 180, 0], "translation": [-9, 0.5, 4], "scale": [1, 1, 1]},
}
POSE = {
    "anchor": "body",
    # The notes come out of the bell.
    "notes_from": [[round(v, 2) for v in SAX.laid((0, -4.6, BELL_Z + 0.6))]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    # As the alto's, a fifth lower: the notes counted down from an open
    # one, the left hand's keys first, then the right's, then the low keys.
    "fingering": {
        "harmonics": [44, 51, 58, 65, 72, 79],
        "valves": [[], [1], [1], [1], [1, 2], [1, 2], [1, 2, 3]],
    },
    "arms": {
        "right": {"rest": RIGHT, "beat": [2, 0, 0], "valve2": [-3, 0, 0], "sway": [1, 0, 0]},
        "left": {"rest": LEFT, "valve1": [-3, 0, 0], "sway": [1, 0, 0]},
    },
    "parts": {
        "mouthpiece": {"follows": "head"},
        "strap": {"follows": "body"},
        "left_keys": {"pivot": [8, 8, 8], "valve1": {"translation": SAX.vector((-0.2, 0, 0))}},
        "right_keys": {"pivot": [8, 8, 8], "valve2": {"translation": SAX.vector((-0.2, 0, 0))}},
        "low_keys": {"pivot": [8, 8, 8], "valve3": {"translation": SAX.vector((-0.25, 0, 0))}},
    },
}
