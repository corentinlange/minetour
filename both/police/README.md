# Police

Police officers who come when a player calls them, and two more services a phone can reach: a
delivery courier and a brass band. Installed on the server and on each player's game
(`side = "both"`): officers, courier and musicians are entity types of this mod, drawn by the
client as people.

- A call (from another mod through `police::dispatch`, or `/police [player]` for operators)
  sends a patrol: four officers appear about 30 blocks away, on solid ground (no water, lava or
  fire; closer when nothing fits that far), and walk to the caller.
- They stand around the caller for two minutes, looking at them, follow if the caller walks
  away, then walk back where they came from and vanish. A caller who leaves the game or the
  dimension sends them away at once.
- They carry a baton. Hit one (by hand, arrow or any other way) and its whole patrol, with every
  officer within 16 blocks, turns on the attacker: they chase them and strike about once a second
  (3 damage, with knockback), until 30 s after the last hit they took, or until the attacker is
  dead, gone, in another dimension or more than 40 blocks away. Then they go back to what they
  were doing, or leave if their stay is over. Players in creative or spectator are left alone.
- They have 30 health (15 hearts) and can be killed: a killed officer drops nothing, no item and
  no experience, and isn't replaced. Once a whole patrol is killed, it counts as having left.
  Falling, suffocating and crowding don't hurt them.
- They can't be led on a lead, put in a boat or traded with. They are never saved with the world:
  a restart leaves none behind.
- Players are sent them within 80 blocks, not the 160 blocks of the wandering trader they copy:
  they come from 64 blocks at most, and the band is heard to 48.
- One patrol per player at a time; once it has left, the player waits a minute before calling
  again.
- Four officers, each with a skin of their own: `assets/police/textures/entity/officer_1.png` to
  `_4`, drawn by `scripts/dessiner-policiers.py`.

### The courier

- A courier in a green and black jacket, an insulated bag on the back, appears about 30 blocks
  away, walks up to the caller, stops in front of them and drops one item at their feet (bone
  meal, lime dye or green dye by default), waits three seconds and walks off.
- Hit, it runs away and vanishes; it never fights back. It has the officers' health, can be
  killed and drops nothing then.
- Once it has gone, the caller waits a minute before ordering again.

### The brass band

- Eight musicians in red or navy uniforms with gold braid and tall plumed shakos (four skins,
  `musician_1.png` to `_4`; trumpets, and two drummers) appear about 30 blocks away, walk to the
  caller and line up in front of them in two rows of four.
- They play "When the Saints Go Marching In" (traditional) for 40 seconds, loud enough to be heard
  about 48 blocks away: trumpets and flute on the tune, guitar chords, bass, snare, hi-hat and bass
  drum, each musician their own part from where they stand (note block sounds, the jukebox
  volume), their arms moving in time. Then they walk off and vanish.
- Hit, they all run away and vanish. Same health and drops as the courier.
- Once they have gone, the caller waits two minutes before calling them again.

## Settings

`config/police.toml`, beside `server.properties`, written with the defaults on the first start:
`police_number`, `delivery_number` and `band_number` (quoted digits; `number`, as 0.1 named the
police's, is still read), `officers` (1 to 8), `distance` (blocks), `stay_seconds`,
`cooldown_seconds`, `health` (half hearts), `retaliate` (`true` or `false`), `damage` (half hearts
per blow), `anger_seconds`, `delivery_items` (quoted item ids, comma separated),
`delivery_count`, `delivery_cooldown_seconds`, `band_seconds`, `band_cooldown_seconds`.

## For other mods

```rust
police::dial(player_uuid, "123"); // None: no service's number
                                  // Some((name, Ok(coming) or Err(why not))), in French
police::is_service_number("123"); // asks only
police::dispatch(player_uuid)?;   // the police, whatever the number
police::number();                 // the police's number
```

## How it works

Each officer type (`data/police/horizon/entity_type/officer_N.json`) copies the wandering trader's
class: a mob with vanilla navigation. The mod takes away its goals but floating and looking at
players, and walks it with `move_to`. The client draws it with a player's model and the type's skin
(a registered entity renderer), its arms and legs swinging with its walk as a player's do, a
baton in its right hand (a box of the model, textured from a free corner of the skin). The damage
hook (`living_incoming_damage`) tells the mod who hit an officer; each angry officer chases with
`move_to` and strikes with `entity_hurt` and `living_swing`, and the server tells the players
around (payload `police:swing`) so their clients swing the baton arm. The courier and the band
are the same kind of mob; what they carry (`gear.png`) is a second set of boxes on the same model
parts. The band's tune is in `src/tune.rs`: each musician plays their part with `play_sound` at
their own position, and the same payload moves their arms on their notes.

With the `animations` mod installed (optional dependency), the client draws them with its model
instead: they walk with bending knees and elbows (`animations::person_pose` and `person_model`),
an arm that holds something keeping the mod's own pose, and what they carry hanging on the parts
where they now stand (`part_poses`). While they play, the musicians march on the spot, knees high,
to the tune's beat (its `fanfare` dance on their legs and hips: a beat every ten ticks, counted
from their age, the band having come all at once). An operator's `/animer pnj <dance>` makes them
dance too.
