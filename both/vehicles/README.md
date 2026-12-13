# Vehicles

A car with five places and a minibus with nine, to drive together. They go off-road: they
climb a block or two, follow slopes and fall when the ground ends. Each has its keys, which lock
and unlock it and start its engine; the engine may cough instead of starting, more often the
worse the vehicle. Installed on the server and on each player's game (`side = "both"`): the
server drives the vehicles and keeps their keys, locks and engines; each game sends its
driver's keys, draws the vehicles and plays their engines.

## In the game

- **Voiture** and **Minibus**, in the creative tab *Véhicules*, or crafted:
  - Voiture: `IGI / BRB / WIW`, I iron ingot, G glass pane, B iron block, R redstone block,
    W black wool.
  - Minibus: `GGG / BRB / WBW`.
- **Placing**: right click a block with the vehicle; it stands there facing the way you look,
  if there is room. A new vehicle draws its quality (one to five stars) and gives its **Clé**
  (key). The key's tooltip names its vehicle and plate (`Voiture rouge · AB-123`).
- **Copying a key**: a key and an iron ingot in any crafting grid give two copies.
- **The key**, in hand:
  - right click the vehicle: lock or unlock (beeps, lights flash);
  - right click in the air or on a block: lock or unlock the nearest vehicle it opens, within
    24 blocks; seated at the wheel, start or stop the engine instead;
  - sneak and right click the vehicle: pick it up (nobody inside). The item keeps its quality,
    colour and key: placed again, it gives no new key.
- **Getting in**: right click an unlocked vehicle with anything but its key or a dye; you sit in
  the free place nearest to where you clicked. A locked vehicle stays shut (a handle rattles).
- **In the vehicle**:
  - **1** to **5** (car) or **1** to **9** (minibus): move to that place, if it is free. Place 1
    is the driver's, on the left.
  - **Shift**: get out, beside your own door (else the other side, the back, the front, or the
    roof when everything is walled in).
  - the view turns with the vehicle.
- **Driving** (place 1, engine running): the game's movement keys (**Z/Q/S/D** on AZERTY, W/A/S/D
  on QWERTY, whatever is set in Controls). Forward accelerates, back brakes then reverses,
  **Space** brakes hard, left and right steer (more at low speed, reversed when backing up).
  Released, it coasts to a stop.
- **Engine**: **I** (or the key, right click, at the wheel) starts or stops it; the key must be
  in the inventory. Without its engine the vehicle doesn't move. It stops on its own when the
  driver gets out, or in water above the wheels' axles.
- **Horn**: **H**, the driver only, while driving or standing. Heard by everybody around (as far
  as a note block's sound carries), at most every 0.6 s.
- Both keys are in the game's **Options > Controls > Key Binds**, category *Véhicules*.
- **Colour**: right click with a dye, carrying its key. The car starts red, the minibus white.
- Vehicles can't be hurt or killed by hits, fire, falls or explosions. Living things in the way
  are pushed aside.

### Quality

Drawn when a crafted vehicle is first placed. Each start may fail: the starter turns, the engine
coughs (*Le moteur tousse…*) and you try again.

| Stars | Drawn | Fails to start |
|---|---|---|
| ★☆☆☆☆ | 25 % | 35 % |
| ★★☆☆☆ | 30 % | 20 % |
| ★★★☆☆ | 25 % | 10 % |
| ★★★★☆ | 15 % | 5 % |
| ★★★★★ | 5 % | 2 % |

### The two vehicles

| | Car | Minibus |
|---|---|---|
| Places | 5 (2 in front, 3 behind) | 9 (3 rows of 3) |
| Size (long × wide × high) | 4 × 1.9 × 1.9 | 6 × 2.25 × 2.5 |
| Top speed, forward / back | 15 / 4.4 blocks/s | 12 / 3.6 blocks/s |
| Climbs | 2 blocks | 2 blocks |

## How it works

- A vehicle is an entity type of its own made from the cat's class (`template: "minecraft:cat"`,
  scaled up with `minecraft:scale`), silent, its AI goals removed, with no gravity and no
  collisions of the game's (`noPhysics`). Each tick, after the level's tick, the server works out
  where it goes (`src/physics.rs`) and gives it that velocity, which the game applies the next
  tick, smoothly on every client like any mob.
- The places are invisible entities (`vehicles:seat`) riding the vehicle in order, at the points
  of its type's `passenger_attachments`; the players ride the seats, so the game carries them
  with the vehicle, without lag between it and its passengers.
- `src/physics.rs`: the vehicle's footprint (a turned rectangle), its speed and steering, the
  blocks and other vehicles it runs into, climbing a step up to its height (`step`) a bit each
  tick (so it rises smoothly), sliding along walls, following the ground down and falling.
  Water slows it down. Everything there is tested without the game.
- `src/seats.rs`: the places, which is nearest to a click, and where to get out.
- `src/quality.rs`: the stars, their odds and the chance to start.
- `src/data.rs`: what a vehicle keeps (kind, quality, key, locked, colour, engine), in an
  attachment saved with the entity and synced to clients, and in the item's `custom_data` when
  picked up; the keys' data; the 16 dyes' colours.
- `src/server.rs`: placing, picking up, clicks, keys, engines, the horn, driving, getting in and
  out. Our entities are listed as they join and leave their level; summoning or removing one
  calls those hooks back at once, so they only touch that list.
- `src/client.rs`: the driver's keys (sent when they change, and once a second), the horn and
  engine keys, the number keys while seated, the view, the engine sounds, and what the renderer
  reads.
- `src/render.rs`: the boxes of `src/shapes.rs`, the body tinted with the vehicle's colour, the
  lights full bright when the engine runs, the wheels turning and the front ones steering, the
  steering wheel.
- `src/proto.rs`: the two messages to the server: `vehicles:input` (the driver's keys, one byte)
  and `vehicles:act` (horn, engine, move to place n).

Hooks and calls used, as the pinned SDK documents them (`horizon-mod-vocab`, under `src/`):

| What | Where |
|---|---|
| The vehicle and seat types: `data/vehicles/horizon/entity_type/*.json` (`template`, `attributes`, `sounds`, `passenger_attachments`), as `docs/modding/src/how-to/content-mods.md` describes | |
| Driving after each level's tick: `level_tick_post`; acts left over dropped in `server_tick` (`ServerTickEnd`) | `hooks/level_tick_post.rs`, `hooks/server_tick.rs` |
| Our entities followed: `entity_join_level`, `entity_leave_level` | `hooks/entity_join_level.rs`, `hooks/entity_leave_level.rs` |
| Getting off, and refusing other riders: `entity_mount` | `hooks/interaction_key_mapping_triggered.rs` |
| Clicks on a vehicle: `entity_interact_specific` (with the point clicked, the acting player from `players().acting_player()`), `entity_interact` (the client's answer, and the click without its point) | `hooks/entity_interact_specific.rs`, `hooks/entity_interact.rs` |
| Placing, and the key on a block or in the air: `right_click_block`, `right_click_item`, both cancelled with `InteractionResult::Success` | `hooks/right_click_block.rs`, `hooks/right_click_item.rs` |
| Never hurt, never dropping anything: `living_incoming_damage`, `attack_entity`, `living_drops`, `living_experience_drop` | `hooks/entity_leave_level.rs`, `hooks/attack_entity.rs`, `hooks/living_drops.rs`, `hooks/living_experience_drop.rs` |
| A player leaving gets out first (else the game would save the vehicle with them): `player_logged_out` | `hooks/player_logged_out.rs` |
| Key copies: `prepare_item_craft`, the grid read with `PlayerRef::container_menu` | `hooks/prepare_item_craft.rs`, `host/players.rs` |
| Moving the vehicle: `EntityRef::set_no_physics`, `set_no_gravity`, `set_velocity`, `set_rotation`, `set_head_yaw`; its goals removed with `MobRef::remove_goal` | `host/entities.rs`, `host/mobs.rs` |
| The world around: `LevelRef::collision_boxes`, `has_collisions`, `entities_in`; `EntityRef::fluid_heights` | `host/levels.rs`, `host/entities.rs` |
| Seats: `ServerHost::summon`, `EntityRef::start_riding` (forced), `stop_riding`, `passengers`, `vehicle`, `teleport_to`, `set_invisible` | `host/entities.rs` |
| The vehicle's data: `AttachmentType` (`sync: true`), `get_existing`, `set` on `Holder::Entity` | `horizon-mod-runtime/src/attachments.rs` |
| Items: `ItemStack::apply_components` (`minecraft:custom_data`), `PlayerRef::give_stack`, `inventory_slots`, `set_inventory_slot`; tooltips with `item_tooltip` | `item/item_stack.rs`, `host/players.rs`, `hooks/item_tooltip.rs` |
| Sounds heard by all: `LevelRef::play_sound` (the vehicle is silent, so the entity's own sounds would not play) | `world/types.rs` |
| Keys: `Registrar::register_key_mapping` (in Controls), `consume_click`, `mod_key`, `mapping("key.forward")`...; the number keys taken with `key_mapping_pre` | `parts/key_mappings.rs`, `host/client_input.rs`, `hooks/key_mapping_pre.rs` |
| The view turning: `set_local_rotation`; messages: `show_action_bar` | `host/client_view.rs` |
| The engine: `play_local_sound` (looping, positioned), `SoundRef::fade`, `set_position` | `host/effects.rs` |
| Drawing: `register_entity_renderers`, `EntityRenderer::submit`, `BlockEntityDrawContext::model_part`, `rotate_about`, `scale`, `set_light`; models from `MeshDefinition`, `CubeListBuilder::add_box_faces`, `LayerDefinition::bake_root` | `hooks/register_entity_renderers.rs`, `client/entity_renderers.rs`, `host/draw.rs`, `client/model_layers.rs` |
| Client ticks: `client_tick_post`, `client_disconnecting` | `hooks/client_tick_post.rs`, `hooks/client_services.rs` |
| Messages: `payload_handlers`, `send_payload_to_server` | `payload/registrar.rs`, `host/payloads.rs` |

## Files

- `assets/vehicles/textures/`, `src/shapes.rs`: drawn and written by
  `scripts/dessiner-vehicules.py` (the boxes and their pixel art together, so they always match).
- `assets/vehicles/sounds/`: synthesised by `scripts/sons-vehicules.py` (starter, coughing,
  engine loop, engine stopping, two horns, lock, unlock, locked door, door), no samples; needs
  `oggenc`.

```sh
scripts/sdk.sh both/vehicles
cd both/vehicles && cargo test
```

## Limits

- The server drives: the driver feels their ping between a key and the vehicle's answer, and
  other players see it with the game's usual smoothing of mobs.
- A vehicle is solid for other vehicles, not for players and mobs (they are pushed aside, and
  can walk through a stopped one).
- Its click and view box is a square as wide as the vehicle (a scaled cat's), plus its seats':
  the front and back of a long vehicle are not clickable from straight ahead.
- Being a cat underneath, creepers and phantoms keep away from it.
- The seats' order on another client follows the order they reached it; after a reload, the
  places' numbers shown there may differ from the server's for a moment.
- The windows are clear holes; the headlights don't light the ground.
- A key keeps the colour its vehicle had when it was made; the plate still names its vehicle.
- While seated, the number keys change places instead of the hotbar slot (the mouse wheel still
  works).
- The engine's pitch rises in five steps with the speed, not continuously (a playing sound's
  pitch can't change).
