"""The triangle's 3D model, texture and pose (see both/instruments/MODELES.md
and tenu.py): hung from its cord in the left hand, open at its bottom
right corner; the right hand holds the beater and strikes its side.
"""
import math

import tenu

NAME = "triangle"
READY = True

REST = {"right": [-15, -5, 0], "left": [-20, 5, 0]}
PLAY = {"right": [-60, -12, 0], "left": [-72, 22, 0]}
BEAT = [12, 0, 0]
SIDE = 5


def corners():
    """The triangle's top, bottom left and bottom right (the player's)."""
    gx, gy, gz = tenu.grip("left", PLAY["left"])
    top = (gx - 0.5, gy - 3.4, gz)
    dy = SIDE * math.sqrt(3) / 2
    return top, (top[0] + SIDE / 2, top[1] - dy, gz), (top[0] - SIDE / 2, top[1] - dy, gz)


def build(m):
    gx, gy, gz = tenu.grip("left", PLAY["left"])
    top, left, right = corners()
    m.bar("y", (top[0], gz), top[1] + 0.3, gy - 1, 0.3, "tape", part="triangle")
    tenu.rod(m, right, top, 0.5, "silver", "triangle")
    tenu.rod(m, top, left, 0.5, "silver", "triangle")
    tenu.rod(m, left, (right[0] + 0.6, right[1], gz), 0.5, "silver", "triangle")
    # The beater, from the right fist to the triangle's right side.
    hx, hy, hz = tenu.grip("right", PLAY["right"])
    m.bar("z", (hx, hy), hz - 1.2, hz + 1.2, 0.7, "black", part="beater")
    aim = [(t + r) / 2 for t, r in zip(top, right)]
    tenu.rod(m, (hx, hy, hz + 1), (aim[0] - 0.5, aim[1] + 1.5, aim[2] + 0.4), 0.3, "silver", "beater")


DISPLAY = tenu.DISPLAY
DISPLAY_PLAYING = tenu.DISPLAY_PLAYING

POSE = {
    "anchor": "body",
    "notes_from": [[round(v, 2) for v in corners()[0]]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    "worn_when_held": True,
    "arms": tenu.arms(REST, PLAY, {"right": BEAT}),
    "parts": {
        "triangle": {"follows": "left_arm", "modelled_at": PLAY["left"]},
        "beater": {"follows": "right_arm", "modelled_at": PLAY["right"]},
    },
}
