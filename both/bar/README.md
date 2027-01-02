# Bar

What a bar and a corner shop sell, for the instruments mod's bottle caps: pints of beer and of
kombucha, packs of Kro to put down and empty one bottle at a time, schmegs, and toasts. Installed on
the server and on each player's game (`side = "both"`), with the instruments mod, whose beer is the
Kro in the packs. The villages mod's barmen and cashiers sell it all.

## Drinks

| Item | Effect | Recipe |
| --- | --- | --- |
| **Pinte de bière** (`bar:pint`) | a Kro's: a few seconds of nausea and regeneration; counts as a beer for the drunkenness and the stats (item tag `c:beers`) | a Kro, a glass |
| **Pinte de kombucha** (`bar:kombucha`) | no alcohol: light feet, higher jumps for 15 seconds and a soft landing for 5 | 3 glasses, sugar, a brown mushroom, sweet berries, a water bucket make 3 |

Both leave their **Verre à pinte** (`bar:glass`; 3 glass blocks make 3).

## Toasts

With a drink in hand (a Kro, a pint or a kombucha, in either hand), right click a player who holds
one too: the glasses clink, and nothing is drunk. Sneaking, you drink as usual. An instrument in
the main hand comes first.

Toasting different people in a row, each within 20 seconds of the last, makes more and more noise:

| People | What happens | Heard within |
| --- | --- | --- |
| 1 | a clink | 16 blocks |
| 2 | foam | 24 |
| 3 | cheers, and both dab | 32 |
| 4 | and a rocket | 40 |
| 5 and more | two or three rockets, and everyone toasted in the chain within 12 blocks dabs | 48 |

- Each player has their own chain; the longer of the two decides. The same person again clinks, but
  neither counts nor keeps the chain going.
- One toast a second for each player. The server checks the glasses, the distance (4.5 blocks) and
  that they see each other.
- The rockets hurt nobody, and need 18 blocks free above the heads: otherwise, only sparks. At most
  12 fly at once. They count for the teuf of a band below, as any firework.
- The dab is the [emotes](../emotes) mod's (optional), and moves with the
  [animations](../animations) mod. Whoever dances, sits, rides or holds an instrument doesn't dab.

## Packs

`bar:pack_6`, `pack_12`, `pack_24` (cardboard), `pack_48` (a crate) and `pack_144` (a pallet).
6 Kro and a paper make a pack of 6; the others are bought.

- Put down, a right click takes one Kro, whatever is in the hand: into the inventory, or at the
  player's feet when it is full. The model shows what is left; the last one takes the block away.
- Sneaking, the held item is used as usual: packs stand on each other.
- Broken, a pack gives itself back with what is left in it, told by its tooltip and its model. Full
  ones stack, and those with the same count.

What is left is the block's own state (`left`, 1 to 144): no block entity to keep in step, the
world saves it, everyone sees it, and the server takes a bottle from the block before giving it.
Two players clicking in the same tick get two bottles, or one when it was the last.

## Schmegs

**Paquet de schmegs** holds 20: use it to take one out; the empty packet is gone. Packets don't
stack. Hold the use button with a **Schmeg** to take a drag: the arm goes to the mouth and back,
seen by everyone, a puff of smoke comes out, and a thread of smoke rises from the lit end. It is
finished after 8 drags. It does nothing else, but for a cough now and then, more often when they
follow each other.

The smoke is sent to the players within 32 blocks; the thread is drawn by each game for the
smokers it shows within 24 blocks, four times a second.

**Sac de capsules** (`bar:cap_bag`) is 64 caps in one item, for prices over two stacks. Use it to
open it.

## Changing it

`scripts/dessiner-bar.py` draws and writes all of it: textures, models, states, items, loot,
recipes, names. The code is in `src/packs.rs`, `src/smoke.rs` (server) and `src/client.rs` (the
arm and the smoke), `src/toast.rs` (server) and `src/arms.rs` (the arm of a toast).
