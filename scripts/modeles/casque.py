"""The ear defenders' 3D model and texture (see src/earmuffs.rs): two yellow
cups on black cushions, and the band over the head. Modelled around the head,
which fills 1.6 to 14.4 on the game's head slot, front to the north.
"""
import commun

# Safety yellow, from the outline to the shine.
commun.PALETTES["hivis"] = [(110, 78, 0), (196, 148, 0), (244, 196, 8), (255, 222, 44), (255, 244, 150)]

DISPLAY = {
    "gui": {"rotation": [20, 215, 0], "translation": [0, -1, 0], "scale": [0.72, 0.72, 0.72]},
    "ground": {"translation": [0, 2, 0], "scale": [0.45, 0.45, 0.45]},
    "fixed": {"rotation": [0, 180, 0], "translation": [0, -1, 0], "scale": [0.8, 0.8, 0.8]},
    "thirdperson_righthand": {"rotation": [60, 45, 0], "translation": [0, 1, 0], "scale": [0.4, 0.4, 0.4]},
    "firstperson_righthand": {"rotation": [0, 215, 0], "translation": [0, 1, 0], "scale": [0.4, 0.4, 0.4]},
}


def build(m):
    # Each side, mirrored: the cushion against the head, the shell, its boss,
    # and the arm up to the band.
    for side in (lambda a, b: (a, b), lambda a, b: (16 - b, 16 - a)):
        for (x0, x1), (y0, y1), (z0, z1), mat in (
            ((0.2, 1.4), (3.4, 11.8), (4.4, 11.6), "black"),
            ((-2.0, 0.2), (3.8, 11.4), (4.8, 11.2), "hivis"),
            ((-2.8, -2.0), (5.0, 10.2), (6.0, 10.0), "hivis"),
            ((-0.8, 0.2), (11.4, 15.4), (7.2, 8.8), "black"),
        ):
            a, b = side(x0, x1)
            m.box((a, y0, z0), (b, y1, z1), mat)
    m.box((-0.8, 15.4, 6.6), (16.8, 16.6, 9.4), "black")


def write():
    m = commun.Model("earmuffs")
    build(m)
    t, rects = commun.paint(m)
    (commun.ASSETS / "textures" / "item" / "earmuffs.png").write_bytes(commun.png(t.rgba()))
    elements = [
        commun.element(b, {d: rects[(n, d)] for d in commun.DIRECTIONS if (n, d) in rects}, t.size)
        for n, b in enumerate(m.boxes)
    ]
    commun.write_json(commun.ASSETS / "models" / "item" / "earmuffs.json", {
        "textures": commun.textures("instruments:item/earmuffs"),
        "elements": elements,
        "display": DISPLAY,
    })
