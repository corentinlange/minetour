//! Fast Chunks: the client asks the server for 64 chunks per tick again.
//!
//! After each chunk batch, the client answers how many chunks a tick it
//! wants next (`ChunkBatchReceived`), and the server sends no faster. Up to
//! Horizon 11cd443 the client always answered 64. Since 9670139e (#21768) it
//! answers like vanilla's `ChunkBatchSizeCalculator`: 3.5 at first, then
//! whatever the batches' transfer time allows. Behind our 5G link and the
//! VPS tunnel that keeps the rate low, and chunks crawl in for everyone.
//!
//! The mixin (horizon-mod.toml, src/mixins/chunks_per_tick.rs) replaces the
//! calculator's answer with 64, the most the server accepts. Remove this mod
//! once Horizon has a setting for it.
use mod_api::Hooks;

/// What the client asks after every batch: the server's ceiling.
pub const CHUNKS_PER_TICK: f32 = 64.0;

#[derive(Default)]
struct FastChunks;

#[mod_api::horizon_mod]
impl Hooks for FastChunks {}
