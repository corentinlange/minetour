"""Writes the instruments mod's data and item models (both/instruments):
its 90 instrument items (the band's 13 instruments and 5 hand percussions,
5 qualities each), the drums' 8 accessories, the bottle cap, the hat, the ear
defenders, the beer and the scores (blank, old, and written: one item whose custom model data says
the instrument and the tune), their recipes, tags, enchantments and creative
tab, the audience's entity types and the names.

The instruments are melee weapons: each one's damage, speed and quirks are
in STATS below, the qualities' in RARITIES. None beats a netherite sword or
axe, which the script checks.
The instruments', the hat's and the ear defenders' 3D models are written by
scripts/modeles-instruments.py, the tip box's block by
scripts/dessiner-boite.py.
Usage: python3 scripts/donnees-instruments.py"""
import json
import pathlib

MOD = pathlib.Path(__file__).resolve().parent.parent / "both" / "instruments"
DATA = MOD / "data"
ASSETS = MOD / "assets" / "instruments"

# Damage per blow (with the hand's 1), blows a second, and what else it does
# in the main hand: extra reach (blocks), knockback, walking speed
# (fraction), seconds a blow stops a shield.
STATS = {
    "trumpet": dict(damage=4.0, speed=1.8),
    "trombone": dict(damage=5.5, speed=1.3, reach=1.0),
    "euphonium": dict(damage=5.0, speed=1.5),
    "sousaphone": dict(damage=8.0, speed=0.7, knockback=0.8, walk=-0.10, shield=3.0),
    "alto_sax": dict(damage=4.0, speed=1.8),
    "snare_drum": dict(damage=3.0, speed=2.2),
    "bass_drum": dict(damage=7.0, speed=0.8, knockback=1.0, walk=-0.05, shield=2.0),
    "tenor_sax": dict(damage=4.5, speed=1.6),
    "baritone_sax": dict(damage=6.5, speed=1.0, knockback=0.4, walk=-0.05),
    "mellophone": dict(damage=4.5, speed=1.6),
    "flute": dict(damage=3.0, speed=2.3),
    "clarinet": dict(damage=3.0, speed=2.2),
    "marimba": dict(damage=6.0, speed=0.9, knockback=0.6, walk=-0.08, shield=1.5),
    "tambourine": dict(damage=2.5, speed=2.0),
    "maracas": dict(damage=2.0, speed=2.6),
    "triangle": dict(damage=2.5, speed=2.4),
    "claves": dict(damage=2.5, speed=2.5),
    "guiro": dict(damage=3.0, speed=1.9),
}

# Item id suffix, vanilla rarity, name colour, durability, and what the
# smithing table adds to the quality below to make it.
RARITIES = [
    ("", "common", "white", 250, None),
    ("_uncommon", "uncommon", "green", 400, "minecraft:gold_block"),
    ("_rare", "rare", "aqua", 700, "minecraft:diamond"),
    ("_epic", "epic", "light_purple", 1100, "minecraft:netherite_ingot"),
    ("_legendary", "epic", "gold", 1700, "minecraft:nether_star"),
]
# Each quality hits a little harder and faster.
DAMAGE_STEP = 0.5
SPEED_STEP = 0.05

# The beer: what drinking one does (ticks), and what three cost.
BEER_EFFECTS = [("minecraft:nausea", 160, 0), ("minecraft:regeneration", 100, 0)]
BEER_FOOD = dict(nutrition=2, saturation=0.4)
BEER_RECIPE = (["instruments:bottle_cap"] * 3 + ["minecraft:glass_bottle"] * 3
               + ["minecraft:wheat"] + ["minecraft:sugar"] + ["minecraft:water_bucket"])

# A score's seal when its tune gives no colour: wax red.
SEAL = 0xB0302A

# The best vanilla weapons: (damage, blows a second).
NETHERITE_SWORD = (8.0, 1.6)
NETHERITE_AXE = (10.0, 1.0)

BRASS = ["trumpet", "trombone", "euphonium", "sousaphone", "alto_sax", "tenor_sax", "baritone_sax",
         "mellophone"]
# The others with notes to play (and an octave to unlock).
MELODIC = BRASS + ["flute", "clarinet", "marimba"]
DRUMS = ["snare_drum", "bass_drum"]
HAND = ["tambourine", "maracas", "triangle", "claves", "guiro"]
# What mends each at the anvil, besides a second one.
MENDS = {
    **{i: "minecraft:copper_ingot" for i in BRASS},
    **{i: "minecraft:leather" for i in DRUMS},
    "flute": "minecraft:iron_ingot",
    "clarinet": "#minecraft:planks",
    "marimba": "#minecraft:planks",
    "tambourine": "minecraft:leather",
    "maracas": "#minecraft:planks",
    "triangle": "minecraft:iron_ingot",
    "claves": "#minecraft:planks",
    "guiro": "#minecraft:planks",
}

# Crafting the Normal quality: copper is the brass, gold the bell's rim.
RECIPES = {
    "trumpet": (["N  ", "CCC", "  G"], {"N": "minecraft:iron_nugget"}),
    "trombone": (["CCC", "C  ", "CCG"], {}),
    "euphonium": ([" G ", "CCC", "CBC"], {"B": "minecraft:copper_block"}),
    "sousaphone": (["CCG", "C C", "BCC"], {"B": "minecraft:copper_block"}),
    "alto_sax": (["N G", " C ", "CC "], {"N": "minecraft:iron_nugget"}),
    "snare_drum": (["S S", "LLL", "PNP"], {"S": "minecraft:stick", "N": "minecraft:iron_nugget"}),
    "bass_drum": (["LLL", "P P", "LLL"], {}),
    "tenor_sax": (["N G", "CC ", "CC "], {"N": "minecraft:iron_nugget"}),
    "baritone_sax": (["NCG", " C ", "CCB"], {"N": "minecraft:iron_nugget", "B": "minecraft:copper_block"}),
    "mellophone": (["N  ", "CCC", "CGG"], {"N": "minecraft:iron_nugget"}),
    # The flute is silver-plated iron, the clarinet wood with iron keys, the
    # marimba wooden bars over iron tubes on a stand.
    "flute": (["N  ", " I ", "  I"], {"N": "minecraft:iron_nugget", "I": "minecraft:iron_ingot"}),
    "clarinet": ([" N ", " P ", " P "], {"N": "minecraft:iron_nugget"}),
    "marimba": (["PPP", "III", "S S"], {"I": "minecraft:iron_ingot", "S": "minecraft:stick"}),
    # The hand percussions: wood, leather, iron and a few seeds.
    "tambourine": (["NPN", "PLP", "NPN"], {"N": "minecraft:iron_nugget"}),
    "maracas": (["P P", "W W", "S S"], {"S": "minecraft:stick", "W": "minecraft:wheat_seeds"}),
    "triangle": ([" N ", "I I", "III"], {"N": "minecraft:iron_nugget", "I": "minecraft:iron_ingot"}),
    "claves": (["S S", "S S"], {"S": "minecraft:stick"}),
    "guiro": (["PNP", "PNP", " S "], {"N": "minecraft:iron_nugget", "S": "minecraft:stick"}),
}
KEYS = {
    "C": "minecraft:copper_ingot",
    "G": "minecraft:gold_ingot",
    "L": "minecraft:leather",
    "P": "#minecraft:planks",
}
ACCESSORY_KEYS = {
    "C": "minecraft:copper_ingot",
    "I": "minecraft:iron_ingot",
    "N": "minecraft:iron_nugget",
    "P": "#minecraft:planks",
    "S": "minecraft:stick",
}

# The drums' accessories (src/percussion.rs): item, its id on the drum, its
# names, its recipe. Mounted at the anvil, taken off at the grindstone.
ACCESSORIES = [
    ("cowbell", "cloche", ("Cloche", "Cowbell"), ["N", "I", "I"]),
    ("crash_cymbal", "crash", ("Cymbale crash", "Crash Cymbal"), ["CCC", " N "]),
    ("ride_cymbal", "ride", ("Cymbale ride", "Ride Cymbal"), ["CCC", "CCC", " N "]),
    ("hi_hat", "charleston", ("Charleston", "Hi-Hat"), ["CCC", " I ", "CCC"]),
    ("splash_cymbal", "splash", ("Cymbale splash", "Splash Cymbal"), ["CC", "N "]),
    ("woodblock", "woodblock", ("Wood-block", "Woodblock"), ["PSP", "PPP"]),
    ("jingle_ring", "tambourin", ("Tambourin de batterie", "Jingle Ring"), [" N ", "N N", " N "]),
    ("agogo", "agogo", ("Agogo", "Agogo Bells"), ["I I", "ISI"]),
]


# The names, French and English.
NAMES = {
    "trumpet": ("Trompette", "Trumpet"),
    "trombone": ("Trombone", "Trombone"),
    "euphonium": ("Euphonium", "Euphonium"),
    "sousaphone": ("Soubassophone", "Sousaphone"),
    "alto_sax": ("Saxophone alto", "Alto Saxophone"),
    "snare_drum": ("Caisse claire", "Snare Drum"),
    "bass_drum": ("Grosse caisse", "Bass Drum"),
    "tenor_sax": ("Saxophone ténor", "Tenor Saxophone"),
    "baritone_sax": ("Saxophone baryton", "Baritone Saxophone"),
    "mellophone": ("Mellophone", "Mellophone"),
    "flute": ("Flûte", "Flute"),
    "clarinet": ("Clarinette", "Clarinet"),
    "marimba": ("Marimba", "Marimba"),
    "tambourine": ("Tambourin", "Tambourine"),
    "maracas": ("Maracas", "Maracas"),
    "triangle": ("Triangle", "Triangle"),
    "claves": ("Claves", "Claves"),
    "guiro": ("Guiro", "Guiro"),
}
# For the French qualities: « Trompette peu commune », « Maracas rares ».
FEMININE = ["trumpet", "snare_drum", "bass_drum", "flute", "clarinet"]
PLURAL = ["maracas", "claves"]
LANG = {
    "item.instruments.bottle_cap": ("Capsule de bière", "Bottle Cap"),
    "item.instruments.beer": ("Kro", "Kro"),
    "item.instruments.hat": ("Chapeau", "Hat"),
    "item.instruments.earmuffs": ("Casque antibruit", "Ear Defenders"),
    "block.instruments.tip_box": ("Boîte à manche", "Tip Box"),
    "enchantment.instruments.lustre": ("Lustré", "Lustre"),
    "enchantment.instruments.justesse": ("Justesse", "Accuracy"),
    "enchantment.instruments.octave": ("Octave", "Octave"),
    "enchantment.instruments.panoplie": ("Panoplie", "Kit"),
    "key.instruments.sharp": ("Jouer un demi-ton plus haut (dièse)", "Play a semitone up (sharp)"),
    "key.instruments.octave_down": ("Jouer une octave plus bas", "Play an octave down"),
    "key.instruments.octave_up": ("Jouer une octave plus haut", "Play an octave up"),
    "key.instruments.tune_menu": ("Morceaux : jouer, rejoindre, arrêter", "Tunes: play, join, stop"),
    "key.instruments.panel": ("Panneau de l'instrument (gamme, stats)", "Instrument's panel (scale, stats)"),
    "item.instruments.score": ("Partition", "Score"),
    "item.instruments.blank_score": ("Partition vierge", "Blank Score"),
    "item.instruments.old_score": ("Partition ancienne", "Old Score"),
    "key.category.instruments": ("Instruments", "Instruments"),
    "itemGroup.instruments.instruments": ("Fanfare", "Brass Band"),
    "subtitles.instruments.bonk": ("Bonk d'instrument", "Instrument bonks"),
}
SUBTITLES = {
    "trumpet": ("Trompette qui joue", "Trumpet plays"),
    "trombone": ("Trombone qui joue", "Trombone plays"),
    "euphonium": ("Euphonium qui joue", "Euphonium plays"),
    "sousaphone": ("Soubassophone qui joue", "Sousaphone plays"),
    "alto_sax": ("Saxophone qui joue", "Saxophone plays"),
    "snare_drum": ("Caisse claire qui roule", "Snare drum plays"),
    "bass_drum": ("Grosse caisse qui tape", "Bass drum booms"),
    "tenor_sax": ("Saxophone ténor qui joue", "Tenor saxophone plays"),
    "baritone_sax": ("Saxophone baryton qui joue", "Baritone saxophone plays"),
    "mellophone": ("Mellophone qui joue", "Mellophone plays"),
    "flute": ("Flûte qui joue", "Flute plays"),
    "clarinet": ("Clarinette qui joue", "Clarinet plays"),
    "marimba": ("Marimba qui résonne", "Marimba rings"),
    "tambourine": ("Tambourin qui sonne", "Tambourine jingles"),
    "maracas": ("Maracas qui crépitent", "Maracas shake"),
    "triangle": ("Triangle qui tinte", "Triangle rings"),
    "claves": ("Claves qui claquent", "Claves click"),
    "guiro": ("Guiro qui râpe", "Guiro scrapes"),
    "kit": ("Accessoire de tambour qui sonne", "Drum accessory rings"),
}


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def modifier(attribute, name, amount, operation="add_value"):
    return {
        "type": f"minecraft:{attribute}",
        "id": name,
        "amount": round(amount, 3),
        "operation": operation,
        "slot": "mainhand",
    }


def item(instrument, level):
    suffix, rarity, color, durability, _ = RARITIES[level]
    stats = STATS[instrument]
    damage = stats["damage"] + DAMAGE_STEP * level
    speed = stats["speed"] + SPEED_STEP * level
    # No harder than the axe, no more damage a second than the sword.
    assert damage <= NETHERITE_AXE[0], (instrument, level)
    assert damage * speed <= NETHERITE_SWORD[0] * NETHERITE_SWORD[1], (instrument, level)
    modifiers = [
        modifier("attack_damage", "minecraft:base_attack_damage", damage - 1.0),
        modifier("attack_speed", "minecraft:base_attack_speed", speed - 4.0),
    ]
    if "reach" in stats:
        modifiers.append(modifier("entity_interaction_range", "instruments:reach", stats["reach"]))
    if "knockback" in stats:
        modifiers.append(modifier("attack_knockback", "instruments:knockback", stats["knockback"]))
    if "walk" in stats:
        modifiers.append(
            modifier("movement_speed", "instruments:weight", stats["walk"], "add_multiplied_total")
        )
    weapon = {"item_damage_per_attack": 1}
    if "shield" in stats:
        weapon["disable_blocking_for_seconds"] = stats["shield"]
    material = MENDS[instrument]
    return {
        "template": "minecraft:iron_sword",
        "max_stack_size": 1,
        "rarity": rarity,
        "components": {
            "minecraft:item_name": {"translate": f"item.instruments.{instrument}{suffix}", "color": color},
            "minecraft:max_damage": durability,
            "minecraft:attribute_modifiers": modifiers,
            "minecraft:weapon": weapon,
            "minecraft:repairable": {"items": material},
            "minecraft:enchantable": {"value": 10 + 3 * level},
        },
    }


def model(texture, parent="minecraft:item/handheld"):
    return {"parent": parent, "textures": {"layer0": f"instruments:item/{texture}"}}


def model_ref(path):
    return {"type": "minecraft:model", "model": f"instruments:item/{path}"}


def worn(path):
    """Worn past half, then past four fifths, it looks dented."""
    return {
        "type": "minecraft:range_dispatch",
        "property": "minecraft:damage",
        "entries": [
            {"threshold": 0.5, "model": model_ref(f"{path}_dented")},
            {"threshold": 0.8, "model": model_ref(f"{path}_very_dented")},
        ],
        "fallback": model_ref(path),
    }


def item_model(instrument):
    """The 32x32 icon in the inventory, on the ground and in frames (and in
    the phone's shop); elsewhere the 3D model (scripts/modeles-instruments.py).
    On players the mod draws it itself (src/looks.rs)."""
    return {
        "type": "minecraft:select",
        "property": "minecraft:display_context",
        "cases": [{"when": ["gui", "ground", "fixed", "on_shelf"], "model": worn(instrument)}],
        "fallback": worn(f"{instrument}_3d"),
    }


def quality_names(instrument, names, suffix):
    """An instrument's names with its quality in them; a normal one's has none."""
    french = {"_uncommon": "peu commun", "_rare": "rare", "_epic": "épique", "_legendary": "légendaire"}
    english = {"_uncommon": "Uncommon", "_rare": "Rare", "_epic": "Epic", "_legendary": "Legendary"}
    if not suffix:
        return names
    word = french[suffix]
    if instrument in FEMININE + PLURAL and suffix == "_uncommon":
        word += "e"
    if instrument in PLURAL:
        word += "s"
    return f"{names[0]} {word}", f"{english[suffix]} {names[1]}"


def main():
    ids = []
    for instrument in STATS:
        for level, (suffix, *_) in enumerate(RARITIES):
            item_id = instrument + suffix
            ids.append(f"instruments:{item_id}")
            write(DATA / "instruments/horizon/item" / f"{item_id}.json", item(instrument, level))
            write(ASSETS / "items" / f"{item_id}.json", {"model": item_model(instrument)})
            if level > 0:
                below = instrument + RARITIES[level - 1][0]
                write(DATA / "instruments/recipe" / f"{item_id}.json", {
                    "type": "minecraft:smithing_transform",
                    "base": f"instruments:{below}",
                    "addition": RARITIES[level][4],
                    "result": {"id": f"instruments:{item_id}"},
                })
        for look in ("", "_dented", "_very_dented"):
            write(ASSETS / "models/item" / f"{instrument}{look}.json", model(instrument + look))
        pattern, keys = RECIPES[instrument]
        used = {k: v for k, v in {**KEYS, **keys}.items() if any(k in row for row in pattern)}
        write(DATA / "instruments/recipe" / f"{instrument}.json", {
            "type": "minecraft:crafting_shaped",
            "category": "equipment",
            "pattern": pattern,
            "key": used,
            "result": {"id": f"instruments:{instrument}"},
        })

    write(DATA / "instruments/horizon/item/bottle_cap.json", {
        "template": "minecraft:iron_nugget",
        "max_stack_size": 64,
    })
    write(ASSETS / "items/bottle_cap.json", {"model": model_ref("bottle_cap")})
    write(ASSETS / "models/item/bottle_cap.json", model("bottle_cap", "minecraft:item/generated"))

    # The hat, passed round the audience (src/hat.rs): held, never worn, five
    # leathers the other way up from the game's helmet.
    write(DATA / "instruments/horizon/item/hat.json", {
        "template": "minecraft:iron_nugget",
        "max_stack_size": 1,
    })
    write(ASSETS / "items/hat.json", {"model": {
        "type": "minecraft:select",
        "property": "minecraft:display_context",
        "cases": [{"when": ["gui", "ground", "fixed", "on_shelf"], "model": model_ref("hat")}],
        "fallback": model_ref("hat_3d"),
    }})
    write(ASSETS / "models/item/hat.json", model("hat", "minecraft:item/generated"))
    write(DATA / "instruments/recipe/hat.json", {
        "type": "minecraft:crafting_shaped",
        "category": "equipment",
        "pattern": ["L L", "LLL"],
        "key": {"L": "minecraft:leather"},
        "result": {"id": "instruments:hat"},
    })

    # The ear defenders, worn on the head: the instruments are heard quieter
    # (src/earmuffs.rs).
    write(DATA / "instruments/horizon/item/earmuffs.json", {
        "template": "minecraft:paper",
        "max_stack_size": 1,
        "components": {"minecraft:equippable": {"slot": "head"}},
    })
    write(ASSETS / "items/earmuffs.json", {"model": model_ref("earmuffs")})
    write(DATA / "instruments/recipe/earmuffs.json", {
        "type": "minecraft:crafting_shaped",
        "category": "equipment",
        "pattern": ["III", "L L", "W W"],
        "key": {"I": "minecraft:iron_ingot", "L": "minecraft:leather", "W": "#minecraft:wool"},
        "result": {"id": "instruments:earmuffs"},
    })

    # The tip box (src/tip_box.rs), a little open case; its block and its
    # models are scripts/dessiner-boite.py's.
    write(DATA / "instruments/recipe/tip_box.json", {
        "type": "minecraft:crafting_shaped",
        "category": "misc",
        "pattern": ["P P", "PLP"],
        "key": {"P": "#minecraft:planks", "L": "minecraft:leather"},
        "result": {"id": "instruments:tip_box"},
    })
    write(DATA / "instruments/advancement/recipes/misc/tip_box.json", {
        "parent": "minecraft:recipes/root",
        "criteria": {
            "has_cap": {
                "trigger": "minecraft:inventory_changed",
                "conditions": {"items": [{"items": "instruments:bottle_cap"}]},
            },
            "has_the_recipe": {
                "trigger": "minecraft:recipe_unlocked",
                "conditions": {"recipe": "instruments:tip_box"},
            },
        },
        "requirements": [["has_cap", "has_the_recipe"]],
        "rewards": {"recipes": ["instruments:tip_box"]},
    })

    # A beer: drunk like honey, it leaves its cap (into the inventory, or
    # dropped when full).
    write(DATA / "instruments/horizon/item/beer.json", {
        "template": "minecraft:honey_bottle",
        "max_stack_size": 16,
        "components": {
            "minecraft:food": {**BEER_FOOD, "can_always_eat": True},
            "minecraft:consumable": {
                "consume_seconds": 1.6,
                "animation": "drink",
                "sound": "minecraft:entity.generic.drink",
                "has_consume_particles": False,
                "on_consume_effects": [{
                    "type": "minecraft:apply_effects",
                    "effects": [{"id": e, "duration": t, "amplifier": a} for e, t, a in BEER_EFFECTS],
                }],
            },
            "minecraft:use_remainder": {"id": "instruments:bottle_cap", "count": 1},
        },
    })
    write(ASSETS / "items/beer.json", {"model": model_ref("beer")})
    write(ASSETS / "models/item/beer.json", model("beer", "minecraft:item/generated"))
    write(DATA / "instruments/recipe/beer.json", {
        "type": "minecraft:crafting_shapeless",
        "category": "misc",
        "ingredients": BEER_RECIPE,
        "result": {"id": "instruments:beer", "count": 3},
    })

    # The accessories: plain items, the drums' parts.
    for item_id, _, _, pattern in ACCESSORIES:
        write(DATA / "instruments/horizon/item" / f"{item_id}.json", {
            "template": "minecraft:iron_ingot",
            "max_stack_size": 16,
            "components": {"minecraft:item_name": {"translate": f"item.instruments.{item_id}"}},
        })
        write(ASSETS / "items" / f"{item_id}.json", {"model": model_ref(item_id)})
        write(ASSETS / "models/item" / f"{item_id}.json", model(item_id, "minecraft:item/generated"))
        used = {k: v for k, v in ACCESSORY_KEYS.items() if any(k in row for row in pattern)}
        write(DATA / "instruments/recipe" / f"{item_id}.json", {
            "type": "minecraft:crafting_shaped",
            "category": "misc",
            "pattern": pattern,
            "key": used,
            "result": {"id": f"instruments:{item_id}"},
        })
    accessories = [f"instruments:{item_id}" for item_id, *_ in ACCESSORIES]

    # The scores: a blank one (paper and ink), and the written one, which
    # the mod makes (its tune and instrument in its custom model data). Its
    # picture: the sheet, the seal in the tune's colour, the instrument.
    write(DATA / "instruments/horizon/item/blank_score.json", {
        "template": "minecraft:paper",
        "max_stack_size": 64,
    })
    write(ASSETS / "items/blank_score.json", {"model": model_ref("blank_score")})
    write(ASSETS / "models/item/blank_score.json", model("blank_score", "minecraft:item/generated"))
    write(DATA / "instruments/recipe/blank_score.json", {
        "type": "minecraft:crafting_shapeless",
        "category": "misc",
        "ingredients": ["minecraft:paper", "minecraft:ink_sac"],
        "result": {"id": "instruments:blank_score"},
    })
    write(DATA / "instruments/horizon/item/score.json", {
        "template": "minecraft:paper",
        "max_stack_size": 16,
        "rarity": "uncommon",
    })
    # An old score, found in the villages mod's houses: used, the mod
    # deciphers it into one of the server's tunes.
    write(DATA / "instruments/horizon/item/old_score.json", {
        "template": "minecraft:paper",
        "max_stack_size": 16,
        "rarity": "uncommon",
    })
    write(ASSETS / "items/old_score.json", {"model": model_ref("old_score")})
    write(ASSETS / "models/item/old_score.json", model("old_score", "minecraft:item/generated"))

    def score_model(path):
        return {
            "type": "minecraft:model",
            "model": f"instruments:item/{path}",
            "tints": [
                {"type": "minecraft:constant", "value": -1},
                {"type": "minecraft:custom_model_data", "index": 0, "default": SEAL},
            ],
        }

    write(ASSETS / "items/score.json", {"model": {
        "type": "minecraft:select",
        "property": "minecraft:custom_model_data",
        "index": 0,
        "cases": [{"when": i, "model": score_model(f"score_{i}")} for i in NAMES],
        "fallback": score_model("score"),
    }})
    write(ASSETS / "models/item/score.json", {
        "parent": "minecraft:item/generated",
        "textures": {"layer0": "instruments:item/score", "layer1": "instruments:item/score_seal"},
    })
    for instrument in NAMES:
        write(ASSETS / "models/item" / f"score_{instrument}.json", {
            "parent": "minecraft:item/generated",
            "textures": {
                "layer0": "instruments:item/score",
                "layer1": "instruments:item/score_seal",
                "layer2": f"instruments:item/score_mark_{instrument}",
            },
        })

    write(DATA / "instruments/tags/item/instruments.json", {"values": ids})
    write(DATA / "instruments/horizon/creative_tab/instruments.json", {
        "title": "itemGroup.instruments.instruments",
        "icon": "instruments:trumpet",
        "items": ids + accessories + [
            "instruments:bottle_cap",
            "instruments:hat",
            "instruments:tip_box",
            "instruments:earmuffs",
            "instruments:beer",
            "instruments:blank_score",
            "instruments:old_score",
        ],
    })

    # The audience: people, drawn by the mod, of the wandering trader's class.
    for n in range(1, 7):
        write(DATA / "instruments/horizon/entity_type" / f"listener_{n}.json", {
            "template": "minecraft:wandering_trader",
            "sounds": {
                "ambient": "none",
                "hurt": "minecraft:entity.player.hurt",
                "death": "minecraft:entity.player.death",
            },
        })

    lang = dict(LANG)
    for n in range(1, 7):
        lang[f"entity.instruments.listener_{n}"] = ("Spectateur", "Listener")
    for instrument, names in NAMES.items():
        for suffix, *_ in RARITIES:
            lang[f"item.instruments.{instrument}{suffix}"] = quality_names(instrument, names, suffix)
    for item_id, _, names, _ in ACCESSORIES:
        lang[f"item.instruments.{item_id}"] = names
    for sound, subtitle in SUBTITLES.items():
        lang[f"subtitles.instruments.{sound}"] = subtitle
    write(ASSETS / "lang/fr_fr.json", {k: v[0] for k, v in sorted(lang.items())})
    write(ASSETS / "lang/en_us.json", {k: v[1] for k, v in sorted(lang.items())})

    # Four enchantments of their own, and none of vanilla's: Lustré (a
    # better tone), Justesse (fewer wrong notes), Octave (an octave more to
    # play at each level; the winds and the marimba only) and Panoplie (one more
    # slot for an accessory at each level; the snare and bass drums only).
    # The mod reads them.
    # What counts as a beer once drunk: other mods add theirs.
    write(DATA / "c/tags/item/beers.json", {"values": ["instruments:beer"]})
    write(DATA / "instruments/tags/item/melodic.json",
          {"values": [f"instruments:{i}{s}" for i in MELODIC for s, *_ in RARITIES]})
    write(DATA / "instruments/tags/item/drums.json",
          {"values": [f"instruments:{i}{s}" for i in DRUMS for s, *_ in RARITIES]})
    for name, weight, items, levels in (("lustre", 5, "instruments", 3), ("justesse", 5, "instruments", 3),
                                        ("octave", 5, "melodic", 3), ("panoplie", 5, "drums", 4)):
        write(DATA / "instruments/enchantment" / f"{name}.json", {
            "anvil_cost": 2,
            "description": {"translate": f"enchantment.instruments.{name}"},
            "effects": {},
            "max_cost": {"base": 40, "per_level_above_first": 10},
            "max_level": levels,
            "min_cost": {"base": 8, "per_level_above_first": 10},
            "primary_items": f"#instruments:{items}",
            "slots": ["mainhand"],
            "supported_items": f"#instruments:{items}",
            "weight": weight,
        })
    # Optional in vanilla's tags: Horizon first reads them without the mods'
    # data (its sync data preload), where a required id it doesn't know yet
    # fails the whole tag, with an error in the log. With the mods' data the
    # enchantments are known and join the tags all the same.
    enchantments = [{"id": f"instruments:{name}", "required": False}
                    for name in ("lustre", "justesse", "octave", "panoplie")]
    for tag in ("in_enchanting_table", "non_treasure", "tradeable", "on_random_loot"):
        write(DATA / "minecraft/tags/enchantment" / f"{tag}.json", {"values": enchantments})


if __name__ == "__main__":
    main()
