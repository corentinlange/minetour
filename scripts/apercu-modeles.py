#!/usr/bin/env python3
"""Draws the instruments' 3D models as the game shows them, without the
game: what an instrument's module (scripts/modeles/) wrote, read back from
both/instruments/assets and both/instruments/src/poses, with the game's
conventions (element and display transforms, the player model's parts, the
held item's place in the hand, the first-person hand, the pose of a player
playing). See both/instruments/MODELES.md.

    python3 scripts/apercu-modeles.py INSTRUMENT [...] [--sortie DIR]
    python3 scripts/apercu-modeles.py --planche [--sortie DIR]
    python3 scripts/apercu-modeles.py --percussions [--sortie DIR]

Writes DIR/INSTRUMENT.png (default DIR: both/instruments/target/apercu): the
model alone in its three wears; held at rest, and played, on a player, from
the front, the side and behind, and close; a note, a note of the other hand,
the lowest note, looking up and down, the head turned; in the off hand; in
the first person held, played, at notes, and in the off hand. Each view also
alone in DIR/INSTRUMENT/ (a place for an instrument's own scratch files too).
--planche writes DIR/planche.png: the eighteen side by side. --percussions
writes DIR/percussions.png: the drums' accessories, the snare and bass drums
with five each, and the hand percussions played.
"""
import json
import math
import struct
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "both" / "instruments" / "assets" / "instruments"
POSES = ROOT / "both" / "instruments" / "src" / "poses"
OUT = ROOT / "both" / "instruments" / "target" / "apercu"
INSTRUMENTS = ["trumpet", "trombone", "euphonium", "sousaphone", "alto_sax", "snare_drum", "bass_drum",
               "tambourine", "maracas", "triangle", "claves", "guiro",
               "tenor_sax", "baritone_sax", "mellophone", "flute", "clarinet", "marimba"]
HAND = ["tambourine", "maracas", "triangle", "claves", "guiro"]
# Struck: no breath pushing the first person's display at a note.
DRUMS = {"snare_drum", "bass_drum", "marimba", *HAND}
# The drums' accessories (src/percussion.rs), and those drawn on each drum
# in these views, slot by slot.
ACCESSORIES = ["cloche", "crash", "ride", "charleston", "splash", "woodblock", "tambourin", "agogo"]
KIT = {}
SIGNALS = ("beat", "beat_right", "beat_left", "held", "slide", "valve1", "valve2", "valve3", "sway", "playing")
WEARS = ("", "_dented", "_very_dented")
# Where a played instrument hangs, in the model's texels (+y down, -z the front):
# the mouth, and the top of the chest's front.
ANCHORS = {"head": ("head", (0, -2, -4)), "body": ("body", (0, 0, -2))}
# HumanoidModel's TOOT_HORN pose turns the head's pitch at most this far.
PITCH_LIMIT = 1.2
# The arms' pivots, standing.
SHOULDERS = {"right_arm": (-5, 2, 0), "left_arm": (5, 2, 0)}

# ---- PNG ----


def read_png(path):
    data = Path(path).read_bytes()
    pos, idat, palette, alpha = 8, b"", [], b""
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos:pos + 4])
        kind, body = data[pos + 4:pos + 8], data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, depth, ctype = struct.unpack(">IIBB", body[:10])
            assert depth == 8 and body[12] == 0, f"{path}: only 8-bit, not interlaced"
        elif kind == b"PLTE":
            palette = [tuple(body[i:i + 3]) for i in range(0, len(body), 3)]
        elif kind == b"tRNS":
            alpha = body
        elif kind == b"IDAT":
            idat += body
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ctype]
    raw = zlib.decompress(idat)
    stride = width * channels
    rows, prev, i = [], bytearray(stride), 0
    for _ in range(height):
        kind, line = raw[i], bytearray(raw[i + 1:i + 1 + stride])
        i += 1 + stride
        for x in range(stride):
            a = line[x - channels] if x >= channels else 0
            b, c = prev[x], prev[x - channels] if x >= channels else 0
            if kind == 1:
                line[x] = (line[x] + a) & 255
            elif kind == 2:
                line[x] = (line[x] + b) & 255
            elif kind == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif kind == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        row = []
        for x in range(width):
            px = line[x * channels:(x + 1) * channels]
            if ctype == 6:
                row.append(tuple(px))
            elif ctype == 2:
                row.append(tuple(px) + (255,))
            elif ctype == 0:
                row.append((px[0],) * 3 + (255,))
            elif ctype == 4:
                row.append((px[0],) * 3 + (px[1],))
            else:
                row.append(palette[px[0]] + ((alpha[px[0]] if px[0] < len(alpha) else 255),))
        rows.append(row)
    return rows


def write_png(path, rows):
    height, width = len(rows), len(rows[0])

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    raw = b"".join(b"\0" + bytes(v for px in row for v in px) for row in rows)
    Path(path).write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


# ---- Matrices (4x4, row-major, applied to column vectors) ----


def mul(*ms):
    out = ms[0]
    for m in ms[1:]:
        out = [[sum(out[i][k] * m[k][j] for k in range(4)) for j in range(4)] for i in range(4)]
    return out


def I():
    return [[1.0 if i == j else 0.0 for j in range(4)] for i in range(4)]


def T(x, y, z):
    m = I()
    m[0][3], m[1][3], m[2][3] = x, y, z
    return m


def S(x, y, z):
    m = I()
    m[0][0], m[1][1], m[2][2] = x, y, z
    return m


def RX(a):
    c, s = math.cos(a), math.sin(a)
    return [[1, 0, 0, 0], [0, c, -s, 0], [0, s, c, 0], [0, 0, 0, 1]]


def RY(a):
    c, s = math.cos(a), math.sin(a)
    return [[c, 0, s, 0], [0, 1, 0, 0], [-s, 0, c, 0], [0, 0, 0, 1]]


def RZ(a):
    c, s = math.cos(a), math.sin(a)
    return [[c, -s, 0, 0], [s, c, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]


def apply(m, p):
    return tuple(m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3] for i in range(3))


def rad(v):
    return [math.radians(a) for a in v]


def display(t, left=False):
    """`ItemTransform.apply`: a model's display transform, clamped, turned
    the other way for a left hand."""
    if t is None:
        return I()
    tr = [max(-5.0, min(5.0, v / 16)) for v in t.get("translation", [0, 0, 0])]
    rx, ry, rz = t.get("rotation", [0, 0, 0])
    sc = [max(-4.0, min(4.0, v)) for v in t.get("scale", [1, 1, 1])]
    if left:
        tr[0], ry, rz = -tr[0], -ry, -rz
    return mul(T(*tr), RX(math.radians(rx)), RY(math.radians(ry)), RZ(math.radians(rz)), S(*sc))


def inverse(m):
    """A 4x4 matrix's inverse (Gauss-Jordan)."""
    a = [row[:] + [1.0 if i == j else 0.0 for j in range(4)] for i, row in enumerate(m)]
    for c in range(4):
        p = max(range(c, 4), key=lambda r: abs(a[r][c]))
        a[c], a[p] = a[p], a[c]
        k = a[c][c]
        a[c] = [v / k for v in a[c]]
        for r in range(4):
            if r != c:
                f = a[r][c]
                a[r] = [v - f * w for v, w in zip(a[r], a[c])]
    return [row[4:] for row in a]


# ---- Models ----

CONTEXTS = ["thirdperson_lefthand", "thirdperson_righthand", "firstperson_lefthand", "firstperson_righthand",
            "head", "gui", "ground", "fixed", "on_shelf"]
VANILLA = {
    "minecraft:item/generated": {
        "display": {
            "ground": {"rotation": [0, 0, 0], "translation": [0, 2, 0], "scale": [0.5, 0.5, 0.5]},
            "head": {"rotation": [0, 180, 0], "translation": [0, 13, 7], "scale": [1, 1, 1]},
            "thirdperson_righthand": {"rotation": [0, 0, 0], "translation": [0, 3, 1], "scale": [0.55, 0.55, 0.55]},
            "firstperson_righthand": {"rotation": [0, -90, 25], "translation": [1.13, 3.2, 1.13], "scale": [0.68, 0.68, 0.68]},
            "fixed": {"rotation": [0, 180, 0], "scale": [1, 1, 1]},
        },
    },
    "minecraft:item/handheld": {
        "parent": "minecraft:item/generated",
        "display": {
            "thirdperson_righthand": {"rotation": [0, -90, 55], "translation": [0, 4, 0.5], "scale": [0.85, 0.85, 0.85]},
            "thirdperson_lefthand": {"rotation": [0, 90, -55], "translation": [0, 4, 0.5], "scale": [0.85, 0.85, 0.85]},
            "firstperson_righthand": {"rotation": [0, -90, 25], "translation": [1.13, 3.2, 1.13], "scale": [0.68, 0.68, 0.68]},
            "firstperson_lefthand": {"rotation": [0, 90, -25], "translation": [1.13, 3.2, 1.13], "scale": [0.68, 0.68, 0.68]},
        },
    },
}
CORNERS = {
    "down": [(0, 0, 1), (0, 0, 0), (1, 0, 0), (1, 0, 1)],
    "up": [(0, 1, 0), (0, 1, 1), (1, 1, 1), (1, 1, 0)],
    "north": [(1, 1, 0), (1, 0, 0), (0, 0, 0), (0, 1, 0)],
    "south": [(0, 1, 1), (0, 0, 1), (1, 0, 1), (1, 1, 1)],
    "west": [(0, 1, 0), (0, 0, 0), (0, 0, 1), (0, 1, 1)],
    "east": [(1, 1, 1), (1, 0, 1), (1, 0, 0), (1, 1, 0)],
}
TEXTURES = {}


def texture(name):
    if name not in TEXTURES:
        ns, path = name.split(":", 1) if ":" in name else ("minecraft", name)
        TEXTURES[name] = read_png(ROOT / "both" / "instruments" / "assets" / ns / "textures" / f"{path}.png")
    return TEXTURES[name]


def read_model(name):
    if not name.startswith("minecraft:") and ":" not in name:
        name = "minecraft:" + name
    if name in VANILLA:
        return VANILLA[name]
    ns, path = name.split(":", 1)
    file = ROOT / "both" / "instruments" / "assets" / ns / "models" / f"{path}.json"
    if not file.exists() and (ROOT / "both" / "instruments" / "assets" / ns / "textures" / f"{path}.png").exists():
        # An icon whose model donnees-instruments.py has not written yet.
        return {"parent": "minecraft:item/handheld", "textures": {"layer0": name}}
    return json.loads(file.read_text())


class Model:
    """A model file and its parents, as the game resolves them: textures
    merged, the nearest elements, each display context from the nearest
    file that has it (a file's missing left hand copies its right hand)."""

    def __init__(self, name):
        chain = []
        while name:
            data = read_model(name)
            chain.append((name, data))
            name = data.get("parent")
        self.textures, self.elements, self.display, self.generated = {}, None, {}, False
        for name, data in reversed(chain):
            self.textures.update(data.get("textures", {}))
            if name == "minecraft:item/generated":
                self.generated = True
        for name, data in chain:
            if self.elements is None and "elements" in data:
                self.elements = data["elements"]
            own = dict(data.get("display", {}))
            for left, right in (("thirdperson_lefthand", "thirdperson_righthand"),
                                ("firstperson_lefthand", "firstperson_righthand")):
                if left not in own and right in own:
                    own[left] = own[right]
            for ctx in CONTEXTS:
                if ctx not in self.display and ctx in own:
                    self.display[ctx] = own[ctx]
        if self.elements is not None:
            self.generated = False

    def sprite(self, ref):
        seen = 0
        while ref.startswith("#") and seen < 10:
            ref = self.textures.get(ref[1:], "minecraft:missingno")
            seen += 1
        return texture(ref)

    def transform(self, ctx):
        """The display transform, and whether it is a left hand's (mirrored)."""
        return self.display.get(ctx), ctx.endswith("lefthand")

    def quads(self):
        """The baked faces, in blocks: (corners, uvs, texture, uv box)."""
        if self.generated:
            tex = self.sprite("#layer0")
            front = [(0, 1, 8.5 / 16), (0, 0, 8.5 / 16), (1, 0, 8.5 / 16), (1, 1, 8.5 / 16)]
            back = [(1, 1, 7.5 / 16), (1, 0, 7.5 / 16), (0, 0, 7.5 / 16), (0, 1, 7.5 / 16)]
            uv = [(0, 0), (0, 1), (1, 1), (1, 0)]
            buv = [(1, 0), (1, 1), (0, 1), (0, 0)]
            return [(front, uv, tex, (0, 0, 1, 1)), (back, buv, tex, (0, 0, 1, 1))]
        out = []
        for e in self.elements or []:
            frm, to = e["from"], e["to"]
            matrix, origin = element_matrix(e.get("rotation"))
            for d, face in e["faces"].items():
                pos = [tuple((to[i] if c[i] else frm[i]) / 16 for i in range(3)) for c in CORNERS[d]]
                if matrix:
                    pos = [tuple(sum(matrix[i][j] * (p[j] - origin[j]) for j in range(3)) + origin[i]
                                 for i in range(3)) for p in pos]
                b = face.get("uv") or default_uv(frm, to, d)
                turn = int(face.get("rotation", 0)) // 90
                uvs = []
                for i in range(4):
                    c = (i + turn) % 4
                    uvs.append((b[0 if c < 2 else 2] / 16, b[1 if c in (0, 3) else 3] / 16))
                box = (min(b[0], b[2]) / 16, min(b[1], b[3]) / 16, max(b[0], b[2]) / 16, max(b[1], b[3]) / 16)
                out.append((pos, uvs, self.sprite(face["texture"]), box))
        return out


def default_uv(f, t, d):
    return {
        "down": [f[0], 16 - t[2], t[0], 16 - f[2]],
        "up": [f[0], f[2], t[0], t[2]],
        "north": [16 - t[0], 16 - t[1], 16 - f[0], 16 - f[1]],
        "south": [f[0], 16 - t[1], t[0], 16 - f[1]],
        "west": [f[2], 16 - t[1], t[2], 16 - f[1]],
        "east": [16 - t[2], 16 - t[1], 16 - f[2], 16 - f[1]],
    }[d]


def element_matrix(rotation):
    """`ElementMatrix.from_rotation` (bake.rs): one axis, or x, y, z angles
    turned x first, then y, then z; `rescale` stretches it back."""
    if not rotation:
        return None, None
    origin = [v / 16 for v in rotation["origin"]]
    if "axis" in rotation:
        a = math.radians(rotation["angle"])
        if a == 0:
            return None, None
        c, s = math.cos(a), math.sin(a)
        m = {"x": [[1, 0, 0], [0, c, -s], [0, s, c]],
             "y": [[c, 0, s], [0, 1, 0], [-s, 0, c]],
             "z": [[c, -s, 0], [s, c, 0], [0, 0, 1]]}[rotation["axis"].lower()]
    else:
        r = mul(RZ(math.radians(rotation.get("z", 0))), RY(math.radians(rotation.get("y", 0))),
                RX(math.radians(rotation.get("x", 0))))
        m = [row[:3] for row in r[:3]]
    if rotation.get("rescale"):
        for j in range(3):
            k = 1 / max(abs(m[0][j]), abs(m[1][j]), abs(m[2][j]))
            for i in range(3):
                m[i][j] *= k
    return m, origin


def resolve_item(node, ctx, damage):
    """Walks an item's model definition (items/*.json) to the model drawn."""
    kind = node["type"].removeprefix("minecraft:")
    if kind == "model":
        return node["model"]
    if kind == "select":
        assert node["property"] == "minecraft:display_context", node["property"]
        for case in node["cases"]:
            when = case["when"] if isinstance(case["when"], list) else [case["when"]]
            if ctx in when:
                return resolve_item(case["model"], ctx, damage)
        return resolve_item(node["fallback"], ctx, damage)
    if kind == "range_dispatch":
        assert node["property"] == "minecraft:damage", node["property"]
        value, chosen = damage * node.get("scale", 1), node.get("fallback")
        for entry in sorted(node["entries"], key=lambda e: e["threshold"]):
            if value >= entry["threshold"]:
                chosen = entry["model"]
        return resolve_item(chosen, ctx, damage)
    raise ValueError(f"unknown item model type {kind}")


def item_model(name, ctx, wear=0):
    file = ASSETS / "items" / f"{name}.json"
    if not file.exists():
        # Not written yet by donnees-instruments.py: what it will select.
        icon = ctx in ("gui", "ground", "fixed", "on_shelf")
        return Model(f"instruments:item/{name}{'' if icon else '_3d'}{WEARS[wear]}")
    root = json.loads(file.read_text())["model"]
    return Model(resolve_item(root, ctx, (0.0, 0.6, 0.9)[wear]))


# ---- Poses ----


def pose_of(name):
    return json.loads((POSES / f"{name}.json").read_text())


def fingering(pose, note):
    """How many semitones below its nearest open note `note` is, and the
    valves that lower it so far (both games' `fingering`)."""
    f = pose.get("fingering")
    if not f or note is None:
        return 0, []
    above = [h for h in f["harmonics"] if h >= note]
    lowered = min(6, min(above) - note) if above else 0
    valves = f.get("valves", [[]] * 7)
    return lowered, valves[lowered]


def signals(pose, note=None, beat=0.0, side=0, held=0.0, sway=0.0, playing=1.0):
    """The signals as src/looks.rs has them: a note `beat` ago (1 just
    struck), from the right hand (side 0) or the left, `held` while it
    sounds, `playing` while the player plays."""
    lowered, valves = fingering(pose, note)
    s = dict.fromkeys(SIGNALS, 0.0)
    s.update(beat=beat, held=held, sway=sway, slide=lowered / 6, playing=playing)
    s["beat_right" if side == 0 else "beat_left"] = beat
    for v in valves:
        s[f"valve{v}"] = held
    return s


def arm_angles(pose, sig, head):
    """Each arm's pitch, yaw and roll in radians: its rest, each signal
    times its own, and with `follow_head` the head's pitch and yaw."""
    out = {}
    for side in ("right", "left"):
        spec = pose.get("arms", {}).get(side, {})
        a = rad(spec.get("rest", [0, 0, 0]))
        for key, v in spec.items():
            if key != "rest":
                a = [x + sig[key] * r for x, r in zip(a, rad(v))]
        if pose.get("follow_head"):
            a[0] += max(-PITCH_LIMIT, min(PITCH_LIMIT, head[0]))
            a[1] += head[1]
        out[side] = a
    return out


def part_motion(spec, sig):
    """A moving part's offset: translation in texels, then turns in degrees
    about its pivot (x, then y, then z): its `rest`, and each signal times
    its own."""
    move, turn = [0.0] * 3, [0.0] * 3
    for key, v in spec.items():
        if key in ("pivot", "follows", "modelled_at"):
            continue
        k = 1.0 if key == "rest" else sig[key]
        move = [m + k * x for m, x in zip(move, v.get("translation", [0, 0, 0]))]
        turn = [m + k * x for m, x in zip(turn, v.get("rotation", [0, 0, 0]))]
    p = [v / 16 for v in spec.get("pivot", [8, 8, 8])]
    return mul(T(*(v / 16 for v in move)), T(*p), RX(math.radians(turn[0])), RY(math.radians(turn[1])),
               RZ(math.radians(turn[2])), T(*(-v for v in p)))


def place_matrix(place):
    t = [v / 16 for v in place.get("translation", [0, 0, 0])]
    r = place.get("rotation", [0, 0, 0])
    return mul(T(*t), RX(math.radians(r[0])), RY(math.radians(r[1])), RZ(math.radians(r[2])),
               S(*place.get("scale", [1, 1, 1])))


def anchored(pose):
    """From the anchor's part, standing, to the instrument's centre: the
    anchor, back to +y up and +z ahead, then `place` (Look::to_instrument)."""
    _, offset = ANCHORS[pose["anchor"]]
    return mul(T(*(v / 16 for v in offset)), RX(math.pi), place_matrix(pose.get("place", {})))


def arm_at_rest(pose, arm, spec):
    """An arm posed where a part that follows it is modelled (`modelled_at`,
    or the arm's `rest`), in the model's frame."""
    side = arm.removesuffix("_arm")
    return part_pose(SHOULDERS[arm], rad(spec.get("modelled_at", pose["arms"][side]["rest"])))


def mounted(name, frame):
    """The accessories on the drum `name` (KIT), from its model's corner
    `frame`, as percussion::draw_mounted puts them on its `mounts`."""
    quads = []
    for accessory, mount in zip(KIT.get(name, []), pose_of(name).get("mounts", [])):
        r = [math.radians(v) for v in mount.get("rotation", [0, 0, 0])]
        m = mul(frame, T(*(v / 16 for v in mount["at"])), RX(r[0]), RY(r[1]), RZ(r[2]), T(-0.5, -0.5, -0.5))
        quads += transformed(Model(f"instruments:item/accessory_{accessory}").quads(), m)
    return quads


def parts_of(name, wear):
    pose = pose_of(name)
    return [(spec, Model(f"instruments:item/{name}_{p}{WEARS[wear]}").quads()) for p, spec in pose.get("parts", {}).items()]


# ---- The player ----

SKIN = (196, 146, 108, 255)
HAIR = (70, 46, 28, 255)
SHIRT = (38, 150, 150, 255)
PANTS = (52, 62, 150, 255)
SHOES = (80, 80, 84, 255)
# PlayerModel's parts: pivot, then the box's corner and size, in texels.
PARTS = {
    "head": ((0, 0, 0), (-4, -8, -4), (8, 8, 8)),
    "body": ((0, 0, 0), (-4, 0, -2), (8, 12, 4)),
    "right_arm": ((-5, 2, 0), (-3, -2, -2), (4, 12, 4)),
    "left_arm": ((5, 2, 0), (-1, -2, -2), (4, 12, 4)),
    "right_leg": ((-1.9, 12, 0), (-2, 0, -2), (4, 12, 4)),
    "left_leg": ((1.9, 12, 0), (-2, 0, -2), (4, 12, 4)),
}


def skin(part, d, w, h):
    """A face of the player's model, as a small texture (rows top to bottom)."""
    def fill(c):
        return [[c] * w for _ in range(h)]
    if part == "head":
        if d == "up":
            return fill(HAIR)
        rows = fill(SKIN)
        for x in range(w):
            rows[0][x] = rows[1][x] = HAIR
        if d == "north":
            # The face: eyes on the fifth row, the mouth on the seventh.
            for x in (1, 2, 5, 6):
                rows[4][x] = (250, 250, 250, 255) if x in (1, 6) else (60, 70, 170, 255)
            rows[6][3] = rows[6][4] = (120, 66, 50, 255)
        if d == "south":
            rows = fill(HAIR)
        return rows
    if part == "body":
        return fill(SHIRT)
    if part.endswith("arm"):
        rows = fill(SKIN)
        for y in range(min(4, h)):
            rows[y] = [SHIRT] * w
        if d == "up":
            return fill(SHIRT)
        return rows
    rows = fill(PANTS)
    for y in range(h - 3, h):
        rows[y] = [SHOES] * w
    return fill(SHOES) if d == "down" else rows


def part_pose(pivot, angles):
    """`ModelPart.translateAndRotate`: to the pivot, then turned z, y, x."""
    x, y, z = angles
    return mul(T(*(v / 16 for v in pivot)), RZ(z), RY(y), RX(x))


def player(head=(0.0, 0.0), right=(0.0, 0.0, 0.0), left=(0.0, 0.0, 0.0)):
    """The player's model facing +z (south), feet at the origin: its faces
    and each part's matrix. `base` is LivingEntityRenderer's frame."""
    base = mul(RY(math.pi), S(-1, -1, 1), T(0, -1.501, 0))
    angles = {"head": (head[0], head[1], 0), "right_arm": right, "left_arm": left}
    quads, frames = [], {"base": base}
    for part, (pivot, corner, size) in PARTS.items():
        m = mul(base, part_pose(pivot, angles.get(part, (0, 0, 0))))
        frames[part] = m
        frm = [v / 16 for v in corner]
        to = [(c + s) / 16 for c, s in zip(corner, size)]
        for d, cs in CORNERS.items():
            pos = [apply(m, tuple(to[i] if c[i] else frm[i] for i in range(3))) for c in cs]
            # Texture rows run down the model (+y), columns across it.
            axes = {"down": (0, 2), "up": (0, 2), "north": (0, 1), "south": (0, 1), "west": (2, 1), "east": (2, 1)}[d]
            w, h = int(size[axes[0]]), int(size[axes[1]])
            tex = skin(part, d, w, h)
            uvs = [((c[axes[0]]), (c[axes[1]])) for c in cs]
            quads.append((pos, uvs, tex, (0, 0, 1, 1)))
    return quads, frames


def ground(size=1.5):
    quads = []
    n = int(size * 4)
    for i in range(-n, n):
        for j in range(-n, n):
            c = (110, 150, 84, 255) if (i + j) % 2 else (124, 166, 94, 255)
            x0, z0, x1, z1 = i / 4, j / 4, (i + 1) / 4, (j + 1) / 4
            quads.append(([(x0, 0, z0), (x0, 0, z1), (x1, 0, z1), (x1, 0, z0)], [(0, 0)] * 4, [[c]], (0, 0, 1, 1)))
    return quads


def transformed(quads, m):
    return [([apply(m, p) for p in pos], uvs, tex, box) for pos, uvs, tex, box in quads]


def in_hand(name, frames, wear, sig, left=False):
    """ItemInHandLayer's place for an item in the hand, as the mod's layer
    takes it, with the pose's third-person display; the parts at rest."""
    pose = pose_of(name)
    arm = frames["left_arm" if left else "right_arm"]
    centre = mul(arm, RX(math.radians(-90)), RY(math.pi), T((-1 if left else 1) / 16, 2 / 16, -10 / 16),
                 display(pose["display"]["third_person"], left))
    quads = transformed(item_model(name, "none", wear=wear).quads(), mul(centre, T(-0.5, -0.5, -0.5)))
    quads += mounted(name, mul(centre, T(-0.5, -0.5, -0.5)))
    for spec, q in parts_of(name, wear):
        if spec.get("follows") != "body":
            quads += transformed(q, mul(centre, T(-0.5, -0.5, -0.5), part_motion(spec, sig)))
    return quads


def note_colour(c):
    """A note particle's colour (NoteParticle): `c` 0 to 1 round the hues."""
    return tuple(int(255 * max(0.0, math.sin((c + k) * 2 * math.pi) * 0.65 + 0.35)) for k in (0, 1 / 3, 2 / 3)) + (255,)


def marker(at, colour=note_colour(0.3), size=0.05):
    """A small cube at `at` (blocks): where a note's particle comes out."""
    x, y, z = at
    box = [[(x - size if c[0] == 0 else x + size, y - size if c[1] == 0 else y + size,
             z - size if c[2] == 0 else z + size) for c in cs] for cs in CORNERS.values()]
    return [(pos, [(0, 0)] * 4, [[colour]], (0, 0, 1, 1)) for pos in box]


def worn(name, frames, wear, sig, head):
    """What the mod's layer draws for an instrument worn: at its anchor,
    and its parts with what they follow (src/looks.rs)."""
    pose = pose_of(name)
    to_centre = anchored(pose)
    pitch = max(-PITCH_LIMIT, min(PITCH_LIMIT, head[0]))
    if pose["anchor"] == "head":
        bone = mul(frames["base"], part_pose(PARTS["head"][0], (pitch, head[1], 0)))
    else:
        bone = mul(frames["base"], part_pose(PARTS["body"][0], (0, 0, 0)))
    centre = mul(bone, to_centre)
    # The instrument's own moves (a breath, a sway), about its pivot.
    own = mul(centre, T(-0.5, -0.5, -0.5), part_motion(pose.get("moves", {}), sig))
    quads = transformed(item_model(name, "none", wear=wear).quads(), own)
    quads += mounted(name, own)
    for spec, q in parts_of(name, wear):
        follows = spec.get("follows", "instrument")
        if follows == "head":
            # With the head while played, else with the body (head and body
            # share their pivot when standing).
            k = sig["playing"]
            turned = (max(-PITCH_LIMIT, min(PITCH_LIMIT, head[0])) * k, head[1] * k, 0)
            frame = mul(frames["base"], part_pose(PARTS["head"][0], turned), to_centre)
        elif follows == "body":
            frame = mul(frames["base"], part_pose(PARTS["body"][0], (0, 0, 0)), to_centre)
        elif follows in SHOULDERS:
            frame = mul(frames[follows], inverse(arm_at_rest(pose, follows, spec)), to_centre)
        else:
            quads += transformed(q, mul(own, part_motion(spec, sig)))
            continue
        quads += transformed(q, mul(frame, T(-0.5, -0.5, -0.5), part_motion(spec, sig)))
    if sig["beat"] > 0:
        points = pose["notes_from"]
        point = points[(0 if sig["beat_right"] else 1) % len(points)]
        # Just above the point (looks::LIFT).
        x, y, z = apply(centre, tuple(v / 16 - 0.5 for v in point))
        quads += marker((x, y + 0.3, z))
    return quads


def playing_scene(name, wear=0, sig=None, head=(0.0, 0.0)):
    """A player playing: (the player, the instrument)."""
    pose = pose_of(name)
    sig = sig or signals(pose)
    if pose["anchor"] == "hand":
        if name in DRUMS:
            right, left = (-math.pi / 10, 0, 0), (0, 0, 0)
        else:
            # TOOT_HORN: the arm to the mouth, following the head.
            right = (max(-PITCH_LIMIT, min(PITCH_LIMIT, head[0])) - 1.4835298, head[1] - math.pi / 6, 0)
            left = (0, 0, 0)
        quads, frames = player(head, right, left)
        return quads, in_hand(name, frames, wear, sig)
    arms = arm_angles(pose, sig, head)
    quads, frames = player(head, arms["right"], arms["left"])
    return quads, worn(name, frames, wear, sig, head)


def resting_scene(name, wear=0, left=False):
    """A player holding it, not playing: worn if it is worn whenever held,
    otherwise in the hand (the off hand with `left`)."""
    pose = pose_of(name)
    rest = signals(pose, playing=0)
    if pose.get("worn_when_held") and not left:
        return playing_scene(name, wear, rest)
    # HumanoidModel's ITEM pose, both hands.
    quads, frames = player((0, 0), (-math.pi / 10, 0, 0), (-math.pi / 10, 0, 0) if left else (0, 0, 0))
    return quads, in_hand(name, frames, wear, rest, left)


# ---- Drawing ----

L0 = (0.2, 1.0, -0.7)
L1 = (-0.2, 1.0, 0.7)


def unit(v):
    n = math.sqrt(sum(c * c for c in v)) or 1
    return tuple(c / n for c in v)


L0, L1 = unit(L0), unit(L1)


def normal(pos):
    a = [pos[1][i] - pos[0][i] for i in range(3)]
    b = [pos[2][i] - pos[0][i] for i in range(3)]
    if sum(c * c for c in a) < 1e-12 or sum(c * c for c in b) < 1e-12:
        b = [pos[3][i] - pos[0][i] for i in range(3)]
    return unit((a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]))


def light(n):
    """The game's two entity lights, 40 % ambient."""
    d = max(0.0, sum(a * b for a, b in zip(n, L0))) + max(0.0, sum(a * b for a, b in zip(n, L1)))
    return min(1.0, 0.4 + 0.6 * d)


class Canvas:
    def __init__(self, w, h, bg=(186, 204, 222, 255)):
        self.w, self.h = w, h
        self.px = [[bg] * w for _ in range(h)]
        self.depth = [[math.inf] * w for _ in range(h)]

    def triangle(self, v, uv, tex, box, shade):
        (x0, y0, d0, q0), (x1, y1, d1, q1), (x2, y2, d2, q2) = v
        area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0)
        if abs(area) < 1e-9:
            return
        th, tw = len(tex), len(tex[0])
        umin, vmin, umax, vmax = box
        for y in range(max(0, int(min(y0, y1, y2))), min(self.h, int(max(y0, y1, y2)) + 1)):
            py = y + 0.5
            for x in range(max(0, int(min(x0, x1, x2))), min(self.w, int(max(x0, x1, x2)) + 1)):
                px = x + 0.5
                w0 = ((x1 - px) * (y2 - py) - (x2 - px) * (y1 - py)) / area
                w1 = ((x2 - px) * (y0 - py) - (x0 - px) * (y2 - py)) / area
                w2 = 1 - w0 - w1
                if w0 < -1e-6 or w1 < -1e-6 or w2 < -1e-6:
                    continue
                d = w0 * d0 + w1 * d1 + w2 * d2
                if d >= self.depth[y][x]:
                    continue
                q = w0 * q0 + w1 * q1 + w2 * q2
                u = (w0 * uv[0][0] * q0 + w1 * uv[1][0] * q1 + w2 * uv[2][0] * q2) / q
                t = (w0 * uv[0][1] * q0 + w1 * uv[1][1] * q1 + w2 * uv[2][1] * q2) / q
                u = min(max(u, umin), umax - 1e-6)
                t = min(max(t, vmin), vmax - 1e-6)
                c = tex[min(th - 1, int(t * th))][min(tw - 1, int(u * tw))]
                if c[3] < 26:
                    continue
                self.depth[y][x] = d
                self.px[y][x] = (int(c[0] * shade), int(c[1] * shade), int(c[2] * shade), 255)

    def draw(self, quads, project, cull=True):
        """`project` maps a point to view space (x right, y up, z toward the
        eye) and then to (screen x, screen y, depth, 1/w)."""
        for pos, uvs, tex, box in quads:
            n = normal(pos)
            shade = light(n)
            view = [project.view(p) for p in pos]
            if cull and project.facing_away(view):
                continue
            poly = project.clip(list(zip(view, uvs)))
            if len(poly) < 3:
                continue
            pts = [project.screen(p) for p, _ in poly]
            for i in range(1, len(poly) - 1):
                self.triangle([pts[0], pts[i], pts[i + 1]], [poly[0][1], poly[i][1], poly[i + 1][1]], tex, box, shade)


class Ortho:
    """An orthographic camera: turned `yaw` about the target (0 in front of
    a player facing +z), raised `pitch`, `scale` pixels a block."""

    def __init__(self, yaw, pitch, scale, target, size):
        self.m = mul(RX(math.radians(pitch)), RY(math.radians(-yaw)), T(*(-v for v in target)))
        self.scale, self.size = scale, size

    def view(self, p):
        return apply(self.m, p)

    def facing_away(self, view):
        n = normal(view)
        return n[2] <= 0

    def clip(self, poly):
        return poly

    def screen(self, p):
        return (self.size[0] / 2 + p[0] * self.scale, self.size[1] / 2 - p[1] * self.scale, -p[2], 1.0)


class Perspective:
    """The first-person hand's camera: at the origin looking down -z, a
    vertical field of view of 70 degrees (the default)."""

    def __init__(self, size, fov=70):
        self.size = size
        self.f = 1 / math.tan(math.radians(fov) / 2)
        self.near = 0.05

    def view(self, p):
        return p

    def facing_away(self, view):
        n = normal(view)
        return sum(a * b for a, b in zip(n, view[0])) >= 0

    def clip(self, poly):
        out = []
        for i, (p, uv) in enumerate(poly):
            q, quv = poly[i - 1]
            pin, qin = p[2] <= -self.near, q[2] <= -self.near
            if pin != qin:
                k = (-self.near - q[2]) / (p[2] - q[2])
                out.append((tuple(q[j] + (p[j] - q[j]) * k for j in range(3)),
                            tuple(quv[j] + (uv[j] - quv[j]) * k for j in range(2))))
            if pin:
                out.append((p, uv))
        return out

    def screen(self, p):
        w = -p[2]
        aspect = self.size[0] / self.size[1]
        sx = (p[0] * self.f / aspect / w * 0.5 + 0.5) * self.size[0]
        sy = (0.5 - p[1] * self.f / w * 0.5) * self.size[1]
        return (sx, sy, -1 / w, 1 / w)


def fit(quads, yaw, pitch, size, margin=12):
    """An orthographic camera that frames `quads`."""
    probe = Ortho(yaw, pitch, 1, (0, 0, 0), (0, 0))
    pts = [probe.view(p) for pos, *_ in quads for p in pos]
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    scale = min((size[0] - 2 * margin) / max(1e-6, max(xs) - min(xs)),
                (size[1] - 2 * margin) / max(1e-6, max(ys) - min(ys)))
    cx, cy = (max(xs) + min(xs)) / 2, (max(ys) + min(ys)) / 2
    cam = Ortho(yaw, pitch, scale, (0, 0, 0), size)
    cam.m = mul(T(-cx, -cy, 0), cam.m)
    return cam


# ---- Captions ----

FONT = {
    "A": "010101111101101", "B": "110101110101110", "C": "011100100100011", "D": "110101101101110",
    "E": "111100110100111", "F": "111100110100100", "G": "011100101101011", "H": "101101111101101",
    "I": "111010010010111", "J": "001001001101010", "K": "101101110101101", "L": "100100100100111",
    "M": "101111111101101", "N": "110101101101101", "O": "010101101101010", "P": "110101110100100",
    "Q": "010101101110011", "R": "110101110101101", "S": "011100010001110", "T": "111010010010010",
    "U": "101101101101111", "V": "101101101101010", "W": "101101111111101", "X": "101101010101101",
    "Y": "101101010010010", "Z": "111001010100111", "0": "111101101101111", "1": "010110010010111",
    "2": "110001010100111", "3": "110001010001110", "4": "101101111001001", "5": "111100110001110",
    "6": "011100111101111", "7": "111001010010010", "8": "111101111101111", "9": "111101111001110",
    " ": "000000000000000", "-": "000000111000000", "+": "000010111010000", ".": "000000000000010",
    ",": "000000000010100", ":": "000010000010000", "/": "001001010100100", "(": "010100100100010",
    ")": "010001001001010", "%": "101001010100101", "=": "000111000111000", "'": "010010000000000",
}


def caption(rows, text, x, y, scale=2, color=(30, 30, 40, 255)):
    for ch in text.upper():
        glyph = FONT.get(ch, FONT[" "])
        for i, bit in enumerate(glyph):
            if bit == "1":
                gx, gy = i % 3, i // 3
                for dy in range(scale):
                    for dx in range(scale):
                        px, py = x + gx * scale + dx, y + gy * scale + dy
                        if 0 <= py < len(rows) and 0 <= px < len(rows[0]):
                            rows[py][px] = color
        x += 4 * scale


BG = (232, 232, 236, 255)


def sheet(rows):
    """Rows of panels (caption, canvas), each captioned above."""
    width = max(sum(c.w + 8 for _, c in row) for row in rows)
    out = []
    for row in rows:
        height = max(c.h for _, c in row) + 22
        block = [[BG] * width for _ in range(height)]
        ox = 4
        for text, c in row:
            caption(block, text, ox, 4)
            for y in range(c.h):
                block[18 + y][ox:ox + c.w] = c.px[y]
            ox += c.w + 8
        out += block
    return out


# ---- Views ----


def view_alone(name, wear, yaw, size=(220, 220)):
    model = item_model(name, "none", wear=wear)
    quads = transformed(model.quads(), T(-0.5, -0.5, -0.5)) + mounted(name, T(-0.5, -0.5, -0.5))
    pose = pose_of(name)
    w = ("", "_dented", "_very_dented")[wear]
    for p in pose.get("parts", {}):
        quads += transformed(Model(f"instruments:item/{name}_{p}{w}").quads(), T(-0.5, -0.5, -0.5))
    c = Canvas(*size, bg=(139, 139, 139, 255))
    c.draw(quads, fit(quads, yaw, 30, size), cull=not model.generated)
    return c


def view_icon(name, wear, size=(220, 220)):
    """The 32x32 icon as the inventory draws it (the `gui` context)."""
    model = item_model(name, "gui", wear=wear)
    tex = model.sprite("#layer0") if model.generated else None
    c = Canvas(*size, bg=(139, 139, 139, 255))
    if tex:
        k = min(size) // len(tex)
        ox, oy = (size[0] - len(tex[0]) * k) // 2, (size[1] - len(tex) * k) // 2
        for y in range(len(tex) * k):
            for x in range(len(tex[0]) * k):
                px = tex[y // k][x // k]
                if px[3] > 25:
                    c.px[oy + y][ox + x] = px
    return c


def view_player(scene, yaw, size=(220, 380), scale=100, pitch=12, target=(0, 1.45, 0.2), close=False):
    """A player and what they hold; `close` frames the instrument."""
    body, instrument = scene
    if close:
        pts = [p for pos, *_ in instrument for p in pos]
        target = tuple((min(p[i] for p in pts) + max(p[i] for p in pts)) / 2 for i in range(3))
        size, scale = (220, 220), 280
    c = Canvas(*size)
    cam = Ortho(yaw, pitch, scale, target, size)
    c.draw(ground(), cam)
    c.draw(body + instrument, cam)
    return c


def first_person(name, sig, wear=0, left=False):
    """What the mod draws for the first-person hand (looks::hand): the arm's
    place, the display going from rest to played, and the parts that follow
    an arm moved as that arm would."""
    pose = pose_of(name)
    shown = pose["display"]
    k = sig["playing"] if not left else 0
    rest, played = shown["first_person"], shown["first_person_playing"]
    mix = {key: [a + (b - a) * k for a, b in zip(rest.get(key, d), played.get(key, d))]
           for key, d in (("translation", [0, 0, 0]), ("rotation", [0, 0, 0]), ("scale", [1, 1, 1]))}
    beat = 0 if name in DRUMS else sig["beat"]
    centre = mul(T(0, -0.01 * beat, 0.02 * beat), T(-0.56 if left else 0.56, -0.52, -0.72), display(mix, left))
    quads = transformed(item_model(name, "none", wear=wear).quads(), mul(centre, T(-0.5, -0.5, -0.5)))
    quads += mounted(name, mul(centre, T(-0.5, -0.5, -0.5)))
    to_centre = anchored(pose) if pose["anchor"] != "hand" else I()
    arms = arm_angles(pose, sig, (0, 0)) if pose["anchor"] != "hand" else {}
    for spec, q in parts_of(name, wear):
        follows = spec.get("follows", "instrument")
        frame = centre
        if follows == "body":
            continue
        if follows in SHOULDERS and not left:
            arm = part_pose(SHOULDERS[follows], arms[follows.removesuffix("_arm")])
            frame = mul(centre, inverse(to_centre), arm, inverse(arm_at_rest(pose, follows, spec)), to_centre)
        quads += transformed(q, mul(frame, T(-0.5, -0.5, -0.5), part_motion(spec, sig)))
    if sig["beat"] > 0 and not left:
        # Ahead of the eyes (looks::show_notes).
        quads += marker((0.6, -0.1, -2.0), size=0.03)
    return quads


def view_first_person(name, sig, wear=0, left=False, size=(400, 225)):
    c = Canvas(*size, bg=(150, 190, 235, 255))
    for y in range(size[1] // 2 + 10, size[1]):
        c.px[y] = [(112, 152, 86, 255)] * size[0]
    c.draw(first_person(name, sig, wear, left), Perspective(size))
    cx, cy = size[0] // 2, size[1] // 2
    for d in range(-4, 5):
        c.px[cy][cx + d] = c.px[cy + d][cx] = (255, 255, 255, 255)
    return c


def instrument_sheet(name):
    pose = pose_of(name)
    mid = {"trumpet": 61, "trombone": 50, "euphonium": 50, "sousaphone": 38, "alto_sax": 66, "tenor_sax": 54,
           "baritone_sax": 47, "mellophone": 56, "flute": 83, "clarinet": 70}.get(name)
    low = {"trumpet": 54, "trombone": 40, "euphonium": 40, "sousaphone": 28, "alto_sax": 49, "tenor_sax": 38,
           "baritone_sax": 38, "mellophone": 47, "flute": 59, "clarinet": 47}.get(name)
    rest = signals(pose)
    beat = signals(pose, note=mid, beat=1, side=0, held=1)
    other = signals(pose, note=mid, beat=1, side=1, held=1)
    slide = signals(pose, note=low, held=1)
    idle = signals(pose, playing=0)
    front, side = -35, -90
    return [
        [("icon", view_icon(name, 0)),
         ("new", view_alone(name, 0, 225)),
         ("poque", view_alone(name, 1, 225)),
         ("tres poque", view_alone(name, 2, 225)),
         ("new, other side", view_alone(name, 0, 45))],
        [("held", view_player(resting_scene(name), front)),
         ("held, side", view_player(resting_scene(name), side)),
         ("playing", view_player(playing_scene(name, sig=rest), front)),
         ("playing, side", view_player(playing_scene(name, sig=rest), side)),
         ("playing, back", view_player(playing_scene(name, sig=rest), 150))],
        [("close, held", view_player(resting_scene(name), front, close=True)),
         ("close, held, side", view_player(resting_scene(name), side, close=True)),
         ("close", view_player(playing_scene(name, sig=rest), front, close=True)),
         ("close, side", view_player(playing_scene(name, sig=rest), side, close=True)),
         ("close, above", view_player(playing_scene(name, sig=rest), -20, pitch=70, close=True)),
         ("note", view_player(playing_scene(name, sig=beat), front, close=True)),
         ("note, other hand", view_player(playing_scene(name, sig=other), front, close=True))],
        [("lowest note", view_player(playing_scene(name, sig=slide), side)),
         ("looking up 30", view_player(playing_scene(name, sig=rest, head=(-0.52, 0)), side)),
         ("looking down 30", view_player(playing_scene(name, sig=rest, head=(0.52, 0)), side)),
         ("head turned 40", view_player(playing_scene(name, sig=rest, head=(0, 0.7)), front)),
         ("worn, very", view_player(playing_scene(name, wear=2, sig=rest), front)),
         ("off hand", view_player(resting_scene(name, left=True), front))],
        [("first person, held", view_first_person(name, idle)),
         ("first person, playing", view_first_person(name, rest)),
         ("first person, note", view_first_person(name, beat))],
        [("first person, other hand", view_first_person(name, other)),
         ("first person, lowest note", view_first_person(name, slide)),
         ("first person, off hand", view_first_person(name, idle, left=True))],
    ]


def board():
    """Played, from the side and held: nine instruments a band of rows."""
    size = dict(size=(200, 380), scale=95)
    rows = []
    for k in range(0, len(INSTRUMENTS), 9):
        names = INSTRUMENTS[k:k + 9]
        rows += [
            [(n.replace("_", " "), view_player(playing_scene(n), -35, **size)) for n in names],
            [(n.replace("_", " ") + ", side", view_player(playing_scene(n), -90, **size)) for n in names],
            [(n.replace("_", " ") + ", held", view_player(resting_scene(n), -35, **size)) for n in names],
        ]
    return rows


def view_accessory(accessory, size=(140, 140)):
    quads = transformed(Model(f"instruments:item/accessory_{accessory}").quads(), T(-0.5, -0.5, -0.5))
    c = Canvas(*size, bg=(139, 139, 139, 255))
    c.draw(quads, fit(quads, 205, 30, size))
    return c


def percussion_board():
    """The accessories alone, the snare and bass drums with five each, the
    hand percussions played and in the first person."""
    KIT.update(snare_drum=["cloche", "crash", "charleston", "splash", "woodblock"],
               bass_drum=["agogo", "ride", "crash", "tambourin", "cloche"])
    size = dict(size=(200, 380), scale=95)
    pose = signals(pose_of("maracas"), beat=1, side=0)
    rows = [[(a, view_accessory(a)) for a in ACCESSORIES]]
    for drum in ("snare_drum", "bass_drum"):
        rows.append([(drum.replace("_", " ") + ", 5 accessories", view_alone(drum, 0, 225)),
                     ("held", view_player(resting_scene(drum), -35, **size)),
                     ("playing", view_player(playing_scene(drum), -35, **size)),
                     ("side", view_player(playing_scene(drum), -90, **size)),
                     ("close", view_player(playing_scene(drum), -35, close=True)),
                     ("first person", view_first_person(drum, signals(pose_of(drum))))])
    rows.append([(n, view_player(playing_scene(n), -35, **size)) for n in HAND]
                + [("maracas, note", view_player(playing_scene("maracas", sig=pose), -35, **size))])
    rows.append([(n + ", close", view_player(playing_scene(n), -20, close=True)) for n in HAND]
                + [(n + ", held", view_player(resting_scene(n), -35, close=True)) for n in ("triangle",)])
    rows.append([(n + ", first person", view_first_person(n, signals(pose_of(n)), size=(300, 170))) for n in HAND])
    KIT.clear()
    return rows


def write_views(out, name, rows):
    """The sheet, OUT/NAME.png, and each view alone in OUT/NAME/."""
    write_png(out / f"{name}.png", sheet(rows))
    print(out / f"{name}.png")
    folder = out / name
    folder.mkdir(exist_ok=True)
    for old in folder.glob("[0-9][0-9]-*.png"):
        old.unlink()
    n = 0
    for row in rows:
        for text, c in row:
            n += 1
            slug = "".join(ch if ch.isalnum() else "-" for ch in text).strip("-")
            write_png(folder / f"{n:02d}-{slug}.png", c.px)


def main():
    args = sys.argv[1:]
    out = OUT
    if "--sortie" in args:
        i = args.index("--sortie")
        out = Path(args[i + 1])
        del args[i:i + 2]
    out.mkdir(parents=True, exist_ok=True)
    if not args:
        sys.exit(__doc__)
    if "--planche" in args:
        args.remove("--planche")
        write_views(out, "planche", board())
    if "--percussions" in args:
        args.remove("--percussions")
        write_views(out, "percussions", percussion_board())
    for name in args:
        if name not in INSTRUMENTS:
            sys.exit(f"unknown instrument {name!r}: one of {', '.join(INSTRUMENTS)}")
        write_views(out, name, instrument_sheet(name))


if __name__ == "__main__":
    main()
