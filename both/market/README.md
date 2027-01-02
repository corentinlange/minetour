# Market

A market between players, at the bandstand: put a stack up for sale, browse and buy what others
sell, and collect what you earned, even when it sold while you were away. The money is the
instruments mod's bottle caps, so that mod is required. Installed on the server and on each player's
game (`side = "both"`).

## In the game

The clerk at the bandstand (the hub mod) opens it. Operators can open it anywhere with `/marche`.

- **Acheter**: everything for sale, or only the instruments (with their accessories), the scores,
  the resources (the game's items that stack) or the rest; the newest, cheapest or dearest first.
  A long name goes on two lines, and the mouse over a row shows the item's own tooltip. A listing is bought whole, after a question. What you can't pay is marked.
- **Vendre**: pick a stack of your inventory, how many of it and the price of the lot. The keyboard,
  the wheel and the arrows change the number, Tab goes from one to the other.
- **Mes ventes**: take a listing back, and collect your caps.

Caps from a sale are never handed over directly: they wait at the counter. A seller who is on is told
at once; one who isn't is told at the next login, once, what sold and how much waits. Later logins
only recall the caps still there.

There is no tax and nothing expires. The screen closes 8 blocks away from where it was opened.

## Settings

`config/market.toml`, written at the first start:

- `max_listings` (20): listings a player may have at once;
- `max_price` (2304): an inventory full of caps, so the most anyone could pay.

## What can't be traded

- Nothing in creative mode: that game mode makes items on the client's side, so caps from nowhere
  would buy real things. Browsing works. To try the market, switch to survival.
- Bottle caps, even inside a shulker box or a bundle, and a stack that weighs more than 24 kB once saved (a shulker box full of written
  books). Shulker boxes and bundles are otherwise sold as they are, with what is in them.
- Items of a mod that is gone: their listings stay in the file, out of the market, until it is back.

## Nothing lost, nothing doubled

The server checks every click again: the listing and its price, the caps, the room (before anything
is paid), the stack still being the one shown, the player alive and near.

A trade changes the market and one player's inventory. The market is in `<world>/market.dat`, written
whole at each trade (a temporary file, synced, then renamed) before the inventory changes for good; if
it can't be written, the inventory is put back and the trade refused. The inventory is only on the
disk at the game's next save, up to five minutes later. So the file also keeps the trades the player's
own file may not have yet, numbered, and the player's file holds the number of the last one it has.
After a crash, those missing are done again when the player logs in: nobody sees the difference.

What remains:

- After a crash the rest of the world goes back to its last save too. If a player took something out
  of a chest and sold it within those minutes, the chest has it again and the listing stays: that item
  is doubled. If they paid with caps earned since the save, those caps are not found again and the
  purchase stands. The log says so (`missing`). The other choice would lose items.
- Putting back an old copy of only `market.dat`, or of only a player's file, puts the two out of step:
  the trades in between are then not replayed. Put the whole world back instead.
- Each trade waits for the disk, on the server's thread: a few milliseconds on an SSD.

When `market.dat` can't be read (a sum tells damage), it is left untouched, the log says why, and
nothing is traded until a good copy is put back.

## For other mods

```toml
# horizon-mod.toml
[dependencies]
market = { version = "^0.1", optional = true }
```

```rust
mod_api::if_installed!(host, market, {
    market::open(host, player); // false when it can't open; the player is told why
});
```

Don't hold a lock of your own that your hooks take while calling it.
