"""The euphonium's 3D model, texture and pose: see both/instruments/MODELES.md,
and trumpet.py for the reference.

Silver plated, about 14 texels tall (the bell 5 across), worn on the chest: the mouthpiece's rim
at the mouth, the bell up on the player's right beside the head, the three
valves in front of the chest, the bottom bow at the stomach. +z is the
player's front, +y up, +x the player's left; the instrument stands in the
plane z = 12.5, a little ahead of the chest (its front is z = 8).
"""
import random

from commun import paint_face, wear as metal_wear

NAME = "euphonium"
READY = True

Z = 12.5         # the plane of the bow, the bell's pipe and the main branch
VZ = 13.4        # the valves, a little ahead of it
BELL_X = 1.4     # the bell's pipe, on the player's right
VALVES = (7.3, 5.8, 4.3)   # valve 1 to 3, from the leadpipe toward the bell


def bell_top(t, rect, direction):
    """The bell seen from above: a lit rim, and the dark inside."""
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            if x in (0, w - 1) or y in (0, h - 1):
                t.put(x0 + x, y0 + y, "silver", 4 if x + y < w else 2)
            else:
                t.put(x0 + x, y0 + y, "hole", 1 if x + y > 3 else 0)


def bell_rim(t, rect, direction):
    """The bell's top, and a brass band around its rim."""
    if direction == "up":
        bell_top(t, rect, direction)
    else:
        paint_face(t, rect, "brass", direction)


def shiny(t, rect, direction):
    """Polished silver: a big face a shade lighter than paint_face, its
    outline kept."""
    paint_face(t, rect, "silver", direction)
    x0, y0, w, h = rect
    for y in range(y0, y0 + h):
        for x in range(x0, x0 + w):
            if t.lvl[y][x] >= 2:
                t.lvl[y][x] = min(4, t.lvl[y][x] + 1)


def button_top(t, rect, direction):
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            t.put(x0 + x, y0 + y, "head", 4 if x == 0 and y == 0 else 3)


def button(t, rect, direction):
    if direction == "up":
        button_top(t, rect, direction)
    else:
        paint_face(t, rect, "head", direction)


def build(m):
    # The bottom bow, the widest pipe, from the bell's pipe to the main
    # branch, its corners cut at 45 degrees.
    m.bar("x", (-0.9, Z), BELL_X + 1, 8.4, 2.4, "silver", paint=shiny)
    for x, y, size, angle in ((BELL_X + 0.6, -0.3, 2.2, -45), (8.9, -0.5, 1.9, 45)):
        m.bar("x", (y, Z), x - size / 2, x + size / 2, (size, 2), "silver", paint=shiny,
              rotation={"origin": [x, y, Z], "axis": "z", "angle": angle})
    # The bell's pipe, up from the bow, and the bell flaring in steps, open
    # at the top, leaning a little out and ahead.
    m.bar("y", (BELL_X, Z), 0.2, 7.5, 2.2, "silver", paint=shiny)
    lean = {"origin": [BELL_X, 7.5, Z], "x": 6, "z": 10}
    for y0, y1, size in ((7.5, 8.8, 2.8), (8.8, 9.9, 3.6), (9.9, 10.9, 4.4)):
        m.bar("y", (BELL_X, Z), y0, y1, size, "silver", rotation=lean, skip=("up",), paint=shiny)
    m.bar("y", (BELL_X, Z), 10.9, 11.8, 5.2, "silver", rotation=lean, paint=bell_rim)
    # The main branch, up from the bow beside the valves.
    m.bar("y", (9.2, Z), 0.2, 3.6, 1.8, "silver", paint=shiny)
    m.bar("x", (2.8, VZ - 0.4), 7.9, 8.4, 1.0, "silver")
    # The three valves ahead of the pipes: casings, brass caps, and the
    # moving stems and buttons.
    for n, x in enumerate(VALVES, 1):
        m.bar("y", (x, VZ), 0.7, 3.7, 1.3, "silver", paint=shiny)
        m.bar("y", (x, VZ), 0.3, 0.7, 1.5, "brass")
        m.bar("y", (x, VZ), 3.7, 4.1, 1.6, "brass")
        part = f"valve{n}"
        m.bar("y", (x, VZ), 4.1, 4.8, 0.4, "silver", part=part)
        m.bar("y", (x, VZ), 4.8, 5.1, 1.0, "head", part=part, paint=button)
    # The valve slides, two loops back between the pipes, their bends brass.
    for y, a, b in ((1.2, VALVES[2], VALVES[1]), (2.4, VALVES[1], VALVES[0])):
        for x in (a, b):
            m.bar("z", (x, y), 10.75, VZ - 0.65, 0.7, "silver")
        m.bar("x", (y, 10.75), a - 0.4, b + 0.4, 0.8, "brass")
    # The main tuning slide, a loop out on the left.
    m.bar("x", (0.9, Z), 10.1, 11.4, 0.8, "silver")
    m.bar("x", (2.5, Z), 10.1, 11.4, 0.8, "silver")
    m.bar("y", (11.4, Z), 0.45, 2.95, 0.9, "brass")
    # The leadpipe, from beside the first valve up and back to the mouthpiece.
    m.bar("y", (8, 13), 3, 10.4, 0.8, "silver",
          rotation={"origin": [8, 3, 13], "axis": "x", "angle": -11.25})
    # The mouthpiece in its receiver: its cup at the lips, then its shank.
    # It follows the head, so that it stays at the lips.
    m.bar("z", (8, 10), 11.1, 12, 1.0, "brass", part="mouthpiece")
    m.bar("z", (8, 10), 10, 10.6, 1.4, "silver", part="mouthpiece")
    m.bar("z", (8, 10), 10.6, 11.1, 0.7, "silver", part="mouthpiece")


def wear(t, heavy, seed):
    """The metal's dents; very worn, the silver also tarnished in its shadows."""
    c = metal_wear(t, heavy, seed)
    if heavy:
        rand = random.Random(seed + "-tarnish")
        for y in range(c.size):
            for x in range(c.size):
                if c.mat[y][x] == "silver" and c.lvl[y][x] <= 2 and rand.random() < 0.3:
                    c.mat[y][x], c.lvl[y][x] = "black", 3
    return c


# In the hand, at rest: held by the valves, bell up, against the right side.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [72, 90, 0], "translation": [-1, 1.3, 4], "scale": [1, 1, 1]},
    "firstperson_righthand": {"rotation": [10, 215, 0], "translation": [3, 0, 1], "scale": [1, 1, 1]},
}
# In the first person, played: the mouthpiece at the mouth, the valves below.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [15, 180, 0], "translation": [-8, 1.5, 7], "scale": [1, 1, 1]},
}
# Played: on the chest, the mouthpiece at the mouth; the right hand on the
# valves, pressing them as it plays, the left arm around the bow.
POSE = {
    "anchor": "body",
    # The notes come out of the bell, up beside the head.
    "notes_from": [[0.6, 12.5, 13]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    # Concert pitches it plays with no valve (an octave under the trumpet),
    # and the valves that lower them 0 to 6 semitones.
    "fingering": {
        "harmonics": [34, 46, 53, 58, 62, 65, 70],
        "valves": [[], [2], [1], [1, 2], [2, 3], [1, 3], [1, 2, 3]],
    },
    "arms": {
        "right": {"rest": [-96, -27, 0], "beat": [3, 0, 0], "sway": [1, 0, 0]},
        "left": {"rest": [-54, 33, 0], "sway": [1, 0, 0]},
    },
    "parts": {
        "mouthpiece": {"follows": "head"},
        "valve1": {"pivot": [8, 8, 8], "valve1": {"translation": [0, -0.5, 0]}},
        "valve2": {"pivot": [8, 8, 8], "valve2": {"translation": [0, -0.5, 0]}},
        "valve3": {"pivot": [8, 8, 8], "valve3": {"translation": [0, -0.5, 0]}},
    },
}
