#!/usr/bin/env python3
"""Makes the instruments mod's tip box (both/instruments, `tip_box.rs`):
its textures, its models from empty to full, its block and its loot table.
Its name, its recipe and its place in the creative tab come from
scripts/donnees-instruments.py.

    python3 scripts/dessiner-boite.py
"""
import random
from pathlib import Path

from blocs import FACINGS, Mod, Picture, cuboid, rgb, shade, shapes

MOD = Mod(Path(__file__).resolve().parent.parent, "instruments")

LEATHER, VELVET, CREAM = rgb(0x6B4226), rgb(0x8E2A35), rgb(0xF0E4C4)
BRASS, GREEN, RED = rgb(0xD9AE45), rgb(0x2F8F4E), rgb(0xC8352E)
LEVELS = 4
# The lid leans back from its hinge.
OPEN = {"rotation": {"origin": [8, 2.5, 11.5], "axis": "x", "angle": 22.5}}


def leather():
    p = Picture(LEATHER)
    p.box(0, 0, 16, 1, shade(LEATHER, 1.25))
    p.box(0, 15, 16, 16, shade(LEATHER, 0.7))
    return p.grain(0.1)


def lining():
    """The lid's inside, 12 by 7.5 of the model's pixels on 32 by 20."""
    p = Picture(VELVET, 32, 32).grain(0.06)
    p.frame(1, 1, 31, 19, shade(BRASS, 0.9))
    for dx, dy, colour in ((1, 1, shade(VELVET, 0.6)), (0, 0, CREAM)):
        p.write("MERCI", 5 + dx, 7 + dy, colour)
    return p


def cap():
    """From above, as the item's picture: green, a white ring, a red middle."""
    p = Picture(shade(GREEN, 0.7))
    for n in range(0, 16, 4):
        p.box(n, 0, n + 2, 16, GREEN)
        p.box(0, n, 16, n + 2, GREEN)
    p.box(2, 2, 14, 14, GREEN)
    p.box(4, 4, 12, 12, CREAM)
    p.box(6, 6, 10, 10, RED)
    return p


def heap():
    """Caps in bulk, at the size of the loose ones."""
    p = Picture(shade(GREEN, 0.45), 32, 32)
    for n in range(64):
        x, y = n % 8 * 4 + n // 8 % 2 * 2, n // 8 * 4
        light = 0.75 + 0.1 * (n * 7 % 5)
        for dx in range(4):
            for dy in range(4):
                ring = dx in (1, 2) and dy in (1, 2)
                p.put((x + dx) % 32, y + dy, shade(CREAM if ring else GREEN, light))
        p.put((x + 1 + n % 2) % 32, y + 1 + n // 3 % 2, RED)
    return p


def case():
    """A little suitcase, its front to the north, open."""
    wall = {"*": "leather"}
    lid = lambda a, b, faces: cuboid(a, b, faces, **OPEN)
    return [
        cuboid((1, 0, 1.5), (15, 0.6, 11.5), {"up": "velvet", "*": "leather"}),
        cuboid((1, 0.6, 1.5), (15, 3, 2.5), wall),
        cuboid((1, 0.6, 10.5), (15, 3, 11.5), wall),
        cuboid((1, 0.6, 2.5), (2, 3, 10.5), wall),
        cuboid((14, 0.6, 2.5), (15, 3, 10.5), wall),
        lid((1, 2.5, 11.5), (15, 12, 12.1), wall),
        lid((1, 2.5, 10.5), (2, 12, 11.5), wall),
        lid((14, 2.5, 10.5), (15, 12, 11.5), wall),
        lid((2, 11, 10.5), (14, 12, 11.5), wall),
        lid((2, 3.5, 11.3), (14, 11, 11.5), {"north": ("lining", [0, 0, 16, 10]), "*": "leather"}),
        # Two latches and a handle.
        *[cuboid((x, 1.2, 1.2), (x + 1.5, 3.1, 1.5), "brass") for x in (3, 11.5)],
        cuboid((6, 1.4, 0.7), (6.6, 2, 1.5), "brass"),
        cuboid((9.4, 1.4, 0.7), (10, 2, 1.5), "brass"),
        cuboid((6, 1.3, 0.3), (10, 2.1, 0.8), "leather"),
    ]


def loose(count, x, y, z, seed):
    """`count` caps strewn between `x` and `z`'s bounds, from `y` up."""
    dice = random.Random(seed)
    out = []
    for n in range(count):
        cx, cz = dice.uniform(x[0] + 1, x[1] - 1), dice.uniform(z[0] + 1, z[1] - 1)
        low = y + 0.02 * n
        out.append(cuboid((cx - 0.9, low, cz - 0.9), (cx + 0.9, low + 0.45, cz + 0.9),
                          {"up": ("cap", [0, 0, 16, 16]), "down": None, "side": ("cap", [0, 0, 16, 4])},
                          rotation={"origin": [cx, low, cz], "axis": "y",
                                    "angle": dice.choice((-45, -22.5, 0, 22.5))}))
    return [{**e, "from": [round(v, 2) for v in e["from"]], "to": [round(v, 2) for v in e["to"]],
             "rotation": {**e["rotation"], "origin": [round(v, 2) for v in e["rotation"]["origin"]]}} for e in out]


def pile(start, end):
    return cuboid(start, end, {"down": None, "*": "heap"})


CAPS = [
    [],
    loose(7, (2, 14), 0.6, (2.5, 10.5), 3),
    [pile((3.5, 0.6, 3.5), (12.5, 1.3, 9.5)), *loose(9, (2, 14), 0.6, (2.5, 10.5), 5),
     *loose(7, (3.5, 12.5), 1.3, (3.5, 9.5), 8)],
    [pile((2, 0.6, 2.5), (14, 2.6, 10.5)), pile((3.5, 2.6, 3.5), (12.5, 3.5, 9.8)),
     *loose(8, (2, 14), 2.6, (2.5, 10.5), 2), *loose(9, (3.5, 12.5), 3.5, (3.5, 9.8), 6)],
]
HAND = {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.375, 0.375, 0.375]}
IN_VIEW = {"rotation": [0, 45, 0], "translation": [0, 1, 0], "scale": [0.42, 0.42, 0.42]}
TEXTURES = {"leather": leather(), "velvet": Picture(VELVET).grain(0.08), "lining": lining(),
            "brass": Picture(BRASS).grain(0.05), "cap": cap(), "heap": heap()}

for name, picture in TEXTURES.items():
    MOD.texture(f"block/tip_box_{name}", picture)
for level, caps in enumerate(CAPS):
    MOD.model(f"block/tip_box_{level}", {t: f"block/tip_box_{t}" for t in TEXTURES}, case() + caps, display={
        "thirdperson_righthand": HAND, "thirdperson_lefthand": HAND,
        "firstperson_righthand": IN_VIEW, "firstperson_lefthand": IN_VIEW,
        "gui": {"rotation": [30, 205, 0], "translation": [0, 1.5, 0], "scale": [0.72, 0.72, 0.72]},
    })
MOD.json(MOD.assets / "items/tip_box.json",
         {"model": {"type": "minecraft:model", "model": "instruments:block/tip_box_0"}})
MOD.json(MOD.assets / "blockstates/tip_box.json", {"variants": {
    f"facing={f},fill={n}": {"model": f"instruments:block/tip_box_{n}", **({"y": y} if y else {})}
    for n in range(LEVELS) for f, y in FACINGS.items()
}})
MOD.json(MOD.data / "horizon/block/tip_box.json", {
    "template": "minecraft:stone",
    "properties": {"hardness": 0.8, "explosion_resistance": 3600000.0, "sounds": "minecraft:oak_planks",
                   "requires_tool": False, "push_reaction": "IMMOVEABLE", "occludes": False},
    "state_properties": {"facing": {"type": "enum", "values": list(FACINGS)},
                         "fill": {"type": "enum", "values": [str(n) for n in range(LEVELS)]}},
    "default_state": {"facing": "north", "fill": "0"},
    "shapes": shapes([(1, 0, 1, 15, 3, 12), (1, 3, 11, 15, 11, 15)]),
    "components": {"minecraft:max_stack_size": 16},
})
MOD.json(MOD.data / "loot_table/blocks/tip_box.json", {
    "type": "minecraft:block",
    "pools": [{"rolls": 1, "entries": [{"type": "minecraft:item", "name": "instruments:tip_box"}]}],
})
