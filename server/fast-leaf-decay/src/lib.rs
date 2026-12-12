//! Leaves fall within a second or two once their tree's trunk is cut.
//!
//! Vanilla already works out which leaves lost their tree: a leaf's
//! `distance` to the nearest log climbs, a tick per block, up to 7, the
//! value that means "no log within reach". Such a leaf then only falls on a
//! random tick, which can take minutes. This mod hears every leaf that
//! reaches `distance=7` without being `persistent` (those a player placed),
//! and removes it a few ticks later, silently, dropping what vanilla decay
//! drops (saplings, sticks, apples). A leaf that found a log again in between
//! (one put back beside it) stays.
//!
//! Server only: players need nothing.
mod config;
mod queue;

use config::Config;
use mod_api::{
    BlockChangedEvent, BlockState, Hooks, HostSide, LevelHost, LevelTickPostEvent, ServerHost,
    ServerStartedEvent,
};
use queue::Queue;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

/// The blocks this mod lets fall: vanilla's and any data pack's leaves.
const LEAVES: &str = "minecraft:leaves";

#[derive(Default)]
struct Decay {
    config: Config,
    /// Per level, by its dimension's id (`minecraft:overworld`).
    queues: HashMap<&'static str, Queue<BlockState>>,
    /// Whether the last full queue was reported, not to fill the log.
    warned: bool,
}

static DECAY: LazyLock<Mutex<Decay>> = LazyLock::new(Default::default);

fn decay() -> MutexGuard<'static, Decay> {
    DECAY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether `state` is a natural leaf no log holds any more. Asked on every
/// block write: the property read first turns away nearly all of them.
fn cut_off(level: &dyn LevelHost, state: BlockState) -> bool {
    level.state_property(state, "distance") == Some("7")
        && level.state_property(state, "persistent") != Some("true")
        && level.block_in_tag(state.block(), LEAVES) == Some(true)
}

#[derive(Default)]
struct FastLeafDecay;

#[mod_api::horizon_mod]
impl Hooks for FastLeafDecay {
    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        let dir = std::env::current_dir().unwrap_or_default();
        let config = Config::load(&dir).unwrap_or_else(|e| {
            log::error!("fast_leaf_decay: {e}; using the defaults");
            Config::default()
        });
        let mut decay = decay();
        decay.config = config;
        decay.queues.clear();
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        if !cut_off(level, event.new) {
            return;
        }
        let mut decay = decay();
        let delay = decay.config.delay();
        let level_queue = decay.queues.entry(event.dimension.key().id()).or_default();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let queued = level_queue.push(pos, event.new, delay);
        if !queued && !decay.warned {
            decay.warned = true;
            log::warn!(
                "fast_leaf_decay: {} leaves waiting already; the next ones decay at vanilla speed",
                queue::MAX_QUEUED
            );
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let mut decay = decay();
        if decay.queues.values().all(Queue::is_empty) {
            return;
        }
        let Some(id) = event.level.dimension().id(&*host) else {
            return;
        };
        let per_tick = decay.config.per_tick;
        let Some(queue) = decay.queues.get_mut(id.as_str()) else {
            return;
        };
        queue.tick();
        let mut fallen = 0;
        while fallen < per_tick {
            let Some((pos, state)) = queue.pop_due() else {
                break;
            };
            // Unloaded, or changed since: not ours to break.
            if event.level.block_state(&*host, pos) != Some(state) {
                continue;
            }
            // Not `destroy_block`, whose break event plays the block's break sound and
            // particles: the drops are rolled as an empty hand gets them, the leaf is
            // removed quietly, and the drops fall where it was.
            let drops = match event.level.block_drops(host, pos, None, None) {
                Ok(Some(drops)) => drops,
                Ok(None) => continue,
                Err(e) => {
                    log::warn!("fast_leaf_decay: the leaf at {pos:?} stays: {e:?}");
                    continue;
                }
            };
            if !event.level.remove_block(host, pos, false) {
                continue;
            }
            let [x, y, z] = pos.map(|c| f64::from(c) + 0.5);
            for stack in drops {
                if let Err(e) = event.level.spawn_item(host, x, y, z, stack, 10) {
                    log::warn!("fast_leaf_decay: a drop at {pos:?} is lost: {e:?}");
                }
            }
            fallen += 1;
        }
        if queue.is_empty() {
            decay.warned = false;
        }
    }
}
