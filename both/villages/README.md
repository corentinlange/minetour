# Villages

Bigger villages than the game's own, whose people live by the clock: they work, chat on the
square, have a drink at the bar, go home in the evening and sleep in their beds at night. They
stop and dance when someone plays music; at night, the noise wakes them, and the police come.
Installed on the server and on each player's game (`side = "both"`): residents and officers are
entity types of this mod, drawn by the client as people.

## The villages

- A structure of this mod, `villages:bourg`, in the biomes where the game puts its villages
  (plains, desert, savanna, taiga, snowy plains), one style each, and a French one for half of
  those in plains and meadows and all of those in sunflower plains (see below). Four regions of
  56 × 56 chunks in five get one (`structure_set/bourgs.json`, `structure::CHANCE`), never within
  10 chunks of a game village. Sizes 1, 2 and 3 come four, four and three times in eleven
  (`structure::SIZES`); the French style also has its towns, sizes 4 and 5, twice each in
  fifteen.
- Each region's place is in its first 24 × 24 chunks, so two places of this mod are always 33
  chunks (528 blocks) apart or more. A grande ville goes only where none of the eight regions
  around can put a place within 800 blocks (`spread::roomy`); elsewhere it is a size 3 bourg. The
  tests in `src/spread.rs` work the places out as the game does and check both distances.
- Worlds made before keep their villages: those already found stay where they are; the new
  numbers only place the ones in land still to come.
- A square in the middle (a fountain, benches, lanterns, a tree), four streets out of it and cross
  streets, as long as the land lasts: no street goes out over a lake. Then, along the streets,
  closest to the square first: the bar, the police station (sizes 2 and up), shops, houses (9, 15,
  22, 44 or 70) and fields. Steep or wet ground is left empty; a village with fewer than 8
  buildings isn't built.
- Each place has a French name of its own, from its plan (`src/names.rs`): Roquebrune,
  Saint-Cyr-sur-Loire, Castelnau-la-Gaillarde… Walking in shows it above the hotbar.
- Every resident has a bed. A house sleeps two, a big house four; the station has two beds for
  its officers.
- Each house has a chest at the back, between the beds: bread, apples, candles, paper, now and
  then an emerald (`loot_table/chests/house.json`), rolled once, when it is first opened. With the
  instruments mod, an old score in about two houses in seven. Houses already in the world stay as
  they were.
- Everything is built with the game's blocks, in the style's woods and stones; the French style
  adds blocks of this mod.

## The French style

- Around the square, always: the church (a nave with stained glass, a bell tower, a slate spire
  and its rooster), the PMU, the mairie-école and the supérette. Then the bakery, the police
  station (sizes 2 and 3) and a grocer's, and houses of plaster and cut stone, with shutters,
  geraniums, chimneys and roofs of tile or slate.
- On the square: plane trees, a fountain, benches, a war memorial, a pétanque pitch, street lamps.
- It is a structure of its own, `villages:bourg_french`, so a village is French from the start or
  never: those already found or built keep their style, and the numbers saved in their markers
  didn't change.
- Its 31 blocks (signs, shutters, awnings, zinc counter, shelves, fridge, bistro chairs…) are in
  the creative tab "Village français", drawn by `scripts/dessiner-bourg.py`. Their front turns to whoever puts
  them down; the three blocks of a sign go from left to right.

## The towns

The French style's sizes 4 and 5: a ville (44 houses) and a grande ville (70), on a bigger square.

- A cathedral instead of the church (`src/town.rs`): two towers with their bells, slate spires and
  a clock, a rose window over the doors, a nave on pillars with pews and a lamp hanging over the
  aisle, a choir and its altar.
- Covered halles on the square: open on all sides, posts and beams under a tile roof, two rows of
  stalls, two shopkeepers.
- A cours from the square: a street eleven blocks wide between two rows of plane trees, with
  lamp posts, benches and a fountain halfway.
- More shops along the streets: bakeries, bars, supérettes and grocers (5 in a ville, 9 in a
  grande ville), each with its staff. Half the houses are townhouses, two floors and a balcony.
- A grande ville stands in its ramparts, 104 blocks from the middle every way: walls of stone
  bricks with merlons, towers at the corners, and a gate between two towers where each of the
  four streets goes out.
- The structure's pieces stay within the 8 chunks of its start the game builds around it; the
  ramparts are one piece per side.

## The barman and the cashier

- Right-click the barman of any village's bar, or the cashier of a supérette, while they are at
  their counter: the game's trading screen, for the instruments mod's bottle caps. The barman
  sells pints, kombucha, Kro and schmegs; the cashier Kro by the unit and in packs, cheaper per
  bottle the bigger the pack, and bags of 64 caps for the dearest ones (`src/trade.rs`).
- What they sell comes from the bar and instruments mods; what isn't installed isn't sold.
  Offers run out and come back each day.

## The people

- Each has a name, a look (skin, hair, clothes, from `scripts/dessiner-villageois.py`), a home,
  maybe a job (barman, shopkeeper, farmer, officer), and their own hours, a little off the others'
  and different each day.
- Up around 6 to 7:30. At work from morning to evening (the bar until late). Free time on the
  square (sitting on the benches, chatting in small groups, watching), at the bar or at home, the
  lunch break included. Home again in
  the evening, the light on; in bed from 21:30 to past midnight. So the streets fill in the
  morning, are busiest in the afternoon and are empty at night.
- One officer keeps watch at night. A village without a station still has one officer.
- They open the doors they go through and close them behind them.
- Zombies and raiders leave them alone.
- They walk the animations mod's way when it is installed.

## Music

With the instruments mod installed:

- Someone plays: those within 16 blocks (up to 46 with a hot teuf) stop for a second and a half,
  turn to the player, come closer and stand in a ring at a polite distance, rows behind rows, then
  dance on the beat. Calm with a free player, arms up with a hot teuf.
- They count as dancers for the instruments mod's teuf.
- Four seconds after the music stops, everyone goes back to their day.

## Villes manchées

With the instruments mod installed (0.1.26 or later: it tells which band each player plays in):

- Each tune played in a place (within its radius) adds, for each player of the band, the tune's
  highest teuf there (0 to 100) to their total in that place. Free play adds nothing.
- At 500, the place is theirs: a big title for them (« Ville manchée ! » or « Village manché ! »
  and the place's name), and everyone on the server reads « Pseudo a manché Nom-de-la-ville ! ».
  Each player can manche each place once.
- From then on, walking in shows « … manchée par toi », and now and then a resident close by
  greets them above the hotbar (at most once in three minutes).
- `/village` (or `/village info`), for everyone: the place's name, what it is, its people, and
  « Ta teuf ici : 320/500 de teuf. ».
- The totals are kept in the world's folder, `villages/manche.txt`: written every 30 seconds when
  they change, at once when a place is manchée, and when the server stops. The test music of
  `/village musique` counts for nothing.
- With the screens mod installed, its board « Villes manchées »: who manched how many places.

## At night

- Playing within 20 to 40 blocks (by the teuf) of a sleeper wakes them: lights go on in the
  houses and "Chut !" shows above the hotbar.
- Go on, and the neighbours call the police. The officers on duty walk to the player, warn them
  in the chat, then, five seconds later, strike with the baton every second and a half as long as
  the music goes on: hurt and pushed back while the player has more than three hearts, only
  pushed below. Never toward water, lava, fire or a drop of more than two blocks (nor off a
  pier): the push turns, up to a right angle, or there is none; below three hearts, no push at
  all near danger. Creative and spectator players are left alone.
- With the hub mod and its square set down, five blows, each within eight seconds of the last
  (those that only push count), and the player is taken to the cell of the spawn's police
  station. The police leave them alone for the rest of that music.
- Eight seconds of quiet and the police walk back; forty and the lights go off and the village is
  asleep again.
- The game rule `villages:night_police` (true by default) turns the police off, or
  `/village police on|off`.

## Commands

For everyone:

- `/village` or `/village info`: the place the player is in, and their teuf there.

For operators:

- `/village ici [taille] [style]`: builds a village of size 1 to 3 (2 by default) here, in the
  biome's style or in `plains`, `desert`, `savanna`, `taiga`, `snowy` or `french`; 4 and 5, a
  ville and a grande ville, in the French style.
- `/village poser <x y z> [taille] [style]`: the same, there.
- `/village heure <heure>`: sets the time of day, 0 to 23.
- `/village debug`: what the nearest village is doing, the time each tick takes; above each
  person, what they do.
- `/village musique <secondes> [teuf]`: plays a test music where the operator stands (0 stops).
- `/village police on|off`.

## For other mods

`villages::town_at(dimension, at)` gives the middle of the French village or town the place `at` is
in, while it is loaded: the `police` mod's bands pass through them.

## Performance

- Nothing is computed for a village with no player within its radius plus 48 blocks. Only the
  people near a player are in the world: within 48 blocks (20 for sleepers), at most 32 per village
  (48 in a town) and 64 in all. The others are only a schedule.
- They are sent to the players within 64 blocks only, not the 160 blocks of the wandering trader
  they copy: a player far from the others isn't sent their village.
- People within 24 blocks of a player move every 10 ticks, the others every 40. The schedule, the
  music and the night are decided once a second.
- In a test game with a village of 20 people: 0.05 to 0.07 ms a tick on average, a few ms at the
  worst tick (when the village is found, or many people come out at once).
- People are never saved with the world: after a restart they come back from the village's
  marker, as they were.

## Messages

Two messages, both from the server to the players near the people they are about:
`villages:people` (what each person shown does: standing, sitting, chatting, dancing, asleep and in
which bed) and `villages:swing` (an officer swings the baton). The client sends nothing: every
decision is the server's.
