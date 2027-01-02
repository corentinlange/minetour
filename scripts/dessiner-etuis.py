#!/usr/bin/env python3
"""Makes what the cases mod (both/cases) is made of: textures, models, block
states, blocks, menus, recipes and names, all from here:

    python3 scripts/dessiner-etuis.py

Written by hand, without libraries. Run it again after changing the drawing.
The cases' sizes are also in the mod's code (`lib.rs`): a test there reads
the files made here.
"""
from pathlib import Path

from blocs import FACINGS, Mod, Picture, cuboid, rgb, shade, shapes

ROOT = Path(__file__).resolve().parent.parent
MOD = Mod(ROOT, "cases")

NAVY, RED, CREAM = rgb(0x2B3A5C), rgb(0xB23A3A), rgb(0xE8DCC0)
BROWN, BLACK, WINE = rgb(0x7A4A28), rgb(0x2B2A30), rgb(0x7C2435)
GREEN, BRASS, STEEL = rgb(0x2F4A3C), rgb(0xD9AE45), rgb(0xB9BEC6)

# What is painted on a case, for whoever looks for theirs.
TRUMPET = (
    "..........#.",
    ".........##.",
    "#.#.#.#.###.",
    "############",
    "#.######.##.",
    "..#....#..#.",
    "..######....",
)
TROMBONE = (
    "#...........",
    "##..........",
    "############",
    "##...#.....#",
    "#...########",
    ".....#......",
)
TUBA = (
    "..######..",
    ".########.",
    "##......##",
    "##.####.##",
    "##.####.##",
    "##.####.##",
    "##......##",
    ".########.",
    "..######..",
)


def sign(picture, rows, x, y, colour):
    for dy, row in enumerate(rows):
        for dx, on in enumerate(row):
            if on == "#":
                picture.put(x + dx, y + dy, colour)
    return picture


def fabric():
    p = Picture(NAVY)
    for y in range(16):
        for x in range(16):
            if (x + y) % 4 == 0:
                p.put(x, y, shade(NAVY, 1.18))
    return p.grain(0.06)


def zipped():
    """The pouch's side: its zip, its seam."""
    p = fabric()
    p.box(0, 13, 16, 14, RED)
    for x in range(0, 16, 2):
        p.put(x, 13, shade(RED, 1.35))
    p.box(0, 15, 16, 16, shade(NAVY, 0.7))
    return p


def leather(colour, seed=1):
    return Picture(colour).grain(0.1, seed)


def side(colour, trim, top):
    """A hard case's side, `top` its height: the joint of the two halves,
    the seams."""
    p = leather(colour, 2)
    joint = 16 - top // 2
    p.box(0, joint - 1, 16, joint, trim)
    p.box(0, joint, 16, joint + 1, shade(colour, 0.55))
    p.box(0, 15, 16, 16, shade(colour, 0.7))
    p.box(0, 16 - top, 16, 17 - top, shade(colour, 1.25))
    return p


def metal(colour):
    p = Picture(colour)
    p.box(0, 0, 16, 2, shade(colour, 1.15))
    p.box(0, 14, 16, 16, shade(colour, 0.75))
    return p.grain(0.04)


def latch(x, y, z):
    """Seen from the front: its plate and its hook."""
    return [
        cuboid((x, y, z - 0.5), (x + 2, y + 3, z), "metal"),
        cuboid((x + 0.5, y + 0.5, z - 0.9), (x + 1.5, y + 2, z - 0.5), "metal"),
    ]


def handle(x0, x1, y, z):
    """On the front, standing off it."""
    return [
        cuboid((x0, y, z - 1.5), (x0 + 1, y + 1, z), "metal"),
        cuboid((x1 - 1, y, z - 1.5), (x1, y + 1, z), "metal"),
        cuboid((x0, y - 0.1, z - 2.3), (x1, y + 1.1, z - 1.3), "grip"),
    ]


def small():
    """A soft pouch and its strap."""
    return [
        cuboid((1, 0, 5), (15, 4, 11), {"side": "side", "*": "body"}),
        cuboid((2, 4, 5.6), (14, 5, 10.4), "body"),
        cuboid((0.4, 1, 6), (1, 3, 10), "body"),
        cuboid((15, 1, 6), (15.6, 3, 10), "body"),
        cuboid((4, 5, 7.5), (5, 6.5, 8.5), "grip"),
        cuboid((11, 5, 7.5), (12, 6.5, 8.5), "grip"),
        cuboid((4, 6.5, 7.5), (12, 7.2, 8.5), "grip"),
        cuboid((10, 1, 4.8), (13, 3, 5), {"*": ("tag", [2, 2, 5, 4])}),
    ]


def medium():
    """A trumpet's: a box, with its corners and its latches."""
    corners = [
        cuboid((x - 0.2, y - 0.01, z - 0.2), (x + 1.7, y + 1.5, z + 1.7), "metal")
        for x in (0.2, 14.3) for y in (0.01, 4.6) for z in (3.2, 11.3)
    ]
    return [
        cuboid((0.1, 0, 3.1), (15.9, 6, 12.9), {"side": "side", "up": "top", "down": "body"}),
        *corners, *latch(3, 2, 3.1), *latch(11, 2, 3.1), *handle(6, 10, 2.6, 3.1),
    ]


def large():
    """A trombone's: wide where the bell is."""
    faces = {"side": "side", "up": "top", "down": "body"}
    return [
        cuboid((0, 0, 2), (7, 7, 15), faces),
        cuboid((7, 0, 2.8), (11, 7, 13), faces),
        cuboid((11, 0, 3.6), (16, 7, 11), faces),
        *latch(1.5, 2, 2), *latch(12.5, 2, 3.6), *handle(7.3, 10.9, 3, 2.8),
        cuboid((-0.01, 2, 7), (0.5, 5, 10), "metal"),
    ]


def huge():
    """A sousaphone's: round, standing, hooped with steel, on wheels."""
    faces = {"north": "top", "south": "body", "*": "side"}
    return [
        cuboid((0.5, 4, 3), (15.5, 12, 13), faces),
        cuboid((2, 2.2, 3.02), (14, 13.8, 12.98), faces),
        cuboid((4, 1, 3.04), (12, 15, 12.96), faces),
        cuboid((0.3, 4.5, 7.5), (15.7, 11.5, 8.5), "metal"),
        cuboid((1.8, 2, 7.5), (14.2, 14, 8.5), "metal"),
        cuboid((3.8, 0.8, 7.5), (12.2, 15.2, 8.5), "metal"),
        *latch(0.6, 6.5, 3), *latch(13.4, 6.5, 3),
        *[cuboid((x, 0, z), (x + 1.5, 2, z + 2), "grip") for x in (4, 10.5) for z in (3.6, 10.4)],
        cuboid((5.5, 15, 7.6), (6.5, 15.8, 8.4), "metal"),
        cuboid((9.5, 15, 7.6), (10.5, 15.8, 8.4), "metal"),
        cuboid((5.5, 15.4, 7.4), (10.5, 16, 8.6), "grip"),
    ]


W, L, S, I, B, C = (
    "#minecraft:wool", "minecraft:leather", "minecraft:string", "minecraft:iron_ingot",
    "minecraft:iron_block", "minecraft:chest",
)
CASES = {
    # Name, name in English, slots, shape, model, what it sounds like, recipe.
    "small_case": ("Petite housse", "Small Case", 9, (1, 0, 5, 15, 6, 11), small, "minecraft:white_wool",
                   (("LSL", "LWL"), {"L": L, "S": S, "W": W})),
    "medium_case": ("Étui moyen", "Medium Case", 18, (0, 0, 3, 16, 6, 13), medium, "minecraft:oak_planks",
                    (("LIL", "WWW", "LIL"), {"L": L, "I": I, "W": W})),
    "large_case": ("Grand étui", "Large Case", 27, (0, 0, 2, 16, 7, 15), large, "minecraft:oak_planks",
                   (("LIL", "WCW", "LBL"), {"L": L, "I": I, "W": W, "C": C, "B": B})),
    "huge_case": ("Très grand étui", "Huge Case", 36, (1, 0, 3, 15, 16, 13), huge, "minecraft:oak_planks",
                  (("LBL", "BCB", "LBL"), {"L": L, "C": C, "B": B})),
}
# Carried by its handle, flat against the leg.
CARRIED = {"rotation": [90, 90, 0], "translation": [0, -2.5, 1], "scale": [0.6, 0.6, 0.6]}
STANDING = {"rotation": [0, 90, 0], "translation": [0, -4, 1], "scale": [0.6, 0.6, 0.6]}
ICON = {"small": 0.9, "medium": 0.85, "large": 0.85, "huge": 0.7}
IN_VIEW = {"rotation": [0, 45, 0], "translation": [0, 1, 0], "scale": [0.42, 0.42, 0.42]}


def textures():
    emblem = {
        "medium": sign(leather(BROWN), TRUMPET, 2, 5, shade(BRASS, 0.95)),
        "large": sign(leather(BLACK), TROMBONE, 2, 5, CREAM),
        "huge": sign(leather(GREEN), TUBA, 3, 4, BRASS),
    }
    MOD.texture("block/small_body", fabric())
    MOD.texture("block/small_side", zipped())
    for name, colour, trim, top in (("medium", BROWN, BRASS, 6), ("large", BLACK, WINE, 7), ("huge", GREEN, STEEL, 16)):
        MOD.texture(f"block/{name}_body", leather(colour))
        MOD.texture(f"block/{name}_side", side(colour, trim, top) if name != "huge" else leather(colour, 3))
        MOD.texture(f"block/{name}_top", emblem[name])
    MOD.texture("block/brass", metal(BRASS))
    MOD.texture("block/steel", metal(STEEL))
    MOD.texture("block/grip", leather(shade(BLACK, 0.8)))
    MOD.texture("block/tag", Picture(CREAM).grain(0.05))


def case(name):
    fr, en, slots, shape, model, sounds, (pattern, key) = CASES[name]
    look = name.removesuffix("_case")
    names[f"block.cases.{name}"] = (fr, en)
    used = {"body": f"block/{look}_body", "side": f"block/{look}_side", "grip": "block/grip"}
    if look == "small":
        used["tag"] = "block/tag"
    else:
        used |= {"top": f"block/{look}_top", "metal": "block/steel" if look == "huge" else "block/brass"}
    hand = STANDING if look in ("small", "huge") else CARRIED
    MOD.model(f"block/{name}", used, model(), "body", display={
        "thirdperson_righthand": hand, "thirdperson_lefthand": hand,
        "firstperson_righthand": IN_VIEW, "firstperson_lefthand": IN_VIEW,
        "gui": {"rotation": [30, 225, 0], "scale": [ICON[look]] * 3},
    })
    MOD.json(MOD.assets / "items" / f"{name}.json",
             {"model": {"type": "minecraft:model", "model": f"cases:block/{name}"}})
    MOD.json(MOD.assets / "blockstates" / f"{name}.json", {"variants": {
        f"facing={f}": {"model": f"cases:block/{name}", **({"y": y} if y else {})} for f, y in FACINGS.items()
    }})
    MOD.json(MOD.data / "horizon/block" / f"{name}.json", {
        "template": "minecraft:stone",
        "properties": {"hardness": 0.8, "explosion_resistance": 0.8, "sounds": sounds,
                       "requires_tool": False, "push_reaction": "IMMOVEABLE", "occludes": False},
        "state_properties": {"facing": {"type": "enum", "values": list(FACINGS)}},
        "default_state": {"facing": "north"},
        "shapes": shapes([shape]),
        "components": {"minecraft:max_stack_size": 1},
    })
    MOD.json(MOD.data / "horizon/menu" / f"{name}.json", {"slots": slots})
    # The mod drops it itself, full.
    MOD.json(MOD.data / "loot_table/blocks" / f"{name}.json", {"type": "minecraft:block", "pools": []})
    MOD.json(MOD.data / "recipe" / f"{name}.json", {
        "type": "minecraft:crafting_shaped", "category": "misc", "pattern": list(pattern), "key": key,
        "result": {"id": f"cases:{name}", "count": 1},
    })


names = {"itemGroup.cases.cases": ("Étuis d'instruments", "Instrument Cases")}
textures()
for name in CASES:
    case(name)
MOD.json(MOD.data / "horizon/creative_tab/cases.json", {
    "title": "itemGroup.cases.cases", "icon": "cases:medium_case", "items": [f"cases:{n}" for n in CASES],
})
MOD.json(MOD.data / "advancement/recipes/misc/cases.json", {
    "parent": "minecraft:recipes/root",
    "criteria": {"has_leather": {
        "trigger": "minecraft:inventory_changed",
        "conditions": {"items": [{"items": "minecraft:leather"}]},
    }},
    "requirements": [["has_leather"]],
    "rewards": {"recipes": [f"cases:{n}" for n in CASES]},
})
MOD.lang(names)
