"""The trombone's 3D model, texture and pose: see both/instruments/MODELES.md,
and trumpet.py for the reference.

About 115 cm closed, 20 texels: the mouthpiece's rim at (8, 8, 8), the
slide ahead toward +z, the bell section on the player's left (+x), its
tuning slide back along the left of the head.

The outer slide (the hand's brace, the bow) is the moving part `slide`.
The body has the slide's tubes in first position and a thin bar across
their ends, so the trombone reads whole where the parts are not drawn
(held at rest, first person); played, the outer tubes, a little thicker,
slide out over them.
"""
from commun import paint_face

NAME = "trombone"
READY = True

# The slide's axis: the upper tube (mouthpiece) and the lower one.
UP, LOW = 8, 6.3
# The bell section's axis, on the left: the bell's pipe and the return pipe.
BX, BY = 12.6, 8.4
# How far the slide goes out at the lowest position (7th), in texels: a
# real slide goes out about twice as far, but a straight arm reaches no
# further from the shoulder.
TRAVEL = 3.5


def bell_front(t, rect, direction):
    """The bell seen from the front: its rim, and the dark inside."""
    x0, y0, w, h = rect
    for y in range(h):
        for x in range(w):
            if x in (0, w - 1) or y in (0, h - 1):
                t.put(x0 + x, y0 + y, "brass", 3 if x + y < w else 2)
            else:
                t.put(x0 + x, y0 + y, "hole", 1 if x + y > 2 else 0)


def build(m):
    # The mouthpiece: its cup, then its shank.
    m.bar("z", (8, UP), 8, 8.7, 1.3, "silver")
    m.bar("z", (8, UP), 8.7, 9.6, 0.6, "silver")
    # The slide's tubes, braced at the back, a thin bar across their ends
    # (inside the bow while the slide is in).
    m.bar("z", (8, UP), 9.6, 21.5, 0.8, "brass")
    m.bar("z", (8, LOW), 10, 21.5, 0.8, "brass")
    m.bar("y", (8, 10.1), LOW, UP, 0.4, "brass")
    m.bar("y", (8, 21.2), LOW, UP, 0.4, "brass")
    # The bell: its pipe back along the head, flaring in steps to the front.
    m.bar("z", (BX, BY), 3.6, 14.2, 0.8, "brass")
    for z0, z1, size in ((14.2, 15.6, 1.3), (15.6, 16.8, 2), (16.8, 17.9, 2.8), (17.9, 18.8, 3.5)):
        m.bar("z", (BX, BY), z0, z1, size, "brass", skip=("south",))
    m.bar("z", (BX, BY), 18.8, 19.3, 4.1, "brass", paint=lambda t, r, d: (
        bell_front(t, r, d) if d == "south" else paint_face(t, r, "brass", d)))
    # The tuning slide's bow behind, the return pipe, the gooseneck into
    # the slide's lower tube, and the bell brace by the left hand.
    m.bar("y", (BX, 3.2), LOW - 0.4, BY + 0.4, 0.8, "brass")
    m.bar("z", (BX, LOW), 3.6, 10.4, 0.8, "brass")
    m.bar("x", (LOW, 10.1), 8.2, BX - 0.4, 0.6, "brass")
    m.bar("x", (BY - 0.2, 10.1), 8.3, BX - 0.4, 0.4, "brass")
    # The outer slide (the moving part): the hand's brace, the tubes, the bow
    # and its rubber bumper.
    m.bar("y", (8, 11), LOW, UP, 0.4, "brass", part="slide")
    m.bar("z", (8, UP), 10.6, 21.7, 0.9, "brass", part="slide")
    m.bar("z", (8, LOW), 10.6, 21.7, 0.9, "brass", part="slide")
    m.bar("y", (8, 22.1), LOW - 0.5, UP + 0.5, (1, 0.8), "brass", part="slide")
    m.bar("y", (8, 22.6), LOW - 0.3, LOW + 0.5, 0.5, "black", part="slide")


# In the hand, at rest: carried by the back of the slide, pointing down and
# ahead along the leg.
DISPLAY = {
    "thirdperson_righthand": {"rotation": [200, 0, 0], "translation": [0, 0, 4], "scale": [1, 1, 1]},
    "firstperson_righthand": {"rotation": [20, -140, 0], "translation": [4, -2, 1], "scale": [1, 1, 1]},
}
# In the first person, played: at the mouth, below the eyes, the slide ahead.
DISPLAY_PLAYING = {
    "firstperson_righthand": {"rotation": [-8, 180, 0], "translation": [-9, 2, 6.7], "scale": [1, 1, 1]},
}
# Played: at the mouth, the slide a little down; the left hand holds the
# bell's pipe by the mouthpiece, the right holds the slide's brace and
# follows it out, a position (a semitone below the open note) at a time.
POSE = {
    "anchor": "head",
    # The notes come out of the bell.
    "notes_from": [[BX, BY, 20]],
    "place": {"translation": [0, 0, 0], "rotation": [12, 0, 0], "scale": [1, 1, 1]},
    "follow_head": True,
    # Concert pitches the trombone plays in first position (its harmonics on
    # B flat); each position lower is a semitone.
    "fingering": {"harmonics": [34, 46, 53, 58, 62, 65, 70, 72, 74, 77]},
    "arms": {
        "right": {"rest": [-108.5, -33.5, 0], "slide": [9, 9.5, 0], "sway": [1.5, 0, 0]},
        "left": {"rest": [-108.5, 22, 0], "sway": [1.5, 0, 0]},
    },
    "parts": {
        "slide": {"pivot": [8, 8, 8], "slide": {"translation": [0, 0, TRAVEL]}},
    },
}
