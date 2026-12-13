"""The claves' 3D model, texture and pose (see both/instruments/MODELES.md
and tenu.py): one clave across the left hand, the other in the right fist,
which brings it down on the first.
"""
import tenu

NAME = "claves"
READY = True

REST = {"right": [-15, -5, 0], "left": [-15, 5, 0]}
PLAY = {"right": [-72, -14, 0], "left": [-62, 20, 0]}
BEAT = [10, 0, 0]


def build(m):
    lx, ly, lz = tenu.grip("left", PLAY["left"])
    tenu.rod(m, (lx + 1.5, ly + 0.8, lz), (lx - 5.5, ly + 0.8, lz + 0.8), 1, "wood", "clave_left")
    rx, ry, rz = tenu.grip("right", PLAY["right"])
    tenu.rod(m, (rx - 0.5, ry + 0.5, rz), (rx + 5, ry + 1.2, rz + 2.5), 1, "wood", "clave_right")


DISPLAY = tenu.DISPLAY
DISPLAY_PLAYING = tenu.DISPLAY_PLAYING

POSE = {
    "anchor": "body",
    "notes_from": [[round(v, 2) for v in tenu.grip("left", PLAY["left"])]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    "worn_when_held": True,
    "arms": tenu.arms(REST, PLAY, {"right": BEAT}),
    "parts": {
        "clave_left": {"follows": "left_arm", "modelled_at": PLAY["left"]},
        "clave_right": {"follows": "right_arm", "modelled_at": PLAY["right"]},
    },
}
