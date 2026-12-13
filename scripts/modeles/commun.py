"""What the instruments' 3D models share: boxes laid out on one texture, the
icons' palettes, faces painted lit from the top left, wear, and the files the
game reads. See both/instruments/MODELES.md.

An instrument's module (trumpet.py, ...) builds its model on a Model, in
texels (1/16 of a block), as a block model's elements:

    def build(m):
        m.bar("z", (8, 8), 9, 15, 1, "brass")
"""
import importlib.util
import json
import math
import random
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MOD = ROOT / "both" / "instruments"
ASSETS = MOD / "assets" / "instruments"
POSES = MOD / "src" / "poses"

_spec = importlib.util.spec_from_file_location("dessiner", ROOT / "scripts" / "dessiner-instruments.py")
_sprites = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_sprites)
# The icons' materials, five shades each from the outline (0) to the shine (4).
PALETTES = _sprites.PALETTES
METALS = _sprites.METALS
png = _sprites.png

WEARS = ("", "_dented", "_very_dented")
DIRECTIONS = ("down", "up", "north", "south", "west", "east")
SIGNALS = ("beat", "beat_right", "beat_left", "held", "slide", "valve1", "valve2", "valve3", "sway", "playing")
ANCHORS = ("head", "body", "hand")
# What a moving part follows besides its signals: the instrument (by default),
# the head, or an arm.
FOLLOWS = ("instrument", "head", "body", "right_arm", "left_arm")
# Where the first-person camera is, in the model's texels, for an instrument
# at the mouth (`anchor: "head"`) and one on the chest (`"body"`).
EYE = {"head": (8, 11.9, 4), "body": (8, 9.9, 6)}


def until_played(translation=(0, 0, 0), rotation=(0, 0, 0)):
    """A part's moves away from where it is modelled, undone while playing:
    a mouthpiece hanging at rest, at the lips when played."""
    return {
        "rest": {"translation": list(translation), "rotation": list(rotation)},
        "playing": {"translation": [-v for v in translation], "rotation": [-v for v in rotation]},
    }


def seen_from(eye, rotation=(0, 0, 0)):
    """A first-person display that puts the camera at `eye` (texels, in the
    model) looking ahead, then turns the model by `rotation` about the eye:
    what the player would see of it worn. The first-person hand's place is
    (0.56, -0.52, -0.72) blocks from the camera; the display turns the model
    half round, its centre (8, 8, 8) first."""
    x, y, z = eye
    return {"rotation": [rotation[0], 180 + rotation[1], rotation[2]], "scale": [1, 1, 1],
            "translation": [round(-8.96 + x - 8, 2), round(8.32 - y + 8, 2), round(11.52 + z - 8, 2)]}


class Box:
    def __init__(self, frm, to, mat, rotation, skip, paint, part):
        self.frm = [float(v) for v in frm]
        self.to = [float(v) for v in to]
        self.mat = mat
        self.rotation = rotation
        self.skip = set(skip)
        self.paint = paint
        self.part = part

    def face_size(self, direction):
        """The face's width and height in texels."""
        dx, dy, dz = (b - a for a, b in zip(self.frm, self.to))
        return {
            "down": (dx, dz), "up": (dx, dz),
            "north": (dx, dy), "south": (dx, dy),
            "west": (dz, dy), "east": (dz, dy),
        }[direction]


class Model:
    """An instrument's boxes: those of its body, and those of its moving
    parts (`part="slide"`), drawn and moved apart while it is played."""

    def __init__(self, name):
        self.name = name
        self.boxes = []

    def box(self, frm, to, mat, rotation=None, skip=(), paint=None, part=None):
        """A box from `frm` to `to` of material `mat` (a PALETTES key).
        `rotation` is the element's, as in a model file
        ({"origin": [8, 8, 8], "axis": "z", "angle": 30}, or "x", "y", "z"
        angles in degrees for a turn about several axes). `skip` leaves faces
        out ("north"...), `paint(texture, rect, direction)` paints a face
        instead of `paint_face`."""
        for a, b in zip(frm, to):
            assert -16 <= a <= b <= 32, (self.name, frm, to)
        self.boxes.append(Box(frm, to, mat, rotation, skip, paint, part))
        return self.boxes[-1]

    def bar(self, axis, center, start, end, size, mat, **kw):
        """A square bar along `axis` ("x", "y" or "z") from `start` to `end`,
        `size` thick (or (a, b) for the other two axes in order), centred on
        `center`, the other two coordinates in x, y, z order."""
        i = "xyz".index(axis)
        a, b = (size, size) if isinstance(size, (int, float)) else size
        others = [j for j in range(3) if j != i]
        frm, to = [0.0] * 3, [0.0] * 3
        frm[i], to[i] = start, end
        for j, c, s in zip(others, center, (a, b)):
            frm[j], to[j] = c - s / 2, c + s / 2
        return self.box(frm, to, mat, **kw)

    def parts(self):
        names = []
        for box in self.boxes:
            if box.part and box.part not in names:
                names.append(box.part)
        return names


# ---- The texture ----


class Texture:
    """A texture as materials and shades, as the icons are drawn."""

    def __init__(self, size):
        self.size = size
        self.mat = [[None] * size for _ in range(size)]
        self.lvl = [[0] * size for _ in range(size)]

    def put(self, x, y, mat, level):
        if 0 <= x < self.size and 0 <= y < self.size:
            self.mat[y][x] = mat
            self.lvl[y][x] = max(0, min(4, level))

    def copy(self):
        other = Texture(self.size)
        other.mat = [row[:] for row in self.mat]
        other.lvl = [row[:] for row in self.lvl]
        return other

    def rgba(self):
        return [
            [(0, 0, 0, 0) if m is None else PALETTES[m][lv] + (255,) for m, lv in zip(mr, lr)]
            for mr, lr in zip(self.mat, self.lvl)
        ]


def pixels(texels):
    return max(1, math.ceil(texels - 1e-6))


def layout(model):
    """Each face's rectangle on the texture, one texel a pixel, packed in
    rows: the texture's side and {(box index, direction): (x, y, w, h)}."""
    faces = []
    for n, box in enumerate(model.boxes):
        for d in DIRECTIONS:
            if d not in box.skip:
                w, h = box.face_size(d)
                faces.append((pixels(h), pixels(w), n, d))
    faces.sort(key=lambda f: (-f[0], -f[1], f[2]))
    for size in (16, 32, 64, 128):
        rects, x, y, row = {}, 0, 0, 0
        for h, w, n, d in faces:
            if x + w > size:
                x, y, row = 0, y + row, 0
            rects[(n, d)] = (x, y, w, h)
            x, row = x + w, max(row, h)
        if y + row <= size:
            return size, rects
    raise ValueError(f"{model.name}: too many faces for a 128x128 texture")


def paint_face(t, rect, mat, direction):
    """A face lit from above: tops a shade lighter, a big face outlined and
    lit on its top and left edges, a long thin top with a glint."""
    x0, y0, w, h = rect
    base = 3 if direction == "up" else 2
    for y in range(h):
        for x in range(w):
            level = base
            if w >= 3 and h >= 3:
                if x in (0, w - 1) or y in (0, h - 1):
                    level = 1
                elif x == 1 or y == 1:
                    level = base + 1
            t.put(x0 + x, y0 + y, mat, level)
    if mat in METALS and direction == "up" and min(w, h) <= 2 and max(w, h) >= 4:
        t.put(x0 + (1 if w > h else 0), y0 + (0 if w > h else 1), mat, 4)


def paint(model):
    size, rects = layout(model)
    t = Texture(size)
    for n, box in enumerate(model.boxes):
        for d in DIRECTIONS:
            if (n, d) in rects:
                (box.paint or (lambda t, r, d, m=box.mat: paint_face(t, r, m, d)))(t, rects[(n, d)], d)
    return t, rects


def wear(t, heavy, seed):
    """Dents (a dark pixel by a light one) in the metal; heavily worn, more
    of them, green patina on the brass's shadows and scuffed drum heads."""
    c = t.copy()
    rand = random.Random(seed)
    metal = [(x, y) for y in range(c.size) for x in range(c.size) if c.mat[y][x] in METALS]
    for _ in range(len(metal) // (8 if heavy else 18)):
        x, y = rand.choice(metal)
        c.lvl[y][x] = max(1, c.lvl[y][x] - 1)
        nx, ny = x + rand.choice((-1, 1)), y + rand.choice((-1, 0, 1))
        if 0 <= nx < c.size and 0 <= ny < c.size and c.mat[ny][nx] in METALS:
            c.lvl[ny][nx] = min(4, c.lvl[ny][nx] + 1)
    if heavy:
        for y in range(c.size):
            for x in range(c.size):
                if c.mat[y][x] == "brass" and c.lvl[y][x] <= 2 and rand.random() < 0.3:
                    c.mat[y][x] = "patina"
                elif c.mat[y][x] in ("head", "felt", "white") and rand.random() < 0.15:
                    c.lvl[y][x] = max(1, c.lvl[y][x] - 1)
    return c


# ---- Files ----


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(value, indent=2)
    # Lists of numbers on one line.
    text = re.sub(r"\[[-\d.,\s]*\]", lambda m: json.dumps(json.loads(m.group())), text)
    path.write_text(text + "\n")


def element(box, rects, size):
    faces = {}
    k = 16 / size
    for d in DIRECTIONS:
        if d in rects:
            x, y, w, h = rects[d]
            faces[d] = {"uv": [round(v * k, 4) for v in (x, y, x + w, y + h)], "texture": "#0"}
    value = {"from": box.frm, "to": box.to}
    if box.rotation:
        value["rotation"] = box.rotation
    value["faces"] = faces
    return value


def textures(path):
    return {"0": path, "particle": path}


def check_pose(name, pose, parts):
    assert pose.get("anchor") in ANCHORS, (name, "anchor")
    points = pose.get("notes_from")
    assert points and all(len(p) == 3 for p in points), (name, "notes_from: where the notes come out")
    for side in pose.get("arms", {}).values():
        for key in side:
            assert key == "rest" or key in SIGNALS, (name, "arm signal", key)
    assert set(pose.get("parts", {})) == set(parts), (name, "the parts moved are not the model's", parts)
    for part in pose.get("parts", {}).values():
        assert part.get("follows", "instrument") in FOLLOWS, (name, "follows", part.get("follows"))
        for key in part:
            assert key in ("pivot", "follows", "modelled_at", "rest") or key in SIGNALS, (name, "part signal", key)


def clear(name):
    """Removes the instrument's 3D files from an earlier run (an old part)."""
    sprites = {f"{name}{w}.json" for w in WEARS}
    for path in (ASSETS / "models" / "item").glob(f"{name}_*.json"):
        if path.name not in sprites:
            path.unlink()


def write(module):
    """Writes an instrument's 3D models, textures and pose from its module."""
    name = module.NAME
    clear(name)
    models = ASSETS / "models" / "item"
    if not getattr(module, "READY", False):
        # Not modelled yet: the icon in the hand, as before.
        for w in WEARS:
            write_json(models / f"{name}_3d{w}.json", {
                "parent": "minecraft:item/handheld",
                "textures": {"layer0": f"instruments:item/{name}{w}"},
            })
        write_json(POSES / f"{name}.json", {"anchor": "hand"})
        return
    m = Model(name)
    module.build(m)
    parts = m.parts()
    pose = dict(module.POSE)
    pose.setdefault("parts", {})
    check_pose(name, pose, parts)
    t, rects = paint(m)
    worn = getattr(module, "wear", wear)
    out = ASSETS / "textures" / "item"
    out.mkdir(parents=True, exist_ok=True)
    for w, texture in zip(WEARS, (t, worn(t, False, f"{name}-1"), worn(t, True, f"{name}-2"))):
        (out / f"{name}_3d{w}.png").write_bytes(png(texture.rgba()))
    for group in [None] + parts:
        elements = [
            element(b, {d: rects[(n, d)] for d in DIRECTIONS if (n, d) in rects}, t.size)
            for n, b in enumerate(m.boxes)
            if b.part == group
        ]
        file = f"{name}_3d" if group is None else f"{name}_{group}"
        value = {"textures": textures(f"instruments:item/{name}_3d"), "elements": elements}
        if group is None:
            value["display"] = module.DISPLAY
        write_json(models / f"{file}.json", value)
        for w in WEARS[1:]:
            write_json(models / f"{file}{w}.json", {
                "parent": f"instruments:item/{file}",
                "textures": textures(f"instruments:item/{name}_3d{w}"),
            })
    # The mod draws it on players: in the hand with these displays, the
    # first person's going to DISPLAY_PLAYING while it is played.
    pose["display"] = {
        "third_person": module.DISPLAY["thirdperson_righthand"],
        "first_person": module.DISPLAY["firstperson_righthand"],
        "first_person_playing": module.DISPLAY_PLAYING["firstperson_righthand"],
    }
    write_json(POSES / f"{name}.json", pose)
