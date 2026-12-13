"""The maracas' 3D model, texture and pose (see both/instruments/MODELES.md
and tenu.py): one in each hand, upright in front of the chest while
played; a note shakes one down, the right then the left.
"""
import tenu

NAME = "maracas"
READY = True

REST = {"right": [-20, -5, 0], "left": [-20, 5, 0]}
PLAY = {"right": [-68, -18, 0], "left": [-68, 18, 0]}
SHAKE = [16, 0, 0]
COLOURS = {"right": "red", "left": "green"}


def band(colour):
    """A gourd's side: its colour, a white band round its middle."""
    def paint(t, rect, direction):
        x0, y0, w, h = rect
        for y in range(h):
            for x in range(w):
                if direction in ("up", "down"):
                    t.put(x0 + x, y0 + y, colour, 3 if direction == "up" else 1)
                elif y == h // 2:
                    t.put(x0 + x, y0 + y, "white", 3)
                else:
                    t.put(x0 + x, y0 + y, colour, 1 if x in (0, w - 1) else 3 if y < h // 2 else 2)
    return paint


def top(side):
    gx, gy, gz = tenu.grip(side, PLAY[side])
    return [gx, round(gy + 3.6, 2), gz]


def build(m):
    for side in ("right", "left"):
        gx, gy, gz = tenu.grip(side, PLAY[side])
        part = f"maraca_{side}"
        m.bar("y", (gx, gz), gy - 1.2, gy + 2.1, 0.7, "wood", part=part)
        tenu.octagon(m, top(side), 3, 3.2, "y", COLOURS[side], part, paint=band(COLOURS[side]))


DISPLAY = tenu.DISPLAY
DISPLAY_PLAYING = tenu.DISPLAY_PLAYING

POSE = {
    "anchor": "body",
    "notes_from": [top("right"), top("left")],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    "worn_when_held": True,
    "arms": tenu.arms(REST, PLAY, {"right": SHAKE, "left": SHAKE}),
    "parts": {f"maraca_{side}": {"follows": f"{side}_arm", "modelled_at": PLAY[side]} for side in ("right", "left")},
}
