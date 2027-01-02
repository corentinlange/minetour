# Beto

An orange concrete mixer full of **Jacqueline**, the party cocktail of white wine and grenadine,
that never runs dry. Fill an ecocup there and drink it: you get nausea, and each Jacqueline adds to it. Installed
on the server and on each player's game (`side = "both"`): the server fills the cups and gives the
nausea; each game draws the mixer and the cups and sways its own view.

## In the game

- **Bétonnière**, crafted: `CBC / BKB / WMW`, C orange concrete, B iron block, K cauldron, W wheel
  and M motor of the vehicles mod (without it, only in the creative tab *Beto*). It is **2 blocks wide, long
  and high** (eight blocks that are one mixer). The block you aim at is the one nearest you, the
  other seven reach away from you, to the side you look to and up. It is set down only where all
  eight fit (air and small plants give way), facing you, its drum leaning your way. Breaking any of
  its blocks, with any tool, takes the whole away and drops it once. A right click works on any of
  its blocks.
- **Écocup**, crafted: `G_G / _G_`, G glass pane (three), makes two. They stack by 16.
  - **Dyed** like leather, in a crafting grid (the table's or the inventory's): the cup and one
    or more dyes, mixed as leather mixes them; a dyed cup can be dyed again. A cauldron of water
    washes the colour off, as with leather.
- **Right click on the mixer with an ecocup**: it comes out full of Jacqueline (*Écocup de
  Jacqueline*), the same colour. One cup alone turns full in your hand; one from a stack goes to
  your inventory (at your feet when it is full). In creative mode the empty cups stay.
- **Drinking** a Jacqueline (hold the right click, as a potion): one food point, and the empty
  cup comes back, still in its colour.
- **The nausea adds up**: the first Jacqueline gives Nausea for 20 seconds; each one after,
  drunk before it wears off, adds 20 seconds and one level (Nausea II, III, ...), up to Nausea X
  and 5 minutes. From the second level on, the view also **sways** (rolls, turns and nods
  slowly, never in step), wider at each level. The game's Distortion Effects setting scales
  that sway as it scales the game's own nausea, so a player who turns it off sees none.

## How it is made

- `src/lib.rs`: the hooks.
  - `right_click_block` on the mixer with an ecocup. The client only swings the hand; the server
    makes a `beto:jacqueline` stack, copies the cup's colour (`minecraft:dyed_color`) onto it, and
    plays `item.bottle.fill`.
  - `living_entity_use_item_finish`, once a Jacqueline is drunk. The game hands back a plain
    ecocup (the item's `use_remainder`), and the hook copies the colour onto it, on both sides.
    On the server it gives the nausea again, from what is left of it (`LivingRef::effect`).
    A higher level replaces the old one, as `MobEffectInstance.update` does.
  - `camera_shake` on the client: the sway, from the local player's nausea level and its fade
    in (`effect_blend_factor`). Horizon scales it by Distortion Effects and bounds it.
  - A `BlockPart` on the mixer: `state_for_placement` turns it towards the player.
- `src/drink.rs`, pure and tested: how the nausea adds up (`stacked`), how far the view sways at each
  level (`sway`) and which way a mixer faces (`facing`).
- `src/mixer.rs`, pure and tested: the mixer's eight blocks. Each has a `part` property
  (`x1y0z1`: its offsets from the lowest corner), `corner` says where the corner is from the block
  aimed at and the placer's look, `cells` lists the eight and `free` which blocks give way.
  - `state_for_placement` (the block part) refuses a place where the eight don't fit and sets
    `part` and `facing`.
  - `on_block_placed_by` (a part of the mixer's *item*) writes the other seven, quietly (clients
    told, neighbours not), once the first is down. A dispenser has no placer, so it can't place one.
  - `on_destroyed_by_player` removes the seven others silently, and drops the item itself when
    the block broken wasn't the lowest corner, whose loot table is the only one that drops it. A
    mixer taken by an explosion drops once for the same reason. Anything else that removes a block
    (a piston can't: `IMMOVEABLE`) leaves the others standing, and breaking one of those takes the rest.
- Data: the mixer (`data/beto/horizon/block/concrete_mixer.json`: `facing` and `part` properties, an
  outline per part that cuts the whole's footprint, 2 blocks by 1.875 high, its loot table), the ecocup (`minecraft:paper`'s behaviour) and
  the Jacqueline (`minecraft:honey_bottle`'s, with its own `consumable`, `food` and
  `use_remainder`, one per stack). The recipes are the mixer's, the ecocup's and its dyeing, a
  `minecraft:crafting_dye` as leather armour's, plus their recipe-book unlocks. The ecocup is
  also in the `minecraft:dyeable` item tag, for the cauldron.
- Assets: the mixer is drawn once, in cuboids on a grid of 32 texels, facing south, with the drum
  leaning 22.5°. `scripts/modeles-beto.py` turns it for each way of facing (a block's model can't be
  turned about the whole's centre by the blockstate), cuts it into the eight blocks' models (each
  holds the pieces whose centre is in it, in its own texels) and writes the blockstate, the block's
  states and outline and the loot table. The item shows the whole, scaled down. The cups' icons have two layers: the cup,
  tinted by `minecraft:dye`, then its rim, or the Jacqueline and a straw, never tinted. The
  textures are drawn by `scripts/dessiner-beto.py` (run it again after changing it).

## Develop

`cargo test` runs `drink.rs`'s tests without the game. The SDK is fetched by `scripts/sdk.sh both/beto`.
