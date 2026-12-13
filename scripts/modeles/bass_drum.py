"""The bass drum's 3D model, texture and pose (see both/instruments/MODELES.md,
and trumpet.py for the reference).

A marching bass drum, about 70 cm across and 42 cm deep: hung from the
shoulders in front of the belly, its axis along x, so that its heads face the
player's right and left. Its two mallets are moving parts that follow the
arms: each is built in its hand with the arm at ARM, ready to play.
"""
import math
import random

import commun

NAME = "bass_drum"
READY = True

# The drum's axis: along x through (8, Y, Z), just in front of the chest.
Y, Z = 1.5, 15
# The shell between the hoops, and the hoops with the heads on their outsides.
SHELL_X = (5, 11)
HOOPS = ((4.2, 5), (11, 11.8))
# A round section in steps: half-widths along z, then y, of the boxes.
SHELL = [(2.5, 6), (4.5, 5), (5, 4.5), (6, 2.5)]
HOOP = [(2.5, 6.5), (4.5, 5.5), (5.5, 4.5), (6.5, 2.5)]

# The right arm, in degrees as the pose takes them (pitch, yaw, roll); the
# left mirrors it. Not playing it is LOW, the mallets down by the heads;
# playing, at ARM; a hit turns its yaw by HIT toward the drum.
ARM = [-33, 14, 0]
LOW = [-16, 10, 0]
HIT = 13
# The shoulders' pivots, and the grip from the shoulder with the arm hanging.
SHOULDERS = {"right": (3, 6, 6), "left": (13, 6, 6)}
GRIPS = {"right": (-1, -9, 0), "left": (1, -9, 0)}
# Where the mallet's ball is when it hits the right head.
BALL = 1.6
STRIKE = (HOOPS[0][0] - BALL / 2 - 0.05, Y + 1.5, Z + 0.5)

# The heads' faces on the texture, for the wear.
HEADS = []


def turn_x(v, degrees):
    a = math.radians(degrees)
    x, y, z = v
    return (x, y * math.cos(a) - z * math.sin(a), y * math.sin(a) + z * math.cos(a))


def turn_y(v, degrees):
    a = math.radians(degrees)
    x, y, z = v
    return (x * math.cos(a) + z * math.sin(a), y, -x * math.sin(a) + z * math.cos(a))


def add(a, b):
    return tuple(p + q for p, q in zip(a, b))


def sub(a, b):
    return tuple(p - q for p, q in zip(a, b))


def inside(a, b, steps):
    return any(abs(a) < hz and abs(b) < hy for hz, hy in steps)


def head_face(t, rect, direction):
    """A head seen from outside: the wooden hoop, its claws, the skin with
    its red ring, lit from the top left. Out of the hoop, nothing."""
    x0, y0, w, h = rect
    HEADS.append(rect)
    claws = set()
    for k in range(8):
        a = math.radians(k * 45 + 22.5)
        claws.add((round(w / 2 - 0.5 + 5.6 * math.cos(a)), round(h / 2 - 0.5 + 5.6 * math.sin(a))))
    for y in range(h):
        for x in range(w):
            a, b = x + 0.5 - w / 2, y + 0.5 - h / 2
            if not inside(a, b, HOOP):
                continue
            rim = not all(inside(a + da, b + db, HOOP) for da, db in ((1, 0), (-1, 0), (0, 1), (0, -1)))
            r = math.hypot(a, b)
            if rim:
                if (x, y) in claws:
                    t.put(x0 + x, y0 + y, "silver", 4 if a + b < 0 else 3)
                else:
                    t.put(x0 + x, y0 + y, "wood", 3 if a + b < 0 else 2)
            elif 3.3 <= r < 4.3:
                t.put(x0 + x, y0 + y, "red", 3 if a + b < 2 else 2)
            elif not all(inside(a + da, b + db, HOOP) for da in (-2, 0, 2) for db in (-2, 0, 2)):
                # The skin by the hoop: in its shadow low on the right.
                t.put(x0 + x, y0 + y, "head", 4 if a + b < -4 else 2 if a + b > 4 else 3)
            else:
                t.put(x0 + x, y0 + y, "head", 3 if a + b > 5 else 4)


def shell_face(t, rect, direction):
    """The shell: blue, dark on its two ends by the hoops."""
    x0, y0, w, h = rect
    across = direction in ("up", "down", "north", "south")
    base = {"up": 3, "down": 1}.get(direction, 2)
    for y in range(h):
        for x in range(w):
            end = (x in (0, w - 1)) if across else (y in (0, h - 1))
            t.put(x0 + x, y0 + y, "blue", 1 if end else base)


def mallet(m, side):
    """A mallet in the hand at rest: a wooden shaft and a felt ball, built
    along +y from the grip and turned to point at the head."""
    shoulder = SHOULDERS[side]
    pitch, yaw, _ = ARM if side == "right" else [ARM[0], -ARM[1], 0]
    grip = add(shoulder, turn_y(turn_x(GRIPS[side], pitch), -yaw))
    strike = STRIKE if side == "right" else (16 - STRIKE[0], STRIKE[1], STRIKE[2])
    back = -HIT if side == "right" else HIT
    ball = add(shoulder, turn_y(sub(strike, shoulder), back))
    d = sub(ball, grip)
    length = math.sqrt(sum(v * v for v in d))
    rotation = {
        "origin": [round(v, 3) for v in grip],
        "x": round(math.degrees(math.acos(d[1] / length)), 2),
        "y": round(math.degrees(math.atan2(d[0], d[2])), 2),
    }
    part = f"mallet_{side}"
    gx, gy, gz = (round(v, 3) for v in grip)
    m.bar("y", (gx, gz), gy - 1.4, gy - 1, 0.7, "black", rotation=rotation, part=part)
    m.bar("y", (gx, gz), gy - 1, gy + length - BALL / 2, 0.5, "wood", rotation=rotation, part=part)
    m.bar("y", (gx, gz), gy + length - BALL / 2, gy + length + BALL / 2, BALL, "felt",
          rotation=rotation, part=part)


def build(m):
    HEADS.clear()
    # The shell, round in steps, open at its ends (the heads close it).
    for hz, hy in SHELL:
        m.box((SHELL_X[0], Y - hy, Z - hz), (SHELL_X[1], Y + hy, Z + hz), "blue",
              skip=("west", "east"), paint=shell_face)
    # The hoops: their rims in steps, then each head as one face.
    for (x0, x1), outside in zip(HOOPS, ("west", "east")):
        for hz, hy in HOOP:
            m.box((x0, Y - hy, Z - hz), (x1, Y + hy, Z + hz), "wood", skip=(outside,))
        x = x0 if outside == "west" else x1
        m.box((x, Y - 6.5, Z - 6.5), (x, Y + 6.5, Z + 6.5), "head",
              skip=tuple(d for d in commun.DIRECTIONS if d != outside), paint=head_face)
    # The tension rods, hoop to hoop, on the shell's four slants.
    for angle in (45, 135, 225, 315):
        m.box((SHELL_X[0], Y + 5.9, Z - 0.3), (SHELL_X[1], Y + 6.6, Z + 0.3), "silver",
              rotation={"origin": [8, Y, Z], "axis": "x", "angle": angle})
    # The carrier against the chest, and the straps over the shoulders: a
    # part that follows the body, drawn only while the drum is worn.
    m.box((6, Y - 2, 8), (10, Y + 2.5, Z - 6), "silver", part="straps")
    for x in (5, 9.8):
        m.box((x, Y + 2.5, 8), (x + 1.2, 8, 8.4), "black", part="straps")
        m.box((x, 0, 3.6), (x + 1.2, 8, 4), "black", part="straps")
    mallet(m, "right")
    mallet(m, "left")


def wear(t, heavy, seed):
    """The shared dents, then stains on the heads; very worn, the skin
    greyed where the mallets hit."""
    c = commun.wear(t, heavy, seed)
    rand = random.Random(seed)
    for x0, y0, w, h in HEADS:
        skin = [(x0 + x, y0 + y) for y in range(h) for x in range(w) if c.mat[y0 + y][x0 + x] == "head"]
        for _ in range(6 if heavy else 2):
            x, y = rand.choice(skin)
            for dx, dy in ((0, 0), (1, 0), (0, 1)):
                if c.mat[y + dy][x + dx] == "head":
                    c.mat[y + dy][x + dx], c.lvl[y + dy][x + dx] = "wood", 4
        if heavy:
            for x, y in skin:
                a, b = x - x0 + 0.5 - w / 2, y - y0 + 0.5 - h / 2
                if math.hypot(a, b - 1) < 2.2 and c.mat[y][x] == "head":
                    c.lvl[y][x] = 1
    return c


# Held by a mob, or anywhere it is not worn: hung from the hand, smaller.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [90, 0, 0], "translation": [3, 1, 0], "scale": [0.5, 0.5, 0.5]},
    "firstperson_righthand": {"rotation": [0, 180, 0], "translation": [-9, 0, 4], "scale": [1, 1, 1]},
}
# Played, in the first person: the drum raised into view and seen from
# behind, the mallets on both sides, so that the hits show.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [30, 180, 0], "translation": [-9, 2, -6], "scale": [1, 1, 1]},
}
# Where the accessories are clamped on top of the shell (src/percussion.rs),
# slot 1 to 5 from the player's right to their left.
MOUNTS = [{"at": [x, Y + 6.5, z], "rotation": [0, 0, 0]}
          for x, z in ((4.8, 16.5), (6.4, 12.8), (8, 17.5), (9.6, 12.8), (11.2, 16.5))]

# Worn on the chest whenever held. The arms hold the mallets by the heads;
# a hit turns an arm (and its mallet with it) toward the drum: the right on
# the right head, the left on the left.
POSE = {
    "anchor": "body",
    # The notes come out of the head hit: the right, then the left.
    "notes_from": [[round(HOOPS[0][0] - 0.8, 2), Y, Z], [round(HOOPS[1][1] + 0.8, 2), Y, Z]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    "worn_when_held": True,
    "arms": {
        "right": {"rest": LOW, "playing": [a - b for a, b in zip(ARM, LOW)], "beat_right": [0, -HIT, 0]},
        "left": {"rest": [LOW[0], -LOW[1], 0], "playing": [ARM[0] - LOW[0], LOW[1] - ARM[1], 0],
                 "beat_left": [0, HIT, 0]},
    },
    "parts": {
        "straps": {"follows": "body"},
        "mallet_right": {"follows": "right_arm", "modelled_at": ARM},
        "mallet_left": {"follows": "left_arm", "modelled_at": [ARM[0], -ARM[1], 0]},
    },
    "mounts": MOUNTS,
}
