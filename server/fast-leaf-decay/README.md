# Fast Leaf Decay

Leaves fall within a few seconds once their tree's trunk is cut, instead of over several
minutes. Installed on the server only (`side = "server"`): players need nothing.

- Cut the last log holding some leaves and they come down as a shower: each falls between 10 and
  80 ticks (0.5 to 4 seconds) after vanilla found it cut off, in a random order.
- They drop what vanilla decay drops (saplings, sticks, apples), and
  vanish without the block's break sound or particles.
- Only the leaves vanilla would let decay: natural leaves (not `persistent`, so never those a
  player placed) further than 6 blocks from any log. A leaf still near another tree's trunk
  stays, and so does one beside which a log was put back before it fell.
- Every block in the `minecraft:leaves` tag counts, a data pack's leaves included.

## Settings

`config/fast_leaf_decay.toml`, beside `server.properties`, written with the defaults on the first
start: `min_delay_ticks` and `max_delay_ticks` (1 to 1200, 20 ticks a second), `per_tick` (the
most leaves falling in one level each tick, 1 to 4096; the rest wait for the next tick).

## How it works

Vanilla already works out which leaves lost their tree: a leaf's `distance` to the nearest log
climbs, a tick per block, up to 7, which means "no log within reach". Such a leaf then only falls
on a random tick, which can take minutes. The mod hears every block write (`block_changed`), keeps
the leaves that just reached `distance=7` without being `persistent`, and removes each a few ticks
later in `level_tick_post`, if it is still the same block state. It rolls the drops with
`LevelRef::block_drops`, removes the leaf with `remove_block` and spawns the drops: `destroy_block`
would play the break sound. Other mods' `block_drops` listeners are not asked. More than 65,536 leaves waiting in one level are left to vanilla's slow decay. Nothing is
saved: leaves waiting when the server stops decay at vanilla speed after the restart.
