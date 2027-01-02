# Cases

Instrument cases that hold things: a soft gig bag, two cases and a big round one. They open in the
hand, in the inventory or on the ground, and keep what is in them wherever they go. Installed on the
server and on each player's game (`side = "both"`): the server holds the contents and decides every
move, each game draws the cases and sends one request, to open a case of its inventory.

## In the game

| Case | Made for | Slots | Recipe |
| --- | --- | --- | --- |
| **Petite housse** | flute, clarinet, small percussion | 9 | `LSL / LWL` |
| **Étui moyen** | trumpet, alto sax, mellophone | 18 | `LIL / WWW / LIL` |
| **Grand étui** | trombone, tenor sax, euphonium, snare drum | 27 | `LIL / WCW / LBL` |
| **Très grand étui** | sousaphone, baritone sax, bass drum, marimba | 36 | `LBL / BCB / LBL` |

L leather, S string, W any wool, I iron ingot, B iron block, C chest. They are in the creative tab
*Étuis*. The instruments are only what each size is drawn for: a case takes any item.

- **Right click**, a case in either hand: it opens.
- **Right click on a case in the inventory**, nothing on the cursor: it opens too, from any screen
  that shows the inventory, a chest's for one. Not in the creative inventory, which the game's own
  client runs by itself.
- **Sneak and right click** on a block: the case is put down, its front to you. Right click opens it
  there, for several people at once.
- Broken, by hand, in creative or by an explosion, it drops as one item with all it held. Pistons
  don't move it, hoppers don't see what is in it.
- No case goes in a case, nor a shulker box in a case, nor a case in a shulker box or a bundle.
- While a carried case is open it stays where it is: it can't be moved, thrown or swapped. Taken away
  by something else, a command or a death, it goes with its contents, and the screen moves nothing more.
- The tooltip lists the first items, as a shulker box's does. A name given on an anvil stays, on the
  ground too.

`/setblock` and `/fill` without `destroy` remove a case and its contents, as they do a chest's.

## How it works

- Carried, the contents are the item's own `minecraft:container`, a shulker box's component. The menu's
  slots are backed by it: each click is written to the item at once, so closing the screen, a
  disconnection or a stop of the server has nothing left to save.
- `src/bag.rs` opens a carried case and remembers which slot of the inventory it is in;
  `src/clicks.rs` answers the clicks the game doesn't check by itself (number keys, Q, the off hand's
  key, drags, double clicks).
- On the ground, `src/ground.rs` moves the contents into the slots of the block's entity, the same
  for everyone who looks, and back into the item as the block goes. Contents that can't be read or
  don't fit are left on the item, whole.
- `src/client.rs` is the right click in the inventory and the tooltip.
- `scripts/dessiner-etuis.py` writes the models, the textures and all the JSON files.

MIT, as the rest.
