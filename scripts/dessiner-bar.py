#!/usr/bin/env python3
"""Makes what the bar mod (both/bar) is made of: the drinks, the packs of
Kro, the schmegs and their packet, the bag of caps. Textures, models, block
states, items, loot tables, recipes and names, all from here:

    python3 scripts/dessiner-bar.py

Written by hand, without libraries. Run it again after changing the drawing.
The packs' sizes and the schmegs' drags are also in the mod's code
(`packs.rs`, `smoke.rs`): a test there reads the files made here.
"""
from pathlib import Path

from blocs import FACINGS, Mod, Picture, cuboid, rgb, shade, shapes, width_of

ROOT = Path(__file__).resolve().parent.parent
MOD = Mod(ROOT, "bar")

NAVY, CREAM, ORANGE = rgb(0x24386B), rgb(0xF3E9D0), rgb(0xE8842A)
BROWN, CAP, DARK = rgb(0x6B3D18), rgb(0xE0B23C), rgb(0x16141A)
CARD, INK, WHITE = rgb(0xB98E5C), rgb(0x26282C), rgb(0xFFFFFF)
PACKS = {
    # Size: name, name in English, stack, shape.
    6: ("Pack de 6 Kro", "6-Pack of Kro", 16, (2, 0, 4, 14, 16, 12)),
    12: ("Pack de 12 Kro", "12-Pack of Kro", 16, (1, 0, 3, 15, 16, 13)),
    24: ("Pack de 24 Kro", "24-Pack of Kro", 16, (0, 0, 1, 16, 16, 15)),
    48: ("Caisse de 48 Kro", "Crate of 48 Kro", 8, (0, 0, 0, 16, 16, 16)),
    144: ("Palette de 144 Kro", "Pallet of 144 Kro", 4, (0, 0, 0, 16, 16, 16)),
}
# The caps seen from above in an open box: columns, rows, a cap's size and
# the step from one to the next.
CAPS = {12: (4, 3, 2, 3.5), 24: (6, 4, 2, 2.6), 48: (8, 6, 1, 2)}
DRAGS = 8

names = {
    "itemGroup.bar.bar": ("Bar", "Bar"),
    "item.bar.glass": ("Verre à pinte", "Pint Glass"),
    "item.bar.pint": ("Pinte de bière", "Pint of Beer"),
    "item.bar.kombucha": ("Pinte de kombucha", "Pint of Kombucha"),
    "item.bar.schmeg": ("Schmeg", "Schmeg"),
    "item.bar.schmeg_pack": ("Paquet de schmegs", "Packet of Schmegs"),
    "item.bar.cap_bag": ("Sac de capsules", "Bag of Caps"),
}


def plain(colour, grain=0.05):
    return Picture(colour).grain(grain)


# ---- The packs ----


def box_side(size):
    """A box's side: KRO on a cream band, a hop cone, the count below."""
    p = Picture(NAVY)
    p.box(0, 3, 16, 10, CREAM)
    p.box(0, 2, 16, 3, ORANGE)
    p.write("KRO", 3, 4, NAVY)
    p.box(7, 0, 9, 1, shade(ORANGE, 1.1))
    p.box(6, 1, 10, 2, ORANGE)
    p.write(str(size), 15 - width_of(str(size)), 11, CREAM)
    p.box(1, 12, 6, 14, ORANGE)
    return p.grain(0.03)


def lid():
    p = Picture(NAVY)
    p.box(0, 7, 16, 9, shade(CARD, 1.15))
    p.frame(0, 0, 16, 16, shade(NAVY, 0.8))
    p.write("KRO", 3, 1, CREAM)
    p.write("KRO", 3, 10, CREAM)
    return p.grain(0.03)


def caps(size, left):
    """An open box from above, `left` caps in it, those of the front (at
    the top of the picture) taken first."""
    p = Picture(DARK)
    cols, rows, dot, step = CAPS[size]
    start = [(16 - (n - 1) * step - dot) / 2 for n in (cols, rows)]
    for n in range(size):
        x, y = round(start[0] + n % cols * step), round(start[1] + (rows - 1 - n // cols) * step)
        colour = CAP if n < left else rgb(0x2C2832)
        p.box(x, y, x + dot, y + dot, colour)
        if n < left and dot == 2:
            p.put(x, y, shade(CAP, 1.2))
            p.put(x + 1, y + 1, shade(CAP, 0.75))
    return p


def crate_side():
    """A plastic crate: slots, a handle, the band."""
    p = Picture(ORANGE)
    p.frame(0, 0, 16, 16, shade(ORANGE, 0.8))
    p.box(5, 2, 11, 4, DARK)
    p.box(1, 6, 15, 12, NAVY)
    p.write("KRO", 3, 7, CREAM)
    for x in range(2, 15, 3):
        p.box(x, 13, x + 1, 15, shade(ORANGE, 0.55))
    return p.grain(0.03)


def planks():
    p = Picture(rgb(0xB08B58))
    for y in range(0, 16, 4):
        p.box(0, y, 16, y + 1, rgb(0x6E5230))
    return p.grain(0.08)


def label():
    p = Picture(BROWN)
    p.box(0, 6, 16, 12, CREAM)
    p.box(0, 8, 16, 10, ORANGE)
    return p.grain(0.04)


def closed(size):
    x0, y0, z0, x1, y1, z1 = PACKS[size][3]
    side = "crate" if size == 48 else "side"
    return [cuboid((x0, y0, z0), (x1, y1, z1), {"side": (side, [0, 0, 16, 16]), "up": ("lid", [16, 16, 0, 0]), "down": "card"})]


def opened(size):
    """The same box without its lid, the caps a little below the rim."""
    x0, y0, z0, x1, y1, z1 = PACKS[size][3]
    side = ("crate" if size == 48 else "side", [0, 0, 16, 16])
    inner = "crate" if size == 48 else "card"
    walls = [((x0, z0), (x1, z0 + 1)), ((x0, z1 - 1), (x1, z1)), ((x0, z0 + 1), (x0 + 1, z1 - 1)), ((x1 - 1, z0 + 1), (x1, z1 - 1))]
    out = []
    for n, ((ax, az), (bx, bz)) in enumerate(walls):
        outer = ("north", "south", "west", "east")[n]
        faces = {outer: side, "*": (inner, [0, 0, 16, 1]), "up": (inner, [0, 0, 16, 1]), "down": "card"}
        back = {"north": "south", "south": "north", "west": "east", "east": "west"}[outer]
        faces[back] = (inner, [0, 0, 16, 2])
        out.append(cuboid((ax, y0, az), (bx, y1, bz), faces))
    out.append(cuboid((x0 + 1, 0, z0 + 1), (x1 - 1, 14.4, z1 - 1), {"up": ("caps", [0, 0, 16, 16]), "down": "card"}))
    return out


def six_pack(left):
    """A carrier with its handle, and its bottles."""
    side = ("side", [0, 3, 16, 12])
    out = [
        cuboid((2, 0, 4), (14, 7, 12), {"north": side, "south": side, "west": ("side", [0, 3, 4, 12]),
                                       "east": ("side", [0, 3, 4, 12]), "up": ("inside", [2, 4, 14, 12]), "down": "card"}),
        cuboid((2, 7, 7.6), (14, 13, 8.4), {"*": ("card", [2, 2, 14, 8])}),
        cuboid((2, 13, 7.6), (5, 16, 8.4), {"*": ("card", [2, 0, 5, 3])}),
        cuboid((11, 13, 7.6), (14, 16, 8.4), {"*": ("card", [2, 0, 5, 3])}),
        cuboid((5, 15, 7.6), (11, 16, 8.4), {"*": ("card", [5, 0, 11, 1])}),
    ]
    for n in range(left):
        x, z = 4 + n % 3 * 4, 5.8 + n // 3 * 4.4
        out += [
            cuboid((x - 1.4, 7, z - 1.2), (x + 1.4, 10, z + 1.2), {"side": ("label", [2, 5, 5, 8]), "up": "bottle"}),
            cuboid((x - 0.6, 10, z - 0.6), (x + 0.6, 13, z + 0.6), {"side": ("bottle", [0, 0, 2, 3])}),
            cuboid((x - 0.8, 13, z - 0.8), (x + 0.8, 13.8, z + 0.8), {"*": ("cap", [0, 0, 2, 2])}),
        ]
    return out


def pallet(left):
    """Twelve boxes of twelve on a pallet, the one being emptied open."""
    out = [cuboid((0, 1, 0), (16, 2, 16), "planks")]
    out += [cuboid((x, 0, 0), (x + 3, 1, 16), "planks") for x in (0, 6.5, 13)]
    boxes = -(-left // 12)
    for n in range(boxes):
        layer, place = divmod(n, 4)
        x, z = place % 2 * 8, place // 2 * 8
        y = 2 + layer * 14 / 3
        half_empty = n == boxes - 1 and left % 12
        out.append(cuboid((x + 0.1, y, z + 0.1), (x + 7.9, y + 14 / 3, z + 7.9), {
            "side": ("side", [0, 0, 16, 16]), "down": "card",
            "up": ("caps" if half_empty else "lid", [16, 16, 0, 0]),
        }))
    return out


def pack_models(size):
    """The model of each count, by name: many counts of a pallet look the
    same."""
    name = f"pack_{size}"
    textures = {"side": f"block/box_{size}", "lid": "block/lid", "card": "block/card"}
    models = {}
    if size == 6:
        textures |= {"side": "block/box_6", "inside": "block/inside", "bottle": "block/bottle", "label": "block/label", "cap": "block/cap"}
        for left in range(1, 7):
            models[left] = f"block/{name}_{left}"
            MOD.model(models[left], textures, six_pack(left), "card")
    elif size == 144:
        textures = {"side": "block/box_12", "lid": "block/lid", "card": "block/card", "planks": "block/planks", "caps": "block/caps_12_6"}
        for left in range(1, 145):
            boxes = -(-left // 12)
            models[left] = f"block/{name}_{boxes}" + ("_open" if left % 12 else "")
            MOD.model(models[left], textures, pallet(left), "card")
    else:
        if size == 48:
            textures["crate"] = "block/crate"
            del textures["side"]
        models[size] = f"block/{name}"
        MOD.model(models[size], textures, closed(size), "card")
        MOD.model(f"block/{name}_open", {k: v for k, v in textures.items() if k != "lid"} | {"caps": f"block/caps_{size}_1"}, opened(size), "card")
        for left in range(1, size):
            MOD.texture(f"block/caps_{size}_{left}", caps(size, left))
            models[left] = f"block/{name}_{left}"
            MOD.json(MOD.assets / "models/block" / f"{name}_{left}.json",
                     {"parent": f"bar:block/{name}_open", "textures": {"caps": f"bar:block/caps_{size}_{left}"}})
    return models


def pack(size):
    name = f"pack_{size}"
    fr, en, stack, shape = PACKS[size]
    names[f"block.bar.{name}"] = (fr, en)
    counts = [str(n) for n in range(1, size + 1)]
    MOD.json(MOD.data / "horizon/block" / f"{name}.json", {
        "template": "minecraft:stone",
        "properties": {"hardness": 0.4, "explosion_resistance": 0.4, "sounds": "minecraft:bamboo_planks",
                       "requires_tool": False, "push_reaction": "IMMOVEABLE", "occludes": False},
        "state_properties": {"left": {"type": "enum", "values": counts},
                             "facing": {"type": "enum", "values": list(FACINGS)}},
        "default_state": {"left": str(size), "facing": "north"},
        "shapes": shapes([shape]),
        "item": True,
        "components": {"minecraft:max_stack_size": stack},
    })
    models = pack_models(size)
    MOD.json(MOD.assets / "blockstates" / f"{name}.json", {"variants": {
        f"facing={f},left={left}": {"model": f"bar:{model}", **({"y": y} if y else {})}
        for left, model in sorted(models.items()) for f, y in FACINGS.items()
    }})
    # Counts that look the same share a case.
    cases = {}
    for left, model in models.items():
        if left != size:
            cases.setdefault(model, []).append(str(left))
    MOD.json(MOD.assets / "items" / f"{name}.json", {"model": {
        "type": "minecraft:select",
        "property": "minecraft:block_state",
        "block_state_property": "left",
        "cases": [{"when": when, "model": {"type": "minecraft:model", "model": f"bar:{model}"}}
                  for model, when in cases.items()],
        "fallback": {"type": "minecraft:model", "model": f"bar:{models[size]}"},
    }})
    # What is left goes with the item, but on a full one, so that they stack.
    MOD.json(MOD.data / "loot_table/blocks" / f"{name}.json", {
        "type": "minecraft:block",
        "pools": [{
            "entries": [{
                "type": "minecraft:item",
                "name": f"bar:{name}",
                "modifier": [{
                    "type": "minecraft:copy_state",
                    "block": f"bar:{name}",
                    "properties": ["left"],
                    "condition": {"type": "minecraft:inverted", "term": {
                        "type": "minecraft:match_block", "blocks": f"bar:{name}", "state": {"left": str(size)}}},
                }],
            }],
            "rolls": 1,
        }],
        "random_sequence": f"bar:blocks/{name}",
    })


def packs():
    for name, picture in {
        "lid": lid(), "card": plain(CARD, 0.07), "crate": crate_side(), "planks": planks(), "label": label(),
        "bottle": plain(BROWN, 0.1), "cap": plain(CAP, 0.12), "inside": plain(DARK, 0.1),
    }.items():
        MOD.texture(f"block/{name}", picture)
    for size in (6, 12, 24):
        MOD.texture(f"block/box_{size}", box_side(size))
    for size in PACKS:
        pack(size)


# ---- The drinks ----

# A pint in the hand, upright, and drawn a little from above in the slots.
GLASS_DISPLAY = {
    "gui": {"rotation": [25, 35, 0], "translation": [0, 0.6, 0], "scale": [1.15, 1.15, 1.15]},
    "ground": {"translation": [0, 3, 0], "scale": [0.5, 0.5, 0.5]},
    "fixed": {"rotation": [0, 180, 0], "scale": [1, 1, 1]},
    "thirdperson_righthand": {"rotation": [75, 0, 0], "translation": [0, 1.5, -1], "scale": [0.6, 0.6, 0.6]},
    "firstperson_righthand": {"rotation": [0, 20, 0], "translation": [0.5, 2, 0], "scale": [0.75, 0.75, 0.75]},
}


def drink(light, deep):
    """What shows through the glass: bubbles, a shine down one side."""
    p = Picture(deep)
    for y in range(16):
        for x in range(16):
            if (x * 7 + y * 11) % 13 == 0:
                p.put(x, y, shade(light, 1.15))
            elif (x + y * 3) % 5 == 0:
                p.put(x, y, light)
    p.box(2, 0, 4, 16, shade(light, 1.2))
    return p


def glass_side():
    p = Picture()
    p.frame(0, 0, 16, 16, rgb(0xC9DDE4))
    p.box(2, 2, 4, 14, rgb(0xEAF6FA))
    p.box(0, 13, 16, 16, rgb(0xAFC8D2))
    return p


def pint(name, textures, top, extra=()):
    MOD.model(f"item/{name}", textures, [
        cuboid((5, 0, 5), (11, 1, 11), "glass"),
        cuboid((5, 1, 5), (11, 10, 11), {"side": ("drink", [0, 0, 11, 16])}),
        cuboid((4.7, 10, 4.7), (11.3, 12.4, 11.3), {"*": ("top", top)}),
        *extra,
    ], display=GLASS_DISPLAY)


def drinks():
    MOD.texture("item/beer", drink(rgb(0xF2B63A), rgb(0xD98E1F)))
    MOD.texture("item/foam", plain(rgb(0xFBF6E6), 0.05))
    MOD.texture("item/kombucha", drink(rgb(0xF08A62), rgb(0xD9603F)))
    MOD.texture("item/glass", plain(rgb(0xBFD5DE), 0.04))
    MOD.texture("item/glass_side", glass_side())
    lemon = Picture(rgb(0xF6E27A))
    lemon.frame(0, 0, 16, 16, rgb(0xE3C22E))
    for i in range(16):
        lemon.put(i, i, WHITE)
        lemon.put(i, 15 - i, WHITE)
    MOD.texture("item/lemon", lemon)
    MOD.texture("item/mint", plain(rgb(0x4E9A4A), 0.15))

    pint("pint", {"drink": "item/beer", "top": "item/foam", "glass": "item/glass"}, [0, 0, 10, 4])
    pint("kombucha", {"drink": "item/kombucha", "top": "item/kombucha", "glass": "item/glass", "lemon": "item/lemon",
                      "mint": "item/mint"}, [0, 0, 10, 4], [
        cuboid((9, 10, 7.6), (13, 14, 8.4), {"*": ("lemon", [0, 0, 16, 16])}),
        cuboid((6, 12, 6), (8, 14, 7), "mint"),
        cuboid((5.4, 12.4, 6.8), (7, 13.4, 8.4), "mint"),
    ])
    side = {"side": ("side", [0, 0, 16, 16])}
    MOD.model("item/glass", {"glass": "item/glass", "side": "item/glass_side"}, [
        cuboid((5, 0, 5), (11, 1, 11), "glass"),
        cuboid((5, 1, 5), (11, 12, 11), side),
    ], display=GLASS_DISPLAY)


def item(name, template, *, model=None, stack=None, **components):
    out = {"template": template}
    if stack:
        out["max_stack_size"] = stack
    if components:
        out["components"] = {f"minecraft:{k}": v for k, v in components.items()}
    MOD.json(MOD.data / "horizon/item" / f"{name}.json", out)
    model = model or {"type": "minecraft:model", "model": f"bar:item/{name}"}
    MOD.json(MOD.assets / "items" / f"{name}.json", {"model": model})


def drunk(*effects):
    return {
        "consume_seconds": 1.6,
        "animation": "drink",
        "sound": "minecraft:entity.generic.drink",
        "has_consume_particles": False,
        "on_consume_effects": [{
            "type": "minecraft:apply_effects",
            "effects": [{"id": f"minecraft:{e}", "duration": ticks, "amplifier": amplifier} for e, ticks, amplifier in effects],
        }],
    }


# ---- The schmegs ----


def schmeg(drags):
    """One, upright: the filter, the paper shorter with each drag, the ash
    and its ember once lit."""
    top = 14 - drags * 8 / DRAGS
    out = [
        cuboid((7.4, 1, 7.4), (8.6, 4.5, 8.6), {"*": ("filter", [0, 0, 2, 6])}),
        cuboid((7.4, 4.5, 7.4), (8.6, 4.9, 8.6), {"*": ("ring", [0, 0, 2, 1])}),
        cuboid((7.4, 4.9, 7.4), (8.6, top, 8.6), {"*": ("paper", [0, 0, 2, 12])}),
    ]
    if drags:
        out += [
            cuboid((7.45, top, 7.45), (8.55, top + 0.5, 8.55), {"*": ("ember", [0, 0, 2, 2])}, light_emission=15),
            cuboid((7.55, top + 0.5, 7.55), (8.45, top + 1.1, 8.45), {"*": ("ash", [0, 0, 2, 2])}),
        ]
    return out


SCHMEG_DISPLAY = {
    "gui": {"rotation": [0, 0, -45], "scale": [1.5, 1.5, 1.5]},
    "ground": {"rotation": [0, 0, 90], "translation": [0, 1, 0], "scale": [0.6, 0.6, 0.6]},
    "fixed": {"rotation": [0, 0, -45], "scale": [1.2, 1.2, 1.2]},
    "thirdperson_righthand": {"rotation": [-60, 0, 0], "translation": [0, 1.5, 1.5], "scale": [0.6, 0.6, 0.6]},
    "firstperson_righthand": {"rotation": [-65, 12, 0], "translation": [0, 3, -1], "scale": [0.7, 0.7, 0.7]},
}


def packet_front():
    """A sleepy snail blowing rings: nobody's brand."""
    p = Picture(rgb(0x6FB7A8))
    p.box(0, 0, 16, 4, rgb(0xF6D25A))
    p.box(0, 4, 16, 5, INK)
    shell, body = rgb(0xD8573F), rgb(0xF1E3C2)
    p.box(4, 13, 14, 15, body)
    p.box(11, 10, 14, 14, body)
    p.put(11, 9, body)
    p.put(13, 9, body)
    p.box(5, 9, 10, 14, shell)
    p.frame(6, 10, 9, 13, shade(shell, 0.65))
    p.box(12, 11, 13, 12, INK)
    for x, y in ((14, 6), (15, 7), (14, 8), (13, 7)):
        p.put(x, y, CREAM)
    for x in range(1, 15, 2):
        p.put(x, 1 + x // 2 % 2, INK)
    return p


def packet(opened):
    top = 11 if opened else 12
    front = ("front", [0, 0, 16, 16])
    out = [cuboid((4.5, 1, 6.2), (11.5, top, 9.8), {
        "north": front, "south": front, "west": ("side", [0, 0, 6, 16]), "east": ("side", [0, 0, 6, 16]),
        "up": "inside" if opened else "side", "down": "side"})]
    if opened:
        # The flap thrown back, three of them sticking out.
        out.append(cuboid((4.5, 10.6, 9.8), (11.5, 13.6, 10.4), "side"))
        out += [cuboid((x, 11, 7.2), (x + 1.2, 12.4 + n % 2 * 0.6, 8.4), {"*": ("filter", [0, 0, 2, 2])})
                for n, x in enumerate((5.4, 7.4, 9.4))]
    return out


PACKET_DISPLAY = {
    "gui": {"rotation": [20, 205, 0], "translation": [0, 0.8, 0], "scale": [1.25, 1.25, 1.25]},
    "ground": {"translation": [0, 2, 0], "scale": [0.5, 0.5, 0.5]},
    "fixed": {"scale": [1, 1, 1]},
    "thirdperson_righthand": {"rotation": [75, 180, 0], "translation": [0, 1.5, 0], "scale": [0.45, 0.45, 0.45]},
    "firstperson_righthand": {"rotation": [0, 195, 0], "translation": [0.5, 3, 0], "scale": [0.6, 0.6, 0.6]},
}

def smoking():
    for name, picture in {
        "filter": plain(rgb(0xD9914A), 0.12), "ring": plain(rgb(0xE0B23C), 0.05), "paper": plain(rgb(0xF4F2EC), 0.03),
        "ember": plain(rgb(0xFF7A1E), 0.15), "ash": plain(rgb(0x8E8B88), 0.15), "packet": packet_front(),
        "packet_side": plain(rgb(0x4F9385), 0.04),
    }.items():
        MOD.texture(f"item/{name}", picture)
    textures = {"filter": "item/filter", "ring": "item/ring", "paper": "item/paper"}
    for drags in range(DRAGS):
        lit = {"ember": "item/ember", "ash": "item/ash"} if drags else {}
        name = f"item/schmeg_{drags}" if drags else "item/schmeg"
        MOD.model(name, textures | lit, schmeg(drags), "paper", display=SCHMEG_DISPLAY)
    item("schmeg", "minecraft:stick", stack=1, model={
        "type": "minecraft:range_dispatch",
        "property": "minecraft:custom_model_data",
        "index": 0,
        "fallback": {"type": "minecraft:model", "model": "bar:item/schmeg"},
        "entries": [{"threshold": n, "model": {"type": "minecraft:model", "model": f"bar:item/schmeg_{n}"}}
                    for n in range(1, DRAGS)],
    }, consumable={
        "consume_seconds": 1.6,
        "animation": "none",
        "sound": "minecraft:block.campfire.crackle",
        "has_consume_particles": False,
    })
    textures = {"side": "item/packet_side", "front": "item/packet", "inside": "item/ash", "filter": "item/filter"}
    MOD.model("item/schmeg_pack", {k: textures[k] for k in ("side", "front")}, packet(False), display=PACKET_DISPLAY)
    MOD.model("item/schmeg_pack_open", textures, packet(True), display=PACKET_DISPLAY)
    item("schmeg_pack", "minecraft:paper", stack=1, model={
        "type": "minecraft:condition",
        "property": "minecraft:has_component",
        "component": "minecraft:custom_data",
        "on_true": {"type": "minecraft:model", "model": "bar:item/schmeg_pack_open"},
        "on_false": {"type": "minecraft:model", "model": "bar:item/schmeg_pack"},
    })


# ---- The bag of caps ----


def bag():
    p = Picture()
    cloth = rgb(0x9A7B4F)
    for y, (x0, x1) in enumerate([(0, 0), (5, 11), (6, 10), (6, 10), (5, 11), (4, 12), (3, 13), (2, 14), (2, 14),
                                  (1, 15), (1, 15), (1, 15), (1, 15), (2, 14), (3, 13), (0, 0)]):
        p.box(x0, y, x1, y + 1, cloth)
        if x1:
            p.put(x0, y, shade(cloth, 0.7))
            p.put(x1 - 1, y, shade(cloth, 0.7))
    p.box(5, 3, 11, 4, rgb(0xB03A2E))
    for x, y in ((6, 1), (8, 1), (9, 1)):
        p.put(x, y, CAP)
    p.box(6, 7, 10, 11, CAP)
    p.frame(6, 7, 10, 11, shade(CAP, 0.75))
    p.put(7, 8, shade(CAP, 1.3))
    return p.grain(0.04)


def recipe(name, ingredients, result, count=1):
    MOD.json(MOD.data / "recipe" / f"{name}.json", {
        "type": "minecraft:crafting_shapeless",
        "category": "misc",
        "ingredients": ingredients,
        "result": {"id": result, "count": count},
    })


def main():
    packs()
    drinks()
    smoking()
    glass = {"id": "bar:glass", "count": 1}
    food = {"nutrition": 2, "saturation": 0.4, "can_always_eat": True}
    item("glass", "minecraft:stick", stack=16)
    item("pint", "minecraft:honey_bottle", stack=16, food=food, use_remainder=glass,
         consumable=drunk(("nausea", 160, 0), ("regeneration", 100, 0)))
    item("kombucha", "minecraft:honey_bottle", stack=16, food=food, use_remainder=glass,
         consumable=drunk(("jump_boost", 300, 1), ("slow_falling", 100, 0)))
    item("cap_bag", "minecraft:paper", stack=16)
    MOD.texture("item/cap_bag", bag())
    MOD.json(MOD.assets / "models/item/cap_bag.json",
             {"parent": "minecraft:item/generated", "textures": {"layer0": "bar:item/cap_bag"}})
    # A pint counts as a beer for whoever counts them.
    MOD.json(MOD.data.parent / "c/tags/item/beers.json", {"values": ["bar:pint"]})
    MOD.json(MOD.data / "horizon/creative_tab/bar.json", {
        "title": "itemGroup.bar.bar",
        "icon": "bar:pint",
        "items": ["instruments:beer", *[f"bar:pack_{size}" for size in PACKS],
                  *[f"bar:{name}" for name in ("pint", "kombucha", "glass", "schmeg", "schmeg_pack", "cap_bag")]],
    })
    recipe("glass", ["minecraft:glass"] * 3, "bar:glass", 3)
    recipe("pint", ["instruments:beer", "bar:glass"], "bar:pint")
    recipe("pack_6", ["instruments:beer"] * 6 + ["minecraft:paper"], "bar:pack_6")
    recipe("kombucha", ["bar:glass"] * 3 + ["minecraft:sugar", "minecraft:brown_mushroom", "minecraft:sweet_berries",
                                           "minecraft:water_bucket"], "bar:kombucha", 3)
    MOD.lang(names)


if __name__ == "__main__":
    main()
