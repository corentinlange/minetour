# Cours Jean-Jau

A square for the server to gather on, after Marseille's cours Julien and place Jean-Jaurès: two rows
of tall houses with shutters and tiled roofs, a town hall at the head, a basin with a footbridge,
painted stairs with the metro under them, a market, a bandstand with room to dance in front, and a
shop for each mod, kept by someone who greets you, tells you how their mod works and sells its
things for the instruments mod's bottle caps. Installed on the server and on each player's game
(`side = "both"`): the shopkeepers are entity types of this mod, drawn by the client as people.

## Setting it down

`/hub poser <x y z>` (operators), with the block to stand in at the middle of the square. The mod
waits for the ground to load, **empties a box of 97 × 48 × 97 blocks** (48 to each side, 14 below,
33 above) and builds the square there, on its rock. Leave a free spot in the air, away from what players
built. A lane leaves the square on its south side, ready for a bridge.

`/hub fermer` sends the shopkeepers away; the buildings stay. A world has one square, in the
overworld; its place is in `<world>/hub.txt`.

## The shops

| Shop | Kept by | Its mod |
| --- | --- | --- |
| Au Bon Pavillon | Léonce, luthier | instruments, tip boxes, ear defenders, blank and old scores |
| Le Combiné | Nadia | smartphone |
| Garage Piston | Gégé | vehicles |
| Ciné Lumen | Ariane, projectionist | frames, screens |
| Le Cornet à Dés | Lazare, croupier | dice |
| Chez Marcel | Marcel | the bar: beers |
| Commissariat | Brigadier Poulain | police |
| Le Bal Perdu | Yolanda, dance teacher | animations |
| Office du Tourisme | Basile, guide | villages |
| Radio Kiosque | Fanny | voice-chat |
| La Scierie | Colette, lumberjack | fast-leaf-decay |
| Le Changeur, on the market | Isidore | emeralds, gold and diamonds into caps |
| Kiosque à musique | Mireille | market: players sell to each other |

- Right-click a shopkeeper: a word in the chat, then the game's own trading screen.
- Things of a mod that isn't installed are left out, so the hub works with any of them.
- Mireille sells nothing herself: her counter opens the market mod's screen, when it is installed.
- Offers run out and come back each morning.
- ` x10` at the end of an offer: ten times a Minecraft day at most, all players together (64 without
  it). What was sold is kept in `<world>/hub_sold.txt`: leaving and coming back, or restarting the
  server, doesn't fill the shop again.
- Prices and wares: `config/hub.txt` in the server's folder, written at the first start, read at
  each start (`src/prices.rs` is the default). A file already written keeps its offers: a ware added
  since (the ear defenders) is added to it by hand.
- The shopkeepers can't be hurt, pushed away, leashed or renamed. They are in the world only while
  a player is within 48 blocks, and never saved with it.

## The police station's cell

The Commissariat has a cell for two or three (`src/cell.rs`). Its iron door opens by itself once
someone has been in for 20 seconds, which are counted down to them, and closes behind them. The
button inside only works then; the one outside lets them out at once. Nobody breaks the cell's
blocks or puts anything on them, except in creative mode.
`hub::cell(host)` gives other mods the place to stand in it and the way to look, or `None` when no
square is set down.

`hub::square_at(at)` gives the middle of the square when the place `at` is on it: the `police` mod's
bands pass through it.

## Changing it

- The square: `scripts/construire-place.py` writes `data/hub/structure/place.nbt` and
  `src/place.rs` (where each shopkeeper stands, and the
  cell).
- The skins: `scripts/dessiner-commercants.py`.
- Names and lines: `src/shops.rs`.
