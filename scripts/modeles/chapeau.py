"""The hat's 3D model and texture (see src/hat.rs): a felt hat upside down,
held out in the hand, two bottle caps in the hollow.
"""
import commun
import tenu

# Held flat, a little in front of the fist.
HAND = {"rotation": [0, 0, 0], "translation": [0, 2, 1], "scale": [0.75, 0.75, 0.75]}
DISPLAY = {
    "thirdperson_righthand": {**HAND, "rotation": [75, 0, 0], "translation": [0, 1, 2.5]},
    "firstperson_righthand": {"rotation": [20, 25, 0], "translation": [1, 3, 0], "scale": [0.4, 0.4, 0.4]},
}


def build(m):
    # The crown, underneath: its floor, four walls and the band.
    m.box((4, 5, 4), (12, 6, 12), "wood")
    for frm, to in (((4, 6, 4), (12, 9, 5)), ((4, 6, 11), (12, 9, 12)),
                    ((4, 6, 5), (5, 9, 11)), ((11, 6, 5), (12, 9, 11))):
        m.box(frm, to, "wood")
    m.box((3.8, 7.2, 3.8), (12.2, 8.4, 12.2), "cap_red", skip=("up", "down"))
    # The brim round the opening.
    for frm, to in (((1, 9, 1), (15, 10, 5)), ((1, 9, 11), (15, 10, 15)),
                    ((1, 9, 5), (5, 10, 11)), ((11, 9, 5), (15, 10, 11))):
        m.box(frm, to, "wood")
    # The two caps, one on the other's edge.
    for x, y, z in ((5.4, 7.6, 5.6), (7.9, 8.0, 7.6)):
        tenu.octagon(m, (x + 1.5, y, z + 1.5), 3, 0.8, "y", "green", None)
        m.box((x + 0.7, y + 0.4, z + 0.7), (x + 2.3, y + 0.5, z + 2.3), "white")
        m.box((x + 1.1, y + 0.5, z + 1.1), (x + 1.9, y + 0.6, z + 1.9), "cap_red")


def write():
    m = commun.Model("hat_3d")
    build(m)
    t, rects = commun.paint(m)
    (commun.ASSETS / "textures" / "item" / "hat_3d.png").write_bytes(commun.png(t.rgba()))
    elements = [
        commun.element(b, {d: rects[(n, d)] for d in commun.DIRECTIONS if (n, d) in rects}, t.size)
        for n, b in enumerate(m.boxes)
    ]
    commun.write_json(commun.ASSETS / "models" / "item" / "hat_3d.json", {
        "textures": commun.textures("instruments:item/hat_3d"),
        "elements": elements,
        "display": DISPLAY,
    })
