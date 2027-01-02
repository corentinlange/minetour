# Police

Police officers who come when a player calls them, and more services a phone can reach: a
delivery courier, a brass band and the happening; and the Fanfareball, to catch one's happening
band and let it out again. Installed on the server and on each player's game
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
- They have 30 health (15 hearts) and can be killed: a killed officer drops little (below) and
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

### The happening

Needs the `instruments` mod (on the server and the players' games) and a number in the settings:
none by default.

- A brass band in red marching jackets (white braid, gold buttons, black trousers, some in a black
  peaked cap; six outfits, `happening_1.png` to `_6`) appears about 30 blocks away: one musician
  for each part of its tune, every instrument of the `instruments` mod (a tune with two trumpet
  parts brings two trumpeters), each carrying that instrument. They walk to the caller and stand
  facing them, from the caller's left: flute, clarinet, trumpet, mellophone, marimba, alto and tenor
  sax, then the hand percussion, snare drum, sousaphone, bass drum, euphonium, trombone and baritone
  sax. Up to eight stand in an arc 4.5 blocks from the caller; a bigger band makes two rows, the
  high winds and the marimba in front, the drums and the low brass 6.5 blocks away behind them.
- They start as soon as three quarters of them are in place, or after 20 s (the brass band too):
  the last ones join from where they are.
- Then they play the tune `happening_tune` (an `instruments` tune id: a built-in one, or one of the
  server's own in `instruments/tunes/`) once through, each musician their part, through the
  `instruments` mod: its samples (Légendaire instruments, every octave and accessory), its timing,
  the notes coming out of their instruments, their arms playing on the notes, the band's teuf. They
  march on the spot on its beat (with the `animations` mod). A looping tune goes round until
  `happening_seconds`.
- Players nearby join in as with any band (N with an instrument in hand): from the next bar, their
  own part, reading the tune if they don't know it. That band breaks no teuf record.
- Once the tune is over they walk off and vanish.
- Hit one and the music stops at once, for everyone (players who joined in too), and they all run
  off and vanish. Same health and drops as the courier.
- The caller waits five minutes, once they have gone, before calling again.

### The Fanfareball

A brass ball girt with a red braid, a small trumpet bell standing out of it, to catch one's own
happening band, carry it about and let it play again elsewhere.

- **Fanfareball** (two): ` G / CNC / C `, G a gold ingot, C copper ingots, N a note block; in the
  creative tab *Police*. Empty balls stack to 16; a full one doesn't, and shines. Its tooltip
  says what it holds: « Fanfare · Les Saints · 7 musiciens ».
- **Throwing**: right click, as a snowball (also at a musician close by): the arm swings, the
  ball flies spinning end over end, with a throw's sound. One throw every 8 ticks at most.
- **Catching**: an empty ball that hits a musician of the happening **you** called, or lands within
  3.5 blocks of one of them (anywhere on its way: arriving, playing, leaving, running off) stops its music at once for everyone, and the
  whole band shrinks into the ball in a second, a golden beam from each of them to it, with a
  flash. The ball drops at the musician's feet, wobbles three times and goes « clic » (a bell and
  a few notes): the full ball goes to your inventory, or at your feet when it is full. It always
  catches (no chance of failing). The happening is over for you, its usual five minutes to wait
  before calling again. An empty ball that hits anything else (someone else's band, a band let
  out, a mob, a block) drops there as an item.
- **Letting out**: a full ball thrown opens where it lands, with a flash and a fanfare of sounds:
  the musicians grow out of it, each in the outfit they wore when caught, walk to their places in
  front of you as the happening stands (an arc, or two rows for a big band, on the ball's side),
  and play their tune again through the instruments mod, from the start. Players nearby join in
  with N as with any band. While they are out the ball is « in the world »: it is in no
  inventory.
- **Back into the ball**: the band shrinks back into its ball, a beam to its owner (the one who
  threw it), and the ball goes to the owner's inventory (at their feet when it is full), when:
  - the tune is over (a looping tune: after `happening_seconds`);
  - the owner right-clicks one of the musicians (recalling them);
  - anyone hits one of them: the music stops at once, and the hit does no harm;
  - the owner goes more than 64 blocks away, or to another dimension;
  - the owner leaves the game: the ball waits for their next login (below);
  - they are all gone (killed by a command, say).
  The owner is told why, in the chat.
- **One band out per player**: a full ball thrown while one's band is out (or a full ball of
  one's in the air) is refused, with a word in the action bar.
- **A tune gone from the server** (a server tune removed from `instruments/tunes/`): the ball
  doesn't open (« Ce morceau n'est plus sur le serveur ») and comes back to the thrower full,
  for the day the tune is back.
- **Owner**: a full ball can be given, dropped, traded; whoever throws it is its owner from then
  on, and gets it back.
- **Never lost**: a ball out of an inventory (in the air, catching, its band out) is written down
  in the world's folder (`police/fanfareballs.txt`). A ball that can't go back to its owner
  because they are offline waits there, and so does every ball out when the server stops or
  restarts (the musicians are never saved, as the happening's): each is given to its owner at
  their next login (« Ta Fanfareball t'attendait : la voici. »). A ball lost in the air (into the
  void, an unloaded chunk) or still flying after 30 s goes back to its thrower.

## Arrest

With the hub mod and its square in the world, a player who takes `arrest_blows` blows of the baton
(5; 0 for never), each within `arrest_seconds` (8) of the last, from any officer, is taken to the
cell of the hub's police station, and the officers calm down. A button opens the cell. Without the
hub, the officers only hit. With the instruments mod, each arrest counts in the player's stats.

## Reinforcements

A player who keeps hitting officers gets more of them, in waves. Each wave called also makes the
fight longer: `arrest_blows` more blows before the station.

- Each blow that hurts an officer counts once (a sweep too), a blow that kills one counts 3;
  creative and spectator players don't count.
- At 3, 8, 15 and 25 blows a wave of 2, 3, 4 then 6 officers is called; after that, a van of 6 riot
  officers (CRS) every 12 blows. Never a wave without a new blow.
- It appears 5 to 10 s later, about 30 blocks away, says so in the chat, and runs at the attacker.
  Once calm, it leaves at once.
- The van (the `vehicles` mod's minibus, in their colours) appears about 45 blocks away, drives up
  with its siren and lights on, parks some 9 blocks from the attacker (or where it got stuck, or
  after 20 s), and lets its squad out. It drives off once they are back or dead. Nobody can hurt
  it or get in. Without `vehicles`, they come on foot.
- Riot officers have a helmet, a shield and a longer fight in them: `riot_health` (50), 8 points
  of armour, hardly pushed back, and `riot_damage` (5) a blow.
- At most `waves_most` (16) officers around one player, their other patrols included (a wave waits
  for room), and 48 out in all.
- The count starts over after 60 s without a blow, when the player dies, leaves the game or is
  taken to the station. `waves = false`, or `retaliate = false`: no waves.

## What they drop

An officer killed by a player drops, each on its own chance: a **Matraque** (15 %, 5 damage, pushes
back), a **Képi** to wear (12 %), a schmeg of the `bar` mod (4 %), a Kro of the `instruments` mod (4 %).
A riot officer: a **Matraque de CRS** (12 %, 7 damage), a **Casque de CRS** (10 %, 3 armour and 1
toughness), and the same schmeg and Kro. Never any experience.

## Night noise

With the `instruments` mod: players who play music at night (from 13000 to 23000 in the day),
anywhere in the Overworld, disturb the neighbors. Players within 48 blocks of each other are one
place, that follows them. Only players count, not the bands this mod sends. At night the villages of
the `villages` mod look after the music themselves, with their own police.

- After 20 s of music (silences under 30 s don't start the count over), a neighbor shouts at
  those who play there from their window.
- By day too, for those who play ten minutes without a pause (`day_noise`).
- If they still play 10 s later, a patrol comes as for a call, asks them to put the instruments
  away, stays two minutes and leaves. It leaves at once, with a kind word, when the music stops.
- At night, 5 s after they spoke (`noise_strike_seconds`, 0 for never; nor with `retaliate = false`),
  they hit whoever still plays, until the music stops. Enough blows in a row, and it is the station,
  as in any fight.
- Stop after the warning and nobody comes. One such patrol at a time at each place, and no new
  warning there for four minutes after a patrol was called. When nobody can get there, they try again. It doesn't count as the player's own call.

## Settings

`config/police.toml`, beside `server.properties`, written with the defaults on the first start:
`police_number`, `delivery_number` and `band_number` (quoted digits; `number`, as 0.1 named the
police's, is still read), `officers` (1 to 8), `distance` (blocks), `stay_seconds`,
`cooldown_seconds`, `health` (half hearts), `retaliate` (`true` or `false`), `damage` (half hearts
per blow), `anger_seconds`, `arrest_blows` and `arrest_seconds` (see below), `delivery_items` (quoted item ids, comma separated),
`delivery_count`, `delivery_cooldown_seconds`, `band_seconds`, `band_cooldown_seconds`,
`happening_number` (quoted digits, `""` for no happening, the default), `happening_tune` (a quoted
tune id, `"saints"` by default), `happening_seconds` (the longest it plays, 600 by default) and
`happening_cooldown_seconds` (300),
`night_noise` and `day_noise` (`true` or `false`), `day_noise_seconds`, `noise_warn_seconds`, `noise_patrol_seconds`, `noise_strike_seconds`,
`noise_silence_seconds`, `noise_stay_seconds`, `noise_cooldown_seconds`, `waves`
(`true` or `false`) and `waves_most` (0 to 48; see above), `riot_health`, `riot_damage`. Two services can't share a number. A number is matched as
dialed, leading zeros included: `"0000"` is reached by 0000, not by 0. The phone never gives a
player a service's number (it gives a new one to a player who had it).

For example, a server's own happening:

```toml
happening_number = "0000"
happening_tune = "you_and_me"
```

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

The happening (`src/happening.rs`) has an entity type per instrument (`police:happening_trumpet`...)
and six skins the client picks by entity id. Once its musicians stand by the caller, the server asks
the `instruments` mod to start a band of them (`instruments::start_band`, their entity ids and
parts, `trumpet_2` for a tune's second trumpet part, from `instruments::tune_part_names`): that mod's server keeps it as a session like a players' band, and every client around
plays the parts against the game time. Its client tells this mod's renderer when each musician plays
a note (`instruments::band_play`), for the arms and the march. A hit, or the musicians leaving,
ends that band at once (`instruments::stop_band`): every client stops its notes.

The Fanfareball (`src/ball.rs` without the world, `src/balls.rs` in it, `src/ball_look.rs` on the
client) is an item of this mod (`police:fanfareball`, on paper's template, so it does nothing of
its own) and two thrown entity types on the snowball's template: `police:fanfareball` flying and
`police:fanfareball_landed` on the ground (a thrown type names its own item, one type per item:
the landed one has `police:fanfareball_landed`, never given). A right click (`right_click_item`, or
`entity_interact` on a musician) throws it with `spawn_projectile_from_rotation`, as a snowball
(power 1.5): the game moves it and the client flies its copy smoothly. Its impact
(`projectile_impact`, with `hears_projectile_impacts`) is cancelled and the ball removed at once;
after the level's tick the server sees what it met. A full ball keeps its band in its
`minecraft:custom_data` (`fanfare`: the tune's id and name, the owner's UUID, each musician's
part and outfit), with `max_stack_size` 1 and a glint. Shrinking and growing are the musicians'
`minecraft:scale` attribute, set every tick (the client draws them at that scale); the beams are
golden `minecraft:dust` particles along a line, the flashes `minecraft:end_rod`, the « clic »
`minecraft:note` and vanilla sound events (note block bell and hat, beacon, firework, snowball
throw, trapdoor). The ball on the ground draws its drop and wobbles from its age: it is summoned
at the hit, so its age is the capture's time (`ball::wobble`, three wobbles, a constant), and the
server plays each wobble's sound and the « clic » on the same timeline. The musicians let out
are the happening's entity types; the server tells the clients around which outfit each wears
(payload `police:outfits`, at once and every 2 s), since their skin would otherwise go by their
new entity id. Their hits are cancelled in `living_incoming_damage` and send the band back. The
band plays through `instruments::start_band`, as the happening does; `instruments::tune_name`
gives the tune's name for the tooltip. The ledger (`ball::Ledger`) is a line per ball out:
owner, tune, name and musicians, or `-` for an empty ball; written whole (a temporary file
renamed) at most every half second when it changed, and when the server stops.

The ball's textures (`textures/entity/fanfareball.png`, the net of the model's four boxes, and
`textures/item/fanfareball.png`) are drawn by `scripts/dessiner-fanfareball.py`.

## Limits

- The Fanfareball has not been tried in a game yet: its rules, its data, its timelines and the
  ledger are tested without it; the throw, the impacts, the scales, the particles, the outfits'
  payload and the drawing are not.
- The ball on the ground wobbles by its age on each client: a player who comes into view during a
  capture sees it wobble late.
- A ball a server can't write its file for (no world folder) is still handed back while the server
  runs, but a restart loses the balls out.
- After a crash (no clean stop), a ball handed back in the last half second before it may be in
  the ledger still, and given again at the next login.
