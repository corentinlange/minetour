#!/usr/bin/env python3
"""Makes the blocks of the French village (both/villages): shutters,
geraniums, awnings, shop signs, the bar's furniture, the shop's shelves...
Textures, models, block states, items and loot tables, all from here:

    python3 scripts/dessiner-bourg.py

Written by hand, without libraries. Run it again after changing the drawing.
A block's front is its north side; what hangs on a wall has it to the south.
"""
from pathlib import Path

from blocs import FACINGS, Mod, Picture, cuboid, rgb, shade, shapes, width_of

ROOT = Path(__file__).resolve().parent.parent
MOD = Mod(ROOT, "villages")

WHITE, INK = rgb(0xF4F1E8), rgb(0x26282C)
RED, GREEN, BLUE = rgb(0xB92B2B), rgb(0x2C7A4B), rgb(0x2B5C9E)
ZINC, IRON, GOLD = rgb(0xB9C0C6), rgb(0x3A3D42), rgb(0xE0B23C)
VARNISH = rgb(0x7A3B28)
SHUTTERS = {
    "blue": (0x6D93B8, "bleu", "Blue"), "green": (0x4F7A5B, "vert", "Green"),
    "red": (0x8C3A38, "bordeaux", "Burgundy"), "grey": (0xB9BDB6, "gris", "Grey"),
}
AWNINGS = {"red": (RED, "rouge", "Red"), "green": (GREEN, "vert", "Green"), "blue": (BLUE, "bleu", "Blue")}
SIGNS = {
    # What it says, the board, the letters, the border.
    "pmu": ("BAR PMU", rgb(0x1F6B40), WHITE, rgb(0xC9302C), "Enseigne du bar PMU", "PMU Bar Sign"),
    "superette": ("SUPERETTE", rgb(0x1E8C4E), WHITE, rgb(0xF2C230), "Enseigne de supérette", "Corner Shop Sign"),
    "boulangerie": ("BOULANGERIE", rgb(0x24456F), rgb(0xF0CF7A), rgb(0xF0CF7A), "Enseigne de boulangerie", "Bakery Sign"),
    "epicerie": ("EPICERIE", rgb(0x7A2F2A), WHITE, GOLD, "Enseigne d'épicerie", "Grocer's Sign"),
    "police": ("POLICE", rgb(0x24407A), WHITE, WHITE, "Enseigne de police", "Police Sign"),
    "mairie": ("MAIRIE", rgb(0xE9E2CE), rgb(0x33363C), rgb(0x9A8F76), "Enseigne de mairie", "Town Hall Sign"),
}

names = {
    "itemGroup.villages.bourg": ("Village français", "French Village"),
    "entity.villages.resident": ("Habitant", "Villager"),
    "entity.villages.officer": ("Gendarme", "Officer"),
    "gamerule.category.villages:villages": ("Villages", "Villages"),
    "gamerule.villages:night_police": ("La police vient la nuit pour le bruit", "Police come at night for noise"),
    "gamerule.villages:night_police.description": (
        "Jouer d'un instrument la nuit près des maisons réveille les habitants, puis fait venir les gendarmes du village.",
        "Playing an instrument at night near houses wakes the residents, then brings the village's officers.",
    ),
}
blocks = []


# ---- Textures ----


def plain(colour, grain=0.05, seed=1):
    return Picture(colour).grain(grain, seed)


def shutter(colour):
    p = Picture(colour)
    p.frame(0, 0, 16, 16, shade(colour, 0.86))
    for y in range(2, 14):
        if y not in (7, 8):
            p.box(2, y, 14, y + 1, shade(colour, 1.08 if y % 2 else 0.72))
    p.box(1, 7, 15, 9, shade(colour, 0.95))
    for y in (3, 12):
        p.box(0, y, 3, y + 1, IRON)
    return p.grain(0.03)


def geraniums():
    """Leaves and red and pink heads, to stand in the box."""
    p = Picture()
    leaf = [rgb(0x3F7A35), rgb(0x55963F), rgb(0x2F5F2A)]
    for x in range(16):
        top = 7 + (x * 7 % 5 > 2) - (x * 3 % 7 == 1)
        for y in range(top, 16):
            if (x * 5 + y * 3) % 7 != 0 or y > 11:
                p.put(x, y, leaf[(x * 3 + y * 5) % 3])
    for n, (x, y) in enumerate([(1, 6), (4, 4), (7, 7), (9, 3), (12, 5), (14, 7), (3, 9), (10, 9)]):
        petal = [rgb(0xD6262E), rgb(0xE8505B), rgb(0xE98BB0)][n % 3]
        for dx, dy, by in ((0, 0, 1.1), (1, 0, 1), (0, 1, 0.9), (1, 1, 0.8), (-1, 0, 0.95), (0, -1, 1.15)):
            p.put(x + dx, y + dy, shade(petal, by))
    return p


def stripes(colour, scalloped):
    p = Picture()
    for x in range(16):
        c = colour if x // 4 % 2 == 0 else WHITE
        for y in range(16):
            if scalloped and y > 5 + (x % 4 in (1, 2)):
                continue
            p.put(x, y, shade(c, 0.9) if scalloped and y == 0 else c)
    return p.grain(0.04)


def board(text, back, ink, border):
    p = Picture(back, 48, 16)
    p.box(0, 0, 48, 3, shade(back, 0.55))
    p.box(0, 13, 48, 16, shade(back, 0.55))
    p.frame(0, 3, 48, 13, border)
    x = (48 - width_of(text)) // 2
    p.write(text, x, 6, shade(back, 0.6))
    p.write(text, x, 5, ink)
    return p


def carrot():
    """The red lozenge every French tobacconist hangs out."""
    p = Picture()
    for y in range(16):
        half = 2 + min(y, 15 - y) * 5 // 7
        for x in range(8 - half, 8 + half):
            p.put(x, y, shade(rgb(0xC8202A), 0.75 if x in (8 - half, 7 + half) else 1.0))
    p.box(7, 3, 9, 13, WHITE)
    p.box(5, 7, 11, 9, WHITE)
    return p


def zinc():
    p = Picture(ZINC)
    for y in range(16):
        for x in range(16):
            if (x * 2 + y * 5) % 11 == 0:
                p.put(x, y, shade(ZINC, 1.1))
    p.frame(0, 0, 16, 16, shade(ZINC, 0.82))
    return p.grain(0.04)


def panelling():
    """The counter's front: two panels of varnished wood, a brass rail."""
    p = Picture(VARNISH)
    for x0, x1 in ((1, 8), (8, 15)):
        p.frame(x0, 3, x1, 14, shade(VARNISH, 0.7))
        p.box(x0 + 1, 4, x1 - 1, 5, shade(VARNISH, 1.2))
    p.box(0, 0, 16, 2, ZINC)
    p.box(0, 14, 16, 15, GOLD)
    return p.grain(0.05)


def marble():
    p = Picture(rgb(0xE6E2DA))
    for i in range(16):
        p.put(i, (i * 3 + 2) % 16, rgb(0xC4BEB4))
        p.put((i * 5 + 1) % 16, i, rgb(0xD2CCC2))
    p.frame(2, 2, 14, 14, rgb(0xB79A55))
    return p


def rattan():
    p = Picture(rgb(0xD9C08A))
    for y in range(16):
        for x in range(16):
            if (x + y) % 4 == 0:
                p.put(x, y, rgb(0x9C3B34))
            elif (x - y) % 4 == 0:
                p.put(x, y, rgb(0xB99A5E))
    return p


def bottle(p, x, y, colour, tall=4):
    """A bottle two pixels wide, standing on row `y`."""
    p.box(x, y - tall + 2, x + 2, y + 1, colour)
    p.put(x, y - tall + 2, shade(colour, 1.25))
    p.box(x, y - tall + 1, x + 1, y - tall + 2, shade(colour, 0.8))


def drinks():
    """Three rows of goods, 5 pixels tall each, to put on the boards."""
    p = Picture()
    for x in (0, 8):
        p.box(x, 0, x + 7, 5, rgb(0x24386B))
        p.box(x, 1, x + 7, 4, rgb(0xF3E9D0))
        p.box(x + 1, 2, x + 6, 3, rgb(0xE8842A))
    beers = [rgb(0x7A4A1C), rgb(0x2F6B3A), rgb(0x7A4A1C), rgb(0xA83A48)]
    waters = [rgb(0x86C4DC), rgb(0xE59A33), rgb(0x86C4DC), rgb(0xD9D9D0)]
    for n in range(8):
        bottle(p, n * 2, 9, beers[n % 4], 5)
        bottle(p, n * 2, 14, waters[n % 4], 5)
    return p


def groceries():
    p = Picture()
    tins = [RED, rgb(0xE5B53A), GREEN, BLUE, rgb(0xD97B2D)]
    for n, x in enumerate(range(0, 16, 3)):
        c = tins[n % 5]
        p.box(x, 1, x + 3, 5, c)
        p.box(x, 1, x + 3, 2, ZINC)
        p.box(x, 3, x + 3, 4, WHITE)
    for n, x in enumerate(range(0, 16, 4)):
        c = tins[(n + 2) % 5]
        p.box(x, 5, x + 4, 10, c)
        p.box(x + 1, 6, x + 3, 8, WHITE)
        p.box(x + 3, 5, x + 4, 10, shade(c, 0.75))
    for n, x in enumerate(range(0, 16, 4)):
        c = [rgb(0xD8C49A), rgb(0x9A5A36), rgb(0xF0EEE6), rgb(0xC9B27C)][n]
        p.box(x, 11, x + 4, 15, c)
        p.box(x + 1, 12, x + 3, 13, tins[n])
        p.box(x + 3, 11, x + 4, 15, shade(c, 0.6))
    return p


def loaves():
    p = Picture()
    crust, light = rgb(0xC9853A), rgb(0xE9B566)
    for x in range(0, 16, 3):
        p.box(x, 0, x + 2, 5, crust)
        for y in range(0, 5, 2):
            p.put(x + (y // 2) % 2, y, light)
    for x in (0, 5, 10):
        p.box(x + 1, 6, x + 4, 10, crust)
        p.box(x, 7, x + 5, 10, crust)
        p.box(x + 1, 6, x + 4, 7, light)
        p.put(x + 2, 8, light)
    for x in range(0, 16, 4):
        p.box(x, 13, x + 4, 15, rgb(0xD99A46))
        p.box(x + 1, 12, x + 3, 13, light)
        p.put(x + 3, 14, crust)
    return p


def fridge():
    """A glass door on lit shelves of cold drinks."""
    p = Picture(rgb(0xE8ECEE))
    p.box(1, 1, 15, 15, rgb(0xBFE3F0))
    kinds = [rgb(0x7A4A1C), rgb(0x2F6B3A), rgb(0xE0672E), rgb(0xD84A6A)]
    for row, y in enumerate((5, 10, 14)):
        for x in range(2, 14, 2):
            bottle(p, x, y - 1, kinds[(x // 2 + row) % 4], 4)
        p.box(1, y, 15, y + 1, rgb(0xF7FBFC))
    for i in range(5):
        p.put(3 + i, 7 - i, rgb(0xF4FCFF))
    p.box(13, 6, 14, 11, IRON)
    return p


def rooster():
    """A gilded weathercock."""
    rows = [
        "................", "...........##...", "..........####..", "#...#.....#####.", "##.##....####...",
        ".####....####...", ".#####..#####...", "..###########...", "..###########...", "...##########...",
        "....########....", ".....######.....", ".......##.......", ".......##.......", ".....######.....",
        ".......##.......",
    ]
    p = Picture()
    for y, row in enumerate(rows):
        for x, on in enumerate(row):
            if on == "#":
                p.put(x, y, shade(GOLD, 1.15 if y < 6 else 0.95 if y < 10 else 0.8))
    p.put(12, 2, INK)
    p.put(11, 0, RED)
    p.put(12, 0, RED)
    p.put(14, 3, rgb(0xE8742C))
    return p


def clock():
    p = Picture()
    for y in range(16):
        for x in range(16):
            d = ((x - 7.5) ** 2 + (y - 7.5) ** 2) ** 0.5
            if d < 7.9:
                p.put(x, y, GOLD if d > 6.6 else WHITE)
    marks = ((7, 2), (8, 2), (7, 13), (8, 13), (2, 7), (2, 8), (13, 7), (13, 8))
    hands = ((8, 8), (7, 7), (6, 6), (5, 5), (8, 7), (9, 6), (10, 5), (11, 4))
    for x, y in marks + hands:
        p.put(x, y, INK)
    return p


def flag():
    p = Picture()
    for x, colour in ((0, rgb(0x27408B)), (5, WHITE), (10, rgb(0xC8202F))):
        for i in range(x, x + 5):
            wave = (i // 3) % 2
            p.box(i, 1 + wave, i + 1, 11 + wave, shade(colour, 0.88 if wave else 1.0))
    return p


def crate():
    p = Picture(rgb(0xB58A55))
    for y in (0, 4, 5, 9):
        p.box(0, y, 16, y + 1, rgb(0x7E5B33))
    for x in (0, 15):
        p.box(x, 0, x + 1, 10, rgb(0x8F6A3E))
    return p.grain(0.06)


def fruit():
    p = Picture(rgb(0x3E5A2A))
    kinds = [rgb(0xC9302C), rgb(0xE58E26), rgb(0x86B83C)]
    for row in range(4):
        for col in range(4):
            c = kinds[col * 3 // 4]
            x, y = col * 4, row * 4
            p.box(x, y, x + 3, y + 3, c)
            p.put(x, y, shade(c, 1.3))
            p.put(x + 2, y + 2, shade(c, 0.7))
    return p


# ---- Blocks ----


def block(name, fr, en, textures, elements, *, facing=True, shape=None, collision=None, light=0,
          sounds="minecraft:oak_planks", particle=None, parts=None):
    """One block's files. `parts`: the values of its `part` property, each
    with its own model (`textures` is then a function of the part)."""
    blocks.append(name)
    names[f"block.villages.{name}"] = (fr, en)
    out = {
        "template": "minecraft:stone",
        "properties": {"hardness": 0.6, "explosion_resistance": 1.0, "sounds": sounds, "requires_tool": False,
                       "occludes": False},
        "item": True,
    }
    if light:
        out["properties"]["light"] = light
    states, default = {}, {}
    if facing:
        states["facing"] = {"type": "enum", "values": list(FACINGS)}
        default["facing"] = "north"
    if parts:
        states["part"] = {"type": "enum", "values": parts}
        default["part"] = parts[len(parts) // 2]
    if states:
        out["state_properties"], out["default_state"] = states, default
    for key, boxes in (("shapes", shape), ("collision_shapes", collision)):
        if boxes is not None:
            out[key] = shapes(boxes, facing)
    MOD.json(MOD.data / "horizon/block" / f"{name}.json", out)

    variants = {}
    for part in parts or [None]:
        path = f"block/{name}" + (f"_{part}" if part else "")
        MOD.model(path, textures(part) if part else textures, elements, particle)
        for f, y in (FACINGS if facing else {None: 0}).items():
            key = ",".join(k for k in (f and f"facing={f}", part and f"part={part}") if k)
            variants[key] = {"model": f"villages:{path}", **({"y": y} if y else {})}
    MOD.json(MOD.assets / "blockstates" / f"{name}.json", {"variants": variants})
    shown = f"villages:block/{name}" + (f"_{default['part']}" if parts else "")
    MOD.json(MOD.assets / "items" / f"{name}.json", {"model": {"type": "minecraft:model", "model": shown}})
    MOD.json(MOD.data / "loot_table/blocks" / f"{name}.json", {
        "type": "minecraft:block",
        "pools": [{
            "condition": {"type": "minecraft:survives_explosion"},
            "entries": [{"type": "minecraft:item", "name": f"villages:{name}"}],
            "rolls": 1,
        }],
        "random_sequence": f"villages:blocks/{name}",
    })


def t(*wanted):
    return {n: f"block/{n}" for n in wanted}


def on_walls():
    for colour, (value, fr, en) in SHUTTERS.items():
        MOD.texture(f"block/shutter_{colour}", shutter(rgb(value)))
        block(f"shutter_{colour}", f"Volet {fr}", f"{en} Shutter", {"shutter": f"block/shutter_{colour}"},
              [cuboid((0, 0, 14.5), (16, 16, 16), "shutter")], shape=[(0, 0, 14.5, 16, 16, 16)])

    flower = ("geraniums", [0, 0, 16, 16])
    block("geraniums", "Jardinière de géraniums", "Geranium Box", t("terracotta_box", "geraniums"), [
        cuboid((1, 0, 9), (15, 5, 16), "terracotta_box"),
        *[cuboid((1, 3, z), (15, 13, z), {"north": flower, "south": flower}) for z in (10.5, 13.5)],
        *[cuboid((x, 3, 8.5), (x, 13, 15.9), {"west": ("geraniums", [0, 0, 8, 16]), "east": ("geraniums", [8, 0, 16, 16])})
          for x in (2.5, 13.5)],
    ], shape=[(1, 0, 9, 15, 5, 16)], collision=[], sounds="minecraft:azalea")

    block("street_lamp", "Lanterne de façade", "Wall Street Lamp", t("iron", "lamp_glass"), [
        cuboid((7, 8, 15), (9, 15, 16), "iron"),
        cuboid((7.5, 13, 7), (8.5, 14, 15), "iron"),
        cuboid((7.5, 11.5, 7.5), (8.5, 13, 8.5), "iron"),
        cuboid((5.5, 10.5, 5.5), (10.5, 11.5, 10.5), "iron"),
        cuboid((6, 5, 6), (10, 10.5, 10), "lamp_glass", light_emission=15),
        cuboid((5.5, 4, 5.5), (10.5, 5, 10.5), "iron"),
        *[cuboid((x, 5, z), (x + 0.6, 10.5, z + 0.6), "iron") for x in (5.7, 9.7) for z in (5.7, 9.7)],
    ], shape=[(5, 4, 5, 11, 15, 16)], collision=[], light=14, sounds="minecraft:lantern")

    for colour, (value, fr, en) in AWNINGS.items():
        MOD.texture(f"block/awning_{colour}", stripes(value, False))
        MOD.texture(f"block/valance_{colour}", stripes(value, True))
        edge = ("valance", [0, 0, 16, 7])
        block(f"awning_{colour}", f"Store {fr}", f"{en} Awning",
              {"cloth": f"block/awning_{colour}", "valance": f"block/valance_{colour}"}, [
                  cuboid((0, 14.6, -1.4), (16, 15.4, 16), "cloth",
                         rotation={"origin": [8, 15, 16], "axis": "x", "angle": -22.5}),
                  cuboid((0, 2.4, 0), (16, 8.6, 0.4), {"north": edge, "south": edge}),
              ], shape=[(0, 8, 0, 16, 16, 16)], collision=[], sounds="minecraft:white_wool")

    parts = ["left", "middle", "right"]
    for name, (text, back, ink, border, fr, en) in SIGNS.items():
        whole = board(text, back, ink, border)
        for n, part in enumerate(parts):
            MOD.texture(f"block/sign_{name}_{part}", whole.part(n * 16, 16))
        MOD.texture(f"block/sign_{name}_back", plain(shade(back, 0.55), 0.04))
        block(f"sign_{name}", fr, en,
              lambda part, name=name: {"face": f"block/sign_{name}_{part}", "back": f"block/sign_{name}_back"},
              [cuboid((0, 1, 13), (16, 15, 16), {"north": ("face", [0, 1, 16, 15]), "*": "back"})],
              shape=[(0, 1, 13, 16, 15, 16)], parts=parts)

    side = ("carrot", [0, 0, 16, 16])
    block("sign_tabac", "Carotte de tabac", "Tobacconist's Carrot", t("carrot", "iron"), [
        cuboid((8, 0, 0), (8, 16, 16), {"east": side, "west": side}),
        cuboid((7.5, 11, 13), (8.5, 12, 16), "iron"),
    ], shape=[(6, 0, 0, 10, 16, 16)], collision=[], light=7)

    block("flag", "Drapeau tricolore", "Tricolour Flag", t("flag", "iron", "gold_handle"), [
        cuboid((7.5, 2, 0), (8.5, 3, 16), "iron",
               rotation={"origin": [8, 2.5, 16], "axis": "x", "angle": 22.5}),
        cuboid((8, 1, 1), (8, 17, 16.9), {"west": ("flag", [16, 0, 0, 16]), "east": ("flag", [0, 0, 16, 16])},
               rotation={"origin": [8, 2.5, 16], "axis": "x", "angle": 22.5}),
    ], shape=[(6, 0, 0, 10, 16, 16)], collision=[], sounds="minecraft:white_wool")

    block("clock", "Horloge de clocher", "Tower Clock", t("clock"), [
        cuboid((0, 0, 15.5), (16, 16, 15.5), {"north": ("clock", [0, 0, 16, 16])}),
    ], shape=[(0, 0, 15, 16, 16, 16)], collision=[], light=5)


def bar():
    block("bistro_table", "Table de bistrot", "Bistro Table", t("marble", "iron"), [
        cuboid((1, 13.5, 2), (15, 15, 14), {"up": ("marble", [1, 2, 15, 14]), "*": "iron"}),
        cuboid((2, 13.5, 1), (14, 14.98, 15), {"up": ("marble", [2, 1, 14, 15]), "*": "iron"}),
        cuboid((7, 1, 7), (9, 13.5, 9), "iron"),
        cuboid((4, 0, 4), (12, 1, 12), "iron"),
    ], facing=False, shape=[(1, 0, 1, 15, 15, 15)], sounds="minecraft:stone")

    woven = ("rattan", [3, 4, 13, 10])
    block("bistro_chair", "Chaise de bistrot", "Bistro Chair", t("rattan", "bakery_wood"), [
        cuboid((3, 7, 2.5), (13, 8.5, 13), {"up": ("rattan", [3, 3, 13, 13]), "*": "bakery_wood"}),
        cuboid((3, 11, 12), (13, 17, 13), {"north": woven, "south": woven, "*": "bakery_wood"}),
        *[cuboid((x, 0, 3), (x + 1, 7, 4), "bakery_wood") for x in (3, 12)],
        *[cuboid((x, 0, 12), (x + 1, 11, 13), "bakery_wood") for x in (3, 12)],
    ], shape=[(3, 0, 2.5, 13, 8.5, 13), (3, 8.5, 12, 13, 16, 13)], collision=[(3, 0, 2.5, 13, 8, 13)])

    block("stool", "Tabouret de bar", "Bar Stool", t("red_seat", "chrome"), [
        cuboid((4, 11, 4), (12, 13, 12), "red_seat"),
        cuboid((3.8, 10.4, 3.8), (12.2, 11.2, 12.2), "chrome"),
        cuboid((7, 1, 7), (9, 10.4, 9), "chrome"),
        cuboid((5, 4, 5), (11, 4.8, 11), "chrome"),
        cuboid((4, 0, 4), (12, 1, 12), "chrome"),
    ], facing=False, shape=[(4, 0, 4, 12, 13, 12)], sounds="minecraft:iron_block")

    block("zinc_counter", "Comptoir en zinc", "Zinc Counter", t("panelling", "zinc"), [
        cuboid((0, 0, 1.5), (16, 14, 16), {"up": None, "*": "panelling"}),
        cuboid((0, 14, 0), (16, 16, 16), {"up": "zinc", "*": ("zinc", [0, 0, 16, 2])}),
    ], shape=[(0, 0, 1.5, 16, 14, 16), (0, 14, 0, 16, 16, 16)])

    block("beer_tap", "Tireuse à bière", "Beer Tap", t("chrome", "gold_handle", "red_seat", "iron"), [
        cuboid((3, 0, 3), (13, 1, 10), "iron"),
        cuboid((7, 0, 9), (9, 10, 11), "chrome"),
        cuboid((3, 9, 8), (13, 12, 12), "gold_handle"),
        *[cuboid((x, 6, 6), (x + 1, 10, 8), "chrome") for x in (4.5, 10.5)],
        cuboid((4, 12, 9), (6, 16, 11), "red_seat"),
        cuboid((10, 12, 9), (12, 16, 11), "iron"),
    ], shape=[(3, 0, 3, 13, 15, 12)], sounds="minecraft:iron_block")


def shops():
    for name, goods, wood, fr, en in (
        ("shelf_drinks", "drinks", "shelf_wood", "Rayon boissons", "Drinks Shelf"),
        ("shelf_food", "groceries", "shelf_wood", "Rayon épicerie", "Grocery Shelf"),
        ("shelf_bread", "loaves", "bakery_wood", "Rayon à pain", "Bread Shelf"),
    ):
        rows = [cuboid((1, y, 6), (15, y + 4.4, 14),
                       {"north": (goods, [1, 5 * n, 15, 5 * n + 5]), "up": (goods, [1, 5 * n + 1, 15, 5 * n + 2])})
                for n, y in enumerate((11.4, 6.2, 1))]
        block(name, fr, en, t(wood, goods), [
            cuboid((0, 0, 14), (16, 16, 16), wood),
            cuboid((0, 0, 2), (1, 16, 14), wood),
            cuboid((15, 0, 2), (16, 16, 14), wood),
            *[cuboid((1, y, 3), (15, y + 0.8, 14), wood) for y in (0.2, 5.4, 10.6)],
            *rows,
        ], shape=[(0, 0, 2, 16, 16, 16)])

    block("fridge", "Frigo à boissons", "Drinks Fridge", t("fridge_side", "fridge_front"), [
        cuboid((0, 0, 1), (16, 16, 16), {"north": "fridge_front", "*": "fridge_side"}),
    ], shape=[(0, 0, 1, 16, 16, 16)], light=6, sounds="minecraft:iron_block")

    block("cash_register", "Caisse enregistreuse", "Cash Register", t("register", "screen", "iron"), [
        cuboid((3, 0, 5), (13, 4, 13), "register"),
        cuboid((4, 4, 6), (12, 5, 9), "iron"),
        cuboid((4, 5, 9), (12, 10, 11), "register"),
        cuboid((5, 6, 8.8), (11, 9, 9), "screen", light_emission=10),
    ], shape=[(3, 0, 5, 13, 10, 13)], sounds="minecraft:iron_block")

    block("fruit_crate", "Cageot de fruits", "Fruit Crate", t("crate", "fruit"), [
        cuboid((1, 0, 2), (15, 9, 14), {"side": ("crate", [0, 0, 16, 10]), "down": "crate"}),
        cuboid((1.5, 8, 2.5), (14.5, 10, 13.5), "fruit"),
    ], shape=[(1, 0, 2, 15, 10, 14)])


def outside():
    balls = [((4, 0, 5), 3), ((9, 0, 3), 3), ((8, 0, 10), 3)]
    block("petanque_balls", "Boules de pétanque", "Pétanque Balls", t("steel", "jack"), [
        *[e for (x, y, z), d in balls for e in (
            cuboid((x, y + 0.5, z), (x + d, y + d - 0.5, z + d), "steel"),
            cuboid((x + 0.5, y, z + 0.5), (x + d - 0.5, y + d, z + d - 0.5), "steel"))],
        cuboid((7, 0, 7.5), (8.4, 1.4, 8.9), "jack"),
    ], facing=False, shape=[(3, 0, 2, 13, 3, 14)], collision=[], sounds="minecraft:iron_block")

    block("rooster", "Coq de clocher", "Weathercock", t("rooster", "gold_handle"), [
        cuboid((0, 0, 8), (16, 16, 8), {"north": ("rooster", [0, 0, 16, 16]), "south": ("rooster", [16, 0, 0, 16])}),
        cuboid((7, 0, 7), (9, 3, 9), "gold_handle"),
    ], shape=[(2, 0, 7, 14, 15, 9)], collision=[], sounds="minecraft:copper_block")


def main():
    for name, picture in {
        "geraniums": geraniums(), "terracotta_box": plain(rgb(0xA8583A)), "iron": plain(IRON, 0.08),
        "lamp_glass": plain(rgb(0xFFE9A8), 0.04), "carrot": carrot(), "zinc": zinc(), "panelling": panelling(),
        "marble": marble(), "rattan": rattan(), "red_seat": plain(rgb(0xA8262B), 0.06),
        "chrome": plain(rgb(0xD5DADF), 0.07), "shelf_wood": plain(rgb(0xE4E1D8), 0.03), "drinks": drinks(),
        "groceries": groceries(), "loaves": loaves(), "bakery_wood": plain(rgb(0x9A6B3E), 0.07),
        "fridge_front": fridge(), "fridge_side": plain(rgb(0xDDE3E6), 0.02), "rooster": rooster(),
        "clock": clock(), "flag": flag(), "crate": crate(), "fruit": fruit(), "steel": plain(rgb(0x9FA8AE), 0.1),
        "jack": plain(rgb(0xE9C93A), 0.05), "register": plain(rgb(0x4A4F57), 0.06),
        "screen": plain(rgb(0x7FD6A0), 0.05), "gold_handle": plain(GOLD, 0.06),
    }.items():
        MOD.texture(f"block/{name}", picture)
    on_walls()
    bar()
    shops()
    outside()
    MOD.json(MOD.data / "horizon/creative_tab/bourg.json", {
        "title": "itemGroup.villages.bourg",
        "icon": "villages:sign_pmu",
        "items": [f"villages:{name}" for name in blocks],
    })
    MOD.lang(names)
    print(f"{len(blocks)} blocks")


if __name__ == "__main__":
    main()
