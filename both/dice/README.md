# Dice

Dice to throw and pick up, with no rules of their own: roll them, read them. A cup holds up to
five and throws them the way you look; they roll and bounce on the terrain like real ones. Installed
on the server and on each player's game (`side = "both"`): the server holds all the logic (throwing,
the physics, picking up, dyeing); each game only draws the dice, shows the throw charging and tells
the server how long the click was held.

## In the game

- **Dé** and **Gobelet à dés**, in the creative tab *Dés*, or crafted:
  - Dé (two of them): `BB / BI`, B bone meal, I ink sac.
  - Gobelet: `L L / L L / _L_`, L leather (five).
- **The cup** holds up to **5 dice**. Its tooltip says how many.
  - **Left click, held**: charges the throw like a bow (the cup is drawn back, the view narrows a little; one second for the hardest);
    let go to throw all its dice at once, abreast, the way you look: the pitch of your view
    makes them go up or down. The click doesn't hit or mine while the cup holds a die. Without
    any, it does as usual.
  - **Right click**: takes out the last die that went in, into your inventory (it drops at your
    feet when the inventory is full).
  - **Right click on a die on the ground**: picks it up into the cup (if there is room).
  - **In the inventory**: drop a stack of dice on the cup, or the cup on a stack of dice, as with a
    bundle; as many as fit go in.
- **Range**: no die is thrown further than 6 blocks. The hardest throw, from standing, level, ends
  about 5.7 blocks away (the dice roll on after landing; measured by a test over every pitch of the
  view). A die can of course roll further down a slope.
- **Dyes**, in a crafting grid (the table's or the inventory's), where the dye sits against the die
  says what it colours: a dye on a **side** of the die (left or right of it) colours its **body**; a
  dye **above or below** it colours its **pips**. Up to four dyes: both sides the same colour, and
  above and below the same. A part no dye touches keeps its colour, so a painted die can be painted
  again. A dye on a corner or further off, or two colours on the same part, means nothing: the die comes
  out as it went in. Plain, a die is ivory with black pips.
- The dice are never hurt or hit, and stay where they lie, in the world, until picked up.

### What the terrain does to them

- They fall, bounce on the floor (less each time) and spin, then slide and roll to a stop, and
  settle on the face they lean to. Which one comes up depends on the throw: every face comes up.
- **Walls**: they bounce off, losing some speed. A low edge (a carpet) is rolled over, a slab is a wall.
- **Edges**: a die whose centre is past the edge of a block tips off it; half over is still held.
- **Slopes**: stairs, steps going down one after another, run a die down them: it gathers speed with
  the slope, tumbling from step to step, and only stops at the bottom or on a flat. Up, the risers
  stop it.
- Dice bounce off one another and can lie on one another.
- A die whose floor is broken falls on; one lost to the void is gone.

## How it works

- A die is a thrown entity type of the mod (`dice:die`, `data/dice/horizon/entity_type/die.json`
  on the `minecraft:snowball` template, so that the game draws it with the mod's renderer; its item
  `dice:rolling_die` is never given), with no gravity of the game's and its impacts cancelled
  (`projectile_impact`). Each tick, after its level's tick, the server works out where the die goes
  (`src/physics.rs`) and sends it, with its turn, in the die's synced data (`src/state.rs`); the
  screen draws the die there, eased between the last two ticks, offset from its entity. The entity
  itself stays where the die was thrown from: in single player as on a server, the game sends a
  thrown item's position to the screen only every 10 to 20 ticks, and the screen's copy flies on
  alone in between and stops at the floor, so a moving entity is drawn in jumps. A die resting more
  than 16 blocks from its entity has it brought over. Dice at rest cost nothing, and look
  every half second whether their floor is still there.
- `src/physics.rs`: a cube of a quarter block, swept along each axis against the blocks'
  collision boxes (`LevelRef::collision_boxes`), four steps a tick; bounces, friction, rolling over low
  edges, tipping off edges by the centre, pulled down staircases (the ground's heights are read 0.55 and
  1.55 blocks ahead: two drops in a row are a slope), dice against dice. In water
  (`LevelRef::fluid_state`, `fluid_height`, `fluid_flow`) a die, a little denser than water, is held
  up as much as it is under, braked (harder the faster it goes in: a splash, then a slow sinking),
  its spin and bounces damped, and carried by the current (a die never rests in one). Into lava
  it burns: the server takes it away with vanilla's hiss and smoke (level event 1501). Everything there is tested without the game, including the six-block range.
- `src/orient.rs`: how a die is turned (a quaternion), spinning, the twenty-four ways to lie
  still, which face is up (1 on top, 6 below, 2 and 5 front and back, 3 and 4 the sides; opposite
  faces add up to 7). In the air the spin stays; on the ground the die turns with its speed; slowing
  down it leans onto the face it was nearest.
- `src/state.rs`: a die's colours and turn, in an attachment on its entity (saved, and sent to the
  players who see it). The game moves the entity; the turn comes with the attachment, and the client
  eases from the last turn to the new one between ticks.
- `src/cup.rs`, `src/colors.rs`: what the cup and the dice items keep (`minecraft:custom_data`),
  the sixteen dyes' colours.
- `src/dye.rs`: what a crafting grid makes of a die and its dyes (the grid read into cells; tested).
  It is a crafting recipe kind of the mod (`dice:dye`, `data/dice/recipe/dye.json`,
  `server::DyeRecipe`): the game asks it whether a grid matches and what it makes.
- `src/server.rs`: the throws, the dice's ticks, picking up, the crafting, the inventory.
- `src/client.rs`, `src/render.rs`, `src/proto.rs`: the held click (`key.attack` read each tick, its hit
  and dig cancelled while the cup holds a die), its charge drawn on the cup's model and in the view, the one message
  to the server (`dice:throw`, how many ticks it was held; the server caps it and checks the cup is in
  the hand), and the drawing: a cube of 16 texels scaled to a quarter block, once for the body and
  once, a hair larger, for the pips, each tinted by its own colour. The die's icon is
  tinted through the mod's tint source `dice:paint`.

Hooks and calls used, as the pinned SDK documents them (`horizon-mod-vocab`, under `src/`):

| What | Where |
|---|---|
| The die's entity type: `data/dice/horizon/entity_type/die.json`; impacts: `hears_projectile_impacts`, `projectile_impact` | `docs/modding/src/how-to/content-mods.md`, `hooks/hears_projectile_impacts.rs` |
| Moving the dice after each level's tick: `level_tick_post`, `LevelRef::collision_boxes`, `has_collisions`, the synced attachment `STATE` | `hooks/level_tick_post.rs`, `host/levels.rs`, `host/entities.rs` |
| Our entities followed: `entity_join_level`, `entity_leave_level` | `hooks/entity_join_level.rs`, `hooks/entity_leave_level.rs` |
| Picking up: the die aimed at on a right click with the cup (`right_click_item`, `right_click_block`), also `entity_interact_specific`, `entity_interact`; hits refused: `attack_entity` | `hooks/entity_interact_specific.rs`, `hooks/entity_interact.rs`, `hooks/attack_entity.rs` |
| The cup's right click: `right_click_item`, `right_click_block` | `hooks/right_click_item.rs`, `hooks/right_click_block.rs` |
| The inventory: `item_stacked_on_other` (the cursor and the clicked slot) | `hooks/item_stacked_on_other.rs` |
| Dyeing: `Registrar::register_crafting_recipe_serializer`, `CraftingRecipeKind` | `parts/crafting_recipes.rs`, `docs/modding/src/crafting-recipe-kinds.md` |
| The held click: `interaction_key_mapping_triggered`, `mapping`, `send_payload_to_server`; `client_tick_post`. Icons and charge: `item_tint_source`, `item_model_range_property`, `compute_fov_modifier` | `hooks/interaction_key_mapping_triggered.rs`, `host/client_input.rs`, `host/payloads.rs`, `hooks/item_tint_source.rs` |
| What the server keeps: `AttachmentType` (`sync: true`), items' `minecraft:custom_data` and `minecraft:custom_model_data` | `horizon-mod-runtime/src/attachments.rs`, `item/item_stack.rs` |
| Drawing: `register_entity_renderers`, `BlockEntityDrawContext::model_part`, `rotate_about`, `scale`; the cube from `CubeListBuilder::add_box_with` | `hooks/register_entity_renderers.rs`, `client/entity_renderers.rs`, `client/model_layers.rs` |

## Files

- `assets/dice/textures/`: drawn by `scripts/dessiner-des.py` (the die's net, its pips, the icons,
  the cup), without libraries; run it again after changing a drawing.

```sh
scripts/sdk.sh both/dice
cd both/dice && cargo test
```

## Limits

- Not run in a real game yet: the physics, the maths, the data and the model are tested without it;
  the hooks' behaviour in game (the click held, the inventory, the entity's smoothness) is not.
- The die's body for the physics is a fixed cube, not the turning one: a die resting on a face
  hangs a hair over or under what is drawn while it settles. The turn is drawn, not simulated as a
  rigid body: which face comes up follows from the throw's spin, the bounces' kicks and the rolling.
- The server sends a die's turn every tick while it moves (a few bytes); a hundred dice thrown at once
  would be a lot, a handful is nothing.
- Stairs are slopes because they are two steps going down; a single step down is a ledge, not a slope.
- Dice picked up in the inventory by drag and drop, not by shift-click.
- The recipe book shows no dyeing recipe: the game has no recipe-book display for a mod's recipe kinds.
  The die's and the cup's recipes are unlocked by `data/dice/advancement/recipes/misc/*.json` (bone meal
  or an ink sac; leather or a die), as vanilla's are.
- The cup's drawn-back model follows the charge for every cup shown, not only the one in hand.
