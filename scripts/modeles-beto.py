#!/usr/bin/env python3
"""Writes the beto mod's concrete mixer: its block's states and outline, its eight models
for each of its four ways of facing, its blockstate and its item model.

    both/beto/data/beto/horizon/block/concrete_mixer.json
    both/beto/assets/beto/blockstates/concrete_mixer.json
    both/beto/assets/beto/models/block/concrete_mixer_<part>_<facing>.json   (8 x 4)
    both/beto/assets/beto/models/block/concrete_mixer_item.json              (the whole, for the item)

The mixer is eight blocks: two wide, high and long. It is drawn once, as a whole, on a grid
of 32 texels a side, facing south (its drum leaning towards +z). Each of its blocks has a
model of its own, holding the pieces whose centre is in it, in that block's own texels (a piece
may stick out of the block: the game allows -16 to 32). A block's model can't be turned by
the blockstate, which would turn it about its own centre and not the whole's, so each way of
facing has models of its own, the whole turned here before it is cut up.

The `part` of a block says where it is in the whole (`x1y0z1`: the offsets from the lowest
corner), as `src/mixer.rs` does. Run it again after changing the drawing.
"""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "both/beto"
FACINGS = ["south", "west", "north", "east"]  # a quarter turn each, clockwise seen from above
PARTS = [(x, y, z) for z in (0, 1) for y in (0, 1) for x in (0, 1)]
SIZE = 32  # texels of the whole, a side
# The whole's outline and collision: its whole footprint, a little shorter than two blocks.
HEIGHT = 30

TILT = {"origin": [16, 15, 16], "axis": "x", "angle": 22.5}


def part_name(part):
    return "x%dy%dz%d" % part


# (from, to, texture, tilt?, texture of the top face if not the same)
PIECES = [
    # The stand: two rails on the ground, bars across them, two posts that hold the drum.
    ([3, 0, 3], [6, 2, 29], "#metal", False, None),
    ([26, 0, 3], [29, 2, 29], "#metal", False, None),
    ([6, 0, 25], [26, 2, 28], "#metal", False, None),
    ([6, 0, 6], [26, 2, 9], "#metal", False, None),
    ([3, 2, 13], [6, 19, 19], "#metal", False, None),
    ([26, 2, 13], [29, 19, 19], "#metal", False, None),
    # The wheels, at the back, and the handwheel that tips the drum.
    ([0, 0, 8], [3, 7, 14], "#tyre", False, None),
    ([29, 0, 8], [32, 7, 14], "#tyre", False, None),
    ([29, 9, 12], [31, 19, 20], "#metal", False, None),
    # The drum, leaning: its bottom, its belly, its shoulder and its neck, with its mouth.
    ([10, 5, 10], [22, 8, 22], "#drum", True, None),
    ([7, 8, 7], [25, 22, 25], "#drum", True, None),
    ([10, 22, 10], [22, 26, 22], "#drum", True, None),
    ([12, 26, 12], [20, 30, 20], "#drum", True, "#mouth"),
]


def turn(point, quarter):
    """`point` (x, z) turned `quarter` quarter turns clockwise seen from above, about the
    whole's vertical axis: south (+z) goes to west (-x)."""
    dx, dz = point[0] - SIZE / 2, point[1] - SIZE / 2
    for _ in range(quarter):
        dx, dz = -dz, dx
    return dx + SIZE / 2, dz + SIZE / 2


def turned(piece, quarter):
    lo, hi, texture, tilt, top = piece
    (x0, z0), (x1, z1) = turn((lo[0], lo[2]), quarter), turn((hi[0], hi[2]), quarter)
    lo, hi = [min(x0, x1), lo[1], min(z0, z1)], [max(x0, x1), hi[1], max(z0, z1)]
    rotation = None
    if tilt:
        ox, oz = turn((TILT["origin"][0], TILT["origin"][2]), quarter)
        # The tilt's axis turns with the whole: x becomes z after a quarter, and so on, and
        # is flipped to point the positive way, which flips the angle.
        axis = "x" if quarter % 2 == 0 else "z"
        angle = TILT["angle"] * (-1 if quarter in (2, 3) else 1)
        rotation = {"origin": [ox, TILT["origin"][1], oz], "axis": axis, "angle": angle}
    return lo, hi, texture, rotation, top


def element(lo, hi, texture, rotation, top, offset):
    shift = [16 * offset[0], 16 * offset[1], 16 * offset[2]]
    local = lambda v: [v[i] - shift[i] for i in range(3)]
    faces = {side: {"texture": texture} for side in ("north", "south", "east", "west", "down")}
    faces["up"] = {"texture": top or texture}
    out = {"from": local(lo), "to": local(hi), "faces": faces}
    if rotation:
        out["rotation"] = {**rotation, "origin": local(rotation["origin"])}
    return out


def centre_cell(lo, hi):
    """The block of the whole that holds the middle of a piece: on a boundary, the lower."""
    return tuple(0 if (lo[i] + hi[i]) / 2 <= 16 else 1 for i in range(3))


TEXTURES = {
    "particle": "beto:block/mixer_drum",
    "drum": "beto:block/mixer_drum",
    "mouth": "beto:block/mixer_mouth",
    "metal": "beto:block/mixer_metal",
    "tyre": "beto:block/mixer_tyre",
}


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def main():
    models = ROOT / "assets/beto/models/block"
    for old in models.glob("concrete_mixer*.json"):
        old.unlink()
    for quarter, facing in enumerate(FACINGS):
        pieces = [turned(p, quarter) for p in PIECES]
        for part in PARTS:
            elements = [
                element(*p, part) for p in pieces if centre_cell(p[0], p[1]) == part
            ]
            write(
                models / f"concrete_mixer_{part_name(part)}_{facing}.json",
                {"parent": "minecraft:block/block", "textures": TEXTURES, "elements": elements},
            )
        if facing == "south":
            item = [element(*p, (0, 0, 0)) for p in pieces]
            write(
                models / "concrete_mixer_item.json",
                {
                    "parent": "minecraft:block/block",
                    "textures": TEXTURES,
                    "elements": item,
                    "display": {
                        "gui": {"rotation": [30, 225, 0], "scale": [0.3, 0.3, 0.3]},
                        "ground": {"scale": [0.2, 0.2, 0.2], "translation": [0, 3, 0]},
                        "fixed": {"scale": [0.25, 0.25, 0.25]},
                        "thirdperson_righthand": {"scale": [0.25, 0.25, 0.25]},
                        "firstperson_righthand": {"scale": [0.25, 0.25, 0.25]},
                    },
                },
            )
    write(
        ROOT / "assets/beto/blockstates/concrete_mixer.json",
        {
            "variants": {
                f"facing={facing},part={part_name(part)}": {
                    "model": f"beto:block/concrete_mixer_{part_name(part)}_{facing}"
                }
                for facing in ("north", "south", "east", "west")
                for part in PARTS
            }
        },
    )
    # Each block's outline: the whole's footprint cut to it, in blocks.
    box = lambda part: [
        0,
        0,
        0,
        1,
        min(HEIGHT - 16 * part[1], 16) / 16,
        1,
    ]
    shapes = {part_name(part): [box(part)] for part in PARTS}
    write(
        ROOT / "data/beto/horizon/block/concrete_mixer.json",
        {
            "template": "minecraft:stone",
            "properties": {
                "hardness": 2.0,
                "explosion_resistance": 6.0,
                "sounds": "minecraft:iron_block",
                "requires_tool": False,
                "occludes": False,
                "render_shape": "MODEL",
                "push_reaction": "IMMOVEABLE",
            },
            "state_properties": {
                "facing": {"type": "enum", "values": ["north", "south", "east", "west"]},
                "part": {"type": "enum", "values": [part_name(p) for p in PARTS]},
            },
            "default_state": {"facing": "north", "part": "x0y0z0"},
            "shapes": {"properties": ["part"], "values": shapes},
            "collision_shapes": {"properties": ["part"], "values": shapes},
            "item": True,
        },
    )
    # Only the lowest corner drops the mixer, once whatever breaks it.
    write(
        ROOT / "data/beto/loot_table/blocks/concrete_mixer.json",
        {
            "type": "minecraft:block",
            "pools": [
                {
                    "condition": {
                        "type": "minecraft:all_of",
                        "terms": [
                            {
                                "type": "minecraft:match_block",
                                "blocks": "beto:concrete_mixer",
                                "state": {"part": "x0y0z0"},
                            },
                            {"type": "minecraft:survives_explosion"},
                        ],
                    },
                    "entries": [{"type": "minecraft:item", "name": "beto:concrete_mixer"}],
                    "rolls": 1,
                }
            ],
            "random_sequence": "beto:blocks/concrete_mixer",
        },
    )
    write(
        ROOT / "assets/beto/items/concrete_mixer.json",
        {"model": {"type": "minecraft:model", "model": "beto:block/concrete_mixer_item"}},
    )
    print("beto mixer written")


if __name__ == "__main__":
    main()
