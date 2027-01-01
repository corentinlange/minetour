#!/usr/bin/env python3
"""Builds the hub mod's square, a Marseille "cours" on a limestone rock in the
sky: two rows of tall houses with a shop for each mod, the town hall at the
head, a basin with a footbridge, painted stairs, a market and a bandstand.
Writes both/hub/data/hub/structure/place.nbt, and the shopkeepers' places in
both/hub/src/place.rs.

    python3 scripts/construire-place.py [model-states.json]

With Horizon's prepared model-states.json, block names and states are checked.
"""
import gzip
import json
import math
import struct
import sys
from pathlib import Path

HUB = Path(__file__).resolve().parent.parent / "both/hub"
DATA_VERSION = 5023
SIZE, HEIGHT = 97, 48
C = 48  # the middle, on both axes
G = 13  # the ground's top block; people walk at G + 1
# The fronts of the houses: west and east rows, then the south ones.
WEST, EAST, SOUTH = 26, 70, 84
DEEP = 11  # a house, front and back walls included

blocks = {}  # (x, y, z) -> (name, props, nbt)
keepers = []


def put(x, y, z, name, nbt=None, **props):
    if 0 <= x < SIZE and 0 <= y < HEIGHT and 0 <= z < SIZE:
        name = name if ":" in name else "minecraft:" + name
        blocks[x, y, z] = (name, {k: str(v).lower() for k, v in props.items()}, nbt)


def clear(x, y, z):
    blocks.pop((x, y, z), None)


def fill(xs, ys, zs, name, **props):
    for x in xs:
        for y in ys:
            for z in zs:
                if name:
                    put(x, y, z, name, **props)
                else:
                    clear(x, y, z)


def span(a, b):
    """a to b, both included."""
    return range(a, b + 1)


def noise(*at):
    """0 to 1, always the same at the same place."""
    n = 2166136261
    for a in at:
        n = ((n ^ (a & 0xFFFF)) * 16777619) & 0xFFFFFFFF
        n ^= n >> 13
    return (n * 2654435761 & 0xFFFFFFFF) / 2**32


def hills(x, z, step, seed):
    """Noise without edges, `step` blocks from one hill to the next."""
    i, j = x // step, z // step
    a, b = x / step - i, z / step - j
    a, b = a * a * (3 - 2 * a), b * b * (3 - 2 * b)
    north = noise(i, j, seed) * (1 - a) + noise(i + 1, j, seed) * a
    south = noise(i, j + 1, seed) * (1 - a) + noise(i + 1, j + 1, seed) * a
    return north * (1 - b) + south * b


def pick(choices, *at):
    return choices[int(noise(*at) * len(choices))]


def sign_text(lines, color="white"):
    lines = (list(lines) + [""] * 4)[:4]
    side = {"messages": lines, "color": color, "has_glowing_text": True}
    return {"id": "minecraft:sign", "front_text": side, "back_text": side, "is_waxed": True}


# ---- The rock and the ground ----


def inland(x, z):
    """How far from the edge of the rock: 0 on it, 1 in the middle."""
    a = math.atan2(z - C, x - C)
    ragged = 0.018 * math.sin(5 * a + 1) + 0.014 * math.sin(11 * a) + 0.01 * math.sin(23 * a + 2)
    return 1 + ragged - ((abs(x - C) / 43) ** 7 + (abs(z - C) / 47) ** 7) ** (1 / 7)


def on_square(x, z):
    return (WEST < x < EAST and 3 <= z < SOUTH) or (abs(x - C) <= 4 and z >= SOUTH)


def paving(x, z):
    dx = abs(x - C)
    if z >= SOUTH:
        return "polished_andesite" if dx >= 3 else pick(["stone_bricks", "smooth_stone"], x, z // 2)
    if z < 18 and dx > 12:
        return "smooth_sandstone" if dx in (13, 16) else "dirt_path" if dx < 16 else "grass_block"
    if dx >= 15:
        return "stone_bricks" if dx > 15 else "polished_granite"
    if dx == 10 or (z - 20) % 8 == 0 and dx < 10:
        return "polished_granite"
    return "smooth_stone" if (x // 2 + z // 2) % 2 else "polished_andesite"


def garrigue(x, z):
    n = hills(x, z, 5, 6) + 0.25 * noise(x, z)
    return "calcite" if n > 0.88 else "coarse_dirt" if n < 0.36 else "grass_block"


def rock():
    lime = ["calcite", "calcite", "calcite", "diorite", "bone_block", "smooth_sandstone"]
    for x in range(SIZE):
        for z in range(SIZE):
            inner = inland(x, z)
            lane = abs(x - C) <= 2 and z > C
            if inner < 0 and not lane:
                continue
            # Cliffs that go down at once, then hang in points.
            deep = 6 + min(inner * 40, 2) + 7 * hills(x, z, 9, 1) * min(1, inner * 9) - 3 * hills(x, z, 3, 8)
            if inner < 0:
                deep = 1
            for n in range(int(deep) + 1):
                if n == 0:
                    block = paving(x, z) if on_square(x, z) else garrigue(x, z)
                elif inner < 0:
                    block = "stone_bricks"
                else:
                    # Layers, as in the calanques.
                    block = pick(lime, x // 3, G - n, z // 3) if (n + int(3 * hills(x, z, 12, 2))) % 4 else "andesite"
                put(x, G - n, z, block, **({"axis": "y"} if block == "bone_block" else {}))
    rim = [(x, z) for x in range(SIZE) for z in range(SIZE)
           if (x, G, z) in blocks and any((x + i, G, z + j) not in blocks for i in (-1, 0, 1) for j in (-1, 0, 1))]
    for x, z in rim:
        if abs(x - C) <= 1 and z > C:
            continue
        if z < 20 or z >= 88 and abs(x - C) <= 5:
            put(x, G, z, "smooth_sandstone")
            put(x, G + 1, z, "iron_bars")
        else:
            # A dry-stone wall.
            put(x, G + 1, z, pick(["calcite", "diorite_wall", "diorite_wall", "andesite_wall"], x, z))


def scrub():
    """The garrigue behind the houses: rocks, low bushes, umbrella pines."""
    for x, z, height in ((8, 27, 7), (7, 66, 8), (10, 80, 6), (89, 22, 8), (88, 41, 6), (89, 60, 8), (87, 78, 7), (11, 14, 6), (84, 8, 6)):
        pine(x, z, height)
    for x in range(SIZE):
        for z in range(SIZE):
            if (x, G + 1, z) in blocks or blocks.get((x, G, z), ("",))[0] != "minecraft:grass_block":
                continue
            n = noise(x, z, 9)
            if n < 0.13:
                put(x, G + 1, z, "short_grass")
            elif n < 0.2:
                put(x, G + 1, z, pick(["allium", "oxeye_daisy", "azure_bluet", "dandelion"], x // 5, z // 5))
            elif n < 0.26:
                leaves(x, G + 1, z, pick(["azalea_leaves", "oak_leaves", "flowering_azalea_leaves"], x, z))


# ---- Trees ----


def leaves(x, y, z, kind):
    if (x, y, z) not in blocks:
        put(x, y, z, kind, persistent=True, distance=1)


def crown(x, y, z, kinds, wide, tall):
    for i in range(-5, 6):
        for j in range(-4, 5):
            for k in range(-5, 6):
                at = x + i, y + j, z + k
                if math.sqrt((i * i + k * k) / wide**2 + j * j / tall**2) <= 0.85 + 0.3 * noise(*at):
                    leaves(*at, pick(kinds, *at))


def grate(x, z):
    """The square of earth a tree grows from."""
    for i in (-1, 0, 1):
        for k in (-1, 0, 1):
            put(x + i, G, z + k, "coarse_dirt" if i == k == 0 else "waxed_weathered_copper_grate")
            put(x + i, G - 1, z + k, "dirt")


def plane(x, z):
    """A plane tree: a pale trunk that forks, a high round crown."""
    grate(x, z)
    height = 6 + int(noise(x, z) * 2)
    for n in span(1, height):
        put(x, G + n, z, "birch_log" if n % 3 else "stripped_pale_oak_log", axis="y")
    for i, k in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        put(x + i, G + height, z + k, "stripped_pale_oak_log", axis="x" if i else "z")
    crown(x, G + height + 2, z, ["oak_leaves", "oak_leaves", "azalea_leaves"], 3.3, 2.4)


def cypress(x, z, height, y=G):
    put(x, y, z, "coarse_dirt")
    for n in span(1, height):
        if n < height:
            put(x, y + n, z, "spruce_log", axis="y")
        else:
            leaves(x, y + n, z, "spruce_leaves")
        if n > 1:
            for i, k in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                if n < height - 1 or noise(x + i, n, z + k) < 0.4:
                    leaves(x + i, y + n, z + k, "spruce_leaves")


def olive(x, z, y=G):
    put(x, y, z, "coarse_dirt")
    for n, i in ((1, 0), (2, 0), (3, 1)):
        put(x + i, y + n, z, "stripped_dark_oak_wood" if n < 3 else "dark_oak_wood", axis="y")
    put(x - 1, y + 3, z, "dark_oak_wood", axis="x")
    crown(x, y + 4, z, ["pale_oak_leaves", "pale_oak_leaves", "azalea_leaves"], 2.1, 1.5)


def palm(x, z, height):
    put(x, G, z, "coarse_dirt")
    for n in span(1, height):
        put(x, G + n, z, "jungle_log", axis="y")
    leaves(x, G + height + 1, z, "jungle_leaves")
    for i, k in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        for far, up in ((1, 1), (2, 1), (3, 0), (3, -1)):
            leaves(x + i * far, G + height + up, z + k * far, "jungle_leaves")
    for i in (-1, 1):
        for k in (-1, 1):
            leaves(x + i, G + height + 1, z + k, "jungle_leaves")
            leaves(x + i * 2, G + height, z + k * 2, "jungle_leaves")


def pine(x, z, height):
    if (x, G, z) not in blocks:
        return
    for n in span(1, height):
        put(x, G + n, z, "spruce_log", axis="y")
    crown(x, G + height + 1, z, ["spruce_leaves", "azalea_leaves"], 3.8, 1.3)


# ---- The square ----


def lamp(x, z, height=5):
    put(x, G + 1, z, "polished_deepslate_wall", up=True)
    for n in range(2, height + 1):
        put(x, G + n, z, "dark_oak_fence")
    put(x, G + height + 1, z, "ochre_froglight", axis="y")
    put(x, G + height + 2, z, "dark_oak_slab", type="bottom")


def bench(x, z, facing, along):
    """Three seats, their back on the `facing` side."""
    for n in (-1, 0, 1):
        put(x + n * (along == "x"), G + 1, z + n * (along == "z"), "spruce_stairs", facing=facing, half="bottom")


def basin():
    """Dark green water, two fountains and trees standing in it, and the
    wooden footbridge across."""
    x0, x1, z0, z1 = C - 8, C + 8, 23, 39
    for x in span(x0, x1):
        for z in span(z0, z1):
            corner = min(x - x0, x1 - x) + min(z - z0, z1 - z)
            if corner < 2:
                continue
            if x in (x0, x1) or z in (z0, z1) or corner == 2:
                put(x, G, z, "smooth_sandstone")
                put(x, G + 1, z, "smooth_sandstone_slab", type="bottom")
            else:
                put(x, G - 1, z, "sea_lantern" if x % 4 == 0 and z % 4 == 2 else pick(["dark_prismarine", "dark_prismarine", "prismarine_bricks"], x, z))
                put(x, G, z, "water", level=0)
    for x, z in ((C, 27), (C, 35)):
        for i in (-1, 0, 1):
            for k in (-1, 0, 1):
                put(x + i, G, z + k, "smooth_sandstone")
        put(x, G, z, "sea_lantern")
        # Jets: a pane without neighbours is a thin post.
        for i in (-1, 0, 1):
            for k in (-1, 0, 1):
                for n in span(1, 4 - abs(i) - abs(k)):
                    put(x + i, G + n, z + k, pick(["white", "light_blue"], i, n, k) + "_stained_glass_pane")
    for x, z in ((43, 26), (53, 36)):
        fill(span(x - 1, x + 1), [G], span(z - 1, z + 1), "smooth_sandstone")
        put(x, G + 1, z, "moss_block")
        for i, k in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            put(x + i, G + 1, z + k, "smooth_sandstone_slab", type="bottom")
        olive(x, z, G + 1)
    for x in span(x0 - 1, x1 + 1):
        far = min(x - x0 + 1, x1 + 1 - x)
        for z in range(29, 34):
            clear(x, G + 1, z)
            put(x, G + 1, z, "spruce_slab", type="top" if far else "bottom")
            if z in (29, 33) and 0 < far:
                put(x, G + 2, z, "spruce_fence")
                if far in (1, 8):
                    put(x, G + 3, z, "lantern", hanging=False)


def dance_floor():
    """A sun in the paving, in front of the bandstand."""
    for x in span(C - 7, C + 7):
        for z in span(C - 7, C + 7):
            i, k = x - C, z - C
            r, a = math.hypot(i, k), math.atan2(k, i)
            if r > 7.3:
                continue
            ray = abs(math.sin(4 * a)) < 0.42
            if r > 6.4:
                block = "polished_granite"
            elif r <= 2.3:
                block = "smooth_red_sandstone" if r > 1.2 else "ochre_froglight"
            else:
                block = "waxed_cut_copper" if ray and r < 5.6 else "smooth_sandstone"
            put(x, G, z, block, **({"axis": "y"} if block == "ochre_froglight" else {}))


def bandstand():
    """A small one, open towards the dance floor and the painted stairs."""
    cx, cz = 60, C
    for x in span(cx - 6, cx + 6):
        for z in span(cz - 6, cz + 6):
            r = math.hypot(x - cx, z - cz)
            if r <= 4.5:
                put(x, G + 1, z, "spruce_planks" if r <= 3.7 else "smooth_quartz")
            for up, wide, hole in ((0, 5.3, 4.2), (1, 4.3, 3.0), (2, 3.1, 1.8), (3, 1.9, 0)):
                if hole <= r <= wide:
                    put(x, G + 6 + up, z, "waxed_oxidized_cut_copper" if up % 2 == 0 else "waxed_weathered_cut_copper")
    for i, k in ((4, 2), (4, -2), (-4, 2), (-4, -2), (2, 4), (-2, 4), (2, -4), (-2, -4)):
        for n in range(1, 6):
            put(cx + i, G + n, cz + k, "waxed_oxidized_cut_copper" if n == 1 else "polished_blackstone_wall", **({} if n == 1 else {"up": True}))
    for i, k in ((4, -1), (4, 0), (4, 1), (-1, 4), (0, 4), (1, 4), (-1, -4), (0, -4), (1, -4), (3, 3), (3, -3), (-3, 3), (-3, -3)):
        put(cx + i, G + 2, cz + k, "iron_bars")
    for k in (-1, 0, 1):
        put(cx - 5, G + 1, cz + k, "quartz_stairs", facing="east", half="bottom")
    put(cx, G + 10, cz, "waxed_oxidized_cut_copper")
    put(cx, G + 11, cz, "waxed_oxidized_copper_grate")
    for i, k in ((2, 2), (2, -2), (-2, 2), (-2, -2)):
        put(cx + i, G + 6, cz + k, "lantern", hanging=True)
        put(cx + i, G + 7, cz + k, "waxed_weathered_cut_copper")
    for i, k in ((2, -2), (3, 0), (2, 2)):
        put(cx + i, G + 2, cz + k, "dark_oak_stairs", facing="east", half="bottom")
    put(cx + 1, G + 2, cz + 1, "note_block")
    put(cx - 5, G + 1, cz + 2, "spruce_wall_sign", sign_text(["Le marché", "de Mireille", "achats, ventes", "entre voisins"]), facing="west")
    # Beside the way in: the middle is for the musicians.
    keepers.append(("mairie", cx - 2, G + 2, cz + 3, 135))


BUNTING = ["red", "yellow", "light_blue", "white", "orange", "magenta"]


def garland(x0, x1, z, y=G + 8):
    """Paper flags and lamps on a chain, from one post to the other."""
    for x in (x0, x1):
        put(x, G + 1, z, "polished_deepslate_wall", up=True)
        for n in range(2, y - G + 1):
            put(x, G + n, z, "dark_oak_fence")
    for x in range(x0 + 1, x1):
        put(x, y, z, "iron_chain", axis="x")
        if (x - x0) % 3 == 0:
            put(x, y - 1, z, "lantern", hanging=True)
        elif x % 2 == 0:
            put(x, y - 1, z, pick(BUNTING, x, z) + "_stained_glass_pane", east=True, west=True)


def terrace(x, z, shade, wood="spruce", out=1):
    """Two chairs and their table under a parasol; `out` is the side of the
    square."""
    put(x, G + 1, z - 1, f"{wood}_stairs", facing="north", half="bottom")
    put(x, G + 1, z, f"{wood}_fence")
    put(x, G + 2, z, f"{wood}_pressure_plate")
    put(x, G + 1, z + 1, f"{wood}_stairs", facing="south", half="bottom")
    for n in (1, 2, 3):
        put(x + out, G + n, z, f"{wood}_fence")
    for i in (-1, 0, 1):
        for k in (-1, 0, 1):
            put(x + out + i, G + 4, z + k, f"{shade}_wool" if (i + k) % 2 == 0 else "white_wool")
    put(x + out, G + 5, z, f"{shade}_carpet")


def wallace(x, z):
    """The little green drinking fountain."""
    put(x, G + 1, z, "dark_prismarine")
    for i, k, facing in ((1, 0, "west"), (-1, 0, "east"), (0, 1, "north"), (0, -1, "south")):
        put(x + i, G + 1, z + k, "dark_prismarine_stairs", facing=facing, half="bottom")
        put(x + i, G + 4, z + k, "waxed_oxidized_cut_copper_stairs", facing=facing, half="bottom")
    put(x, G + 2, z, "waxed_oxidized_copper_grate")
    put(x, G + 3, z, "waxed_oxidized_copper_grate")
    put(x, G + 4, z, "waxed_oxidized_cut_copper")
    put(x, G + 5, z, "waxed_oxidized_cut_copper_slab", type="bottom")


def stall(lot, colours, goods, sign, keeper=None):
    """A market stall, 5 wide and 4 deep, its canopy towards the alley."""
    a, b = colours
    for u in range(5):
        for d, n in ((0, 5), (1, 5), (2, 5), (3, 4)):
            lot.put(u, n, d, f"{a if u % 2 == 0 else b}_wool")
    for u in (0, 4):
        for d, top in ((0, 4), (3, 3)):
            for n in span(1, top):
                lot.put(u, n, d, "spruce_fence")
    for u in (1, 2, 3):
        name, up = goods[u - 1], goods[u + 2]
        lot.put(u, 1, 2, name, **AS_PLACED.get(name, {}))
        if up:
            lot.put(u, 2, 2, up, **AS_PLACED.get(up, {}))
    lot.put(1, 1, 0, "composter")
    lot.put(3, 1, 0, "composter")
    lot.text(2, 4, 2, "spruce", sign, "yellow")
    if keeper:
        lot.keeper(keeper, 2, 1)


AS_PLACED = {"barrel": {"facing": "up"}, "hay_block": {"axis": "y"}, "spruce_slab": {"type": "top"}, "melon": {}, "candle": {"candles": 4, "lit": True}}


def market():
    west, east = C - 8, C + 8
    stall(Lot(3, west + 3, 79, 5, 4), ("yellow", "white"), ("barrel", "spruce_slab", "barrel", "raw_gold_block", None, "emerald_block"),
          ["Le", "Changeur", "émeraudes", "→ capsules"], "changeur")
    stall(Lot(3, west + 3, 71, 5, 4), ("lime", "white"), ("hay_block", "melon", "pumpkin", "melon", "pumpkin", None),
          ["Primeur", "melons, blettes", "tout du pays", ""])
    stall(Lot(3, west + 3, 63, 5, 4), ("light_blue", "white"), ("smooth_quartz", "green_terracotta", "smooth_sandstone", "green_terracotta", "smooth_sandstone", "pink_terracotta"),
          ["Savons", "de Marseille", "72 % d'huile", ""])
    stall(Lot(1, east - 3, 75, 5, 4), ("orange", "white"), ("moss_block", "moss_block", "moss_block", "potted_red_tulip", "potted_cornflower", "potted_allium"),
          ["Fleurs", "bouquets", "et mimosa", ""])
    stall(Lot(1, east - 3, 67, 5, 4), ("blue", "white"), ("snow_block", "light_gray_concrete", "snow_block", "dead_tube_coral_block", None, "dead_brain_coral_block"),
          ["Poissons", "du matin", "vivants", "ou presque"])
    stall(Lot(1, east - 3, 59, 5, 4), ("red", "white"), ("bookshelf", "bookshelf", "magenta_wool", "potted_dead_bush", None, "cyan_wool"),
          ["Fripes", "et bouquins", "tout à une", "capsule"])


def notice_board():
    """On the right when coming in: who is where."""
    x = C + 5
    for z in span(80, 82):
        put(x, G + 1, z, "stone_bricks")
        for n in (2, 3):
            put(x, G + n, z, "spruce_planks")
        put(x, G + 4, z, "spruce_slab", type="bottom")
    texts = [
        (3, 80, ["Au kiosque", "chez Mireille :", "achats, ventes", "entre voisins"]),
        (3, 81, ["À gauche", "Tourisme, Combiné", "Chez Marcel", "Cornet à Dés"]),
        (3, 82, ["À droite", "Radio, Pavillon", "Bal, Garage", "Scierie"]),
        (2, 80, ["À l'entrée", "le Commissariat", "le Ciné Lumen", ""]),
        (2, 81, ["Ici, on paie", "en capsules", "de bière :", "jouez, buvez !"]),
        (2, 82, ["Le Changeur", "prend l'or et", "les émeraudes", "juste en face"]),
    ]
    for n, z, lines in texts:
        put(x - 1, G + n, z, "spruce_wall_sign", sign_text(lines), facing="west")


# ---- Painting on walls ----

PAINT = {"g": "gold_block", "y": "yellow_concrete", "w": "white_concrete", "k": "black_concrete", "r": "red_concrete", "b": "light_blue_concrete",
         "s": "light_gray_concrete", "o": "orange_concrete", "n": "brown_concrete", "e": "green_concrete", "m": "magenta_concrete", "l": "sea_lantern",
         "d": "blue_concrete", "p": "pink_concrete", "c": "cyan_concrete", "i": "lime_concrete", "t": "white_terracotta", "a": "orange_terracotta",
         "u": "purple_concrete", "h": "yellow_terracotta"}

OCTOPUS = """
ccccccccccc
cccoooooccc
ccooooooocc
ccowwowwocc
ccowkowkocc
ccooooooocc
cccopppoccc
ccooooooocc
coocoococoo
ococoocoocc
ocoocccooco
ccoccoccoco
coocooccccc
bbbbobbbbbb
""".split()
CICADA = """
yyyyyyyyyyy
yyyyeeeyyyy
yyyreeeryyy
yyyyeeeyyyy
yyyeeeeeyyy
yywenenewyy
yywwenewwyy
ywwwenewwwy
ywbwenewbwy
ywwwenewwwy
ywbwyeywbwy
yywwyeywwyy
yyywyyywyyy
ooooooooooo
""".split()
GUARDIAN = """
ooooooooooo
oooooyooooo
ooooogooooo
ooooogooooo
oooootooooo
yyyyywyyyyy
yyyywkwyyyy
yyyywwwyyyy
yyyywkwyyyy
ppphwwwhppp
pphwswswhpp
phhwwwwwhhp
eehhhhhhhee
eeeeeeeeeee
""".split()
SARDINES = """
ddddddddddd
ddsssssddsd
dswksssssds
dsssssssssd
ddwwwwwddsd
ddddddddddd
dsddsssssdd
ddsssssswkd
dssssssssss
dsddwwwwwdd
ddddddddddd
ddsssssddsd
dswksssssds
ccwwwwwcccc
""".split()
FACE = """
mmmkkkkkmmm
mmkkkkkkkmm
mkkkktkkkkm
mkktttttkkm
mkttttttkkm
mktkktkkttm
mktwdtwdtkm
mkttttttttm
ykttthtttky
yykttttttky
yykttrrrtky
uuykttttkuu
uuuyktttuuu
uuiiiiiiiuu
""".split()
SUN = """
bbbbbybbbbb
bybbbbbbbyb
bbboyyyobbb
bboyyyyyobb
bbyykykyybb
ybyyyyyyyby
bbyykkkyybb
bboyyyyyobb
bbboyyyobbb
bybbbbbbbyb
bwwwbybbwww
wddwwwwwddw
ddddddddddd
cdcdcdcdcdc
""".split()
TAGS = [
    ["wmmkbbw", "mkmwbkb", "wmmwbbw"], ["yykooky", "ykyokok", "yykooky"], ["ckckwww", "ccckwkw", "ckckwww"], ["iipiipp", "ipiwpip", "iipiipp"],
]
LETTERS = {"C": ["###", "#..", "#..", "#..", "###"], "I": ["#", "#", "#", "#", "#"], "N": ["#..#", "##.#", "#.##", "#..#", "#..#"], "E": ["###", "#..", "##.", "#..", "###"]}


# ---- The houses ----

TURN = {"south": "west", "west": "north", "north": "east", "east": "south", "up": "up", "down": "down"}


class Lot:
    """A house's ground: u goes from its left to its right as seen from the
    square, d from its back (0) to its front. `x` and `z` are its front left
    corner; it looks south (side 0), west, north or east."""

    def __init__(self, side, x, z, wide, deep=DEEP):
        self.side, self.x, self.z, self.wide, self.deep = side, x, z, wide, deep

    def at(self, u, d):
        x, z = u, d - self.deep + 1
        for _ in range(self.side):
            x, z = -z, x
        return self.x + x, self.z + z

    def way(self, name):
        way = {"front": "south", "back": "north", "left": "west", "right": "east"}.get(name, name)
        for _ in range(self.side):
            way = TURN[way]
        return way

    def put(self, u, n, d, name, nbt=None, **props):
        x, z = self.at(u, d)
        if "facing" in props:
            props["facing"] = self.way(props["facing"])
        if props.get("axis") in ("u", "d"):
            along_x = (props["axis"] == "u") == (self.side % 2 == 0)
            props["axis"] = "x" if along_x else "z"
        put(x, G + n, z, name, nbt, **props)

    def clear(self, u, n, d):
        x, z = self.at(u, d)
        clear(x, G + n, z)

    def text(self, u, n, d, wood, lines, color="white"):
        self.put(u, n, d, f"{wood}_hanging_sign", sign_text(lines, color), rotation=self.side * 4, attached=False)

    def yaw(self):
        return {0: 0, 1: 90, 2: 180, 3: -90}[self.side]

    def keeper(self, name, u, d):
        x, z = self.at(u, d)
        keepers.append((name, x, G + 1, z, self.yaw()))


def windows(lot, h, front):
    """A side's upper floors: tall windows between their shutters."""
    d, out, facing = (lot.deep - 1, lot.deep, "front") if front else (0, -1, "back")
    trim, shutter = h.get("trim", "smooth_quartz"), h["shutter"] + "_trapdoor"
    for floor in range(h["floors"]):
        low = 6 + 4 * floor
        for u in range(1, lot.wide - 1):
            if h.get("bands", True) or floor == h["floors"] - 1:
                lot.put(u, low + 3, d, trim)
        balcony = front and floor in h.get("balcony", ())
        for u in range(2, lot.wide - 1, 3):
            if low > 6:
                lot.put(u, low - 1, d, trim)
            lot.put(u, low + 3, d, trim)
            closed = noise(u, floor, lot.x, lot.z, front) < 0.16 and not balcony
            for n in range(low, low + 3):
                lot.put(u, n, d, "glass_pane")
                for side in ((0,) if closed else (-1, 1)):
                    lot.put(u + side, n, out, shutter, facing=facing, half="bottom", open=True)
            if balcony:
                for side in (-1, 0, 1):
                    for far in (0, 1):
                        lot.put(u + side, low - 1, out + far, "smooth_stone_slab", type="top")
                    lot.put(u + side, low, out + 1, "iron_bars")
            elif front and not closed and noise(u, floor, lot.z, 7) < 0.13 and low > 6:
                # The washing, out of the window.
                lot.put(u, low - 1, out, pick(["white", "light_blue", "red", "yellow", "pink"], u, floor, lot.z) + "_wall_banner", facing="front")


def tiles(lot, h, top):
    """A low roof of curved tiles, its eaves on a row of bricks, and the
    chimneys on the walls between houses."""
    roof = h["roof"]
    full = {"brick": "bricks", "waxed_cut_copper": "waxed_cut_copper"}.get(roof, roof)
    for u in range(lot.wide):
        lot.put(u, top, lot.deep, "brick_stairs", facing="back", half="top")
        lot.put(u, top, -1, "brick_stairs", facing="front", half="top")
        for d in range(-1, lot.deep + 1):
            step = min(d + 1, lot.deep - d)
            n = top + 1 + step // 2
            if step % 2:
                lot.put(u, n, d, full)
            else:
                lot.put(u, n, d, f"{roof}_slab", type="bottom")
            if u in (0, lot.wide - 1) and 0 <= d < lot.deep:
                for low in range(top + 1, n):
                    lot.put(u, low, d, h["wall"])
    for u, d in ((0, 3), (lot.wide - 1, 7)):
        if noise(u, d, lot.x, lot.z) < 0.75:
            for n in range(top + 2, top + 6):
                lot.put(u, n, d, "bricks")
            lot.put(u, top + 6, d, "brick_wall", up=True)
    if noise(lot.x, lot.z, 4) < 0.6:
        u = lot.wide // 2
        for n in range(top + 4, top + 8):
            lot.put(u, n, 4, "iron_bars")
        for side in (-1, 1):
            lot.put(u + side, top + 7, 4, "iron_chain", axis="u")


def house(lot, h):
    wall, wood = h["wall"], h.get("wood", "spruce")
    top = 5 + 4 * h["floors"]
    wide, deep = lot.wide, lot.deep
    corner = h.get("corner", wall)
    for u in range(wide):
        for d in range(deep):
            lot.put(u, 0, d, h.get("floor", "smooth_stone"))
            for n in range(1, top + 1):
                if u in (0, wide - 1) and d in (0, deep - 1):
                    lot.put(u, n, d, corner if n % 2 or n < 5 else wall)
                elif u in (0, wide - 1) or d in (0, deep - 1):
                    lot.put(u, n, d, wall)
                elif n % 4 == 1 and n > 4:
                    lot.put(u, n, d, f"{wood}_planks")
                else:
                    lot.clear(u, n, d)
    if not h.get("blind"):
        windows(lot, h, True)
    windows(lot, h, False)
    for u in range(2, wide - 1, 3):
        lot.put(u, 2, 0, "glass_pane")
        lot.put(u, 3, 0, "glass_pane")
    # Someone is home, here and there.
    for floor in range(h["floors"]):
        for u in range(2, wide - 1, 3):
            if noise(u, floor, lot.z, lot.x, 5) < 0.6:
                lot.put(u, 9 + 4 * floor, deep - 3, "shroomlight")
    tiles(lot, h, top)
    if h.get("mural"):
        paint(lot, *h["mural"])


def paint(lot, u, rows, low=1):
    """A mural on the side wall at `u`, from the front to the back as read."""
    for row, line in enumerate(reversed(rows)):
        for n, c in enumerate(line):
            d = lot.deep - 1 - n if u <= 0 else n
            lot.put(u, low + row, d, PAINT[c])


def shopfront(lot, s):
    """The ground floor's painted front, its open door and its awning."""
    front, colour, wood = lot.deep - 1, s["paint"], s["wood"]
    for u in range(lot.wide):
        for n in (1, 4, 5):
            lot.put(u, n, front, colour)
        for n in (2, 3):
            lot.put(u, n, front, colour if u % 10 == 0 or u == lot.wide - 1 else "glass_pane")
    for u in (4, 5, 6):
        for n in (1, 2, 3):
            lot.clear(u, n, front)
    if s.get("arch"):
        lot.put(4, 3, front, f"{wood}_stairs", facing="left", half="top")
        lot.put(6, 3, front, f"{wood}_stairs", facing="right", half="top")
    a, b = s["awning"]
    for u in range(lot.wide):
        stripe = f"{a if u % 2 == 0 else b}_wool"
        lot.put(u, 5, front + 1, stripe)
        lot.put(u, 5 if u in (4, 5, 6) else 4, front + 2, stripe)
    lot.text(5, 4, front + 1, wood, s["sign"], "yellow")
    for u in (3, 7):
        lot.put(u, 1, front + 1, "polished_blackstone_bricks")
        lot.put(u, 2, front + 1, "lantern", hanging=False)
    for u in (1, 9):
        lot.put(u, 1, front + 1, "flowering_azalea_leaves", persistent=True, distance=1)


def emblem(lot, rows):
    """The shop's sign, hung across the pavement."""
    for row, line in enumerate(rows):
        for n, c in enumerate(line):
            if c != ".":
                lot.put(0, 11 - row, lot.deep + 1 + n, PAINT[c])
    lot.put(0, 10, lot.deep, "polished_blackstone")
    lot.put(0, 8, lot.deep, "polished_blackstone")


def shop(lot, s):
    house(lot, s)
    shopfront(lot, s)
    if "emblem" in s:
        emblem(lot, s["emblem"])
    # The counter, the shopkeeper behind it, lights.
    for u in range(2, 9):
        lot.put(u, 1, 4, s.get("counter", f"{s['wood']}_planks"))
    lot.put(5, 1, 4, f"{s['wood']}_slab", type="top")
    for u, d in ((2, 7), (8, 7), (2, 2), (8, 2)):
        lot.put(u, 4, d, "lantern", hanging=True)
    lot.keeper(s["keeper"], 5, 3)
    s["inside"](lot)


def closed(lot, h):
    """A house whose shop has its shutter down, and what was painted on it."""
    house(lot, h)
    front = lot.deep - 1
    tag = pick(TAGS, lot.x, lot.z)
    for u in range(lot.wide):
        for n in range(1, 6):
            lot.put(u, n, front, h["paint"])
    left = (lot.wide - 7) // 2
    for u in range(7):
        lot.put(left + u, 4, front, "smooth_stone")
        for n in (1, 2, 3):
            lot.put(left + u, n, front, PAINT[tag[3 - n][u]])
    lot.put(lot.wide // 2, 5, lot.deep, "spruce_wall_sign", sign_text(h["sign"], "yellow"), facing="front")


# ---- Inside the shops ----


def shelves(lot, *things):
    for u, thing in zip(range(1, 10), things):
        for n, name in enumerate(thing if isinstance(thing, tuple) else (thing, thing, thing)):
            if name:
                props = {"facing": "front"} if name in ("barrel", "chiseled_bookshelf", "furnace", "smoker", "loom", "decorated_pot") else {}
                lot.put(u, 1 + n, 1, name, **props)


def pots(lot, *names):
    for u, name in zip((1, 9), names):
        lot.put(u, 1, 9, name)


def carpet(lot, colour):
    for u in (4, 5, 6):
        for d in range(5, 10):
            lot.put(u, 1, d, f"{colour}_carpet")


def in_music(lot):
    shelves(lot, "note_block", ("jukebox", "bookshelf", "note_block"), "bookshelf", ("barrel", "barrel", "gold_block"),
            ("barrel", "note_block", "bell"), ("barrel", "barrel", "gold_block"), "bookshelf", ("jukebox", "bookshelf", "note_block"), "note_block")
    lot.put(5, 3, 1, "bell", attachment="single_wall", facing="back")
    carpet(lot, "red")
    pots(lot, "potted_red_tulip", "potted_red_tulip")


def in_phone(lot):
    shelves(lot, ("white_concrete", "light_blue_stained_glass", "white_concrete"), ("black_concrete", "sea_lantern", "black_concrete"),
            ("white_concrete", "light_blue_stained_glass", "white_concrete"), ("black_concrete", "sea_lantern", "black_concrete"),
            ("white_concrete", "light_blue_concrete", "white_concrete"), ("black_concrete", "sea_lantern", "black_concrete"),
            ("white_concrete", "light_blue_stained_glass", "white_concrete"), ("black_concrete", "sea_lantern", "black_concrete"),
            ("white_concrete", "light_blue_stained_glass", "white_concrete"))
    pots(lot, "potted_bamboo", "potted_bamboo")


def in_garage(lot):
    shelves(lot, ("blast_furnace", "iron_block", None), ("crafting_table", None, None), ("barrel", "barrel", None), ("smithing_table", None, None),
            None, ("cauldron", None, None), ("barrel", "barrel", "barrel"), ("smithing_table", None, None), ("iron_block", "blast_furnace", None))
    lot.put(5, 2, 1, "black_concrete")
    for u in (1, 9):
        # Piles of tyres.
        for n in (1, 2):
            lot.put(u, n, 7, "black_concrete")
        lot.put(u, 3, 7, "black_carpet")
    for u in range(4, 7):
        for d in range(5, 10):
            lot.put(u, 0, d, "yellow_concrete" if (u + d) % 2 else "black_concrete")


def in_cinema(lot):
    for u in range(1, 10):
        for n in (1, 2, 3, 4):
            lot.put(u, n, 1, "white_concrete" if 2 <= u <= 8 and n > 1 else "black_concrete")
    lot.put(3, 2, 2, "frames:tv", facing="front", mount="stand")
    lot.put(3, 1, 2, "black_concrete")
    lot.put(7, 2, 2, "screens:screen")
    lot.put(7, 1, 2, "black_concrete")
    carpet(lot, "red")
    # The room on the right: a white wall and three rows of seats.
    for d in range(1, 10):
        for n in span(1, 4):
            if d not in (8, 9) or n == 4:
                lot.put(10, n, d, "black_concrete")
    for u in range(11, 16):
        for n in (2, 3, 4):
            lot.put(u, n, 1, "white_concrete")
        lot.put(u, 1, 1, "black_concrete")
        for d in (4, 6, 8):
            if u != 15:
                lot.put(u, 1, d, "crimson_stairs", facing="front", half="bottom")
    for u, d in ((11, 3), (15, 3), (11, 9), (15, 9)):
        lot.put(u, 4, d, "lantern", hanging=True)


def in_dice(lot):
    shelves(lot, "bookshelf", ("barrel", "barrel", "white_concrete"), ("chiseled_bookshelf",) * 3, ("bookshelf", "bookshelf", "red_concrete"),
            "bookshelf", ("bookshelf", "bookshelf", "white_concrete"), ("chiseled_bookshelf",) * 3, ("barrel", "barrel", "red_concrete"), "bookshelf")
    for u in range(2, 9):
        lot.put(u, 1, 4, "green_wool")
    for u in (2, 8):
        lot.put(u, 1, 7, "dark_oak_fence")
        lot.put(u, 2, 7, "green_carpet")
        for d, facing in ((6, "back"), (8, "front")):
            lot.put(u, 1, d, "dark_oak_stairs", facing=facing, half="bottom")
    pots(lot, "potted_dead_bush", "potted_dead_bush")


def in_bar(lot):
    shelves(lot, ("barrel",) * 3, ("brewing_stand", None, "barrel"), ("barrel",) * 3, ("cauldron", None, "decorated_pot"), ("barrel", None, "decorated_pot"),
            ("cauldron", None, "decorated_pot"), ("barrel",) * 3, ("brewing_stand", None, "barrel"), ("barrel",) * 3)
    for u in (2, 8):
        lot.put(u, 1, 7, "spruce_fence")
        lot.put(u, 2, 7, "spruce_pressure_plate")
        lot.put(u, 1, 6, "spruce_stairs", facing="back", half="bottom")
        lot.put(u, 1, 8, "spruce_stairs", facing="front", half="bottom")
    lot.put(3, 2, 4, "candle", candles=3, lit=True)
    lot.put(8, 2, 4, "candle", candles=2, lit=True)


def in_police(lot):
    shelves(lot, "iron_bars", "iron_bars", ("chiseled_bookshelf",) * 3, ("bookshelf", "bookshelf", "blue_concrete"), ("bookshelf", "bookshelf", "white_concrete"),
            ("bookshelf", "bookshelf", "red_concrete"), ("chiseled_bookshelf",) * 3, "iron_bars", "iron_bars")
    lot.put(3, 2, 4, "bell", attachment="floor", facing="front")
    for u in (1, 9):
        lot.put(u, 1, 8, "spruce_stairs", facing="back", half="bottom")
    cell(lot)


def cell(lot):
    """The holding cell. An iron door only opens to redstone: a button on each
    side of its post, so nobody stays stuck."""
    for d in range(1, 6):
        for n in span(1, 4):
            lot.put(10, n, d, "stone_bricks")
            lot.put(16, n, d, "stone_bricks")
    for u in (11, 12, 15):
        for n in span(1, 4):
            lot.put(u, n, 5, "iron_bars")
    for n in span(1, 4):
        lot.put(14, n, 5, "stone_bricks")
    for n, half in ((1, "lower"), (2, "upper")):
        lot.put(13, n, 5, "iron_door", facing="back", half=half, hinge="left", open=False, powered=False)
        lot.put(13, n + 2, 5, "stone_bricks")
    lot.put(14, 2, 6, "stone_button", face="wall", facing="front", powered=False)
    lot.put(14, 2, 4, "stone_button", face="wall", facing="back", powered=False)
    for u in (11, 12):
        lot.put(u, 1, 1, "stone_brick_stairs", facing="back", half="bottom")
    lot.put(15, 1, 1, "cauldron")
    lot.put(12, 4, 3, "lantern", hanging=True)
    lot.put(12, 4, 8, "lantern", hanging=True)
    # High windows, barred.
    for u in (11, 14):
        lot.put(u, 2, 0, "stone_bricks")
        lot.put(u, 3, 0, "iron_bars")
    x, z = lot.at(13, 3)
    keepers.append(("cellule", x, G + 1, z, lot.yaw()))


def in_dance(lot):
    colours = ["magenta", "light_blue", "yellow", "lime", "orange", "purple"]
    for u in range(1, 10):
        for d in range(1, 10):
            lot.put(u, 0, d, "sea_lantern" if (u + d) % 4 == 0 else colours[(u + 2 * d) % 6] + "_concrete")
    for u in range(2, 9):
        lot.clear(u, 1, 4)
    shelves(lot, ("note_block", "jukebox", "note_block"), None, "light_blue_stained_glass", "light_blue_stained_glass",
            "light_blue_stained_glass", "light_blue_stained_glass", "light_blue_stained_glass", None, ("note_block", "jukebox", "note_block"))
    # The mirror ball.
    lot.put(5, 4, 6, "sea_lantern")


def in_tourism(lot):
    shelves(lot, "bookshelf", ("cartography_table", "bookshelf", "bookshelf"), "chiseled_bookshelf", ("lectern", None, None), ("lodestone", None, None),
            ("cartography_table", None, None), "chiseled_bookshelf", "bookshelf", "bookshelf")
    pots(lot, "potted_oak_sapling", "potted_cherry_sapling")


def in_voice(lot):
    shelves(lot, ("note_block", "gray_wool", "gray_wool"), "gray_wool", ("lectern", None, "gray_wool"), "gray_wool", ("jukebox", "gray_wool", "gray_wool"),
            "gray_wool", ("lectern", None, "gray_wool"), "gray_wool", ("note_block", "gray_wool", "gray_wool"))
    lot.put(5, 3, 2, "bell", attachment="single_wall", facing="back")
    pots(lot, "potted_blue_orchid", "potted_blue_orchid")


def in_wood(lot):
    shelves(lot, "oak_log", ("birch_log",) * 3, ("stonecutter", None, None), ("spruce_log", "spruce_log", None), ("barrel", None, None),
            ("cherry_log", "cherry_log", None), ("crafting_table", None, None), ("dark_oak_log",) * 3, "acacia_log")
    pots(lot, "potted_spruce_sapling", "potted_oak_sapling")
    for u in (2, 8):
        for d in (6, 7):
            lot.put(u, 1, d, "stripped_oak_log", axis="d")


# ---- Who is where ----

WEST_ROW = [  # from the town hall down to the lane; the painted stairs are between the third and the fourth
    ("closed", 8, {"sign": ["Boulangerie", "navettes", "fermé le lundi", ""], "wall": "white_terracotta", "floors": 3, "shutter": "poplar", "roof": "brick", "paint": "yellow_terracotta", "balcony": (1,)}),
    ("shop", 11, {"keeper": "guide", "sign": ["Office du", "Tourisme", "cartes et", "villages"], "wall": "yellow_terracotta", "wood": "oak", "floors": 2, "shutter": "warped", "roof": "waxed_cut_copper",
                  "floor": "oak_planks", "paint": "lime_terracotta", "awning": ("lime", "white"), "arch": True, "corner": "smooth_quartz", "inside": in_tourism,
                  "emblem": ["ddddd", "ddwdd", "ddddd", "ddwdd", "ddwdd"]}),
    ("shop", 11, {"keeper": "telephone", "sign": ["Le", "Combiné", "téléphones", "réparations"], "wall": "smooth_sandstone", "wood": "birch", "floors": 3, "shutter": "waxed_oxidized_copper", "roof": "brick",
                  "floor": "smooth_quartz", "paint": "light_blue_concrete", "awning": ("light_blue", "white"), "balcony": (1, 2), "inside": in_phone, "mural": (0, OCTOPUS[:-1], 5),
                  "emblem": [".www.", ".wbw.", ".wbw.", ".wbw.", ".wkw."]}),
    ("stairs", 11, None),
    ("shop", 11, {"keeper": "barman", "sign": ["Chez", "Marcel", "bières", "fraîches"], "wall": "orange_terracotta", "wood": "spruce", "floors": 3, "shutter": "pale_oak", "roof": "waxed_cut_copper",
                  "floor": "dark_oak_planks", "paint": "red_terracotta", "awning": ("orange", "white"), "arch": True, "trim": "smooth_sandstone", "inside": in_bar, "mural": (10, FACE[:-1], 5),
                  "emblem": ["wwww.", "yyyyw", "yyy.w", "yyyyw", "yyyy."]}),
    ("shop", 11, {"keeper": "croupier", "sign": ["Le Cornet", "à Dés", "faites", "vos jeux"], "wall": "bone_block", "wood": "dark_oak", "floors": 2, "shutter": "spruce", "roof": "brick",
                  "floor": "dark_oak_planks", "paint": "green_terracotta", "awning": ("green", "red"), "balcony": (1,), "inside": in_dice,
                  "emblem": ["wwwww", "wkwkw", "wwkww", "wkwkw", "wwwww"]}),
    ("closed", 8, {"sign": ["Disquaire", "vinyles, 45 t", "ouvert quand", "on est là"], "wall": "pink_terracotta", "floors": 3, "shutter": "weathered_copper", "roof": "waxed_cut_copper", "paint": "purple_terracotta"}),
]
EAST_ROW = [
    ("closed", 8, {"sign": ["Savonnerie", "du Cours", "", ""], "wall": "stripped_cherry_wood", "floors": 2, "shutter": "pale_oak", "roof": "waxed_cut_copper", "paint": "green_terracotta"}),
    ("shop", 11, {"keeper": "crieur", "sign": ["Radio", "Kiosque", "chat vocal", "à l'antenne"], "wall": "smooth_sandstone", "wood": "oak", "floors": 3, "shutter": "warped", "roof": "brick",
                  "floor": "gray_wool", "paint": "cyan_terracotta", "awning": ("cyan", "white"), "balcony": (1,), "inside": in_voice,
                  "emblem": [".sss.", ".sks.", "wsssw", ".www.", "..w.."]}),
    ("shop", 11, {"keeper": "luthier", "sign": ["Au Bon", "Pavillon", "instruments", "♪ ♫"], "wall": "white_terracotta", "wood": "spruce", "floors": 2, "shutter": "mangrove", "roof": "waxed_cut_copper",
                  "floor": "spruce_planks", "paint": "red_concrete", "awning": ("red", "yellow"), "arch": True, "balcony": (1,), "inside": in_music,
                  "emblem": ["..ggg", "..g.g", "..g.g", "ggggg", "gg.gg"]}),
    ("shop", 11, {"keeper": "danse", "sign": ["Le Bal", "Perdu", "école de", "danse"], "wall": "yellow_terracotta", "wood": "cherry", "floors": 3, "shutter": "waxed_oxidized_copper", "roof": "brick",
                  "floor": "white_concrete", "paint": "magenta_concrete", "awning": ("magenta", "white"), "corner": "smooth_sandstone", "inside": in_dance,
                  "emblem": [".mmm.", "mpppm", "mpwpm", "mpppm", ".mmm."]}),
    ("shop", 11, {"keeper": "garagiste", "sign": ["Garage", "Piston", "voitures", "et minibus"], "wall": "mushroom_stem", "wood": "dark_oak", "floors": 2, "shutter": "poplar", "roof": "waxed_cut_copper",
                  "floor": "smooth_stone", "paint": "yellow_concrete", "awning": ("yellow", "black"), "balcony": (1,), "inside": in_garage,
                  "emblem": ["..rr.", ".rbbr", "rrrrr", "rrrrr", ".k.k."]}),
    ("shop", 11, {"keeper": "bucheron", "sign": ["La", "Scierie", "haches et", "pousses"], "wall": "terracotta", "wood": "spruce", "floors": 3, "shutter": "birch", "roof": "brick",
                  "floor": "coarse_dirt", "paint": "stripped_spruce_wood", "awning": ("green", "brown"), "trim": "smooth_sandstone", "inside": in_wood,
                  "emblem": ["..e..", ".eee.", ".eee.", "eeeee", "..n.."]}),
    ("closed", 8, {"sign": ["Friperie", "retour dans", "5 minutes", "(depuis mars)"], "wall": "bone_block", "floors": 3, "shutter": "warped", "roof": "waxed_cut_copper", "paint": "pink_concrete", "balcony": (1,)}),
]
POLICE = {"keeper": "gendarme", "sign": ["Commissariat", "du Cours", "composez", "le 17"], "wall": "smooth_sandstone", "wood": "dark_oak", "floors": 2, "shutter": "poplar", "roof": "brick",
          "floor": "polished_andesite", "paint": "blue_concrete", "awning": ("blue", "white"), "corner": "smooth_quartz", "inside": in_police}
CINEMA = {"keeper": "cinema", "sign": ["Ciné", "Lumen", "télés, cadres", "écrans"], "wall": "smooth_quartz", "wood": "dark_oak", "floors": 2, "shutter": "crimson", "roof": "brick",
          "floor": "black_terracotta", "paint": "red_concrete", "awning": ("red", "white"), "blind": True, "inside": in_cinema}


def rows():
    build = {"shop": shop, "closed": closed}
    z = 13
    for kind, wide, h in WEST_ROW:
        if kind != "stairs":
            build[kind](Lot(3, WEST, z + wide - 1, wide), h)
        z += wide
    z = 13
    for kind, wide, h in EAST_ROW:
        build[kind](Lot(1, EAST, z, wide), h)
        z += wide
    # The ends of the rows, over the gardens and over the lane.
    paint(Lot(3, WEST, 20, 8), 7, GUARDIAN, 2)
    paint(Lot(1, EAST, 13, 8), 0, SARDINES[3:], 1)
    shop(Lot(2, 43, SOUTH, 17), POLICE)
    paint(Lot(2, 43, SOUTH, 17), -1, SUN)
    lot = Lot(2, 69, SOUTH, 17)
    shop(lot, CINEMA)
    paint(lot, 17, CICADA)
    marquee(lot)
    flag(35, G + 17, 85, ["bwr"] * 2)
    for x, side in ((16, "white_terracotta"), (EAST, "yellow_terracotta")):
        lot = Lot(0, x, 94, 11)
        house(lot, {"wall": side, "floors": 2, "shutter": "warped" if x == 16 else "spruce", "roof": "waxed_cut_copper" if x == 16 else "brick", "corner": "smooth_sandstone", "balcony": (1,)})
        for u in (2, 5, 8):
            for n in (2, 3):
                lot.put(u, n, 10, "glass_pane")


def marquee(lot):
    """The cinema's name in lights."""
    front = lot.deep - 1
    for u in range(1, lot.wide - 1):
        lot.put(u, 6, front, "black_concrete")
        lot.put(u, 13, front, "red_concrete")
        lot.put(u, 6, front + 1, "ochre_froglight" if u % 2 else "red_concrete", **({"axis": "y"} if u % 2 else {}))
    u = 2
    for letter in "CINE":
        rows_ = LETTERS[letter]
        for row, line in enumerate(rows_):
            for n, c in enumerate(line):
                if c == "#":
                    lot.put(u + n, 12 - row, front, "red_concrete")
        u += len(rows_[0]) + 1


def flag(x, y, z, rows_):
    for n in range(6):
        put(x, y + n, z, "polished_blackstone_wall", up=True)
    colours = {"b": "blue", "w": "white", "r": "red", "l": "light_blue"}
    for row, line in enumerate(rows_):
        for n, c in enumerate(line):
            put(x + 1 + n, y + 5 - row, z, f"{colours[c]}_wool")


# ---- The town hall ----


def town_hall():
    lot = Lot(0, 37, 17, 23, 13)
    stone, pale = "smooth_sandstone", "smooth_quartz"
    for u in range(23):
        for d in range(13):
            lot.put(u, 0, d, "smooth_quartz" if (u + d) % 2 else "polished_andesite")
            side = u in (0, 22) or d in (0, 12)
            for n in range(1, 15):
                if n in (7, 14):
                    lot.put(u, n, d, pale if side else "birch_planks")
                elif side:
                    lot.put(u, n, d, "cut_sandstone" if n < 7 and n % 2 else stone)
                else:
                    lot.clear(u, n, d)
    openings = (2, 6, 15, 19)
    for d, out, facing in ((12, 13, "front"), (0, -1, "back")):
        for low, high in ((2, 5), (9, 12)):
            for u in openings:
                for n in range(low, high):
                    lot.put(u, n, d, "glass_pane")
                    lot.put(u + 1, n, d, "glass_pane")
                lot.put(u, high, d, "smooth_quartz_stairs", facing="left", half="top")
                lot.put(u + 1, high, d, "smooth_quartz_stairs", facing="right", half="top")
                for side in (0, 1):
                    lot.put(u + side, low - 1, d, pale)
        for u in ((0, 8, 14, 22) if out > 0 else (0, 22)):
            for n in range(1, 14):
                lot.put(u, n, out, "quartz_pillar" if n not in (1, 6, 8, 13) else "chiseled_quartz_block", **({"axis": "y"} if n not in (1, 6, 8, 13) else {}))
        for u in range(-1, 24):
            lot.put(u, 14, out, "smooth_quartz_stairs", facing="back" if facing == "front" else "front", half="top")
            if 0 <= u < 23:
                lot.put(u, 7, out, "smooth_quartz_slab", type="top")
    for u, facing in ((-1, "right"), (23, "left")):
        for d in range(13):
            lot.put(u, 14, d, "smooth_quartz_stairs", facing=facing, half="top")
    for d in (3, 6, 9):
        for u in (0, 22):
            for n in (3, 4, 9, 10, 11):
                lot.put(u, n, d, "glass_pane")
    # The door, the balcony over it, and the pediment.
    for u in (10, 11, 12):
        for n in range(1, 5):
            lot.clear(u, n, 12)
        for n in range(8, 12):
            lot.put(u, n, 12, "glass_pane")
    for n in (5, 12):
        lot.put(10, n, 12, "smooth_quartz_stairs", facing="left", half="top")
        lot.put(11, n, 12, "chiseled_quartz_block")
        lot.put(12, n, 12, "smooth_quartz_stairs", facing="right", half="top")
    for u in range(8, 15):
        for d in (13, 14):
            lot.put(u, 7, d, "smooth_quartz")
        lot.put(u, 8, 14, "sandstone_wall")
    for u in (8, 14):
        lot.put(u, 6, 14, "smooth_quartz_stairs", facing="back", half="top")
        for n in range(1, 6):
            lot.put(u, n, 14, "quartz_pillar", axis="y")
        lot.put(u, 9, 14, "lantern", hanging=False)
    for step in range(4):
        for u in range(7 + step, 16 - step):
            lot.put(u, 15 + step, 12, stone if step < 3 else pale)
            lot.put(u, 15 + step, 13, pale if u in (7 + step, 15 - step) else stone)
    lot.put(11, 16, 13, "light_blue_glazed_terracotta", facing="front")
    lot.put(11, 19, 13, "chiseled_quartz_block")
    for u in (9, 13):
        lot.put(u, 12, 13, "white_wall_banner", {"patterns": [{"pattern": "minecraft:straight_cross", "color": "light_blue"}]}, facing="front")
    # A balustrade, then the tiles.
    for u in range(-1, 24):
        for d in range(-1, 14):
            edge = min(u + 1, 23 - u, d + 1, 13 - d)
            if edge == 0 and not (d == 13 and 7 <= u <= 15):
                lot.put(u, 15, d, "smooth_quartz" if (u + d) % 4 == 0 else "sandstone_wall")
            elif edge > 0:
                n = 15 + (edge - 1) // 2
                if not (d >= 12 and 7 <= u <= 15):
                    lot.put(u, n, d, "waxed_cut_copper" if edge % 2 == 0 else "waxed_cut_copper_slab", **({} if edge % 2 == 0 else {"type": "bottom"}))
    for u in (3, 19):
        for n in range(16, 20):
            lot.put(u, n, 5, "bricks")
    x, z = lot.at(11, 6)
    flag(x, G + 18, z, ["wwlww", "lllll", "wwlww"])
    for u in (8, 14):
        lot.put(u, 1, 13, "smooth_quartz")
    # The hall.
    for u in range(5, 18):
        lot.put(u, 1, 5, "dark_oak_planks")
        lot.put(u, 1, 1, "chiseled_bookshelf" if u % 3 == 0 else "bookshelf", **({"facing": "front"} if u % 3 == 0 else {}))
        lot.put(u, 2, 1, "barrel" if u % 3 == 0 else "bookshelf", **({"facing": "front"} if u % 3 == 0 else {}))
    for u in (10, 11, 12):
        for n in (1, 2, 3, 4, 5):
            lot.put(u, n, 1, "light_blue_concrete" if u == 11 or n == 3 else "white_concrete")
        for d in range(6, 13):
            lot.put(u, 1, d, "light_blue_carpet")
    lot.put(11, 1, 5, "dark_oak_slab", type="top")
    for u in (7, 15):
        lot.put(u, 2, 5, "lantern", hanging=False)
    lot.put(9, 2, 5, "bell", attachment="floor", facing="front")
    for u in (4, 18):
        for d in (4, 8):
            for n in range(1, 7):
                lot.put(u, n, d, "quartz_pillar", axis="y")
    for u in (7, 11, 15):
        lot.put(u, 6, 8, "iron_chain", axis="y")
        lot.put(u, 5, 8, "lantern", hanging=True)
    lot.put(11, 6, 3, "lantern", hanging=True)
    for u, facing, inside in ((1, "right", ["À vendre ?", "Mireille est", "au kiosque", ""]), (21, "left", ["Avis", "on ne crie pas", "dans le hall", "merci"])):
        for d in (6, 7, 8):
            lot.put(u, 2, d, "spruce_planks")
            lot.put(u, 3, d, "spruce_planks")
            lot.put(u, 1, d, "stripped_spruce_log", axis="y")
        lot.put(u + (1 if u == 1 else -1), 3, 7, "spruce_wall_sign", sign_text(inside), facing=facing)
        for d in (10, 11):
            lot.put(u, 1, d, "dark_oak_stairs", facing="left" if u == 1 else "right", half="bottom")
    for u in (3, 11, 19):
        lot.put(u, 14, 6, "shroomlight")
    for u in (4, 11, 18):
        for n in (4, 11):
            lot.put(u, n, 16, "light", level=13)
    lot.text(11, 6, 13, "dark_oak", ["Hôtel", "de Ville", "", ""], "yellow")


def gardens():
    """On both sides of the town hall, over the sea."""
    for side in (-1, 1):
        for z in (6, 12):
            palm(C + side * 18, z, 7 if z == 6 else 9)
        for z in (4, 9, 15):
            cypress(C + side * 13, z, 9)
        bench(C + side * 16, 9, "west" if side > 0 else "east", "z")
        for z in (15, 16):
            for x in (17, 18, 19):
                leaves(C + side * x, G + 1, z, "flowering_azalea_leaves")
        put(C + side * 20, G + 1, 9, "potted_allium")


# ---- The painted stairs ----

STAIRS = ["warped", "waxed_oxidized_cut_copper", "bamboo", "acacia", "red_sandstone", "cherry", "purpur", "crimson", "prismarine_brick"]


def painted_stairs():
    """Up from the square between two painted walls, the way into the metro
    under them, and a terrace over the sea at the top."""
    z0, z1 = 43, 53
    climb = {28: 1, 27: 2, 26: 3, 25: 4, 21: 5, 20: 6, 19: 7, 18: 8}
    for x in range(9, 29):
        top = climb.get(x, 4 if x in (22, 23, 24) else 8)
        for z in span(z0, z1):
            for n in range(1, top + 1):
                put(x, G + n, z, "smooth_stone")
            if x in climb:
                wave = (climb[x] + int(2.6 * math.sin(z * 0.9))) % len(STAIRS)
                put(x, G + top, z, f"{STAIRS[wave]}_stairs", facing="west", half="bottom")
            elif x < 18:
                put(x, G + 8, z, "smooth_sandstone" if (x + z) % 4 else "polished_granite")
            else:
                put(x, G + 4, z, "polished_andesite" if (x + z) % 2 else "smooth_stone")
    # The metro: a cut in the first flight, then a corridor.
    for x in span(18, 28):
        for z in (47, 48, 49):
            put(x, G, z, "polished_andesite")
            for n in (1, 2, 3):
                clear(x, G + n, z)
            if x >= 25:
                clear(x, G + 4, z)
    for x in span(25, 28):
        for z in (46, 50):
            top = climb[x]
            for n in range(1, top + 1):
                put(x, G + n, z, pick([PAINT[c] for c in "mbyocw"], x, n, z))
            put(x, G + top + 1, z, "iron_bars")
    for z in span(46, 50):
        for n in (4, 5):
            put(24, G + n, z, "blue_concrete")
        put(24, G + 6, z, "iron_bars")
    for z in (46, 50):
        for n in (1, 2, 3):
            put(24, G + n, z, "blue_concrete")
    put(25, G + 4, 48, "spruce_wall_sign", sign_text(["MÉTRO", "Notre-Dame", "du Mont -", "Cours Jean-Jau"], "yellow"), facing="east")
    put(25, G + 4, 47, "copper_wall_torch", facing="east")
    put(25, G + 4, 49, "copper_wall_torch", facing="east")
    for x in range(9, 18):
        for z in span(44, 52):
            for n in range(1, 6):
                wall = x in (9, 17) or z in (44, 52)
                if x == 17 and z in (47, 48, 49) and n < 4:
                    clear(x, G + n, z)
                    continue
                if wall:
                    put(x, G + n, z, "orange_concrete" if n == 3 else "smooth_quartz")
                elif n == 5:
                    put(x, G + n, z, "sea_lantern" if x % 4 == 1 and z % 3 == 0 else "smooth_quartz")
                else:
                    clear(x, G + n, z)
            put(x, G, z, "polished_andesite")
    for x in span(18, 24):
        for z in (46, 50):
            for n in (1, 2, 3):
                put(x, G + n, z, "orange_concrete" if n == 3 else "smooth_quartz")
        if x % 3 == 0:
            put(x, G + 4, 48, "sea_lantern")
    # The gates are shut, and the trains long gone.
    for z in span(45, 51):
        put(12, G + 1, z, "light_gray_concrete" if z % 2 else "iron_bars")
        put(12, G + 2, z, "iron_bars")
        put(11, G, z, "yellow_concrete")
        put(10, G, z, "black_concrete")
    put(16, G + 3, 45, "spruce_wall_sign", sign_text(["Ligne 2", "service terminé", "prochain métro", "demain"]), facing="south")
    for x in (14, 15):
        put(x, G + 1, 51, "spruce_stairs", facing="south", half="bottom")
    # The terrace: the retaining wall, its rail, an olive tree.
    for x in range(8, 16):
        for z in span(39, 57):
            if z0 <= z <= z1 and x > 8:
                continue
            for n in range(1, 9):
                put(x, G + n, z, pick(["calcite", "smooth_sandstone", "diorite"], x, n // 2, z // 2))
            put(x, G + 8, z, "smooth_sandstone")
    for x in range(8, 16):
        for z in span(39, 57):
            if x == 8 or z in (39, 57):
                put(x, G + 9, z, "iron_bars")
    for z in (41, 55):
        olive(12, z, G + 8)
    for z in (45, 51):
        put(9, G + 9, z, "spruce_stairs", facing="east", half="bottom")
    for x, z in ((17, 43), (17, 53)):
        put(x, G + 9, z, "polished_deepslate_wall", up=True)
        put(x, G + 10, z, "ochre_froglight", axis="y")


# ---- Everything together ----


def connect():
    """Fences, walls, panes and bars join their neighbours, as when placed by
    hand."""
    sides = (("north", 0, -1), ("south", 0, 1), ("west", -1, 0), ("east", 1, 0))
    loose = ("lantern", "carpet", "_sign", "stairs", "slab", "leaves", "light", "grass", "chain", "potted", "banner", "water", "bell",
             "candle", "plate", "azalea", "daisy", "dandelion", "bluet", "allium", "lectern", "cauldron", "brewing", "stonecutter", "frames:",
             "screens:", "decorated_pot", "trapdoor", "button", "_door", "torch", "composter")

    def thin(n):
        return n.endswith("_pane") or n == "minecraft:iron_bars"

    def fence(n):
        return n.endswith("_fence")

    def wall(n):
        return n.endswith("_wall")

    def solid(n):
        if n in ("minecraft:grass_block", "minecraft:shroomlight", "minecraft:sea_lantern"):
            return True
        return not (thin(n) or fence(n) or wall(n) or any(w in n for w in loose))

    def joined(name, other):
        if not other:
            return False
        if thin(name) or wall(name):
            return thin(other) or wall(other) or solid(other)
        return fence(other) or solid(other)

    for (x, y, z), (name, props, _) in blocks.items():
        if not (thin(name) or fence(name) or wall(name)) or "stained_glass_pane" in name:
            continue
        for side, i, j in sides:
            other = blocks.get((x + i, y, z + j), ("",))[0]
            # The jets of the fountains and the paper flags touch nothing.
            join = joined(name, other) and "stained_glass_pane" not in other
            props[side] = ("low" if join else "none") if wall(name) else str(join).lower()
        if wall(name):
            props["up"] = "true"


# ---- Writing it ----


def tag(value):
    """An NBT payload and its type."""
    if isinstance(value, bool):
        return 1, struct.pack(">b", value)
    if isinstance(value, int):
        return 3, struct.pack(">i", value)
    if isinstance(value, str):
        text = value.encode()
        return 8, struct.pack(">H", len(text)) + text
    if isinstance(value, (list, tuple)):
        parts = [tag(v) for v in value]
        kind = parts[0][0] if parts else 0
        assert all(k == kind for k, _ in parts)
        return 9, struct.pack(">bi", kind, len(parts)) + b"".join(p for _, p in parts)
    out = b""
    for key, v in value.items():
        kind, payload = tag(v)
        out += struct.pack(">b", kind) + tag(key)[1] + payload
    return 10, out + b"\0"


def check(states_file):
    known = json.loads(Path(states_file).read_text())
    wrong = set()
    for name, props, _ in blocks.values():
        if not name.startswith("minecraft:"):
            continue
        if name not in known:
            wrong.add(name)
            continue
        schema = known[name]["schema"]
        for key, v in props.items():
            values = schema.get(key)
            if values is None or ("named" in values and v not in values["named"]):
                wrong.add(f"{name}[{key}={v}]")
    if wrong:
        sys.exit("unknown: " + ", ".join(sorted(wrong)))


# Blocks that keep data: the game makes it from the structure only if it is there.
KEEP = {name: f"minecraft:{name}" for name in (
    "barrel", "bell", "blast_furnace", "brewing_stand", "campfire", "chiseled_bookshelf", "decorated_pot", "furnace", "jukebox", "lectern", "smoker")}
MOD_KEEP = {"frames:tv": "frames:display", "frames:frame": "frames:display", "frames:projector": "frames:display", "screens:screen": "screens:screen"}


def data_of(name, nbt):
    short = name.removeprefix("minecraft:")
    kind = KEEP.get(short) or MOD_KEEP.get(name)
    if short.endswith("hanging_sign"):
        kind = "minecraft:hanging_sign"
    elif short.endswith("_sign"):
        kind = "minecraft:sign"
    elif short.endswith("_banner"):
        kind = "minecraft:banner"
    return {**(nbt or {}), "id": kind} if kind else nbt


def hidden_lights():
    """Unseen lights wherever someone could stand, so that no monster comes:
    one more each time the others don't reach."""
    clear_blocks = ("glass", "leaves", "fence", "bars", "lantern", "sign", "carpet", "chain", "grass", "banner", "trapdoor", "light")

    def through(at):
        return at not in blocks or any(w in blocks[at][0] for w in clear_blocks)

    lit = set()
    for x, y, z in sorted(blocks):
        at = x, y + 1, z
        if y + 2 >= HEIGHT or at in blocks or (x, y + 2, z) in blocks or at in lit or through((x, y, z)) and blocks[x, y, z][0] != "minecraft:grass_block":
            continue
        put(*at, "light", level=8)
        reached = {at}
        for _ in range(6):
            reached |= {n for i, j, k in reached
                        for n in ((i + 1, j, k), (i - 1, j, k), (i, j + 1, k), (i, j - 1, k), (i, j, k + 1), (i, j, k - 1)) if through(n)}
        lit |= reached


def main():
    rock()
    dance_floor()
    basin()
    rows()
    painted_stairs()
    town_hall()
    gardens()
    bandstand()
    market()
    notice_board()
    for x in (36, 60):
        for z in (59, 69):
            plane(x, z)
        for z in (23, 26, 39):
            cypress(x, z, 9 + int(noise(x, z) * 4))
        for z in (32, 79):
            olive(x, z)
    for x in (33, 63):
        for z in (19, 31, 43, 54, 66, 78):
            lamp(x, z)
    for z in (59, 62, 66, 69):
        terrace(29, z, "orange")
    for z in (25, 29, 36):
        terrace(29, z, "light_blue")
    for z in (24, 35, 39, 58, 70):
        terrace(67, z, pick(["red", "yellow", "cyan"], z), out=-1)
    for z in (41, 55):
        garland(38, 56, z)
    for z in (65, 73, 81):
        garland(39, 57, z)
    wallace(C, 20)
    for z in (60, 68, 76):
        bench(38, z, "west", "z")
        bench(58, z, "east", "z")
    scrub()
    hidden_lights()
    connect()
    if len(sys.argv) > 1:
        check(sys.argv[1])

    palette, index, listed = [], {}, []
    for pos, (name, props, nbt) in sorted(blocks.items(), key=lambda b: (b[0][1], b[0][0], b[0][2])):
        key = name, tuple(sorted(props.items()))
        if key not in index:
            index[key] = len(palette)
            palette.append({"Name": name, **({"Properties": dict(key[1])} if props else {})})
        nbt = data_of(name, nbt)
        listed.append({"state": index[key], "pos": list(pos), **({"nbt": nbt} if nbt else {})})
    root = {"DataVersion": DATA_VERSION, "size": [SIZE, HEIGHT, SIZE], "palette": palette, "blocks": listed, "entities": []}
    out = HUB / "data/hub/structure/place.nbt"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(gzip.compress(b"\x0a\0\0" + tag(root)[1], 9, mtime=0))
    text = "\n".join(f"{name} {x} {y} {z} {yaw}" for name, x, y, z, yaw in keepers)
    (HUB / "src/place.rs").write_text(
        "//! Written by scripts/construire-place.py: who, x y z in the structure, yaw.\n"
        f"//! `cellule` is the holding cell.\n\npub const PLACES: &str = \"\\\n{text}\n\";\n"
    )
    entities = sum("nbt" in b for b in listed)
    print(f"{len(listed)} blocks ({entities} with data), {len(palette)} states, {len(keepers)} places, {out.stat().st_size // 1024} kB")


main()
