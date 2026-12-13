"""The snare drum's 3D model, texture and pose (see both/instruments/MODELES.md).

A marching snare, 14 inches: hoops 7 texels across, 4 deep. It is carried
in front of the belly from a sling over the right shoulder, tilted a little
down to the right. The sticks are moving parts that follow the arms: each
is modelled in its hand with the arm at rest.
"""
import math
import random

from commun import wear as dent

NAME = "snare_drum"
READY = True

# The middle of the head, and the drum's tilt about it (degrees): down to
# the player's right, the head a little toward them.
HEAD = (8.4, 0.6, 12.2)
TILT = (-8, 0, 8)

# The arms, as pitch, yaw, roll (degrees). Not playing, the sticks lie on
# the head, tips together (REST); playing, the arms are UP, the sticks over
# the head, and a note brings an arm down by BEAT, its tip on it.
REST = {"right": [-49, -16, 0], "left": [-56, -3, -5]}
UP = {"right": [-65, -1, 0], "left": [-65, -16, 0]}
BEAT = [20, 0, 0]
# The shoulders' pivots, and the fist from the shoulder with the arm down.
SHOULDER = {"right": (3, 6, 6), "left": (13, 6, 6)}
FIST = {"right": (-1, -9, 0), "left": (1, -9, 0)}
# Where each tip lands, from the middle of the head.
LANDS = {"right": (-1.2, 0.4, 0.7), "left": (0.4, 0.55, -0.3)}


# ---- A little geometry ----

def turned(x, y, z):
    """The matrix turning x degrees about x first, then y, then z."""
    cx, sx = math.cos(math.radians(x)), math.sin(math.radians(x))
    cy, sy = math.cos(math.radians(y)), math.sin(math.radians(y))
    cz, sz = math.cos(math.radians(z)), math.sin(math.radians(z))
    rx = [[1, 0, 0], [0, cx, -sx], [0, sx, cx]]
    ry = [[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]]
    rz = [[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]]
    return mul(rz, mul(ry, rx))


def mul(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(3)) for j in range(3)] for i in range(3)]


def apply(m, v):
    return [sum(m[i][k] * v[k] for k in range(3)) for i in range(3)]


def transpose(m):
    return [list(row) for row in zip(*m)]


def arm(angles):
    """An arm's turn in the model's frame (+y up, +z ahead): the player
    model's z, y, x turns, with y and z flipped."""
    pitch, yaw, roll = angles
    return mul(turned(0, 0, -roll), mul(turned(0, -yaw, 0), turned(pitch, 0, 0)))


def grip(side, angles):
    return [s + g for s, g in zip(SHOULDER[side], apply(arm(angles), FIST[side]))]


def on_drum(v):
    return [c + d for c, d in zip(HEAD, apply(turned(*TILT), v))]


def struck(side):
    return [r + b for r, b in zip(UP[side], BEAT)]


def lift(side):
    return [b - a for a, b in zip(REST[side], UP[side])]


def between(a, b):
    """The arm's turn from the angles a to the angles b."""
    return mul(arm(b), transpose(arm(a)))


# ---- Painting ----

def head_top(t, rect, direction):
    """The top hoop's middle seen from above: the hoop's rim front and back,
    the white head between."""
    if direction != "up":
        return hoop_side(t, rect, direction)
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            if y in (0, h - 1):
                t.put(x0 + x, y0 + y, "silver", 4 if y == 0 and x == 1 else 3 if y == 0 else 2)
            else:
                # In the hoop's shadow along its back and left edges.
                t.put(x0 + x, y0 + y, "head", 2 if x == 0 or y == 1 else 4 if (x, y) == (w - 2, h - 3) else 3)


def wire_bottom(t, rect, direction):
    """The bottom head from below, the snare wires across it."""
    if direction != "down":
        return hoop_side(t, rect, direction)
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            if y in (0, h - 1):
                t.put(x0 + x, y0 + y, "silver", 1)
            elif x % 2:
                t.put(x0 + x, y0 + y, "silver", 2)
            else:
                t.put(x0 + x, y0 + y, "head", 2)


def hoop_side(t, rect, direction):
    x0, y0, w, h = rect
    lit = direction in ("up", "west", "south")
    for y in range(h):
        for x in range(w):
            t.put(x0 + x, y0 + y, "silver", 3 if lit else 2)
    if w >= 3:
        t.put(x0 + 1, y0, "silver", 4)


def shell(t, rect, direction):
    """The shell between the hoops: dark under the top hoop, lit below."""
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            t.put(x0 + x, y0 + y, "red", 1 if y == 0 else 3 if y == 1 else 2)
    if w >= 3:
        t.put(x0 + 1, y0 + 1, "red", 4)


def rod(t, rect, direction):
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            t.put(x0 + x, y0 + y, "silver", 4 if y == h // 2 else 3)


def tip(t, rect, direction):
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            t.put(x0 + x, y0 + y, "wood", 4 if direction == "up" else 3)


# ---- The model ----

def drum_box(m, frm, to, mat, **kw):
    """A box of the drum, from the middle of the head, tilted with it."""
    return m.box([c + v for c, v in zip(HEAD, frm)], [c + v for c, v in zip(HEAD, to)], mat,
                 rotation={"origin": list(HEAD), "x": TILT[0], "y": TILT[1], "z": TILT[2]}, **kw)


def disc(m, w, y0, y1, mat, paint=None, wings=None, skip=()):
    """Something round, w across: a square with its corners cut, as a middle
    box (front to back) and a wing each side (their faces against the middle
    box left out)."""
    h = w / 2
    drum_box(m, (-h + 1, y0, -h), (h - 1, y1, h), mat, paint=paint, skip=skip)
    for x0, inner in ((-h, "east"), (h - 1, "west")):
        drum_box(m, (x0, y0, -h + 1), (x0 + 1, y1, h - 1), mat, paint=wings, skip=(*skip, inner))


def strap(m, a, b, z0, z1, against, width=1.2):
    """A flat band of the sling from a to b (x, y), lying on the body (its
    face `against` it left out)."""
    (ax, ay), (bx, by) = a, b
    length = math.hypot(bx - ax, by - ay)
    cx, cy = (ax + bx) / 2, (ay + by) / 2
    angle = math.degrees(math.atan2(bx - ax, ay - by))
    m.box((cx - width / 2, cy - length / 2, z0), (cx + width / 2, cy + length / 2, z1), "black",
          rotation={"origin": [cx, cy, (z0 + z1) / 2], "axis": "z", "angle": round(angle, 2)},
          skip=(against,), part="sling")


def stick(m, side):
    """A stick in the hand at rest: through the fist, its tip where it lands
    on the head once the arm has come down for a note."""
    g_beat = grip(side, struck(side))
    tip_at = on_drum(LANDS[side])
    u = [p - q for p, q in zip(tip_at, g_beat)]
    length = math.sqrt(sum(c * c for c in u))
    u = [c / length for c in u]
    # Back to the rest pose: undo the arm's turn about the shoulder.
    u = apply(between(struck(side), REST[side]), u)
    g = grip(side, REST[side])
    x = -math.degrees(math.asin(u[1]))
    y = math.degrees(math.atan2(u[0], u[2]))
    turn = {"origin": [round(v, 3) for v in g], "x": round(x, 2), "y": round(y, 2), "z": 0}
    gx, gy, gz = g
    part = f"stick_{side}"
    m.box((gx - 0.25, gy - 0.25, gz - 1.2), (gx + 0.25, gy + 0.25, gz + length - 0.7), "wood",
          rotation=turn, part=part)
    m.box((gx - 0.4, gy - 0.4, gz + length - 0.8), (gx + 0.4, gy + 0.4, gz + length), "wood",
          rotation=turn, part=part, paint=tip)


def build(m):
    # The hoops, the bottom one with the snare wires under it.
    disc(m, 7, -0.5, 0, "silver", paint=head_top, wings=hoop_side)
    disc(m, 7, -4, -3.5, "silver", paint=wire_bottom, wings=hoop_side)
    # The shell, half a texel inside the hoops.
    disc(m, 6, -3.5, -0.5, "red", paint=shell, wings=shell, skip=("up", "down"))
    # The tension rods, two a side.
    for a in (-1, 1):
        for x, z in ((a, -3.25), (a, 3.25), (-3.25, a), (3.25, a)):
            drum_box(m, (x - 0.25, -3.5, z - 0.25), (x + 0.25, -0.5, z + 0.25), "silver", paint=rod,
                     skip=("up", "down"))
    # The hook the sling holds, on the hoop toward the body.
    drum_box(m, (0.6, -0.8, -4.1), (1.4, 0.4, -3.5), "silver")
    # The sling: over the right shoulder, down the chest and the back to the
    # left hip, and round it.
    strap(m, (5.2, 8.3), (11.4, -2.0), 8.02, 8.32, "north")
    strap(m, (5.2, 8.3), (11.4, -2.6), 3.68, 3.98, "south")
    m.box((4.6, 8.0, 3.68), (5.8, 8.3, 8.32), "black", skip=("down",), part="sling")
    m.box((12.0, -3.2, 3.68), (12.3, -2.0, 8.32), "black", skip=("west",), part="sling")
    for side in ("right", "left"):
        stick(m, side)


def wear(t, heavy, seed):
    """The shared dents, then grey marks where the sticks hit the head,
    stains on it and scratches on the shell."""
    c = dent(t, heavy, seed)
    rand = random.Random(seed)
    heads = [(x, y) for y in range(c.size) for x in range(c.size) if c.mat[y][x] == "head" and c.lvl[y][x] >= 3]
    # The marks gather in the middle of the head, where the sticks land.
    mx = sum(x for x, _ in heads) / len(heads)
    my = sum(y for _, y in heads) / len(heads)
    middle = [(x, y) for x, y in heads if abs(x - mx) < 1 and abs(y - my) < 1]
    for x, y in rand.sample(middle, 2 if heavy else 1):
        c.lvl[y][x] = 1
    if heavy:
        # Stains around them, one dark.
        around = [p for p in heads if p not in middle]
        for n, (x, y) in enumerate(rand.sample(around, 2)):
            c.lvl[y][x] = 0 if n == 0 else 1
    reds = [(x, y) for y in range(c.size) for x in range(c.size) if c.mat[y][x] == "red"]
    for _ in range(len(reds) // (6 if heavy else 14)):
        x, y = rand.choice(reds)
        c.lvl[y][x] = 4 if rand.random() < 0.6 else 1
    return c


# In the third person it is worn, but in the off hand it hangs from the
# hand by its hoop. In the first person, low on the left as worn.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [90, 0, 0], "translation": [0, 1, 7.5], "scale": [0.8, 0.8, 0.8]},
    "firstperson_righthand": {"rotation": [12, 185, -6], "translation": [-13, 8.5, -1], "scale": [1, 1, 1]},
}
# Played, in the first person: a little higher, the head seen from above.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [12, 185, -6], "translation": [-11.5, 10, 0], "scale": [1, 1, 1]},
}

# Where the accessories are clamped on the top hoop (src/percussion.rs),
# slot 1 to 5 from the player's right round the front to their left.
MOUNTS = [{"at": [round(v, 2) for v in on_drum((3.6 * math.sin(math.radians(a)), -0.2,
                                                3.6 * math.cos(math.radians(a))))],
           "rotation": [0, 0, 0]} for a in (-110, -55, 0, 55, 110)]

# The sling follows the body: drawn while it is worn, not in the first
# person or in the off hand.
POSE = {
    "anchor": "body",
    # The notes come out of the head where the sticks hit.
    "notes_from": [[round(v, 2) for v in on_drum((0, 0.6, 0))]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    "worn_when_held": True,
    "arms": {
        "right": {"rest": REST["right"], "playing": lift("right"), "beat_right": BEAT},
        "left": {"rest": REST["left"], "playing": lift("left"), "beat_left": BEAT},
    },
    "parts": {
        "sling": {"follows": "body"},
        "stick_right": {"follows": "right_arm"},
        "stick_left": {"follows": "left_arm"},
    },
    "mounts": MOUNTS,
}
