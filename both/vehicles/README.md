# Vehicles

A car with five places and a minibus with nine, to drive together. They go off-road: they
climb a block or two, follow slopes and fall when the ground ends. Each has its keys, which lock
and unlock it and start its engine; the engine may cough instead of starting, more often the
worse the vehicle. Installed on the server and on each player's game (`side = "both"`): the
server drives the vehicles and keeps their keys, locks and engines; each game sends its
driver's keys, draws the vehicles and plays their engines.

## In the game

- **Voiture** and **Minibus**, in the creative tab *Véhicules*, or crafted:
  - **Moteur** (engine): `BPB / PRP / BPB`, B iron block, P piston, R redstone block.
  - Two **Roues** (wheels): an iron ingot with black wool on its four sides.
  - Voiture: `BGB / WMW / WBW`, B iron block, G glass pane, W wheel, M engine.
  - Minibus: `BGB / WMW / WMW`, two engines.
- **Placing**: right click a block with the vehicle; it stands there facing the way you look,
  if there is room. A new vehicle draws its quality (one to five stars) and gives its **Clé**
  (key). The key's tooltip names its vehicle and plate (`Voiture rouge · AB-123`).
- **Copying a key**: a key and an iron ingot in any crafting grid give two copies.
- **The key**, in hand:
  - right click the vehicle: lock or unlock (beeps, lights flash);
  - right click in the air or on a block: lock or unlock the nearest vehicle it opens, within
    24 blocks; seated at the wheel, start or stop the engine instead (a click on the vehicle too);
  - sneak and right click the vehicle: pick it up (nobody inside). The item keeps its quality,
    colour and key: placed again, it gives no new key.
- **Doors**: what a right click (with anything but a key or a dye) will act on is outlined in
  yellow, with its name and what it does: a shut door anywhere on its panel (*Porte avant
  gauche · Ouvrir*), an open one where it swung, slid or lifted to (*· Fermer*). It stays as
  you leave it, even while driving. Locking shuts every door. The car has four doors and a
  boot, the minibus a door on each side in front, a sliding door on the right for the back
  rows and a tailgate. Sneaking, a right click only ever picks a door.
- **Getting in**: open a door, then right click through it the free place you want: it is
  outlined with its name (*1 · Volant*, *Passager avant*, *Rang 2 gauche*...) and you sit
  there; the door stays open. A place is only reached through its own door (the minibus' back
  rows through the sliding door): with its door shut, the look picks that door instead. A taken
  place (outlined orange, *prise*) passes the look on to the next free one behind it. A locked
  vehicle shows *Verrouillé* in red and stays shut (a handle rattles).
- **Boot**: a right click on the back, sneaking or not, opens the boot (car) or the tailgate
  (minibus) as a chest: *Coffre de la voiture*, 27 slots (a chest), *Coffre du minibus*, 54
  (a double chest). It lifts while someone has it open and shuts when the last one closes it.
  What it holds stays with the vehicle (saved with it); everybody who opens it sees the same
  slots. A locked vehicle keeps its boot shut, and locking it, or walking more than 8 blocks
  away from its back, closes the menu. Picked up with its key (or killed with a command), the
  vehicle drops what its boot held at its back first, as a chest minecart does.
- **In the vehicle**:
  - **right click**: open or shut your place's door (holding food, a bow, a shield..., the
    game uses it instead; the key at the wheel starts the engine).
  - **1** to **5** (car) or **1** to **9** (minibus): move to that place, if it is free; the
    place is outlined a moment. Place 1 is the driver's, on the left. Seated, the number
    keys never change the hotbar slot (the mouse wheel still does).
  - **Shift**: get out through your place's door, which opens a moment (else the other side, the
    back, the front, or the roof when everything is walled in).
  - the view turns with the vehicle. Getting in puts it in the first person, from your place;
    **F5** still changes it: behind the vehicle or in front of it, far enough to see it whole
    (farther from the minibus), pulled in where blocks are in the way. Getting out gives back
    the view you had.
- **Driving** (place 1, engine running): the game's movement keys (**Z/Q/S/D** on AZERTY, W/A/S/D
  on QWERTY, whatever is set in Controls). Forward accelerates, back brakes then reverses,
  **Space** brakes hard, left and right steer (more at low speed, reversed when backing up).
  Released, it coasts to a stop.
- **Boost**: **left Ctrl** (sprint's key, which does nothing seated, and in the same place on
  AZERTY and QWERTY), the driver only, engine running: for 1.5 s the vehicle pushes on by
  itself (unless braking) with 2.5 times its acceleration, up to 1.4 times its top speed
  (21 blocks/s for the car), then slows back down to it. It charges again in 20 s; a gauge at the
  bottom right shows it at the wheel (orange: ready, blue: charging, yellow: burning). Flames and
  smoke come out of the exhaust and everybody around hears it. The server keeps the clock: a
  boost asked too early is refused (*Boost en charge : encore 12 s.*).
- **Engine**: **I** (or the key, right click, at the wheel) starts or stops it; the key must be
  in the inventory. Without its engine the vehicle doesn't move. It stops on its own when the
  driver gets out, or in water above the wheels' axles.
- **Horn**: **H**, the driver only, while driving or standing. Heard by everybody around (as far
  as a note block's sound carries), at most every 0.6 s.
- The three keys are in the game's **Options > Controls > Key Binds**, category *Véhicules*.
- **Colour**: right click with a dye, carrying its key. The car starts red, the minibus white.
- Vehicles can't be hurt or killed by hits, fire, falls or explosions.
- **On foot**, a vehicle is solid, turned as it is: one walks along its sides, jumps onto its
  bonnet and from there onto its roof. Standing on it, it carries you, turns included; braking
  hard, a boost or a crash makes you slide, or fall off. A fall onto it hurts as on the ground.
- **Run into**: slowly (under 5 blocks/s), players and mobs are pushed out of the way. Faster,
  they are thrown ahead and to the side, once a hit, and hurt: four hearts by the car at its top
  speed, six by a boost, against the driver's name; the vehicle loses a fifth of its speed. In
  creative, one is thrown and not hurt; a spectator goes through.
- Lights: headlights and tail lights on with the engine, the tail lights brighter when the
  driver brakes (Space, or back while going forward). The wheels turn with the speed, the front
  ones and the steering wheel turn with the steering.
- The body rides on springs: it squats as it speeds up, dives as it brakes, leans out of a turn
  and is jolted by a step, then settles.
- The people inside, as everybody sees them: sitting straight in their place, facing the front
  and leaning with the body as it is drawn; the head where they really look, as far as a neck
  turns; the driver's hands on the wheel, going round with it, the passengers' on their knees (or
  as the game has them when they hold something); everyone pushed back, forward or aside as the
  vehicle speeds up, brakes and turns, the head nodding a little more.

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

- A vehicle is an entity type of its own made from the cat's class (`template: "minecraft:cat"`;
  the game's cat has no `minecraft:scale`, so its box stays a cat's), silent, its AI goals
  removed, with no gravity and no collisions of the game's (`noPhysics`), and sent to players up
  to 160 blocks away (`set_tracking_range`, as a boat; a cat is sent up to 128). Each tick,
  after the level's tick, the server works out where it goes (`src/physics.rs`) and gives it
  that velocity, which the game applies the next tick, smoothly on every client like any mob.
- The places are invisible entities (`vehicles:seat`) riding the vehicle in order, at the points
  of its type's `passenger_attachments`; the players ride the seats, so the game carries them
  with the vehicle, without lag between it and its passengers.
- `src/physics.rs`: the vehicle's footprint (a turned rectangle), its speed and steering, the
  blocks and other vehicles it runs into, climbing a step up to its height (`step`) a bit each
  tick, up a ramp before it (so it rises smoothly without stopping), sliding along walls, following the ground down and falling.
  Water slows it down. Everything there is tested without the game.
- `src/seats.rs`: the places: the look of a player turned into the vehicle's frame, the door or
  place it aims at (the first door, shut or open, or free place behind an open door it goes
  through, else the body), which place a seat is from where it sits (the client doesn't know
  the seats' order), where to get out.
- `src/doors.rs`: how a door moves as it opens (turned about its hinge, slid back or lifted),
  the same for the renderer and for a look, which meets an open door's panel where it is.
- `src/quality.rs`: the stars, their odds and the chance to start.
- `src/boost.rs`: the boost's clock (1.5 s, then 20 s to charge), the server's and the driver's
  gauge's; `Handling::boosted` and `limit` in `src/physics.rs`.
- `src/solid.rs`: the vehicle as people on foot meet it, tested without the game: its two boxes
  (`Spec::solids`, the lower body and the cabin), and what they do to someone over a tick, worked
  out in the vehicle's frame from where both were a tick ago, so nobody is passed through:
  stopped, standing and carried (a grip of 0.06 blocks a tick per tick), found inside and led
  out the shortest free way; the damage and the throw of a hit.
- `src/afoot.rs`: the window's own player. The game lets each client move its player and only
  checks it, so its collisions are the client's, right after the player's own move
  (`player_tick_post`), against the vehicles it sees: nothing comes back from the server to
  jolt it. A hit is told to the server. The game kicks who hovers for 80 ticks and knows no
  ground on a vehicle: once a second, the player standing there falls 0.08 blocks for a tick,
  never drawn, which ends that count.
- `src/crowd.rs`: the server's side: the mobs, met as the client meets its player; the players
  hit, hurt and thrown; the falls that end on a vehicle. A vehicle standing alone looks around
  four times a second only.
- `src/ride.rs`: what each client works out from what it sees of a vehicle tick after tick: the
  wheels' roll and steering, the body on its springs (`Sway`), and how someone sits (`seated`).
- `src/people.rs`, `src/turn.rs`: the people seated, posed each frame over the game's sitting:
  the whole model turned and moved onto the vehicle as it is drawn this frame, then the head,
  the arms, the legs. The *Animations* mod leaves a rider alone, so it is the same with it.
- `src/data.rs`: what a vehicle keeps (kind, quality, key, locked, colour, engine, open doors,
  braking, boosting), in an
  attachment saved with the entity and synced to clients, and in the item's `custom_data` when
  picked up; the keys' data; the 16 dyes' colours.
- `src/boot.rs`: the boot. Its contents are a second attachment of the vehicle (`vehicles:boot`,
  saved like a chest's items, never sent), which the vehicle answers `ENTITY_ITEMS` with. A
  click on the back opens a chest menu (`open_menu`) after the level's tick, whose slots are
  backed by that handler (`back_mod_menu_slots`): the game moves the stacks in a transaction,
  so two menus on one boot take from the same slots and nothing is copied. The server watches
  the menus open each tick (too far, locked, vehicle gone: closed; a change shown to the
  others; the last one closed: the boot shuts). Picking the vehicle up closes them, takes the
  contents out and drops them.
- `src/server.rs`: placing, picking up, clicks, keys, engines, the horn, driving, getting in and
  out, the boot opened and watched. A door or place clicked comes from the client, which aimed
  with its own look: the server checks it (within reach, riding nothing, unlocked, the place
  free and its door open) and does it, without guessing the look again. Our entities are listed as they join and leave their level;
  summoning or removing one calls those hooks back at once, so they only touch that list.
- `src/client.rs`: the driver's keys (sent when they change, and once a second), the horn and
  engine keys, the number keys while seated, the view (first person on getting in, turned
  with the vehicle every frame in `render_frame_pre`, F5's distance), the engine sounds, the
  door or place looked at (worked out again every frame, with the look and the vehicles as they
  are drawn, against every vehicle within reach, not only the one the game's crosshair is on),
  outlined, and a right click on it sent to the server instead of the game using it, and what
  the renderer reads (doors swinging over five ticks).
- `src/render.rs`: the boxes of `src/shapes.rs`, the body tinted with the vehicle's colour, the
  lights full bright when the engine runs, the wheels turning and the front ones steering, the
  steering wheel, the doors turning about their hinges (or sliding, or lifting).
- `src/camera.rs`: F5, behind or in front: how far from the eyes the view goes to be the
  vehicle's length plus two blocks from its middle, whatever the place and the look.
- `src/far.rs`, `src/models.rs`: the vehicles the game leaves out. It draws a vehicle as the cat
  it is made from: it drops it once that cat's little box leaves the screen, even with half the
  vehicle still on it, and past the distance it draws a cat at (60 blocks at a render distance
  of 12). The renderer notes the vehicles it is asked to draw; after it, the others up to
  160 blocks away (as far as they are sent) are drawn again as copies of their parts' block models, which the game culls
  by their own bounds. The models (`assets/vehicles/models/vehicle/`) are made from
  `src/shapes.rs` by the tests (`VEHICLES_WRITE_MODELS=1 cargo test` writes them again).
- `src/proto.rs`: the two messages to the server: `vehicles:input` (the driver's keys, one byte)
  and `vehicles:act` (horn, engine, boost, move to place n, one's own door; from outside, a
  door or a place of a vehicle, by its entity id, or that it ran into them and how fast: the
  server takes no more than the speed it had).

Hooks and calls used, as the pinned SDK documents them (`horizon-mod-vocab`, under `src/`):

| What | Where |
|---|---|
| The vehicle and seat types: `data/vehicles/horizon/entity_type/*.json` (`template`, `attributes`, `sounds`, `passenger_attachments`), as `docs/modding/src/how-to/content-mods.md` describes; sent farther with `EntityRef::set_tracking_range` | `host/entities.rs` |
| Driving after each level's tick: `level_tick_post`; acts left over dropped in `server_tick` (`ServerTickEnd`) | `hooks/level_tick_post.rs`, `hooks/server_tick.rs` |
| Our entities followed: `entity_join_level`, `entity_leave_level` | `hooks/entity_join_level.rs`, `hooks/entity_leave_level.rs` |
| Getting off, and refusing other riders: `entity_mount` | `hooks/interaction_key_mapping_triggered.rs` |
| A right click on a door or place, or seated, taken from the game on the client: `interaction_key_mapping_triggered` (the use key, main hand, cancelled, the hand swung on a press); what is held, `LivingRef::hand_item`, `ItemResource::use_duration` | `hooks/interaction_key_mapping_triggered.rs`, `host/living.rs`, `content/resource.rs` |
| Clicks on a vehicle with the key or a dye: `entity_interact_specific` (the acting player from `players().acting_player()`), `entity_interact` (the client's answer, and the same click again) | `hooks/entity_interact_specific.rs`, `hooks/entity_interact.rs` |
| Placing, and the key on a block or in the air: `right_click_block`, `right_click_item`, both cancelled with `InteractionResult::Success` | `hooks/right_click_block.rs`, `hooks/right_click_item.rs` |
| Never hurt, never dropping anything: `living_incoming_damage`, `attack_entity`, `living_drops`, `living_experience_drop` | `hooks/entity_leave_level.rs`, `hooks/attack_entity.rs`, `hooks/living_drops.rs`, `hooks/living_experience_drop.rs` |
| A player leaving gets out first (else the game would save the vehicle with them): `player_logged_out` | `hooks/player_logged_out.rs` |
| Key copies: `prepare_item_craft`, the grid read with `PlayerRef::container_menu` | `hooks/prepare_item_craft.rs`, `host/players.rs` |
| Moving the vehicle: `EntityRef::set_no_physics`, `set_no_gravity`, `set_velocity`, `set_rotation`, `set_head_yaw`; its goals removed with `MobRef::remove_goal` | `host/entities.rs`, `host/mobs.rs` |
| The world around: `LevelRef::collision_boxes`, `has_collisions`, `entities_in`; `EntityRef::fluid_heights` | `host/levels.rs`, `host/entities.rs` |
| On foot, the player: `player_tick_post` (client), `move_local_player_by`, `set_local_player_velocity`, `set_local_player_on_ground`; sneaking on a vehicle, `player_stays_on_ground_surface` (no mod-made entity collides turned: `player_entity_collisions` are straight boxes) | `host/client_motion.rs`, `host/players.rs`, `hooks/player_stays_on_ground_surface.rs` |
| On foot, the mobs and the hits: `entities_in`, `EntityRef::previous_position`, `displace`, `set_velocity`, `hurt` (`minecraft:fly_into_wall`), `reset_fall_distance`; `PlayerRef::set_velocity` | `host/levels.rs`, `host/entities.rs`, `host/players.rs` |
| The outline: the look from `EntityRef::eye_position` (the view's camera in the first person) and `rotation`; `crosshair_target` (a block or another entity before the vehicle wins); `submit_custom_geometry` with `WorldDrawContext::lines`, `quads` and `text` | `host/entities.rs`, `host/client_view.rs`, `client/world_draw.rs` |
| Seats: `ServerHost::summon`, `EntityRef::start_riding` (forced), `stop_riding`, `passengers`, `vehicle`, `teleport_to`, `set_invisible` | `host/entities.rs` |
| The vehicle's data: `AttachmentType` (`sync: true`), `get_existing`, `set` on `Holder::Entity` | `horizon-mod-runtime/src/attachments.rs` |
| The boot: its contents in an `AttachedItems` (`ITEM_STACKS`, `sync: false`) answering `ENTITY_ITEMS` for the vehicle (`Registrar::entity_capability_before_game`); a chest menu (`ServerHost::open_menu`, `menu`, `close_menu`, `menu_closed`) whose slots are that handler (`PlayerRef::back_mod_menu_slots` with `MenuSlotPlace::EntityItems`); what falls with `LevelRef::spawn_item` | `content/attached_storage.rs`, `entity/entity_capability.rs`, `parts/entities.rs`, `host/menus.rs`, `hooks/menu_closed.rs`, `host/players.rs`, `item/menu_slot_place.rs` |
| Items: `ItemStack::apply_components` (`minecraft:custom_data`), `PlayerRef::give_stack`, `inventory_slots`, `set_inventory_slot`; tooltips with `item_tooltip` | `item/item_stack.rs`, `host/players.rs`, `hooks/item_tooltip.rs` |
| Sounds heard by all: `LevelRef::play_sound` (the vehicle is silent, so the entity's own sounds would not play) | `world/types.rs` |
| Keys: `Registrar::register_key_mapping` (in Controls), `consume_click`, `mod_key`, `mapping("key.forward")`...; the number keys taken with `key_mapping_pre` | `parts/key_mappings.rs`, `host/client_input.rs`, `hooks/key_mapping_pre.rs` |
| The view turning: `set_local_rotation`; first person on getting in: `camera_type`, `set_camera_type`; F5's distance: `camera_distance`; messages: `show_action_bar` | `host/client_view.rs`, `hooks/camera_distance.rs` |
| The engine: `play_local_sound` (looping, positioned), `SoundRef::fade`, `set_position` | `host/effects.rs` |
| Drawing: `register_entity_renderers`, `EntityRenderer::submit`, `BlockEntityDrawContext::model_part`, `rotate_about`, `scale`, `set_light`; models from `MeshDefinition`, `CubeListBuilder::add_box_faces`, `LayerDefinition::bake_root` | `hooks/register_entity_renderers.rs`, `client/entity_renderers.rs`, `host/draw.rs`, `client/model_layers.rs` |
| Client ticks: `client_tick_post`, `client_disconnecting` | `hooks/client_tick_post.rs`, `hooks/client_services.rs` |
| The people seated: `set_player_pose` (`PlayerBodyPose::set_root`, `set`, `set_bend`) | `client/player_body_pose.rs` |
| The boost: its flames, `particle_key`, `add_particle`; its gauge, `render_gui_post` (`Corners`); its sound, `LevelRef::play_sound` (vanilla's fire charge and rocket) | `parts/particles.rs`, `host/effects.rs`, `hooks/render_gui_post.rs` |
| Messages: `payload_handlers`, `send_payload_to_server` | `payload/registrar.rs`, `host/payloads.rs` |
| The vehicles left out: `standalone_models`, `model_baking_completed`, `render_assets().model`, `WorldDrawContext::draw_model_instances`; the light: `LevelRef::brightness` | `hooks/standalone_models.rs`, `client/model_instance.rs`, `host/levels.rs` |

## Files

- `assets/vehicles/textures/`, `src/shapes.rs`: drawn and written by
  `scripts/dessiner-vehicules.py` (the boxes and their pixel art together, so they always match).
- `assets/vehicles/models/vehicle/`: written from `src/shapes.rs` by
  `VEHICLES_WRITE_MODELS=1 cargo test` (after the script).
- `assets/vehicles/sounds/`: synthesised by `scripts/sons-vehicules.py` (starter, coughing,
  engine loop, engine stopping, two horns, lock, unlock, locked door, door opening and
  shutting), no samples; needs `oggenc`.

```sh
scripts/sdk.sh both/vehicles
cd both/vehicles && cargo test
```

## Limits

- The server drives: the driver feels their ping between a key and the vehicle's answer, and
  other players see it with the game's usual smoothing of mobs.
- On foot, someone's box is taken turned with the vehicle: a corner of the game's straight box
  may go 0.1 block into its side. Open doors stop nobody.
- Others see who stands on a vehicle a tick late on it, and the game tells them they are in the
  air. An anticheat that checks the ground, or the player's moves, would not know the vehicle.
- A client says itself that it was hit: one that lies is never hurt by a vehicle.
- The game's own box of a vehicle is a cat's, in its middle, plus its seats' (a cat's each, at
  the places). The doors and places don't need it (the client aims with its own boxes), but a
  dye, and the key sneaking (to pick it up), go the game's way: on those boxes only (the key
  locks and unlocks from anywhere). The game knows a box of a vehicle's size (`width` and
  `height` in the entity type: 1.9 × 1.5 for the car, 2.25 × 1.75 for the minibus, below the
  eyes of the people seated, kept in `kind.rs`' tests), but the official launcher (0.2.109)
  refuses them; they come back once one knows them.
- A look into a vehicle meets its doors and places, not its walls: a free place whose door is
  open can be picked through the window beside it. Its body (hood, roof) takes a right click
  and does nothing.
- A block in the way is seen as the game sees it (its crosshair, up to its reach): a vehicle
  up to 6 blocks away behind a wall farther than that reach can still be clicked.
- In the boot, the game moves a click (left or right) and a shift-click; a drag, a number key, a
  double click or a throw (Q) does nothing there (the SDK leaves them to the mod). Alone in a
  world of one's own (no server), there is no chest menu: the boot only opens and shuts.
- Being a cat underneath, creepers and phantoms keep away from it.
- The windows are clear holes; the headlights don't light the ground.
- Where the game leaves a vehicle out (half off the screen, or far), its copies have no shadow
  and the light of the block above its feet.
- A key keeps the colour its vehicle had when it was made; the plate still names its vehicle.
- The engine's pitch rises in five steps with the speed, not continuously (a playing sound's
  pitch can't change).
- The body leans and the people sway as each client sees the vehicle move (it can't feel the
  driver's keys): a tick or two after the driver.
- Left Ctrl is sprint's key too: both work, sprint on foot and the boost at the wheel (a mod's
  key hears its presses beside the game's own).
