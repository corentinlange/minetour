//! Explosions break nothing around the world spawn: not the blocks, nor the
//! item frames, paintings and armor stands. Players and mobs are hurt as usual.
//!
//! Server only: players need nothing.
mod config;

use mod_api::{ExplosionDetonateEvent, Hooks, ServerHost, ServerStartedEvent};
use std::sync::atomic::{AtomicI32, Ordering};

/// The world spawn is in this dimension.
const OVERWORLD: &str = "minecraft:overworld";

const DECORATIONS: [&str; 4] = [
    "minecraft:item_frame",
    "minecraft:glow_item_frame",
    "minecraft:painting",
    "minecraft:armor_stand",
];

static RADIUS: AtomicI32 = AtomicI32::new(config::RADIUS);

fn guarded(spawn: [i32; 3], radius: i32, x: i32, z: i32) -> bool {
    radius > 0 && (x - spawn[0]).abs() <= radius && (z - spawn[2]).abs() <= radius
}

#[derive(Default)]
struct SpawnGuard;

#[mod_api::horizon_mod]
impl Hooks for SpawnGuard {
    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        let dir = std::env::current_dir().unwrap_or_default();
        let radius = config::load(&dir).unwrap_or_else(|e| {
            log::error!("spawn_guard: {e}; using {} blocks", config::RADIUS);
            config::RADIUS
        });
        RADIUS.store(radius, Ordering::Relaxed);
        log::info!("spawn_guard: explosions break nothing within {radius} blocks of the spawn");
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
        else {
            return;
        };
        let radius = RADIUS.load(Ordering::Relaxed);
        event
            .blocks
            .retain(|&[x, _, z]| !guarded(spawn.pos, radius, x, z));
        event.entities.retain(|entity| {
            let inside = entity.position(&*host).is_some_and(|[x, _, z]| {
                guarded(spawn.pos, radius, x.floor() as i32, z.floor() as i32)
            });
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
    fn a_square_around_the_spawn() {
        let spawn = [64, 64, -32];
        assert!(guarded(spawn, 80, 64, -32));
        assert!(guarded(spawn, 80, -16, 48));
        assert!(!guarded(spawn, 80, -17, 0));
        assert!(!guarded(spawn, 80, 64, 49));
        assert!(!guarded(spawn, 0, 64, -32));
    }
}
