# Police

Police officers who come when a player calls them, and more services a phone can reach: a
delivery courier and a brass band. Other bands pass through the towns now and then, and the
Fanfareball catches one and lets it out again. Installed on the server and on each player's game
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

### The bands that pass through

Needs the `instruments` mod (on the server and the players' games), and towns: the French villages
and towns of the `villages` mod, or the square of the `hub` mod.

- Every 7 days, plus 0 to 3 drawn at random, around noon, a band comes to a town where a player is
  (drawn among the players in a town), plays one tune and leaves. With nobody in a town from noon
  to three, it waits for the next noon someone is there. The day it comes is kept in the world's
  folder (`police/tour.txt`): a restart or a night slept through neither loses it nor brings two.
- Players within 96 blocks read « Tiens, on entend une fanfare au loin… ».
- One musician for each part of its tune, every instrument of the `instruments` mod (a tune with
  two trumpet parts brings two trumpeters), each carrying that instrument, in a marching jacket of
  the band's colour (white braid, gold buttons, black trousers, some in a black peaked cap; six
  outfits). They appear about `distance` blocks away, where they can walk from, out of the players'
  sight if they can, and walk to the middle of the town, or close to it where there is room.
- They stand from left to right: flute, clarinet, trumpet, mellophone, marimba, alto and tenor sax,
  then the hand percussion, snare drum, sousaphone, bass drum, euphonium, trombone and baritone sax.
  Up to eight stand in an arc; a bigger band makes two rows, the high winds and the marimba in
  front, the drums and the low brass behind them.
- They start as soon as three quarters of them are in place, or after 45 s: the last ones join from
  where they are.
- Then they play the tune once through, each musician their part, through the `instruments` mod: its
  samples (Légendaire instruments, every octave and accessory), its timing, the notes coming out of
  their instruments, their arms playing on the notes, the band's teuf. They march on the spot on its
  beat (with the `animations` mod). A looping tune goes round until `happening_seconds`.
- Players nearby join in as with any band (N with an instrument in hand): from the next bar, their
  own part, reading the tune if they don't know it. That band breaks no teuf record.
- Hit one and the music stops at once, for everyone (players who joined in too), and they all run
  off and vanish. Same health and drops as the courier.

#### Adding a band

A file per band in the server's folder, `police/fanfares/<id>.toml` (`<id>`: small letters, digits
and `_`):

```toml
name = "La Marche bleue"          # the name the players read
tunes = ["you_and_me", "saints"]  # it plays one of them, drawn at random
jacket = "#2050C8"                # its jackets; red without this line
musicians = 8                     # at most; everyone its tune needs without this line
parts = ["trumpet", "trumpet_2"]  # only these parts of its tune; all of them without this line
```

Then `/fanfare recharger`: no restart, nothing to update on the players' games. The tunes are ids
of the `instruments` mod, built-in ones or the server's own in `instruments/tunes/`, which
`/instruments recharger` reads again. A file with a mistake is named in the answer, with the line
and what is wrong: its band stays as it was, the others are read. A band none of whose tunes are on
the server doesn't come.

Without any file, one band in red plays `happening_tune`. With several, the same one never comes
twice in a row.

#### Commands

For operators (level 2), and the console:

- `/fanfare venir [id]`: a band comes now, that one or any, to the town the operator is in, or to
  where they stand out of a town; from the console, to a town with a player in it. The next one
  still comes on its day.
- `/fanfare prochaine`: when the next one comes.
- `/fanfare recharger`: reads `police.toml` and the bands' files again.

### The Fanfareball

A brass ball girt with a red braid, a small trumpet bell standing out of it, to catch a band
that passes through, carry it about and let it play again elsewhere.

- **Fanfareball** (two): ` G / CNC / C `, G a gold ingot, C copper ingots, N a note block; in the
  creative tab *Police*. Empty balls stack to 16; a full one doesn't, and shines. Its tooltip
  says what it holds: « Fanfare · Les Saints · 7 musiciens ».
- **Throwing**: right click, as a snowball (also at a musician close by): the arm swings, the
  ball flies spinning end over end, with a throw's sound. One throw every 8 ticks at most.
- **Catching**: an empty ball that hits a musician of a passing band, or lands within 3.5 blocks of
  one of them (anywhere on its way: arriving, playing, leaving, running off) stops its music at
  once for everyone, and the whole band shrinks into the ball in a second, a golden beam from each of them to it, with a
  flash. The ball drops at the musician's feet, wobbles three times and goes « clic » (a bell and
  a few notes): the full ball goes to your inventory, or at your feet when it is full. It always
  catches (no chance of failing). An empty ball that hits anything else (a band let out, a mob, a
  block) drops there as an item.
- **First come, first served**: the first ball to land has the band. Another one that lands within
  16 blocks meanwhile comes back to its thrower, empty.
- **Letting out**: a full ball thrown opens where it lands, with a flash and a fanfare of sounds:
  the musicians grow out of it, each in the outfit they wore when caught, walk to their places in
  front of you as a passing band stands (an arc, or two rows for a big band, on the ball's side),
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
  restarts (the musicians are never saved): each is given to its owner at
  their next login (« Ta Fanfareball t'attendait : la voici. »). A ball lost in the air (into the
  void, an unloaded chunk) or still flying after 30 s goes back to its thrower.

## Arrest

With the hub mod and its square in the world, a player who takes `arrest_blows` blows of the baton
(5; 0 for never), each within `arrest_seconds` (8) of the last, from any officer, is taken to the
cell of the hub's police station, and the officers calm down. The cell opens after 20 seconds. Without the
hub, the officers only hit. With the instruments mod, each arrest counts in the player's stats.

## Smoke and stones

All angry officers use them: patrols, reinforcements, riot officers, the night's patrols.

- **Smoke**: after 25 s on the same player without an arrest (`smoke_seconds`; landing blows
  doesn't start the count over), one of them who sees the player out of reach stops, raises an arm and throws a smoke canister a
  little ahead of the player. It hisses and makes a cloud 4 blocks around for 10 s. Everyone in it,
  chased or not, sees two or three blocks ahead through a grey fog (blindness) and walks a bit
  slower (slowness I); both are gone a second and a half after they leave it. It takes no health
  and does nothing to the officers, the animals and the villagers. One canister at a time for each
  player chased, and 30 s between two (`smoke_cooldown_seconds`).
- **Stones**: an officer who sees the player but has no way to them (a roof, a pillar, a ditch) for
  4 s (`stone_seconds`) steps back and throws stones, one every 3 s each, one every 2 s in all on
  the same player. A stone takes half a heart (`stone_damage`) and pushes a little, enough to fall
  from a narrow perch. It always leaves half a heart (the fall may not), doesn't count towards the
  arrest, and only hurts the player it is for: it flies through anyone else. Moving dodges it.
- Nobody in creative or spectator is touched. Nothing breaks or burns, and nothing is saved with
  the world: a restart leaves no canister and no cloud.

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
`fanfare_days` (days between two passing bands, 7; 0 for none), `fanfare_random_days` (up to this
many more, 3), `fanfare_hour` (0 to 23, 12), `happening_tune` (a quoted tune id, `"saints"` by
default: what the band plays when `police/fanfares/` has none), `happening_seconds` (the longest a
passing band plays, 600),
`night_noise` and `day_noise` (`true` or `false`), `day_noise_seconds`, `noise_warn_seconds`, `noise_patrol_seconds`, `noise_strike_seconds`,
`noise_silence_seconds`, `noise_stay_seconds`, `noise_cooldown_seconds`, `waves`
(`true` or `false`) and `waves_most` (0 to 48; see above), `riot_health`, `riot_damage`,
`smoke_seconds` and `stone_seconds` (0: no smoke, no stones), `smoke_cooldown_seconds`, `stone_damage`
(0 to 2 half hearts; at 0 they only push). Two services can't share a number. A number is matched as
dialed, leading zeros included: `"0000"` is reached by 0000, not by 0. The phone never gives a
player a service's number (it gives a new one to a player who had it).

`happening_number` and `happening_cooldown_seconds`, from before 0.2.18, are ignored: no number
brings a passing band any more.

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

A passing band (`src/passing.rs`, `src/happening.rs` for where they stand and what they play) has an
entity type per instrument (`police:happening_trumpet`...) and six skins, whose jackets are textures
of their own (`happening_N_jacket.png`, in white and grey) the client tints with the band's colour.
When it comes is `src/tour.rs`, the bands' files `src/fanfares.rs`, both without the world.
`villages::town_at` and `hub::square_at` give the towns; `spot::stage` finds the place to play and
`spot::reach` where they can walk from. Once in place, the server asks the `instruments` mod to
start a band of them (`instruments::start_band`, their entity ids and parts, `trumpet_2` for a
tune's second trumpet part, from `instruments::tune_part_names`): that mod's server keeps it as a
session like a players' band, and every client around plays the parts against the game time. Its
client tells this mod's renderer when each musician plays a note (`instruments::band_play`), for the
arms and the march. A hit, or the musicians leaving, ends that band at once
(`instruments::stop_band`): every client stops its notes.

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
part and outfit, the band's name and colour), with `max_stack_size` 1 and a glint. Shrinking and growing are the musicians'
`minecraft:scale` attribute, set every tick (the client draws them at that scale); the beams are
golden `minecraft:dust` particles along a line, the flashes `minecraft:end_rod`, the « clic »
`minecraft:note` and vanilla sound events (note block bell and hat, beacon, firework, snowball
throw, trapdoor). The ball on the ground draws its drop and wobbles from its age: it is summoned
at the hit, so its age is the capture's time (`ball::wobble`, three wobbles, a constant), and the
server plays each wobble's sound and the « clic » on the same timeline. The musicians let out
are a passing band's entity types; the server tells the clients around which outfit and which
colour each wears, for a passing band too (payload `police:clothes`, at once and every 2 s). Their hits are cancelled in `living_incoming_damage` and send the band back. The
band plays through `instruments::start_band`, as a passing band does; `instruments::tune_name`
gives the tune's name for the tooltip. The ledger (`ball::Ledger`) is a line per ball out:
owner, tune, name and musicians, or `-` for an empty ball; written whole (a temporary file
renamed) at most every half second when it changed, and when the server stops.

The ball's textures (`textures/entity/fanfareball.png`, the net of the model's four boxes, and
`textures/item/fanfareball.png`) are drawn by `scripts/dessiner-fanfareball.py`.

The canister and the stone (`src/throwing.rs` without the world, `src/missiles.rs` in it,
`src/missile_look.rs` on the client) are thrown entity types on the snowball's template too, their
impact cancelled as the ball's. An officer who can't strike asks for a path every 2 s at most, 8
searches a tick for all of them, and only looks for a clear line when about to throw. The cloud is
counted twice a second: its puffs (`police:fumes`, `assets/police/particles/fumes.json`), and the
effects of those inside, whose clients turn blindness's black fog grey (payload `police:smoked`).
Textures by `scripts/dessiner-fumigene.py`.

## Limits

- A looping tune would go round until `happening_seconds`: give the bands tunes that end.
- The ball on the ground wobbles by its age on each client: a player who comes into view during a
  capture sees it wobble late.
- A ball a server can't write its file for (no world folder) is still handed back while the server
  runs, but a restart loses the balls out.
- After a crash (no clean stop), a ball handed back in the last half second before it may be in
  the ledger still, and given again at the next login.
