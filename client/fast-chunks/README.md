# Fast Chunks

The world loads around you as fast as it did before Horizon 7ec3f5b. Installed on each player's
game only (`side = "client"`): the server needs nothing, and a player without it can still join.

## Why

After each batch of chunks, the client tells the server how many chunks a tick it wants next
(`ChunkBatchReceived`), and the server never sends faster (at most 64). Up to Horizon 11cd443 the
client always asked for 64. Since 9670139e (#21768) it asks like vanilla's
`ChunkBatchSizeCalculator`: 3.5 at first, then whatever the time the last batches took to arrive
allows. Over a slow or distant link that time stays long, the
rate stays low and chunks crawl in for everyone, while the server itself is idle.

## How

One mixin (`horizon-mod.toml`): a cancellable `HEAD` on `horizon_client::game::remote::Game::apply_packet`,
which sees every packet from the server. When a chunk batch is finished it answers 64 itself
(`src/mixins/chunks_per_tick.rs`); every other packet goes on as usual. The build log shows
`Function replacement: … patched by … mixins`.

The game's own calculator is skipped. Remove this mod once Horizon has a setting for the rate, or
when the link is fast enough for vanilla's.
