#!/usr/bin/env python3
"""Draws the vehicles mod's models and textures:

    both/vehicles/src/shapes.rs                        the boxes of each vehicle
    both/vehicles/assets/vehicles/textures/entity/     car.png, minibus.png
    both/vehicles/assets/vehicles/textures/item/       car.png, minibus.png, key.png, motor.png, wheel.png
    both/police/assets/police/textures/entity/van.png  the minibus in the riot police's colours

Each vehicle is a set of boxes in texels (16 to a block), x to its left, y up,
z forward, its feet at the origin. Its doors are boxes of their own, turning
about their hinge (or sliding, or lifting) in game. Every box gets its own place on the
vehicle's texture, and each pixel of a face is painted from where it is on the
vehicle, so windows, doors and lights line up across the boxes. The body
("paint") is drawn in greys and tinted with the vehicle's colour in game; the
rest keeps its colours. Window panes are left clear, to see out from inside.

Written by hand, without libraries. Run it again after changing the drawing.
"""
import math
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MOD = ROOT / "both/vehicles"
TEXTURES = MOD / "assets/vehicles/textures"

CLEAR = (0, 0, 0, 0)


def png(width, height, pixels):
    raw = b"".join(
        b"\0" + b"".join(bytes(pixels[y][x]) for x in range(width)) for y in range(height)
    )

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def grey(v):
    return (v, v, v, 255)


def shade(colour, factor):
    r, g, b, a = colour
    return (min(255, int(r * factor)), min(255, int(g * factor)), min(255, int(b * factor)), a)


# ---- Materials: the colour of a point (x, y, z) on a face, seen from `side` ----


def body(windows, doors=(), stripe=None, grille=None):
    """Painted metal, in greys: `windows` cut out (a function of side, x, y,
    z), door handles behind the doors' front edges (z, height), an optional
    dark `stripe` (y range) and a front `grille`. The doors' seams are the
    darker edges every box of the body gets."""

    def paint(side, x, y, z):
        if windows(side, x, y, z):
            return CLEAR
        if side in ("left", "right"):
            for front, handle in doors:
                if front - 4 <= z < front - 2 and int(y) == handle:
                    return grey(110)
        if stripe and stripe[0] <= y < stripe[1] and side in ("left", "right", "front", "back"):
            return grey(60)
        if grille and side == "front" and grille(x, y):
            return grey(38) if int(y) % 2 == 0 else grey(70)
        if side == "top":
            return grey(232)
        if side == "bottom":
            return grey(90)
        return grey(214)

    return paint


def flat(colour, dark=None):
    def paint(side, x, y, z):
        if dark and side in dark:
            return shade(colour, 0.75)
        return colour

    return paint


def seat_fabric(side, x, y, z):
    base = (58, 60, 68, 255)
    if (int(x) + int(z) + int(y)) % 3 == 0:
        return shade(base, 1.12)
    return base


def bumper(side, x, y, z):
    return (46, 48, 52, 255) if int(y) % 3 else (64, 66, 72, 255)


def tyre(centre, radius):
    """A tyre: rim with five spokes and a hub on its flanks (the spokes show
    it turning), tread round it."""

    def paint(side, x, y, z):
        if side in ("left", "right"):
            d = math.hypot(y - centre[1], z - centre[2])
            if d < radius * 0.22:
                return (180, 182, 186, 255)
            if d < radius * 0.62:
                angle = math.atan2(y - centre[1], z - centre[2])
                spoke = math.cos(5 * angle) > 0.55
                return (196, 198, 202, 255) if spoke else (70, 72, 78, 255)
            return (30, 30, 33, 255) if d < radius * 0.9 else (22, 22, 24, 255)
        return (26, 26, 28, 255) if (int(y) + int(z)) % 2 else (40, 40, 44, 255)

    return paint


def spare(centre, radius):
    """The spare wheel on the back: a tyre seen from its face."""

    def paint(side, x, y, z):
        if side in ("back", "front"):
            d = math.hypot(x - centre[0], y - centre[1])
            if d < radius * 0.3:
                return (170, 172, 176, 255)
            if d < radius * 0.55:
                return (120, 124, 130, 255)
            return (30, 30, 33, 255)
        return (26, 26, 28, 255) if (int(x) + int(y)) % 2 else (40, 40, 44, 255)

    return paint


def lamp(colour):
    def paint(side, x, y, z):
        if side in ("front", "back"):
            return colour
        return shade(colour, 0.7)

    return paint


def steering(side, x, y, z):
    return (34, 34, 38, 255)


# ---- Boxes ----


class Box:
    def __init__(self, group, frm, to, paint, omit=(), name=None):
        self.group = group
        self.frm = frm
        self.to = to
        self.paint = paint
        self.omit = set(omit)
        self.name = name
        self.uv = (0, 0)

    def size(self):
        return tuple(int(round(self.to[i] - self.frm[i])) for i in range(3))

    def net(self):
        w, h, d = self.size()
        return 2 * (d + w), d + h


def mirror(box):
    """The same box on the other side (x negated)."""
    frm = (-box.to[0], box.frm[1], box.frm[2])
    to = (-box.frm[0], box.to[1], box.to[2])
    return Box(box.group, frm, to, box.paint, box.omit, box.name)


class Door:
    """A door: its boxes (painted as the body), the point it turns about and
    how it opens: `("Swing", side)` turns its back edge out to that side
    (1 left, -1 right), `("Slide", side)` moves it out and back along the
    side, `("Lift", 0)` lifts it up about its top edge."""

    def __init__(self, boxes, hinge, opening):
        self.boxes = boxes
        self.hinge = hinge
        self.opening = opening


def mirror_door(door):
    kind, side = door.opening
    hinge = (-door.hinge[0], door.hinge[1], door.hinge[2])
    return Door([mirror(b) for b in door.boxes], hinge, (kind, -side))


def car():
    def windows(side, x, y, z):
        if not 20 <= y < 28:
            return False
        if side in ("left", "right"):
            return -24 <= z < -10 or -8 <= z < 5
        if side in ("front", "back"):
            return -12 <= x < 12
        return False

    paint = body(windows, doors=((6, 16), (-9, 16)), grille=lambda x, y: -7 <= x < 7 and 11 <= y < 16)
    trim = (52, 54, 60, 255)
    boxes = [
        Box("paint", (-15, 6, 8), (15, 18, 30), paint),
        Box("paint", (-15, 6, -26), (15, 18, 8), paint, omit=("top", "left", "right")),
        Box("paint", (-15, 6, -30), (15, 18, -26), paint),
        Box("paint", (-14, 18, -26), (14, 30, 8), paint, omit=("bottom", "left", "right", "back")),
        Box("trim", (-13, 6, -26), (13, 7, 8), flat((44, 44, 48, 255))),
        Box("trim", (-15, 5, 30), (15, 10, 32), bumper),
        Box("trim", (-15, 5, -32), (15, 10, -30), bumper),
        Box("trim", (-14, 14, 4), (14, 18, 8), flat(trim)),
        Box("trim", (3, 7, -5), (12, 9, 5), seat_fabric),
        Box("trim", (3, 9, -7), (12, 21, -5), seat_fabric),
        Box("trim", (-13, 7, -22), (13, 9, -12), seat_fabric),
        Box("trim", (-13, 9, -24), (13, 21, -22), seat_fabric),
        Box("trim", (10, 30, -22), (12, 31, 4), flat(trim)),
        Box("trim", (15, 19, 4), (17, 21, 6), flat(trim)),
        Box("trim", (-6, 9, -34), (6, 21, -30), spare((0, 15, 0), 6)),
        Box("head", (9, 13, 30), (13, 16, 31), lamp((255, 246, 200, 255))),
        Box("tail", (11, 13, -31), (14, 16, -30), lamp((200, 30, 30, 255))),
    ]
    # The front passenger's seat, a roof rail, a mirror and the lights on the right.
    for i in (8, 9, 12, 13, 15, 16):
        boxes.append(mirror(boxes[i]))
    # The sides between and around the doors, below and beside the windows.
    for z0, z1 in ((-26, -24), (6, 8)):
        for b in (
            Box("paint", (14, 6, z0), (15, 18, z1), paint),
            Box("paint", (13, 18, z0), (14, 30, z1), paint),
        ):
            boxes += [b, mirror(b)]
    # The doors, hinged at their front edge, and the hatch at the back.
    doors = []
    for z0, z1 in ((-9, 6), (-24, -9)):
        door = Door(
            [Box("paint", (14, 6, z0), (15, 18, z1), paint), Box("paint", (13, 18, z0), (14, 30, z1), paint)],
            (15, 18, z1),
            ("Swing", 1),
        )
        doors += [door, mirror_door(door)]
    # Front left, front right, back left, back right, then the hatch.
    doors.append(Door([Box("paint", (-14, 18, -26), (14, 30, -25), paint)], (0, 30, -26), ("Lift", 0)))
    return {
        "name": "CAR",
        "boxes": boxes,
        "doors": doors,
        "wheel": Box("wheel", (-2.5, -7, -7), (2.5, 7, 7), tyre((0, 0, 0), 7)),
        "wheels": [(13.5, 7, 19, True), (-13.5, 7, 19, True), (13.5, 7, -19, False), (-13.5, 7, -19, False)],
        "steering": Box("steering", (-4, -4, -0.5), (4, 4, 0.5), steering),
        "steering_at": (7.5, 17, 5.5),
    }


def minibus():
    def windows(side, x, y, z):
        if side in ("left", "right"):
            if not 25 <= y < 36:
                return False
            return any(a <= z < b for a, b in ((18, 30), (0, 15), (-18, -3), (-36, -21)))
        if side == "front":
            return 24 <= y < 37 and -16 <= x < 16
        if side == "back":
            return 25 <= y < 36 and -15 <= x < 15
        return False

    paint = body(windows, doors=((32, 17), (16, 17)), stripe=(19, 21), grille=lambda x, y: -8 <= x < 8 and 10 <= y < 19)
    trim = (52, 54, 60, 255)
    boxes = [
        Box("paint", (-18, 6, 32), (18, 22, 46), paint),
        Box("paint", (-18, 6, -46), (18, 22, 32), paint, omit=("top", "left", "right", "back")),
        Box("paint", (-18, 22, -46), (18, 40, 32), paint, omit=("bottom", "left", "right", "back")),
        Box("trim", (-17, 6, -46), (17, 8, 32), flat((44, 44, 48, 255))),
        Box("trim", (-18, 5, 46), (18, 11, 48), bumper),
        Box("trim", (-18, 5, -48), (18, 11, -46), bumper),
        Box("trim", (-18, 18, 28), (18, 22, 32), flat(trim)),
    ]
    for row in (22, 2, -18):
        boxes.append(Box("trim", (-17, 9, row - 5), (17, 12, row + 5), seat_fabric))
        boxes.append(Box("trim", (-17, 12, row - 7), (17, 27, row - 5), seat_fabric))
    mirror_box = Box("trim", (18, 26, 30), (20, 29, 32), flat(trim))
    head = Box("head", (10, 14, 46), (15, 18, 47), lamp((255, 246, 200, 255)))
    tail = Box("tail", (14, 12, -47), (17, 18, -46), lamp((200, 30, 30, 255)))
    for b in (mirror_box, head, tail):
        boxes.append(b)
        boxes.append(mirror(b))
    # The sides around the doors: a door on each side in front, the sliding
    # door on the right (the kerb's side), the tailgate at the back.
    boxes.append(Box("paint", (17, 6, -46), (18, 40, 16), paint))
    boxes.append(Box("paint", (-18, 6, -46), (-17, 40, -2), paint))
    front = Door([Box("paint", (17, 6, 16), (18, 40, 32), paint)], (18, 23, 32), ("Swing", 1))
    doors = [
        front,
        mirror_door(front),
        Door([Box("paint", (-18, 6, -2), (-17, 40, 16), paint)], (-18, 23, 16), ("Slide", -1)),
        Door([Box("paint", (-18, 6, -46), (18, 40, -45), paint)], (0, 40, -46), ("Lift", 0)),
    ]
    return {
        "name": "MINIBUS",
        "boxes": boxes,
        "doors": doors,
        "wheel": Box("wheel", (-2.5, -7, -7), (2.5, 7, 7), tyre((0, 0, 0), 7)),
        "wheels": [(16.5, 7, 34, True), (-16.5, 7, 34, True), (16.5, 7, -32, False), (-16.5, 7, -32, False)],
        "steering": Box("steering", (-4, -4, -0.5), (4, 4, 0.5), steering),
        "steering_at": (11, 21, 28.5),
    }


# ---- The riot police's paint ----

FONT = {
    "P": ("###", "#.#", "###", "#..", "#.."),
    "O": ("###", "#.#", "#.#", "#.#", "###"),
    "L": ("#..", "#..", "#..", "#..", "###"),
    "I": ("#", "#", "#", "#", "#"),
    "C": ("###", "#..", "#..", "#..", "###"),
    "E": ("###", "#..", "##.", "#..", "###"),
    "R": ("###", "#.#", "##.", "#.#", "#.#"),
    "S": ("###", "#..", "###", "..#", "###"),
}


def written(text, along, y, top, size=1):
    """Whether the pixel `along` (from the text's middle, to the right) at
    height `y` is in `text`, whose top is at `top`."""
    rows = [".".join(FONT[c][r] for c in text) for r in range(5)]
    i = math.floor(along / size + len(rows[0]) / 2)
    j = math.floor((top - y) / size)
    return 0 <= j < 5 and 0 <= i < len(rows[0]) and rows[j][i] == "#"


def police(paint):
    """`paint` (greys) in white, a blue band round it, POLICE on the sides,
    CRS at the back and on the bonnet, read from the front."""
    blue, white = (28, 52, 120, 255), (240, 242, 246, 255)

    def repaint(side, x, y, z):
        grey_ = paint(side, x, y, z)
        if not grey_[3] or grey_[0] < 200:
            return grey_ if not (grey_[3] and grey_[0] == 60) else (200, 40, 48, 255)
        along = {"left": -z, "right": z, "front": x, "back": -x}.get(side)
        if side == "top" and z > 32 and written("CRS", x, -z, -34, 2):
            return blue
        if side in ("left", "right") and abs(x) > 17.5:
            # Between the wheels.
            if written("POLICE", along + (-1 if side == "left" else 1), y, 18, 2):
                return white
        if side == "back" and written("CRS", along, y, 18, 2):
            return white
        if along is not None and 7 <= y < 19:
            return blue
        return shade(white, grey_[0] / 232)

    return repaint


# ---- Texture sheet ----


def place(boxes, width):
    """Shelf packing: each box's net (or a mirrored box sharing its twin's
    texture) gets its corner on the sheet. Returns the sheet's height."""
    x = y = shelf = 0
    for b in boxes:
        w, h = b.net()
        if x + w > width:
            x, y, shelf = 0, y + shelf, 0
        b.uv = (x, y)
        x += w
        shelf = max(shelf, h)
    height = y + shelf
    return 1 << max(4, (height - 1).bit_length())


# Each face: its rectangle on the net, and the point of the box a pixel (i, j) shows.
def faces(b):
    w, h, d = b.size()
    u, v = b.uv
    x0, y0, z0 = b.frm
    x1, y1, z1 = b.to
    return {
        # Seen from above: the vehicle's right to its left, its back to its front.
        "top": ((u + d, v, w, d), lambda i, j: (x0 + i + 0.5, y1, z0 + j + 0.5)),
        "bottom": ((u + d + w, v, w, d), lambda i, j: (x0 + i + 0.5, y0, z0 + j + 0.5)),
        # The sides as seen from outside, top to bottom.
        "right": ((u, v + d, d, h), lambda i, j: (x0, y1 - j - 0.5, z0 + i + 0.5)),
        "front": ((u + d, v + d, w, h), lambda i, j: (x0 + i + 0.5, y1 - j - 0.5, z1)),
        "left": ((u + d + w, v + d, d, h), lambda i, j: (x1, y1 - j - 0.5, z1 - i - 0.5)),
        "back": ((u + d + w + d, v + d, w, h), lambda i, j: (x1 - i - 0.5, y1 - j - 0.5, z0)),
    }


def paint_box(sheet, b):
    for side, ((fu, fv, fw, fh), point) in faces(b).items():
        for j in range(fh):
            for i in range(fw):
                colour = b.paint(side, *point(i, j))
                edge = i in (0, fw - 1) or j in (0, fh - 1)
                if edge and colour[3] and b.group == "paint":
                    colour = shade(colour, 0.82)
                sheet[fv + j][fu + i] = colour


# ---- Rust ----

# The faces in the game's model frame (+y down, the front towards -z).
DIRECTIONS = {
    "top": "Down",
    "bottom": "Up",
    "right": "West",
    "front": "North",
    "left": "East",
    "back": "South",
}


def num(f):
    return f"{float(f):.1f}"


def cuboid(b, centre=(0, 0, 0)):
    w, h, d = b.size()
    x0, y0, z0 = (b.frm[i] - centre[i] for i in range(3))
    x1, y1, z1 = (b.to[i] - centre[i] for i in range(3))
    # Model frame: x as is, y and z turned over.
    origin = (x0, -y1, -z1)
    shown = ", ".join(
        f"Direction::{DIRECTIONS[s]}" for s in ("top", "bottom", "right", "front", "left", "back") if s not in b.omit
    )
    return (
        f"Cuboid {{ uv: [{b.uv[0]}, {b.uv[1]}], origin: [{', '.join(num(c) for c in origin)}], "
        f"size: [{num(w)}, {num(h)}, {num(d)}], faces: &[{shown}] }}"
    )


def rust_shape(v, texture, size):
    out = [f"pub const {v['name']}: Shape = Shape {{"]
    out.append(f'    texture: "vehicles:entity/{texture}",')
    out.append(f"    texture_size: [{size[0]}, {size[1]}],")
    for group, field in (("paint", "paint"), ("trim", "trim"), ("head", "head_lights"), ("tail", "tail_lights")):
        out.append(f"    {field}: &[")
        for b in v["boxes"]:
            if b.group == group:
                out.append(f"        {cuboid(b)},")
        out.append("    ],")
    out.append("    doors: &[")
    for d in v["doors"]:
        kind, side = d.opening
        opening = "Opening::Lift" if kind == "Lift" else f"Opening::{kind}({num(side)})"
        out.append("        DoorShape {")
        out.append("            parts: &[")
        for b in d.boxes:
            out.append(f"                {cuboid(b, d.hinge)},")
        out.append("            ],")
        out.append(f"            hinge: [{', '.join(num(c) for c in d.hinge)}],")
        out.append(f"            opening: {opening},")
        out.append("        },")
    out.append("    ],")
    out.append(f"    wheel: {cuboid(v['wheel'])},")
    out.append("    wheels: &[")
    for x, y, z, front in v["wheels"]:
        out.append(f"        ([{num(x)}, {num(y)}, {num(z)}], {'true' if front else 'false'}),")
    out.append("    ],")
    out.append(f"    steering: {cuboid(v['steering'])},")
    out.append(f"    steering_at: [{', '.join(num(c) for c in v['steering_at'])}],")
    out.append("};")
    return "\n".join(out)


HEADER = """//! The vehicles' boxes, written by `scripts/dessiner-vehicules.py` with
//! their textures: change the script, not this file.
//!
//! Boxes are in the game's model frame, in texels: x to the vehicle's left,
//! y down, z backwards, the feet at y 0.
use mod_api::Direction;

/// A box of a model part, as `CubeListBuilder::add_box_faces` takes it.
pub struct Cuboid {
    pub uv: [i32; 2],
    pub origin: [f32; 3],
    pub size: [f32; 3],
    pub faces: &'static [Direction],
}

/// A vehicle's model.
pub struct Shape {
    pub texture: &'static str,
    pub texture_size: [u32; 2],
    /// The body, tinted with the vehicle's colour.
    pub paint: &'static [Cuboid],
    /// Bumpers, seats, the dashboard...
    pub trim: &'static [Cuboid],
    /// Lit with the engine.
    pub head_lights: &'static [Cuboid],
    /// Lit with the engine, brighter when braking.
    pub tail_lights: &'static [Cuboid],
    /// The doors, in the order of the vehicle's `doors` (`kind.rs`).
    pub doors: &'static [DoorShape],
    /// One wheel, about its centre.
    pub wheel: Cuboid,
    /// Where each wheel's centre is, in texels with y up and z forward, and
    /// whether it steers.
    pub wheels: &'static [([f32; 3], bool)],
    /// The steering wheel, about its centre.
    pub steering: Cuboid,
    /// The steering wheel's centre, in texels with y up and z forward.
    pub steering_at: [f32; 3],
}

/// How a door opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opening {
    /// Its back edge turns out to that side (1 left, -1 right), about its
    /// front edge.
    Swing(f32),
    /// It moves out to that side, then back along it.
    Slide(f32),
    /// It lifts up about its top edge.
    Lift,
}

/// A door: its boxes about its hinge, painted as the body.
pub struct DoorShape {
    pub parts: &'static [Cuboid],
    /// In texels with y up and z forward.
    pub hinge: [f32; 3],
    pub opening: Opening,
}
"""


# ---- Item icons (16 x 16) ----


def icon(rows, palette):
    return [[palette[c] for c in row] for row in rows]


CAR_ICON = [
    "................",
    "................",
    "................",
    "...kkkkkkkkkk...",
    "...krrrrrrrrk...",
    "...krwwwrwwwk...",
    "...krwwwrwwwk...",
    ".kkkrrrrrrrrkkk.",
    ".krrrrrrrrrrrrk.",
    ".kyrrrrrrrrrrok.",
    ".krrrrrrrrrrrrk.",
    ".kddddddddddddk.",
    "..kttkkkkkkttk..",
    "..ktgtk..ktgtk..",
    "...ttk....ttk...",
    "................",
]

BUS_ICON = [
    "................",
    "................",
    "..kkkkkkkkkkkk..",
    ".kbbbbbbbbbbbbk.",
    ".kbwwbwwbwwbwwk.",
    ".kbwwbwwbwwbwwk.",
    ".kbbbbbbbbbbbbbk",
    ".kddddddddddddbk",
    ".kbbbbbbbbbbbbyk",
    ".kbbbbbbbbbbbbbk",
    ".kddddddddddddk.",
    "..kttkkkkkkttk..",
    "..ktgtk..ktgtk..",
    "...ttk....ttk...",
    "................",
    "................",
]

KEY_ICON = [
    "................",
    "................",
    "........kkk.....",
    ".......kbbbk....",
    "......kbbobbk...",
    "......kbo.obk...",
    "......kbbobbk...",
    ".......kbbbk....",
    "........ksk.....",
    "........kssk....",
    "........ksk.....",
    "........kssk....",
    "........ksk.....",
    "........kssk....",
    ".........kk.....",
    "................",
]

MOTOR_ICON = [
    "................",
    "....kkkk.kkkk...",
    "....krrk.krrk...",
    "....krrk.krrk...",
    "...kkkkkkkkkkk..",
    "...kggggggggsk..",
    "...kgdgdgdgdsk..",
    ".kkkgdgdgdgdskk.",
    "kggkgdgdgdgdskok",
    "kgkkggggggggskok",
    "kggkssssssssskok",
    ".kkkddddddddkkk.",
    "...kdtdtdtdtk...",
    "...kddddddddk...",
    "....kkkkkkkk....",
    "................",
]

WHEEL_ICON = [
    "................",
    ".....kkkkkk.....",
    "...kkttttttkk...",
    "..kttdttttdttk..",
    "..ktttkkkkttdk..",
    ".kttkkgsgskkttk.",
    ".kttkggkkgsktdk.",
    ".kdtksksskgkttk.",
    ".kttkgksskskttk.",
    ".kttksgkkggkttk.",
    ".kdtkkgsgskkttk.",
    "..ktttkkkkttdk..",
    "..ktdttttdtttk..",
    "...kkttttttkk...",
    ".....kkkkkk.....",
    "................",
]

PALETTE = {
    ".": CLEAR,
    "k": (24, 24, 28, 255),
    "r": (196, 44, 36, 255),
    "b": (232, 232, 226, 255),
    "w": (150, 196, 222, 255),
    "y": (255, 236, 150, 255),
    "o": (210, 120, 40, 255),
    "d": (60, 62, 70, 255),
    "t": (36, 36, 40, 255),
    "g": (160, 162, 168, 255),
    "s": (176, 178, 184, 255),
}

KEY_PALETTE = dict(PALETTE, b=(40, 42, 48, 255), o=(90, 92, 100, 255))


def main():
    shapes = [HEADER]
    for vehicle, texture, width in ((car(), "car", 256), (minibus(), "minibus", 256)):
        door_boxes = [b for d in vehicle["doors"] for b in d.boxes]
        boxes = vehicle["boxes"] + door_boxes + [vehicle["wheel"], vehicle["steering"]]
        height = place(boxes, width)
        sheet = [[CLEAR] * width for _ in range(height)]
        for b in boxes:
            paint_box(sheet, b)
        (TEXTURES / "entity").mkdir(parents=True, exist_ok=True)
        (TEXTURES / "entity" / f"{texture}.png").write_bytes(png(width, height, sheet))
        shapes.append(rust_shape(vehicle, texture, (width, height)))
        if texture == "minibus":
            for b in boxes:
                if b.group == "paint":
                    b.paint = police(b.paint)
                paint_box(sheet, b)
            (ROOT / "both/police/assets/police/textures/entity/van.png").write_bytes(png(width, height, sheet))
    (MOD / "src/shapes.rs").write_text("\n".join(shapes) + "\n")

    (TEXTURES / "item").mkdir(parents=True, exist_ok=True)
    for name, rows, palette in (
        ("car", CAR_ICON, PALETTE),
        ("minibus", BUS_ICON, PALETTE),
        ("key", KEY_ICON, KEY_PALETTE),
        ("motor", MOTOR_ICON, PALETTE),
        ("wheel", WHEEL_ICON, PALETTE),
    ):
        (TEXTURES / "item" / f"{name}.png").write_bytes(png(16, 16, icon(rows, palette)))


if __name__ == "__main__":
    main()
