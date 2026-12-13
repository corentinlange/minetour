"""The alto sax's 3D model, texture and pose: see both/instruments/MODELES.md,
and trumpet.py for the reference.

About 65 cm, 12 texels. It is drawn upright (`up`): the top of its body at
the origin, the body down -y, the bow under it, the bell rising toward +z
and the neck and mouthpiece toward -z. Then TILT and MOUTH lay it as it
hangs on its strap in front of a player (+x the player's left): the
mouthpiece's tip at the mouth, the bell low on the right, opening ahead,
and the strap from the back of the body up under the chin. Held and not
played, it hangs the same way from the strap, a little lower.
"""
import math

from commun import paint_face

NAME = "alto_sax"
READY = True

# Where the mouth is from the chest's anchor (8, 8, 8): 2 texels up, 2 ahead.
MOUTH = (8, 10, 10.1)
# The upright sax turned: x first (its top ahead), then z (its bottom to the
# player's right), then y (the bell toward the right).
TILT = (14, -14, -18)


def rx(a):
    c, s = math.cos(a), math.sin(a)
    return [[1, 0, 0], [0, c, -s], [0, s, c]]


def ry(a):
    c, s = math.cos(a), math.sin(a)
    return [[c, 0, s], [0, 1, 0], [-s, 0, c]]


def rz(a):
    c, s = math.cos(a), math.sin(a)
    return [[c, -s, 0], [s, c, 0], [0, 0, 1]]


def mul(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(3)) for j in range(3)] for i in range(3)]


def apply(m, p):
    return [sum(m[i][j] * p[j] for j in range(3)) for i in range(3)]


def angles(m):
    """x, y and z angles in degrees of a turn m = z . y . x (an element's)."""
    y = math.asin(max(-1.0, min(1.0, -m[2][0])))
    x = math.atan2(m[2][1], m[2][2])
    z = math.atan2(m[1][0], m[0][0])
    return [round(math.degrees(a), 3) for a in (x, y, z)]


TURN = mul(ry(math.radians(TILT[2])), mul(rz(math.radians(TILT[1])), rx(math.radians(TILT[0]))))

# Upright, the neck rises from the body's top, bends back toward the player,
# and the mouthpiece goes on in its line: each bend's angle up from -z and
# length.
NECK_ROOT = (0, 0.8, 0)
NECK = ((60, 1.0), (14, 2.4))
MOUTHPIECE = 1.9


def bends():
    """Each bend of the neck and the mouthpiece, upright: (start, angle,
    length), and the mouthpiece's tip."""
    p, out = list(NECK_ROOT), []
    for angle, length in NECK + ((NECK[-1][0], MOUTHPIECE),):
        out.append((p, angle, length))
        a = math.radians(angle)
        p = [p[0], p[1] + length * math.sin(a), p[2] - length * math.cos(a)]
    return out, p


SHIFT = [a - b for a, b in zip(MOUTH, apply(TURN, bends()[1]))]


def laid(p):
    """An upright point, where it is on the player."""
    return [a + b for a, b in zip(apply(TURN, p), SHIFT)]


def up(m, frm, to, mat, turn=None, **kw):
    """A box given upright, laid. `turn` is its own turn upright:
    (axis, degrees, origin)."""
    own = [[1, 0, 0], [0, 1, 0], [0, 0, 1]]
    origin = [(a + b) / 2 for a, b in zip(frm, to)]
    if turn:
        axis, degrees, origin = turn
        own = {"x": rx, "y": ry, "z": rz}[axis](math.radians(degrees))
    d = [a - b for a, b in zip(laid(origin), origin)]
    frm = [round(a + b, 3) for a, b in zip(frm, d)]
    to = [round(a + b, 3) for a, b in zip(to, d)]
    x, y, z = angles(mul(TURN, own))
    rotation = {"origin": [round(a + b, 3) for a, b in zip(origin, d)], "x": x, "y": y, "z": z}
    return m.box(frm, to, mat, rotation=rotation, **kw)


def up_bar(m, axis, center, start, end, size, mat, turn=None, **kw):
    """As Model.bar, upright."""
    i = "xyz".index(axis)
    a, b = (size, size) if isinstance(size, (int, float)) else size
    frm, to = [0.0] * 3, [0.0] * 3
    frm[i], to[i] = start, end
    for j, c, s in zip([j for j in range(3) if j != i], center, (a, b)):
        frm[j], to[j] = c - s / 2, c + s / 2
    return up(m, frm, to, mat, turn, **kw)


def rope(m, a, b, size, mat, **kw):
    """A thin bar from point a to point b, as laid (the strap)."""
    d = [q - p for p, q in zip(a, b)]
    n = math.sqrt(sum(v * v for v in d))
    d = [v / n for v in d]
    mid = [(p + q) / 2 for p, q in zip(a, b)]
    x = math.degrees(math.asin(d[2]))
    z = math.degrees(math.atan2(-d[0], d[1]))
    frm = [round(mid[0] - size / 2, 3), round(mid[1] - n / 2, 3), round(mid[2] - size / 2, 3)]
    to = [round(mid[0] + size / 2, 3), round(mid[1] + n / 2, 3), round(mid[2] + size / 2, 3)]
    rotation = {"origin": [round(v, 3) for v in mid], "x": round(x, 3), "y": 0, "z": round(z, 3)}
    return m.box(frm, to, mat, rotation=rotation, **kw)


def bell_top(t, rect, direction):
    """The bell seen from above: its rim, and the dark inside."""
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            if x in (0, w - 1) or y in (0, h - 1):
                t.put(x0 + x, y0 + y, "brass", 4 if x == 0 or y == 0 else 2)
            else:
                t.put(x0 + x, y0 + y, "hole", 1 if x + y > 2 else 0)


def pearl(t, rect, direction):
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            t.put(x0 + x, y0 + y, "head", 4 if x == 0 and y == 0 else 3)


def painted(special, side):
    return lambda t, r, d: special(t, r, d) if d == side else paint_face(t, r, "brass", d)


# The body, a cone in three steps: top, bottom and width of each.
BODY = ((0.2, -3.4, 1.1), (-3.4, -6.8, 1.3), (-6.8, -10.3, 1.5))


def half(y):
    """The body's half width at a height, upright."""
    return next(size / 2 for top, bottom, size in BODY if bottom <= y <= top)


def build(m):
    # The body.
    for top, bottom, size in BODY:
        up_bar(m, "y", (0, 0), bottom, top, size, "brass")
    # The bow, and the bell rising from it, flaring forward.
    up_bar(m, "z", (0, -10.1), -0.3, 3.4, 1.7, "brass")
    up_bar(m, "y", (0, 3.1), -10.3, -6.6, 1.9, "brass")
    up_bar(m, "y", (0, 3.2), -6.6, -5.2, 2.3, "brass")
    flare = ("x", 25, [0, -5.2, 3.3])
    up_bar(m, "y", (0, 3.3), -5.2, -4.3, 3.0, "brass", flare, skip=("up",))
    up_bar(m, "y", (0, 3.3), -4.3, -3.8, 4.2, "brass", flare, paint=painted(bell_top, "up"))
    # The neck: its socket, its bends, the octave key along it; the cork,
    # the mouthpiece and its ligature.
    up_bar(m, "y", (0, 0), 0.2, 0.9, 1.1, "silver")
    (first, second, mouthpiece), _ = bends()
    for p, angle, length in (first, second):
        up_bar(m, "z", (0, p[1]), p[2] - length, p[2] + 0.35, 0.7, "brass", ("x", angle, p))
    p, angle, length = second
    up_bar(m, "z", (0, p[1] + 0.5), p[2] - 1.9, p[2] - 0.3, 0.3, "silver", ("x", angle, p))
    p, angle, length = mouthpiece
    turn = ("x", angle, p)
    # The mouthpiece follows the head, so that it stays at the lips.
    up_bar(m, "z", (0, p[1]), p[2] - 1.2, p[2], 0.9, "black", turn, part="mouthpiece")
    up_bar(m, "z", (0, p[1]), p[2] - length, p[2] - 1.2, (0.8, 0.6), "black", turn, part="mouthpiece")
    up_bar(m, "z", (0, p[1]), p[2] - 0.9, p[2] - 0.5, 1.05, "silver", turn, part="mouthpiece")
    # Keys: a stack for each hand on the left side, the pads' cups on the
    # right, a rod at the back, the low keys on the bell; the pearls are the
    # parts the fingers press.
    for top, bottom, pearls, part in ((-0.8, -3.6, (-1.2, -2.2, -3.2), "left_keys"),
                                      (-4.4, -7.6, (-4.8, -5.8, -6.8), "right_keys")):
        x = half(top)
        up(m, (x, bottom, -0.45), (x + 0.2, top, 0.45), "silver")
        for k in pearls:
            up(m, (x + 0.2, k - 0.3, -0.3), (x + 0.5, k + 0.3, 0.3), "head", part=part, paint=pearl)
    for y in (-2.0, -4.8, -8.2):
        x = half(y)
        up(m, (-x - 0.25, y - 0.45, -0.45), (-x, y + 0.45, 0.45), "silver")
    up_bar(m, "y", (-0.2, -0.8), -8.6, -0.6, 0.3, "silver")
    up(m, (0.95, -8.0, 2.4), (1.15, -6.6, 3.8), "silver")
    up(m, (1.15, -7.8, 2.6), (1.45, -6.8, 3.6), "silver", part="low_keys")
    # The strap's ring at the back of the body, the strap up round the neck
    # (drawn while it is worn, following the body).
    up_bar(m, "z", (0, -2.0), -1.05, -0.5, 0.5, "silver")
    ring = laid((0, -2.0, -0.95))
    for x in (6.6, 9.4):
        rope(m, ring, (x, 8.4, 7.3), 0.35, "black", part="strap")


def press(depth):
    """A pearl's press, laid."""
    return [round(v, 3) for v in apply(TURN, (-depth, 0, 0))]


# Held: in the third person hanging on its strap as when played, 1.5 texels
# lower (the arm at rest raised 18 degrees, hence 72); in the first person
# upright on the right, the bell toward the eye.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [72, 180, 0], "translation": [-6, 0.3, 9.8], "scale": [1, 1, 1]},
    "firstperson_righthand": {"rotation": [0, -20, -10], "translation": [2.5, 6.5, -8], "scale": [1, 1, 1]},
}
# Played, in the first person: the mouthpiece and the neck at the bottom of
# the screen, the bell's rim beside them.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [25, 180, 0], "translation": [-9, 0.5, 4], "scale": [1, 1, 1]},
}
# On the chest, as it hangs from the neck: the head turns alone. The left
# hand on the upper keys, the right on the lower ones, each pressing its
# pearls as the notes need them.
POSE = {
    "anchor": "body",
    # The notes come out of the bell.
    "notes_from": [[round(v, 2) for v in laid((0, -3.4, 3.95))]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    # Not valves but fingers: the notes counted down from an open one, the
    # left hand's keys first, then the right hand's, then the low keys.
    "fingering": {
        "harmonics": [56, 63, 70, 77, 84],
        "valves": [[], [1], [1], [1], [1, 2], [1, 2], [1, 2, 3]],
    },
    "arms": {
        "right": {"rest": [-53, -26, 0], "beat": [2, 0, 0], "valve2": [-3, 0, 0], "sway": [1, 0, 0]},
        "left": {"rest": [-80, 43, 0], "valve1": [-3, 0, 0], "sway": [1, 0, 0]},
    },
    "parts": {
        "mouthpiece": {"follows": "head"},
        "strap": {"follows": "body"},
        "left_keys": {"pivot": [8, 8, 8], "valve1": {"translation": press(0.2)}},
        "right_keys": {"pivot": [8, 8, 8], "valve2": {"translation": press(0.2)}},
        "low_keys": {"pivot": [8, 8, 8], "valve3": {"translation": press(0.25)}},
    },
}
