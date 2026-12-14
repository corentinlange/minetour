# Fast Chunks

The world loads around you as fast as it did before Horizon 7ec3f5b. Installed on each player's
game only (`side = "client"`): the server needs nothing, and a player without it can still join.

## Why

After each batch of chunks, the client tells the server how many chunks a tick it wants next
(`ChunkBatchReceived`), and the server never sends faster (at most 64). Up to Horizon 11cd443 the
client always asked for 64. Since 9670139e (#21768) it asks like vanilla's
`ChunkBatchSizeCalculator`: 3.5 at first, then whatever the time the last batches took to arrive
allows. Our server sits behind a 5G link and a tunnel through a VPS, so that time stays long, the
rate stays low and chunks crawl in for everyone, while the server itself is idle.

## How

One mixin (`horizon-mod.toml`): a `RETURN` on
`horizon_client::game::remote::chunk_batch::ChunkBatchSizeCalculator::on_batch_finished`, the
calculator's answer after a batch, replaces it with 64 (`src/mixins/chunks_per_tick.rs`). The
build log shows `Function replacement: 1 functions patched by 1 mixins`.

The calculator still runs, its answer is just not used. Remove this mod once Horizon has a setting
for the rate, or when the link is fast enough for vanilla's.
