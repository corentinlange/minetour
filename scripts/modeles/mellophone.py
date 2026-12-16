"""The mellophone's 3D model, texture and pose: see both/instruments/MODELES.md,
and trumpet.py, which it follows.

A marching mellophone in F: held as a big trumpet, about 70 cm from the
mouthpiece to the bell's rim, 13 texels, the bell 5.8 across (32 cm). The
mouthpiece's rim at (8, 8, 8), the bell toward +z, the valves' buttons up,
the round wrap of its tubing under them, the player's left toward +x.
"""
from commun import paint_face
from trumpet import button_top
from tubes import path, reach, rim, rounded

NAME = "mellophone"
READY = True

VALVES = (12.6, 13.9, 15.2)
BELL = 23.0          # the rim's front
BELL_HALF = 2.9


def build(m):
    # The mouthpiece: its cup, then its shank.
    m.bar("z", (8, 8), 8, 8.7, 1.6, "silver")
    m.bar("z", (8, 8), 8.7, 9.9, 0.9, "silver")
    # The pipe from the mouthpiece through the valves to the bell.
    m.bar("z", (8, 8), 9.9, 18.0, 1.1, "brass")
    # The bell, flaring in steps, open at the front, then its rim.
    for z0, z1, size in ((18.0, 19.3, 1.8), (19.3, 20.5, 2.7), (20.5, 21.5, 3.8), (21.5, 22.2, 4.9)):
        m.bar("z", (8, 8), z0, z1, size, "brass", skip=("south",))
    rim(m, (8, 8), BELL, BELL_HALF)
    # The three valves, their stems and buttons (the moving parts).
    for n, z in enumerate(VALVES, 1):
        m.box((7.3, 6.0, z - 0.6), (8.7, 9.6, z + 0.6), "silver")
        part = f"valve{n}"
        m.bar("y", (8, z), 9.6, 10.3, 0.45, "silver", part=part)
        m.bar("y", (8, z), 10.3, 10.6, 0.95, "head", part=part,
              paint=lambda t, r, d: button_top(t, r, d) if d == "up" else paint_face(t, r, "head", d))
    # The wrap: from under the last valve round an oval under the valves,
    # and up into the pipe before the bell.
    path(m, [[8, 6.0, 15.2], [8, 4.7, 16.5], [8, 3.4, 15.4], [8, 3.1, 13.2], [8, 3.7, 11.0],
             [8, 5.1, 10.4], [8, 6.5, 11.3], [8, 7.6, 11.8]],
         [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.9], up=(1, 0, 0))
    # The main tuning slide, out on the left, and the third valve's slide.
    m.bar("x", (4.7, 16.5), 8.4, 10.3, 0.75, "brass")
    m.bar("y", (10.3, 16.5), 4.3, 7.6, 0.75, "brass")
    m.bar("x", (7.6, 16.9), 8.4, 10.3, 0.75, "brass")
    m.bar("x", (7.0, VALVES[2]), 8.7, 9.6, 0.7, "brass")
    m.bar("z", (9.6, 7.0), VALVES[2] - 0.35, VALVES[2] + 2.0, 0.7, "brass")
    rounded(m)


# The right hand by the first valve, fingers on the buttons; the left holds
# the casings and the wrap from below on its side.
RIGHT, _ = reach("right", (6.5, 8.6, 12.8), "head")
LEFT, _ = reach("left", (9.9, 5.8, 14.4), "head")

# In the hand, at rest: held by the valves, the bell forward and down.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [70, 180, 0], "translation": [0, -5.5, 1.4], "scale": [1, 1, 1]},
    "firstperson_righthand": {"rotation": [10, -150, 0], "translation": [3.5, 1, 3], "scale": [0.9, 0.9, 0.9]},
}
# In the first person, played: at the mouth, below the eyes, the bell ahead.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [-4, 180, 0], "translation": [-9, 2.6, 6.7], "scale": [1, 1, 1]},
}
POSE = {
    "anchor": "head",
    # The notes come out of the bell.
    "notes_from": [[8, 8, BELL + 1]],
    "place": {"translation": [0, 0, 0], "rotation": [4, 0, 0], "scale": [1, 1, 1]},
    "follow_head": True,
    # An F horn: the concert pitches it plays with no valve (the trumpet's a
    # fourth lower), and the valves that lower them 0 to 6 semitones.
    "fingering": {
        "harmonics": [41, 53, 60, 65, 69, 72, 77, 81],
        "valves": [[], [2], [1], [1, 2], [2, 3], [1, 3], [1, 2, 3]],
    },
    "arms": {
        "right": {"rest": RIGHT, "beat": [4, 0, 0], "sway": [1.5, 0, 0]},
        "left": {"rest": LEFT, "sway": [1.5, 0, 0]},
    },
    "parts": {
        "valve1": {"pivot": [8, 8, 8], "valve1": {"translation": [0, -0.5, 0]}},
        "valve2": {"pivot": [8, 8, 8], "valve2": {"translation": [0, -0.5, 0]}},
        "valve3": {"pivot": [8, 8, 8], "valve3": {"translation": [0, -0.5, 0]}},
    },
}
