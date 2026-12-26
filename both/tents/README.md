# Tents

Pop-up tents. The bag, a flat disc, is thrown the way you look; where it lands it springs open into
a tent for two. Sleep in it, fold it, take it along. Installed on the server and on each player's
game (`side = "both"`): the server holds all the logic, each game draws the tents and the bags.

## In the game

- **Tente 2 secondes**, in the creative tab *Tentes*, or crafted: `WWW / BSB / WWW`, W any wool
  (six), B bamboo or sticks (two), S string. It comes out green; with dyes in a crafting grid it
  takes any colour leather armour can.
- **Right click** throws it. It bounces off walls and ceilings, flies through people and animals,
  and opens where it touches the ground, the door on the thrower's side.
- It needs a flat place of 2 by 2 blocks with nothing over it for two blocks, and the two cells
  before the door free. It looks for one within two blocks of where it landed, turning if it must.
  Grass, flowers and thin snow don't stop it: they are broken, and drop what they drop.
- No room, water or lava: it stays folded, on the ground, and its thrower is told. The bag doesn't
  burn: it floats on lava. In the void it comes back to its thrower; while they are offline
  it waits below the world for them.
- **Right click** on the tent at night, or in a storm, to sleep, on the side clicked: two beds, for
  two people. It is a bed to the game: the night is skipped, the others see you lie in it, phantoms
  leave you alone, and its messages are the game's own. The one difference: it never changes the
  respawn point. Where beds blow up (the Nether, the End) it only says no.
- **Sneak and right click with an empty hand**, or hit it, to fold it back into your inventory.
  Anyone can fold any tent: this is for servers of friends, where a tent left in the way is worse than
  a tent carried home by someone else, and the owner's name stays on it. Nobody can while someone
  sleeps in it.
- The first who throws a tent owns it: their name is over the door and in the tooltip. Colour, name
  and owner stay through every throw.
- Explosions, pistons and fire do nothing to it. Removed by a command, it drops its bag.

## How it works

- An open tent is four `tents:open_tent` blocks, whose template is a vanilla bed: two beds side by
  side, `side` telling left from right. Sleeping is therefore the game's. The first block (the
  left foot) has the only block entity: it keeps the bag, and draws the whole tent.
- `src/tent.rs` puts the four blocks up and takes them away, so that the bag comes out once whatever
  happens: a fold takes the blocks without any drop and gives the bag; any other removal takes the
  whole tent with it, and the first block drops the bag as it goes.
- The bag in the air is a projectile that carries the item itself, saved with its chunk: the server
  can stop or the thrower leave, it lands later. `src/flight.rs` says what it bounces off,
  `src/site.rs` where the tent fits.
- `src/opening.rs` is the spring; `src/shape.rs` is the tent, as faces; `src/client.rs` draws them.
  Once open, a tent is drawn from a kept mesh and costs the server nothing.
- `scripts/dessiner-tentes.py` draws the textures.

MIT, as the rest.
