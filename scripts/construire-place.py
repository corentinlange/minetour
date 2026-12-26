#!/usr/bin/env python3
"""Builds the hub mod's square: a floating island with a bandstand in the
middle, a shop for each mod around it, a money changer's stall, a fountain and
a gate. Writes both/hub/data/hub/structure/place.nbt, and the shopkeepers'
places in both/hub/src/place.rs.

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
SIZE, HEIGHT = 97, 40
C = 48  # the middle, on both axes
G = 13  # the ground's top block; people walk at G + 1

blocks = {}  # (x, y, z) -> (name, props, nbt)
keepers = []


def put(x, y, z, name, nbt=None, **props):
    if 0 <= x < SIZE and 0 <= y < HEIGHT and 0 <= z < SIZE:
        name = name if ":" in name else "minecraft:" + name
        blocks[x, y, z] = (name, {k: str(v).lower() for k, v in props.items()}, nbt)


def clear(x, y, z):
    blocks.pop((x, y, z), None)


def noise(*at):
    """0 to 1, always the same at the same place."""
    n = 2166136261
    for a in at:
        n = ((n ^ (a & 0xFFFF)) * 16777619) & 0xFFFFFFFF
        n ^= n >> 13
    return (n * 2654435761 & 0xFFFFFFFF) / 2**32


def pick(choices, *at):
    return choices[int(noise(*at) * len(choices))]


def sign_text(lines, color="white"):
    lines = (list(lines) + [""] * 4)[:4]
    side = {"messages": lines, "color": color, "has_glowing_text": True}
    return {"id": "minecraft:sign", "front_text": side, "back_text": side, "is_waxed": True}


# ---- The island ----


def edge(x, z):
    a = math.atan2(z - C, x - C)
    return 44.5 + 1.8 * math.sin(3 * a + 1) + 1.2 * math.sin(7 * a) + 0.8 * math.sin(13 * a + 2)


def dist(x, z):
    return math.hypot(x - C, z - C)


def paved(x, z):
    dx, dz = abs(x - C), abs(z - C)
    return (max(dx, dz) <= 21 and dist(x, z) <= 27) or (dx <= 2 and z > C)


def paving(x, z):
    r, dx, dz = dist(x, z), abs(x - C), abs(z - C)
    if z > C + 21:
        return "polished_andesite" if dx == 2 else pick(["stone_bricks", "stone_bricks", "cobblestone"], x, z)
    if 8.5 <= r < 9.5 or 18.5 <= r < 19.5:
        return "deepslate_tiles"
    if min(dx, dz) <= 1:
        return "smooth_stone" if min(dx, dz) == 0 else "polished_diorite"
    if r < 8.5:
        return "polished_andesite"
    if abs(dx - dz) == 0:
        return "polished_diorite"
    return pick(["stone_bricks", "stone_bricks", "stone_bricks", "andesite", "cobblestone", "cracked_stone_bricks"], x, z)


def island():
    for x in range(SIZE):
        for z in range(SIZE):
            r, e = dist(x, z), edge(x, z)
            lane = abs(x - C) <= 2 and z > C
            if r > e and not lane:
                continue
            deep = 2 if lane and r > e else max(1, int((1 - (r / e) ** 2) * 9 + noise(x // 2, z // 2, 5) * 3))
            for n in range(deep + 1):
                y = G - n
                if n == 0:
                    block = paving(x, z) if paved(x, z) else "grass_block"
                elif lane and r > e:
                    block = "stone_bricks"
                elif n < 3:
                    block = "dirt"
                else:
                    block = pick(["stone", "stone", "andesite", "tuff"], x, y, z)
                put(x, y, z, block)
    # A railing all round, open at the path.
    rim = [(x, z) for x in range(SIZE) for z in range(SIZE)
           if (x, G, z) in blocks and any((x + i, G, z + j) not in blocks for i, j in ((1, 0), (-1, 0), (0, 1), (0, -1)))]
    for x, z in rim:
        if abs(x - C) <= 1 and z > C:
            continue
        put(x, G + 1, z, "spruce_fence")
    for n, (x, z) in enumerate(rim):
        if n % 9 == 4 and (x, G + 1, z) in blocks:
            put(x, G + 2, z, "lantern", hanging=False)


def meadow():
    """Tall grass and flowers where nothing stands, and unseen lights so that
    no monster comes."""
    flowers = ["poppy", "dandelion", "cornflower", "oxeye_daisy", "azure_bluet", "allium", "pink_tulip"]
    for x in range(SIZE):
        for z in range(SIZE):
            if blocks.get((x, G, z), ("",))[0] != "minecraft:grass_block" or (x, G + 1, z) in blocks:
                continue
            n = noise(x, z, 9)
            if n < 0.22:
                put(x, G + 1, z, "short_grass")
            elif n < 0.29:
                put(x, G + 1, z, pick(flowers, x // 5, z // 5))
            elif x % 6 == 0 and z % 6 == 0:
                put(x, G + 1, z, "light", level=13)


def tree(x, z, wood="oak", height=5, y=G, wide=2.6):
    log, leaves = f"{wood}_log", f"{wood}_leaves"
    top = y + height
    for i in range(-4, 5):
        for j in range(-3, 4):
            for k in range(-4, 5):
                d = math.sqrt(i * i + (j * 1.25) ** 2 + k * k)
                at = (x + i, top + j, z + k)
                if d <= wide + 0.7 * noise(*at) and at not in blocks:
                    put(*at, leaves, persistent=True, distance=1)
    for n in range(1, height + 1):
        put(x, y + n, z, log, axis="y")


def lamp(x, z, height=4):
    put(x, G + 1, z, "polished_blackstone_bricks")
    for n in range(2, height + 1):
        put(x, G + n, z, "dark_oak_fence")
    put(x, G + height + 1, z, "dark_oak_planks")
    for i, j in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        put(x + i, G + height + 1, z + j, "dark_oak_slab", type="top")
        put(x + i, G + height, z + j, "lantern", hanging=True)


# ---- The middle of the square ----


def bandstand():
    y = G + 1
    for x in range(C - 9, C + 10):
        for z in range(C - 9, C + 10):
            r = dist(x, z)
            if r <= 6.4:
                put(x, y, z, "spruce_planks" if r <= 5.4 else "smooth_quartz")
                if r <= 5.4 and (x - C) % 4 == 0 and (z - C) % 4 == 0:
                    put(x, y, z, "sea_lantern")
            for up, wide in enumerate((7.2, 6.2, 5.0, 3.7, 2.3, 1.0)):
                inner = (5.9, 4.6, 3.3, 1.9, 0, 0)[up]
                if inner <= r <= wide:
                    shade = "waxed_oxidized_cut_copper" if up % 2 else "waxed_weathered_cut_copper"
                    put(x, y + 6 + up, z, shade)
    for turn, (i, j) in enumerate(((0, 1), (-1, 0), (0, -1), (1, 0))):
        facing = ("north", "east", "south", "west")[turn]
        for side in (-1, 0, 1):
            put(C + 7 * i + side * abs(j), y, C + 7 * j + side * abs(i), "quartz_stairs", facing=facing, half="bottom")
    posts = [(6, 2), (6, -2), (-6, 2), (-6, -2), (2, 6), (-2, 6), (2, -6), (-2, -6)]
    for i, j in posts:
        for n in range(1, 6):
            put(C + i, y + n, C + j, "quartz_pillar", axis="y")
    # The railing between the posts, the four stairs left open.
    for i, j in ((5, 3), (4, 4), (3, 5)):
        for a in (-1, 1):
            for b in (-1, 1):
                put(C + a * i, y, C + b * j, "smooth_quartz")
                put(C + a * i, y + 1, C + b * j, "dark_oak_fence")
    for i, j in ((4, 0), (-4, 0), (0, 4), (0, -4)):
        put(C + i, y + 7, C + j, "waxed_weathered_cut_copper")
        put(C + i, y + 6, C + j, "iron_chain", axis="y")
        put(C + i, y + 5, C + j, "lantern", hanging=True)
    put(C, y + 12, C, "gold_block")
    put(C, y + 13, C, "lightning_rod", facing="up")
    # Music stands on stage: chairs in an arc and note blocks.
    for i, j in ((-3, -2), (-1, -3), (1, -3), (3, -2)):
        put(C + i, y + 1, C + j, "dark_oak_stairs", facing="north", half="bottom")
    put(C, y + 1, C + 2, "lectern", facing="south", has_book=False)


def fountain(cz):
    y = G + 1
    for i in range(-3, 4):
        for j in range(-3, 4):
            r = math.hypot(i, j)
            if r > 3.3:
                continue
            put(C + i, G, cz + j, "prismarine_bricks")
            if r > 2.4:
                put(C + i, y, cz + j, "smooth_quartz")
            else:
                put(C + i, y - 1, cz + j, "sea_lantern" if (i + j) % 2 else "prismarine_bricks")
                put(C + i, y, cz + j, "water", level=0)
    for n in range(3):
        put(C, y + n, cz, "quartz_pillar", axis="y")
    put(C, y + 3, cz, "chiseled_quartz_block")
    for i, j, f in ((1, 0, "east"), (-1, 0, "west"), (0, 1, "south"), (0, -1, "north")):
        put(C + i, y + 2, cz + j, "smooth_quartz_stairs", facing={"east": "west", "west": "east", "south": "north", "north": "south"}[f], half="top")
    put(C, y + 4, cz, "gold_block")


def planter(cx, cz, wood):
    for i in range(-2, 3):
        for j in range(-2, 3):
            if max(abs(i), abs(j)) == 2:
                put(cx + i, G + 1, cz + j, "stone_brick_slab", type="bottom")
            else:
                put(cx + i, G + 1, cz + j, "moss_block")
                if i or j:
                    put(cx + i, G + 2, cz + j, pick(["azalea", "flowering_azalea", "pink_tulip", "oxeye_daisy", "fern"], cx + i, cz + j))
    clear(cx, G + 2, cz)
    tree(cx, cz, wood, 6, G + 1, 3.1)
    for i, j, facing in ((0, 3, "north"), (0, -3, "south"), (3, 0, "west"), (-3, 0, "east")):
        # Benches, looking away from the tree.
        for side in (-1, 0, 1):
            put(cx + i + side * (j != 0), G + 1, cz + j + side * (i != 0), "spruce_stairs", facing=facing, half="bottom")


PENNANTS = ["red", "yellow", "light_blue", "lime", "orange", "magenta"]


def garlands():
    y = G + 9
    for side in (-4, 4):
        for sign in (-1, 1):
            for n in range(7, 22):
                for x, z, axis in ((C + side, C + sign * n, "z"), (C + sign * n, C + side, "x")):
                    if sign == 1 and axis == "z" and n > 20:
                        continue
                    put(x, y, z, "iron_chain", axis=axis)
                    if n % 4 == 0:
                        put(x, y - 1, z, "lantern", hanging=True)
                    elif n % 2 == 0:
                        # A flat pennant, along the chain.
                        ends = ("north", "south") if axis == "z" else ("east", "west")
                        put(x, y - 1, z, pick(PENNANTS, x, z) + "_stained_glass_pane", **{end: True for end in ends})


def gate():
    for side in (-1, 1):
        for i in range(4, 7):
            for z in range(C + 21, C + 24):
                for n in range(1, 11):
                    post = i in (4, 6) and z in (C + 21, C + 23)
                    put(C + side * i, G + n, z, "stripped_dark_oak_log" if post else "bricks", **({"axis": "y"} if post else {}))
                put(C + side * i, G + 11, z, "waxed_oxidized_cut_copper")
        put(C + side * 5, G + 12, C + 22, "waxed_oxidized_cut_copper")
        put(C + side * 5, G + 13, C + 22, "lantern", hanging=False)
        for z, f in ((C + 20, "north"), (C + 24, "south")):
            put(C + side * 5, G + 6, z, "yellow_wall_banner", facing=f)
    for x in range(C - 3, C + 4):
        for z in range(C + 21, C + 24):
            put(x, G + 9, z, "dark_oak_planks")
            put(x, G + 10, z, "waxed_oxidized_cut_copper_slab", type="bottom")
        if abs(x - C) in (2, 3):
            put(x, G + 8, C + 22, "dark_oak_stairs", facing="west" if x < C else "east", half="top")
    for x in (C - 1, C + 1):
        put(x, G + 8, C + 22, "lantern", hanging=True)
    put(C, G + 8, C + 22, "dark_oak_hanging_sign", sign_text(["Bienvenue", "place du", "Kiosque", "♪"], "yellow"), rotation=0, attached=False)


# ---- The shops ----

TURN = {"south": "west", "west": "north", "north": "east", "east": "south", "up": "up", "down": "down"}


class Lot:
    """A shop's ground, 11 wide and 9 deep: u goes from its left to its right
    as seen from the square, d from its back (0) to its front (8)."""

    def __init__(self, side, off, front=30):
        self.side, self.off, self.front = side, off, front

    def at(self, u, d):
        x, z = u - 5 + self.off, d - self.front
        for _ in range(self.side):
            x, z = -z, x
        return C + x, C + z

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

    def keeper(self, name, u, d):
        x, z = self.at(u, d)
        yaw = {0: 0, 1: 90, 2: 180, 3: -90}[self.side]
        keepers.append((name, x, G + 1, z, yaw))


def shop(lot, s):
    wall, wood, floor = s["wall"], s["wood"], s["floor"]
    log = f"stripped_{wood}_log"
    a, b = s["awning"]
    for u in range(11):
        for d in range(9):
            lot.put(u, 0, d, floor)
            lot.put(u, 5, d, f"{wood}_planks")
            lot.put(u, 11, d, f"{wood}_planks")
            edge_u, edge_d = u in (0, 10), d in (0, 8)
            for n in range(1, 11):
                if n == 5:
                    if edge_u or edge_d:
                        lot.put(u, 5, d, log, axis="u" if edge_d else "d")
                elif edge_u and edge_d:
                    lot.put(u, n, d, log, axis="y")
                elif edge_u or edge_d:
                    lot.put(u, n, d, s["upper"] if n > 5 else wall)
                else:
                    lot.clear(u, n, d)
    # The shopfront: a wide door, a window each side, flower boxes.
    for u in (4, 5, 6):
        for n in (1, 2, 3):
            lot.clear(u, n, 8)
    for u in (1, 2, 3, 7, 8, 9):
        lot.put(u, 1, 8, f"{wood}_planks")
        for n in (2, 3):
            lot.put(u, n, 8, "glass_pane")
        lot.put(u, 1, 9, pick(["flowering_azalea_leaves", "azalea_leaves"], u, lot.side, lot.off), persistent=True, distance=1)
    for u in (3, 7):
        lot.put(u, 1, 9, "polished_blackstone_bricks")
        lot.put(u, 2, 9, "lantern", hanging=False)
    # The striped awning, and the shop's sign under it.
    for u in range(11):
        stripe = f"{a if u % 2 == 0 else b}_wool"
        lot.put(u, 5, 9, stripe)
        if u not in (4, 5, 6):
            lot.put(u, 4, 10, stripe)
        else:
            lot.put(u, 5, 10, stripe)
    lot.text(5, 4, 9, wood, s["sign"], "yellow")
    # Side windows.
    for u in (0, 10):
        for d in (3, 4, 5):
            for n in (2, 3):
                lot.put(u, n, d, "glass_pane")
        for d in (3, 5):
            for n in (7, 8):
                lot.put(u, n, d, "glass_pane")
    # The emblem on the front, a board of blocks, lit from above.
    for u in range(1, 10):
        for n in range(6, 11):
            lot.put(u, n, 8, s["board"])
    for row, line in enumerate(s["emblem"]):
        for u, c in enumerate(line):
            if c != ".":
                lot.put(2 + u, 10 - row, 8, s["paint"][c])
    for u in (0, 10):
        lot.put(u, 9, 9, "lantern", hanging=True)
        lot.put(u, 10, 9, f"{wood}_fence")
    # Upstairs isn't open: kept lit.
    for u, d in ((3, 4), (7, 4)):
        lot.put(u, 10, d, "shroomlight")
    # The counter, the shopkeeper behind it, lights.
    for u in range(2, 9):
        lot.put(u, 1, 4, s.get("counter", f"{wood}_planks"))
    lot.put(5, 1, 4, f"{wood}_slab", type="top")
    for u, d in ((2, 6), (8, 6), (2, 2), (8, 2)):
        lot.put(u, 4, d, "lantern", hanging=True)
    lot.keeper(s["keeper"], 5, 3)
    s["inside"](lot)
    s["roof"](lot, s)


FULL = {"deepslate_tile": "deepslate_tiles", "brick": "bricks", "purpur": "purpur_block", "quartz": "quartz_block", "stone_brick": "stone_bricks",
        "prismarine_brick": "prismarine_bricks", "deepslate_brick": "deepslate_bricks"}


def roof_long(lot, s):
    """The ridge along the front."""
    for step in range(6):
        for u in range(-1, 12):
            for d, facing in ((-1 + step, "front"), (9 - step, "back")):
                if step < 5:
                    lot.put(u, 11 + step, d, s["roof_block"] + "_stairs", facing=facing, half="bottom")
            if step == 5:
                lot.put(u, 16, 4, s["roof_block"] + "_slab", type="bottom")
        for u in (0, 10):
            for d in range(step, 9 - step):
                lot.put(u, 11 + step, d, s["upper"])
    for u in (3, 7):
        lot.put(u, 13, 8, FULL.get(s["roof_block"], s["roof_block"]))
    chimney(lot, 8, 2)


def roof_gable(lot, s):
    """The ridge from back to front: a pointed front on the square."""
    for step in range(6):
        for d in range(-1, 10):
            for u, facing in ((-1 + step, "right"), (11 - step, "left")):
                lot.put(u, 11 + step, d, s["roof_block"] + "_stairs", facing=facing, half="bottom")
            lot.put(5, 17, d, s["roof_block"] + "_slab", type="bottom")
        for d in (0, 8):
            for u in range(step, 11 - step):
                lot.put(u, 11 + step, d, s["upper"])
    for u in (4, 5, 6):
        lot.put(u, 12, 8, s["window"])
    lot.put(5, 13, 8, s["window"])
    chimney(lot, 2, 2)


def roof_flat(lot, s):
    """A terrace with a parapet, and the shop's thing on top."""
    for u in range(-1, 12):
        for d in range(-1, 10):
            if u in (-1, 11) or d in (-1, 9):
                lot.put(u, 11, d, s["roof_block"] + "_slab", type="top")
                lot.put(u, 12, d, FULL.get(s["roof_block"], s["roof_block"]) if (u + d) % 2 else s["roof_block"] + "_slab")
    for u, d in ((0, 0), (10, 0)):
        lot.put(u, 12, d, "lantern", hanging=False)
    s["top"](lot)


def chimney(lot, u, d):
    for n in range(12, 18):
        lot.put(u, n, d, "bricks")
    lot.put(u, 18, d, "campfire", lit=True, signal_fire=False)


def shelves(lot, *things):
    for u, thing in zip(range(1, 10), things):
        for n, name in enumerate(thing if isinstance(thing, tuple) else (thing, thing, thing)):
            if name:
                props = {"facing": "front"} if name in ("barrel", "chiseled_bookshelf", "furnace", "smoker", "loom", "decorated_pot") else {}
                lot.put(u, 1 + n, 1, name, **props)


def pots(lot, *names):
    for u, name in zip((1, 9), names):
        lot.put(u, 1, 7, name)


def in_music(lot):
    shelves(lot, "note_block", ("jukebox", "bookshelf", "note_block"), "bookshelf", ("barrel", "barrel", "gold_block"),
            ("barrel", "note_block", "bell"), ("barrel", "barrel", "gold_block"), "bookshelf", ("jukebox", "bookshelf", "note_block"), "note_block")
    lot.put(5, 3, 1, "bell", attachment="single_wall", facing="back")
    for u in (4, 5, 6):
        for d in (5, 6, 7):
            lot.put(u, 1, d, "red_carpet")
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
            None, ("cauldron", None, None), ("barrel", "barrel", "barrel"), ("anvil", None, None), ("iron_block", "blast_furnace", None))
    lot.put(5, 2, 1, "black_concrete")
    for u in (1, 9):
        # Piles of tyres.
        for n in (1, 2):
            lot.put(u, n, 6, "black_concrete")
        lot.put(u, 3, 6, "black_carpet")
    for u in range(4, 7):
        for d in (5, 6, 7):
            lot.put(u, 0, d, "yellow_concrete" if (u + d) % 2 else "black_concrete")


def in_cinema(lot):
    for u in range(1, 10):
        for n in (1, 2, 3, 4):
            lot.put(u, n, 1, "white_concrete" if 2 <= u <= 8 and n > 1 else "black_concrete")
    lot.put(3, 2, 2, "frames:tv", facing="front", mount="stand")
    lot.put(3, 1, 2, "black_concrete")
    lot.put(7, 2, 2, "screens:screen")
    lot.put(7, 1, 2, "black_concrete")
    for u in (1, 2, 8, 9):
        for d in (6, 7):
            lot.put(u, 1, d, "crimson_stairs", facing="front", half="bottom")
    for u in (4, 5, 6):
        for d in (5, 6, 7):
            lot.put(u, 1, d, "red_carpet")


def in_dice(lot):
    shelves(lot, "bookshelf", ("barrel", "barrel", "white_concrete"), ("chiseled_bookshelf",) * 3, ("bookshelf", "bookshelf", "red_concrete"),
            "bookshelf", ("bookshelf", "bookshelf", "white_concrete"), ("chiseled_bookshelf",) * 3, ("barrel", "barrel", "red_concrete"), "bookshelf")
    for u in range(2, 9):
        lot.put(u, 1, 4, "green_wool")
    lot.put(5, 1, 4, "green_wool")
    for u in (2, 8):
        lot.put(u, 1, 6, "dark_oak_fence")
        lot.put(u, 2, 6, "green_carpet")
    pots(lot, "potted_dead_bush", "potted_dead_bush")


def in_bar(lot):
    shelves(lot, ("barrel",) * 3, ("brewing_stand", None, "barrel"), ("barrel",) * 3, ("cauldron", None, "decorated_pot"), ("barrel", None, "decorated_pot"),
            ("cauldron", None, "decorated_pot"), ("barrel",) * 3, ("brewing_stand", None, "barrel"), ("barrel",) * 3)
    for u, d in ((2, 6), (8, 6)):
        lot.put(u, 1, d, "spruce_fence")
        lot.put(u, 2, d, "spruce_pressure_plate")
        lot.put(u, 1, d + 1, "spruce_stairs", facing="front", half="bottom")
    lot.put(3, 2, 4, "candle", candles=3, lit=True)
    lot.put(8, 2, 4, "candle", candles=2, lit=True)


def in_police(lot):
    shelves(lot, "iron_bars", "iron_bars", ("chiseled_bookshelf",) * 3, ("bookshelf", "bookshelf", "blue_concrete"), ("bookshelf", "bookshelf", "white_concrete"),
            ("bookshelf", "bookshelf", "red_concrete"), ("chiseled_bookshelf",) * 3, "iron_bars", "iron_bars")
    lot.put(3, 2, 4, "bell", attachment="floor", facing="front")
    for u in (1, 9):
        lot.put(u, 1, 7, "spruce_stairs", facing="back", half="bottom")


def in_dance(lot):
    colours = ["magenta", "light_blue", "yellow", "lime", "orange", "purple"]
    for u in range(1, 10):
        for d in range(1, 8):
            lot.put(u, 0, d, "sea_lantern" if (u + d) % 4 == 0 else colours[(u + 2 * d) % 6] + "_concrete")
    for u in range(2, 9):
        lot.clear(u, 1, 4)
    shelves(lot, ("note_block", "jukebox", "note_block"), None, "light_blue_stained_glass", "light_blue_stained_glass",
            "light_blue_stained_glass", "light_blue_stained_glass", "light_blue_stained_glass", None, ("note_block", "jukebox", "note_block"))
    lot.put(5, 4, 5, "glowstone")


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
    for u, d in ((2, 6), (8, 6)):
        lot.put(u, 1, d, "stripped_oak_log", axis="d")


def top_phone(lot):
    # A phone mast.
    for n in range(12, 19):
        lot.put(5, n, 4, "iron_bars")
    for u in (4, 6):
        lot.put(u, 17, 4, "white_concrete")
        lot.put(u, 16, 4, "white_concrete")
    lot.put(5, 19, 4, "redstone_block")
    lot.put(5, 20, 4, "lightning_rod", facing="up")


def top_garage(lot):
    # A big wheel, standing.
    for u in range(2, 9):
        for n in range(12, 19):
            r = math.hypot(u - 5, n - 15)
            if r <= 3.4:
                lot.put(u, n, 4, "black_concrete" if r > 2.2 else "light_gray_concrete" if r > 0.8 else "iron_block")


def top_police(lot):
    for u, colour in ((3, "blue"), (4, "blue"), (6, "red"), (7, "red")):
        lot.put(u, 12, 7, "sea_lantern")
        lot.put(u, 13, 7, f"{colour}_stained_glass")
    lot.put(5, 12, 7, "white_concrete")
    lot.put(5, 13, 7, "bell", attachment="floor", facing="front")
    for n in range(12, 18):
        lot.put(5, n, 2, "dark_oak_fence")
    for n in (16, 17):
        for u, colour in ((6, "blue"), (7, "white"), (8, "red")):
            lot.put(u, n, 2, f"{colour}_wool")


def top_dance(lot):
    # A mirror ball.
    for u in range(2, 9):
        for d in range(1, 8):
            for n in range(12, 19):
                r = math.sqrt((u - 5) ** 2 + (d - 4) ** 2 + (n - 15) ** 2)
                if 2.0 < r <= 3.2:
                    lot.put(u, n, d, pick(["light_blue_stained_glass", "white_stained_glass", "sea_lantern", "magenta_stained_glass"], u, n, d))


def top_voice(lot):
    # A radio dish.
    for n in (12, 13):
        lot.put(5, n, 4, "iron_block")
    for u in range(2, 9):
        for n in range(13, 20):
            r = math.hypot(u - 5, n - 16)
            if r <= 3.3:
                lot.put(u, n, 5 if r > 2.2 else 4, "white_concrete" if r > 1 else "light_gray_concrete")
    lot.put(5, 16, 5, "end_rod", facing="front")
    lot.put(5, 16, 6, "redstone_block")


GOLD = {"g": "gold_block", "y": "yellow_concrete", "w": "white_concrete", "k": "black_concrete", "r": "red_concrete", "b": "light_blue_concrete",
        "s": "light_gray_concrete", "o": "orange_concrete", "n": "brown_concrete", "e": "green_concrete", "m": "magenta_concrete", "l": "sea_lantern", "d": "blue_concrete"}

SHOPS = [
    # Behind the bandstand, then along the three other sides.
    (0, -14, {"keeper": "cinema", "sign": ["Ciné", "Lumen", "télés, cadres", "écrans"], "wall": "red_nether_bricks", "upper": "polished_blackstone_bricks", "wood": "dark_oak",
              "floor": "black_terracotta", "awning": ("red", "white"), "board": "black_concrete", "roof": roof_long, "roof_block": "blackstone", "window": "red_stained_glass", "inside": in_cinema,
              "paint": GOLD, "emblem": ["w.w.w.w", "lllllll", "llkllll", "llkklll", "w.w.w.w"]}),
    (0, 0, {"keeper": "luthier", "sign": ["Au Bon", "Pavillon", "instruments", "♪ ♫"], "wall": "bricks", "upper": "white_terracotta", "wood": "spruce",
            "floor": "spruce_planks", "awning": ("red", "yellow"), "board": "red_terracotta", "roof": roof_gable, "roof_block": "deepslate_tile", "window": "yellow_stained_glass", "inside": in_music,
            "paint": GOLD, "emblem": ["......g", ".....gg", "ggggggg", ".g.g.gg", ".ggg..g"]}),
    (0, 14, {"keeper": "danse", "sign": ["Le Bal", "Perdu", "école de", "danse"], "wall": "purple_terracotta", "upper": "pink_terracotta", "wood": "cherry",
             "floor": "white_concrete", "awning": ("magenta", "white"), "board": "purple_concrete", "roof": roof_flat, "roof_block": "purpur", "window": "magenta_stained_glass", "inside": in_dance, "top": top_dance,
             "paint": GOLD, "emblem": ["..wwwww", "..w...w", "..w...w", "www.www", "www.www"]}),
    (1, -14, {"keeper": "telephone", "sign": ["Le", "Combiné", "téléphones", "réparations"], "wall": "white_concrete", "upper": "smooth_quartz", "wood": "birch",
              "floor": "smooth_quartz", "awning": ("light_blue", "white"), "board": "light_blue_concrete", "roof": roof_flat, "roof_block": "quartz", "window": "light_blue_stained_glass", "inside": in_phone, "top": top_phone,
              "paint": GOLD, "emblem": ["..kkk..", "..klk..", "..klk..", "..klk..", "..kwk.."]}),
    (1, 0, {"keeper": "garagiste", "sign": ["Garage", "Piston", "voitures", "et minibus"], "wall": "light_gray_concrete", "upper": "light_gray_concrete", "wood": "dark_oak",
            "floor": "smooth_stone", "awning": ("yellow", "black"), "board": "gray_concrete", "roof": roof_flat, "roof_block": "polished_deepslate", "window": "gray_stained_glass", "inside": in_garage, "top": top_garage,
            "paint": GOLD, "emblem": [".......", "..rrr..", ".rbrbr.", "rrrrrry", ".k...k."]}),
    (1, 14, {"keeper": "crieur", "sign": ["Radio", "Kiosque", "chat vocal", "à l'antenne"], "wall": "cyan_terracotta", "upper": "light_gray_terracotta", "wood": "oak",
             "floor": "gray_wool", "awning": ("cyan", "white"), "board": "cyan_concrete", "roof": roof_flat, "roof_block": "prismarine_brick", "window": "cyan_stained_glass", "inside": in_voice, "top": top_voice,
             "paint": GOLD, "emblem": ["..sss..", "..sks..", "w.sss.w", ".w.w.w.", "..www.."]}),
    (2, -14, {"keeper": "bucheron", "sign": ["La", "Scierie", "haches et", "pousses"], "wall": "spruce_planks", "upper": "stripped_spruce_wood", "wood": "spruce",
              "floor": "coarse_dirt", "awning": ("green", "brown"), "board": "stripped_oak_wood", "roof": roof_gable, "roof_block": "mossy_cobblestone", "window": "green_stained_glass", "inside": in_wood,
              "paint": GOLD, "emblem": ["...e...", "..eee..", ".eeeee.", "eeeeeee", "...n..."]}),
    (2, 14, {"keeper": "gendarme", "sign": ["Gendarmerie", "de la place", "composez", "le 17"], "wall": "smooth_sandstone", "upper": "sandstone", "wood": "dark_oak",
             "floor": "polished_andesite", "awning": ("blue", "white"), "board": "blue_concrete", "roof": roof_flat, "roof_block": "stone_brick", "window": "blue_stained_glass", "inside": in_police, "top": top_police,
             "paint": GOLD, "emblem": ["...g...", "..ggg..", "ggggggg", "..ggg..", ".gg.gg."]}),
    (3, -14, {"keeper": "guide", "sign": ["Office du", "Tourisme", "cartes et", "villages"], "wall": "calcite", "upper": "white_terracotta", "wood": "oak",
              "floor": "oak_planks", "awning": ("lime", "white"), "board": "lime_terracotta", "roof": roof_long, "roof_block": "brick", "window": "lime_stained_glass", "inside": in_tourism,
              "paint": GOLD, "emblem": ["...r...", "..rrr..", ".rrrrr.", ".wwnww.", ".wwnww."]}),
    (3, 0, {"keeper": "barman", "sign": ["Chez", "Marcel", "bières", "fraîches"], "wall": "mud_bricks", "upper": "yellow_terracotta", "wood": "spruce",
            "floor": "dark_oak_planks", "awning": ("orange", "white"), "board": "brown_terracotta", "roof": roof_gable, "roof_block": "deepslate_tile", "window": "orange_stained_glass", "inside": in_bar,
            "paint": GOLD, "emblem": [".wwwww.", ".yyyyww", ".yyyy.w", ".yyyyww", ".yyyy.."]}),
    (3, 14, {"keeper": "croupier", "sign": ["Le Cornet", "à Dés", "faites", "vos jeux"], "wall": "green_terracotta", "upper": "terracotta", "wood": "dark_oak",
             "floor": "dark_oak_planks", "awning": ("green", "red"), "board": "green_concrete", "roof": roof_long, "roof_block": "deepslate_brick", "window": "red_stained_glass", "inside": in_dice,
             "paint": GOLD, "emblem": ["wwwww..", "wkwkw..", "wwkww..", "wkwkw..", "wwwww.."]}),
]


def stall():
    """The money changer's cart, on the left when coming in."""
    lot = Lot(3, -17, 12)
    for u in range(3, 8):
        for d in (0, 1, 2, 3):
            stripe = "yellow_wool" if u % 2 else "white_wool"
            if d in (0, 3):
                lot.put(u, 4, d, stripe)
            else:
                lot.put(u, 5, d, stripe)
    for u in (3, 7):
        for d in (0, 3):
            for n in (1, 2, 3):
                lot.put(u, n, d, "oak_fence")
    for u in (4, 6):
        lot.put(u, 1, 3, "barrel", facing="up")
    lot.put(5, 1, 3, "oak_slab", type="top")
    lot.put(4, 2, 3, "raw_gold_block")
    lot.put(4, 1, 0, "barrel", facing="front")
    lot.put(6, 1, 0, "barrel", facing="front")
    lot.put(6, 2, 0, "emerald_block")
    lot.text(5, 4, 1, "oak", ["Le", "Changeur", "émeraudes", "→ capsules"], "yellow")
    lot.keeper("changeur", 5, 2)


def notice_board():
    """On the right when coming in: who is where."""
    x = C + 10
    for z in range(C + 14, C + 21):
        put(x, G + 1, z, "stone_bricks")
        for n in (2, 3):
            put(x, G + n, z, "spruce_planks")
        put(x, G + 4, z, "spruce_slab", type="bottom")
    for z in (C + 14, C + 20):
        put(x, G + 2, z, "spruce_log", axis="y")
        put(x, G + 3, z, "spruce_log", axis="y")
        put(x, G + 5, z, "lantern", hanging=False)
        put(x, G + 4, z, "spruce_planks")
    texts = [
        (3, 15, ["Au nord", "Ciné Lumen", "Au Bon Pavillon", "Le Bal Perdu"]),
        (3, 17, ["À l'est", "Le Combiné", "Garage Piston", "Radio Kiosque"]),
        (3, 19, ["Au sud", "La Scierie", "Gendarmerie", ""]),
        (2, 15, ["À l'ouest", "Le Cornet à Dés", "Chez Marcel", "Tourisme"]),
        (2, 17, ["Ici, on paie", "en capsules", "de bière :", "jouez, buvez !"]),
        (2, 19, ["Le Changeur", "prend l'or et", "les émeraudes", "juste en face"]),
    ]
    for n, dz, lines in texts:
        put(x - 1, G + n, C + dz, "spruce_wall_sign", sign_text(lines), facing="west")


def connect():
    """Fences, panes and bars join their neighbours, as when placed by hand."""
    sides = (("north", 0, -1), ("south", 0, 1), ("west", -1, 0), ("east", 1, 0))
    thin = lambda n: n.endswith("_pane") or n == "minecraft:iron_bars"
    fence = lambda n: n.endswith("_fence")
    loose = ("lantern", "carpet", "_sign", "stairs", "slab", "leaves", "light", "grass", "chain", "potted", "banner", "water", "bell",
             "candle", "plate", "rod", "azalea", "tulip", "daisy", "poppy", "fern", "dandelion", "cornflower", "bluet", "allium",
             "campfire", "lectern", "cauldron", "brewing", "anvil", "stonecutter", "frames:", "screens:", "decorated_pot")
    solid = lambda n: not (thin(n) or fence(n) or any(w in n for w in loose)) or n in ("minecraft:grass_block", "minecraft:shroomlight", "minecraft:sea_lantern")
    for (x, y, z), (name, props, _) in blocks.items():
        kind = thin if thin(name) else fence if fence(name) else None
        if kind and "stained_glass_pane" not in name:
            for side, i, j in sides:
                other = blocks.get((x + i, y, z + j), ("",))[0]
                props[side] = "true" if other and (kind(other) or solid(other)) else "false"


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


def main():
    island()
    for side, off, s in SHOPS:
        shop(Lot(side, off), s)
    bandstand()
    fountain(C + 14)
    garlands()
    gate()
    stall()
    notice_board()
    for x, z, wood in ((-15, -15, "cherry"), (15, -15, "oak"), (-15, 15, "oak"), (15, 15, "cherry")):
        planter(C + x, C + z, wood)
    for x, z in ((-20, -7), (-20, 7), (20, -7), (20, 7), (-7, -20), (7, -20), (-10, -10), (10, -10), (-10, 10), (10, 10)):
        lamp(C + x, C + z)
    for x, z, wood, height in ((-27, -27, "oak", 7), (27, -27, "cherry", 7), (-27, 27, "cherry", 7), (27, 27, "oak", 7), (-22, 34, "birch", 6),
                               (-9, 34, "oak", 6), (9, 35, "birch", 6), (23, 34, "spruce", 7), (-36, 0, "spruce", 7), (37, -8, "birch", 6),
                               (37, 9, "oak", 6), (-37, -13, "birch", 6), (-36, 13, "oak", 6), (-9, -36, "birch", 6), (8, -37, "spruce", 7),
                               (-22, -35, "cherry", 6), (22, -35, "oak", 6)):
        tree(C + x, C + z, wood, height, wide=3.2)
    meadow()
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
    lines = ["# Written by scripts/construire-place.py: who, x y z in the structure, yaw."]
    lines += [f"{name} {x} {y} {z} {yaw}" for name, x, y, z, yaw in keepers]
    head, *places = lines
    text = "\n".join(places)
    (HUB / "src/place.rs").write_text(
        f"//! {head.lstrip('# ')}\n\npub const PLACES: &str = \"\\\n{text}\n\";\n"
    )
    print(f"{len(listed)} blocks, {len(palette)} states, {len(keepers)} shopkeepers, {out.stat().st_size // 1024} kB")


main()
