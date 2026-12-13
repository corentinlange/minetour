"""The drums' accessories' 3D models and textures (see both/instruments/MODELES.md
and src/percussion.rs): one model each, `accessory_<id>.json`, clamped at
(8, 8, 8), where the mod puts it on one of the drum's `mounts`. Each stands
on a short rod, upright, a little above the hoop.
"""
import commun
import tenu

# Accessory ids (percussion.rs) and their models.
IDS = ["cloche", "crash", "ride", "charleston", "splash", "woodblock", "tambourin", "agogo"]


def clamp(m, height):
    """The clamp on the hoop and the rod up from it."""
    m.box((7.4, 7.6, 7.4), (8.6, 8.4, 8.6), "black")
    m.bar("y", (8, 8), 8.4, 8 + height, 0.4, "silver")


def cymbal(m, y, size, bell=1.4):
    tenu.octagon(m, (8, y, 8), size, 0.3, "y", "brass", None)
    tenu.octagon(m, (8, y + 0.3, 8), bell, 0.5, "y", "brass", None)


def cloche(m):
    clamp(m, 1.6)
    # The bell lying forward, its mouth to the front.
    m.box((7.3, 9.6, 7.4), (8.7, 10.6, 9.4), "black")
    m.box((7.1, 9.4, 9.4), (8.9, 10.9, 10.6), "black", skip=("south",))
    m.box((7.3, 9.6, 10.5), (8.7, 10.7, 10.6), "hole")


def crash(m):
    clamp(m, 4.2)
    cymbal(m, 12, 6)


def ride(m):
    clamp(m, 3.6)
    cymbal(m, 11.4, 7, bell=1.8)


def charleston(m):
    clamp(m, 4.4)
    cymbal(m, 11, 5, bell=1.2)
    tenu.octagon(m, (8, 11.7, 8), 5, 0.3, "y", "brass", None)


def splash(m):
    clamp(m, 3)
    cymbal(m, 10.8, 4, bell=1)


def woodblock(m):
    clamp(m, 1.2)
    m.box((6.4, 9.2, 7.3), (9.6, 10.6, 8.7), "wood")
    m.box((6.8, 9.7, 8.65), (9.2, 9.95, 8.75), "hole")


def tambourin(m):
    clamp(m, 1.8)
    # A half ring of four rods in front of the rod, two jingles on each.
    points = [(8 + 2 * dx, 10, 8 + 2 * dz) for dx, dz in ((-1, 0), (-0.7, 0.7), (0, 1), (0.7, 0.7), (1, 0))]
    for a, b in zip(points, points[1:]):
        tenu.rod(m, a, b, 0.5, "black", None)
    for x, y, z in points[1:4]:
        m.box((x - 0.4, y - 0.5, z - 0.4), (x + 0.4, y + 0.5, z + 0.4), "silver")


def agogo(m):
    clamp(m, 1.4)
    # Two bells, mouths forward: the low one big, the high one small.
    for x, size, length in ((7.1, 1.4, 2.6), (9.1, 1.0, 2.0)):
        h = size / 2
        m.box((x - h, 9.6 - h, 7.6), (x + h, 9.6 + h, 7.6 + length), "silver", skip=("south",))
        m.box((x - h + 0.2, 9.6 - h + 0.2, 7.5 + length), (x + h - 0.2, 9.6 + h - 0.2, 7.6 + length), "hole")
    m.box((6.6, 9.4, 7.2), (9.4, 9.8, 7.6), "silver")


def write():
    models = commun.ASSETS / "models" / "item"
    out = commun.ASSETS / "textures" / "item"
    for id_ in IDS:
        m = commun.Model(f"accessory_{id_}")
        globals()[id_](m)
        t, rects = commun.paint(m)
        (out / f"accessory_{id_}.png").write_bytes(commun.png(t.rgba()))
        elements = [
            commun.element(b, {d: rects[(n, d)] for d in commun.DIRECTIONS if (n, d) in rects}, t.size)
            for n, b in enumerate(m.boxes)
        ]
        commun.write_json(models / f"accessory_{id_}.json", {
            "textures": commun.textures(f"instruments:item/accessory_{id_}"),
            "elements": elements,
        })
