//! Explosions break nothing at the world spawn, a square to the block: not
//! the blocks, nor the item frames, paintings and armor stands. Players and
//! mobs are hurt as usual.
//!
//! Server only: players need nothing.
mod config;

use config::Config;
use mod_api::{ExplosionDetonateEvent, Hooks, ServerHost, ServerStartedEvent};
use std::sync::{Mutex, MutexGuard};

/// The world spawn is in this dimension.
const OVERWORLD: &str = "minecraft:overworld";

const DECORATIONS: [&str; 4] = [
    "minecraft:item_frame",
    "minecraft:glow_item_frame",
    "minecraft:painting",
    "minecraft:armor_stand",
];

static CONFIG: Mutex<Config> = Mutex::new(Config {
    radius: 0,
    depth: 0,
});

fn config() -> MutexGuard<'static, Config> {
    CONFIG.lock().unwrap_or_else(|e| e.into_inner())
}

fn guarded(config: Config, [sx, sy, sz]: [i32; 3], [x, y, z]: [i32; 3]) -> bool {
    let Config { radius, depth } = config;
    radius > 0 && (x - sx).abs() <= radius && (z - sz).abs() <= radius && y >= sy - depth
}

#[derive(Default)]
struct SpawnGuard;

#[mod_api::horizon_mod]
impl Hooks for SpawnGuard {
    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        let dir = std::env::current_dir().unwrap_or_default();
        *config() = Config::load(&dir).unwrap_or_else(|e| {
            log::error!("spawn_guard: {e}; using the defaults");
            Config::default()
        });
    }

    fn explosion_detonate(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ExplosionDetonateEvent<'_>,
    ) {
        if event.dimension != OVERWORLD {
            return;
        }
        let Some(spawn) = host
            .level(OVERWORLD)
            .and_then(|level| level.respawn_data(&*host))
            .map(|spawn| spawn.pos)
        else {
            return;
        };
        let config = *config();
        event.blocks.retain(|&pos| !guarded(config, spawn, pos));
        event.entities.retain(|entity| {
            let inside = entity
                .position(&*host)
                .is_some_and(|at| guarded(config, spawn, at.map(|c| c.floor() as i32)));
            !inside
                || !entity
                    .kind(&*host)
                    .is_some_and(|kind| DECORATIONS.contains(&kind.id(&*host).as_str()))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_square_to_the_block() {
        let (config, spawn) = (Config::default(), [64, 64, -32]);
        for inside in [
            [64, 64, -32],
            [16, 64, -80],
            [112, 64, 16],
            [64, 50, -32],
            [64, 319, -32],
        ] {
            assert!(guarded(config, spawn, inside), "{inside:?}");
        }
        for outside in [
            [15, 64, -32],
            [113, 64, -32],
            [64, 64, -81],
            [64, 64, 17],
            [64, 49, -32],
        ] {
            assert!(!guarded(config, spawn, outside), "{outside:?}");
        }
        let off = Config::parse("radius = 0").unwrap();
        assert!(!guarded(off, spawn, spawn));
    }
}
