"""The trumpet's 3D model, texture and pose: the reference instrument (see
both/instruments/MODELES.md).

About 50 cm long, 10 texels: the mouthpiece's rim at (8, 8, 8), the bell
toward +z, the valves' buttons up (+y), the player's left toward +x.
"""
from commun import paint_face

NAME = "trumpet"
READY = True


def bell_front(t, rect, direction):
    """The bell seen from the front: its rim, and the dark inside."""
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            edge = x in (0, w - 1) or y in (0, h - 1)
            if edge:
                t.put(x0 + x, y0 + y, "brass", 3 if x + y < w else 2)
            else:
                t.put(x0 + x, y0 + y, "hole", 1 if x + y > 2 else 0)


def button_top(t, rect, direction):
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            t.put(x0 + x, y0 + y, "head", 4 if x == 0 and y == 0 else 3)


def build(m):
    # The mouthpiece: its cup, then its shank.
    m.bar("z", (8, 8), 8, 8.6, 1.4, "silver")
    m.bar("z", (8, 8), 8.6, 9.6, 0.8, "silver")
    # The pipe from the mouthpiece through the valves to the bell.
    m.bar("z", (8, 8), 9.6, 15.5, 1, "brass")
    # The bell, flaring in steps, open at the front.
    for z0, z1, size in ((15.5, 16.5, 1.6), (16.5, 17.4, 2.4), (17.4, 18.2, 3.2)):
        m.bar("z", (8, 8), z0, z1, size, "brass", skip=("south",))
    m.bar("z", (8, 8), 18.2, 18.6, 3.8, "brass", paint=lambda t, r, d: (
        bell_front(t, r, d) if d == "south" else paint_face(t, r, "brass", d)))
    # The three valves, their stems and buttons (the moving parts).
    for n, z in enumerate((11.2, 12.3, 13.4), 1):
        m.box((7.4, 6.2, z), (8.6, 9.2, z + 0.9), "silver")
        part = f"valve{n}"
        m.bar("y", (8, z + 0.45), 9.2, 9.8, 0.4, "silver", part=part)
        m.bar("y", (8, z + 0.45), 9.8, 10.1, 0.8, "head", part=part,
              paint=lambda t, r, d: button_top(t, r, d) if d == "up" else paint_face(t, r, "head", d))
    # The main tuning slide: down from the leadpipe, under the valves, up into the bell.
    m.bar("y", (8, 10.4), 5.6, 7.5, 0.8, "brass")
    m.bar("z", (8, 6), 9.9, 16.4, 0.8, "brass")
    m.bar("y", (8, 16), 5.6, 7.2, 0.8, "brass")
    # The third valve's slide, on the left.
    m.bar("x", (7, 13.85), 8.6, 9.4, 0.7, "brass")
    m.bar("z", (9.05, 7), 13.5, 15.6, 0.7, "brass")


# In the hand, at rest: held by the valves, the bell forward and a little down.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [70, 180, 0], "translation": [0, -4.5, 1.6], "scale": [1, 1, 1]},
    "firstperson_righthand": {"rotation": [10, -150, 0], "translation": [3.5, 1, 4], "scale": [1, 1, 1]},
}
# In the first person, played: at the mouth, below the eyes, the bell ahead.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [-4, 180, 0], "translation": [-9, 3.2, 6.7], "scale": [1, 1, 1]},
}
# Played: at the mouth, the bell a little down; the right hand on the
# valves, pressing them as it plays, the left holding the casings.
POSE = {
    "anchor": "head",
    # The notes come out of the bell.
    "notes_from": [[8, 8, 19.5]],
    "place": {"translation": [0, 0, 0], "rotation": [8, 0, 0], "scale": [1, 1, 1]},
    "follow_head": True,
    # Concert pitches the trumpet plays with no valve, and the valves that
    # lower them 0 to 6 semitones.
    "fingering": {
        "harmonics": [46, 58, 65, 70, 74, 77, 82],
        "valves": [[], [2], [1], [1, 2], [2, 3], [1, 3], [1, 2, 3]],
    },
    "arms": {
        "right": {"rest": [-120, -33, 0], "beat": [4, 0, 0], "sway": [1.5, 0, 0]},
        "left": {"rest": [-106, 28, 0], "sway": [1.5, 0, 0]},
    },
    "parts": {
        "valve1": {"pivot": [8, 8, 8], "valve1": {"translation": [0, -0.5, 0]}},
        "valve2": {"pivot": [8, 8, 8], "valve2": {"translation": [0, -0.5, 0]}},
        "valve3": {"pivot": [8, 8, 8], "valve3": {"translation": [0, -0.5, 0]}},
    },
}
