"""The tambourine's 3D model, texture and pose (see both/instruments/MODELES.md
and tenu.py): held upright by its frame in the left hand, its skin to the
front; the right hand strikes it, the left shakes it.
"""
import tenu

NAME = "tambourine"
READY = True

REST = {"right": [-15, -5, 0], "left": [-20, 5, 0]}
PLAY = {"right": [-62, -14, 0], "left": [-66, 22, 0]}
BEATS = {"right": [14, 0, 0], "left": [0, 0, 10]}
SIZE = 6


def centre():
    gx, gy, gz = tenu.grip("left", PLAY["left"])
    return (gx - SIZE / 2 + 0.3, gy + 1.5, gz + 0.5)


def build(m):
    cx, cy, cz = centre()
    tenu.octagon(m, (cx, cy, cz), SIZE, 1.2, "z", "wood", "tambourine")
    tenu.octagon(m, (cx, cy, cz), SIZE - 0.8, 1.3, "z", "head", "tambourine")
    # The jingles, in pairs through the frame.
    h = SIZE / 2
    for x, y in ((-h, 0), (h, 0), (0, h), (0, -h), (-h * 0.7, h * 0.7), (h * 0.7, -h * 0.7)):
        m.box((cx + x - 0.45, cy + y - 0.45, cz - 0.75), (cx + x + 0.45, cy + y + 0.45, cz + 0.75), "silver",
              part="tambourine")


DISPLAY = tenu.DISPLAY
DISPLAY_PLAYING = tenu.DISPLAY_PLAYING

POSE = {
    "anchor": "body",
    "notes_from": [[round(v, 2) for v in centre()]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    "worn_when_held": True,
    "arms": tenu.arms(REST, PLAY, BEATS),
    "parts": {"tambourine": {"follows": "left_arm", "modelled_at": PLAY["left"]}},
}
