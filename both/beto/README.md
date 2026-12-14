# Beto

An orange concrete mixer full of **Jacqueline**, the party cocktail of white wine and grenadine,
that never runs dry. Fill an ecocup there and drink it: you get nausea, and each Jacqueline adds to it. Installed
on the server and on each player's game (`side = "both"`): the server fills the cups and gives the
nausea; each game draws the mixer and the cups and sways its own view.

## In the game

- **Bétonnière**: only in the creative tab *Beto*, **not craftable**. It is set down facing you,
  its drum leaning your way, and breaks with any tool (it drops itself).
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
- Data: the mixer (`data/beto/horizon/block/concrete_mixer.json`, a `facing` property and an outline
  a little smaller than a block, its loot table), the ecocup (`minecraft:paper`'s behaviour) and
  the Jacqueline (`minecraft:honey_bottle`'s, with its own `consumable`, `food` and
  `use_remainder`, one per stack). The recipes are the ecocup's and its dyeing, a
  `minecraft:crafting_dye` as leather armour's, plus their recipe-book unlocks. The ecocup is
  also in the `minecraft:dyeable` item tag, for the cauldron.
- Assets: the mixer's model is cuboids, drawn facing south, with the drum leaning 22.5°. The
  blockstate turns it, and the item shows the block. The cups' icons have two layers: the cup,
  tinted by `minecraft:dye`, then its rim, or the Jacqueline and a straw, never tinted. The
  textures are drawn by `scripts/dessiner-beto.py` (run it again after changing it).

## Develop

`cargo test` runs `drink.rs`'s tests without the game. The SDK is fetched by `scripts/sdk.sh both/beto`.
