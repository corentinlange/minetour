"""The baritone sax's 3D model, texture and pose: see both/instruments/MODELES.md,
and alto_sax.py, which the saxes follow.

About 115 cm from the bow to the top of its loop, 20 texels. It is drawn
upright (see tubes.Upright): its body down -y from its top at the origin,
the bell toward +z, and above the body the loop of its neck, which turns
toward +x (the player) into the mouthpiece. Then it is laid as it hangs
from its harness on the player's right, upright, the bell ahead by the
right hip and the bow at the thigh, the mouthpiece coming to the lips from
the right. Worn whenever held, as the sousaphone.
"""
import math

from alto_sax import bell_top, painted, pearl, rope
from tubes import Upright, reach, tube

NAME = "baritone_sax"
READY = True

MOUTH = (8, 10, 10.1)
TILT = (3, -6, -28)

# The body, a cone in three steps: top, bottom and width of each.
BODY = ((0.2, -5.2, 1.8), (-5.2, -10.4, 2.1), (-10.4, -15.2, 2.4))
BOW_Y = -15.2
BELL_Z = 5.0

# The neck, upright: up from the body, round its loop (each turn a little
# further toward the player, +x, so that it passes beside itself), then
# toward the player into the mouthpiece.
NECK = [(0, 0.2, 0), (0, 1.9, -0.1), (0.25, 3.3, 0.6), (0.5, 3.7, 2.0), (0.8, 2.8, 3.1),
        (1.1, 1.4, 2.7), (1.4, 1.0, 1.3), (1.7, 1.4, -0.3), (2.2, 1.9, -1.7)]
NECK_SIZES = [1.35, 1.25, 1.2, 1.15, 1.1, 1.05, 1.0, 0.95]
MOUTHPIECE = 2.3
# Where the mouthpiece points, upright: toward the player, a little up and back.
AIM = (0.35, 0.12, -0.93)


def unit(v):
    n = math.sqrt(sum(c * c for c in v))
    return [c / n for c in v]


def along(p, d, k):
    return [a + b * k for a, b in zip(p, d)]


TIP = along(NECK[-1], unit(AIM), MOUTHPIECE)
SAX = Upright(TILT, TIP, MOUTH)


def half(y):
    return next(size / 2 for top, bottom, size in BODY if bottom <= y <= top)


STACKS = ((-1.2, -6.0, (-1.8, -3.3, -4.8), "left_keys"),
          (-6.8, -11.4, (-7.4, -8.9, -10.4), "right_keys"))


def build(m):
    up, bar = SAX.box, SAX.bar
    for top, bottom, size in BODY:
        bar(m, "y", (0, 0), bottom, top, size, "brass")
    # The bow, and the bell rising from it, flaring forward.
    bar(m, "z", (0, BOW_Y), -0.5, BELL_Z + 0.5, 2.7, "brass")
    bar(m, "y", (0, BELL_Z), BOW_Y - 0.25, -10.0, 2.9, "brass")
    bar(m, "y", (0, BELL_Z), -10.0, -8.1, 3.5, "brass")
    flare = ("x", 22, [0, -8.1, BELL_Z])
    bar(m, "y", (0, BELL_Z), -8.1, -6.9, 4.5, "brass", flare, skip=("up",))
    bar(m, "y", (0, BELL_Z), -6.9, -6.2, 6.0, "brass", flare, paint=painted(bell_top, "up"))
    # The neck's socket, its loop and its end.
    bar(m, "y", (0, 0), 0.2, 1.1, 1.6, "silver")
    points = [SAX.laid(p) for p in NECK]
    turn = SAX.vector((1, 0, 0))
    for a, b, size in zip(points, points[1:], NECK_SIZES):
        tube(m, a, b, size, up=turn)
    # The mouthpiece and its ligature, which follow the head.
    end = SAX.laid(NECK[-1])
    tip = SAX.laid(TIP)
    d = unit([b - a for a, b in zip(end, tip)])
    tube(m, end, along(end, d, 1.4), 1.15, "black", extend=0, part="mouthpiece")
    tube(m, along(end, d, 1.4), tip, (1.0, 0.7), "black", extend=0, part="mouthpiece")
    tube(m, along(end, d, 0.25), along(end, d, 0.75), 1.3, "silver", extend=0, part="mouthpiece")
    # Keys: a stack for each hand on the player's side with its pearls,
    # the pads' cups on the other, a rod at the back, the low keys on the bell.
    for top, bottom, pearls, part in STACKS:
        x = half(top)
        up(m, (x, bottom, -0.55), (x + 0.25, top, 0.55), "silver")
        for k in pearls:
            up(m, (x + 0.25, k - 0.35, -0.35), (x + 0.6, k + 0.35, 0.35), "head", part=part, paint=pearl)
    for y in (-2.8, -7.0, -11.8):
        x = half(y)
        up(m, (-x - 0.3, y - 0.6, -0.6), (-x, y + 0.6, 0.6), "silver")
    bar(m, "y", (-0.3, -1.1), -12.6, -0.6, 0.35, "silver")
    up(m, (1.45, -11.6, 3.5), (1.7, -9.6, 5.5), "silver")
    up(m, (1.7, -11.4, 3.7), (2.05, -9.8, 5.3), "silver", part="low_keys")
    # The harness's ring at the back, and the harness up round the neck
    # (drawn while it is worn, following the body).
    bar(m, "z", (0, -3.0), -1.5, -0.8, 0.6, "silver")
    ring = SAX.laid((0, -3.0, -1.4))
    for x in (6.6, 9.4):
        rope(m, ring, (x, 8.4, 7.3), 0.4, "black", part="strap")


def key(stack):
    """The middle pearl of a stack, laid, a little out on the player's side."""
    top, bottom, pearls, _ = STACKS[stack]
    return SAX.laid((half(top) + 1.3, pearls[1], 0))


RIGHT, _ = reach("right", key(1))
LEFT, _ = reach("left", key(0))
# Not playing, the right hand rests on the bow's side, the left hangs.
RIGHT_REST = [-22, -6, 0]
LEFT_REST = [-6, 4, 0]

DISPLAY = {
    # Held by a mob or in the off hand: carried by its body, smaller.
    "thirdperson_righthand": {"rotation": [90, 180, 0], "translation": [-3, 3, 6], "scale": [0.6, 0.6, 0.6]},
    # In the first person, worn: seen from the eyes, a little lower.
    "firstperson_righthand": {"rotation": [8, 180, 0], "translation": [-9, 1.5, 1.5], "scale": [1, 1, 1]},
}
# Played, in the first person: the mouthpiece and the loop at the bottom
# right of the screen.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [20, 180, 0], "translation": [-9, 0.5, 3], "scale": [1, 1, 1]},
}
POSE = {
    "anchor": "body",
    # The notes come out of the bell.
    "notes_from": [[round(v, 2) for v in SAX.laid((0, -6.0, BELL_Z + 0.8))]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    "worn_when_held": True,
    # As the alto's, an octave lower.
    "fingering": {
        "harmonics": [44, 51, 58, 65, 72, 79],
        "valves": [[], [1], [1], [1], [1, 2], [1, 2], [1, 2, 3]],
    },
    "arms": {
        "right": {"rest": RIGHT_REST, "playing": [a - b for a, b in zip(RIGHT, RIGHT_REST)],
                  "beat": [2, 0, 0], "valve2": [-3, 0, 0], "sway": [1, 0, 0]},
        "left": {"rest": LEFT_REST, "playing": [a - b for a, b in zip(LEFT, LEFT_REST)],
                 "valve1": [-3, 0, 0], "sway": [1, 0, 0]},
    },
    "parts": {
        "mouthpiece": {"follows": "head"},
        "strap": {"follows": "body"},
        "left_keys": {"pivot": [8, 8, 8], "valve1": {"translation": SAX.vector((-0.2, 0, 0))}},
        "right_keys": {"pivot": [8, 8, 8], "valve2": {"translation": SAX.vector((-0.2, 0, 0))}},
        "low_keys": {"pivot": [8, 8, 8], "valve3": {"translation": SAX.vector((-0.25, 0, 0))}},
    },
}
