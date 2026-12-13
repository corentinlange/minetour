"""The guiro's 3D model, texture and pose (see both/instruments/MODELES.md
and tenu.py): the ridged gourd held across the chest by the left hand, the
right drawing the scraper along its ridges at each note.
"""
import tenu

NAME = "guiro"
READY = True

REST = {"right": [-15, -5, 0], "left": [-20, 5, 0]}
PLAY = {"right": [-66, -16, 0], "left": [-60, 26, 0]}
SCRAPE = [0, -18, 0]
LENGTH = 7


def ridges(t, rect, direction):
    """The gourd's sides, ridged across its length."""
    x0, y0, w, h = rect
    along_x = direction in ("up", "down", "north", "south")
    for y in range(h):
        for x in range(w):
            n = x if along_x else y
            level = 1 if n % 2 else (3 if direction == "up" else 2)
            if direction in ("west", "east"):
                level = 2
            t.put(x0 + x, y0 + y, "wood", level)


def build(m):
    gx, gy, gz = tenu.grip("left", PLAY["left"])
    # Held by its end, a little ahead of the fist.
    y, gz = gy + 1, gz + 1
    m.box((gx - LENGTH, y - 1.1, gz - 1.1), (gx + 1.2, y + 1.1, gz + 1.1), "wood", part="gourd", paint=ridges)
    m.box((gx - LENGTH + 1, y - 1.4, gz - 1.4), (gx - 1, y + 1.4, gz + 1.4), "wood", part="gourd", paint=ridges)
    hx, hy, hz = tenu.grip("right", PLAY["right"])
    m.bar("z", (hx, hy), hz - 1, hz + 1, 0.7, "wood", part="scraper")
    tenu.rod(m, (hx, hy, hz + 1), (gx - LENGTH / 2, y + 1.6, gz), 0.4, "silver", "scraper")


DISPLAY = tenu.DISPLAY
DISPLAY_PLAYING = tenu.DISPLAY_PLAYING

POSE = {
    "anchor": "body",
    "notes_from": [[round(v, 2) for v in tenu.grip("left", PLAY["left"])]],
    "place": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
    "follow_head": False,
    "worn_when_held": True,
    "arms": tenu.arms(REST, PLAY, {"right": SCRAPE}),
    "parts": {
        "gourd": {"follows": "left_arm", "modelled_at": PLAY["left"]},
        "scraper": {"follows": "right_arm", "modelled_at": PLAY["right"]},
    },
}
