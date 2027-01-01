//! Nobody breaks, places or blows up blocks at the world spawn, a square to
//! the block. Doors, buttons, chests and shops work as usual, and a player in
//! creative builds as they like.
//!
//! Server only: players need nothing.
mod config;

use config::Config;
use mod_api::{
    AttackEntityEvent, BlockBurnEvent, BlockIgniteEvent, BlockToolModificationEvent, BonemealEvent,
    BreakBlockEvent, EntityPlaceEvent, ExplosionDetonateEvent, FillBucketEvent, Flow,
    HangingPlaceEvent, Hooks, Host, HostSide, LevelHost, LivingDestroyBlockEvent, Placement,
    PlayerRef, RightClickBlockEvent, ServerHost, ServerStartedEvent, ServerTickEvent, Text,
    TriState,
};
use std::sync::{Mutex, MutexGuard};

/// The world spawn is in this dimension.
const OVERWORLD: &str = "minecraft:overworld";

const HANGING: [&str; 3] = [
    "minecraft:item_frame",
    "minecraft:glow_item_frame",
    "minecraft:painting",
];
const FIRE_STARTERS: [&str; 2] = ["minecraft:flint_and_steel", "minecraft:fire_charge"];
const ARMOR_STAND: &str = "minecraft:armor_stand";

/// A tent thrown at the spawn still folds when it is hit.
const TENTS: &str = "tents:";

#[derive(Clone, Copy, Debug, Default)]
struct Guard {
    config: Config,
    spawn: Option<[i32; 3]>,
}

static GUARD: Mutex<Guard> = Mutex::new(Guard {
    config: Config {
        radius: 0,
        depth: 0,
    },
    spawn: None,
});

fn guard() -> MutexGuard<'static, Guard> {
    GUARD.lock().unwrap_or_else(|e| e.into_inner())
}

impl Guard {
    fn holds(&self, [x, y, z]: [i32; 3]) -> bool {
        let Config { radius, depth } = self.config;
        radius > 0
            && self.spawn.is_some_and(|[sx, sy, sz]| {
                (x - sx).abs() <= radius && (z - sz).abs() <= radius && y >= sy - depth
            })
    }
}

fn holds(pos: [i32; 3]) -> bool {
    guard().holds(pos)
}

fn in_overworld(host: &dyn Host, player: PlayerRef) -> bool {
    player
        .level(host)
        .and_then(|level| level.dimension().id(host))
        .is_some_and(|id| id.as_str() == OVERWORLD)
}

/// Whether `player` may not change the block at `pos`; they are told why.
fn refused(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) -> bool {
    if !holds(pos) || !in_overworld(&*host, player) || player.is_creative(&*host).unwrap_or(false) {
        return false;
    }
    let _ = player.action_bar(
        host,
        Text::literal("Le spawn est protégé : construis plus loin."),
    );
    true
}

fn acting_refused(host: &mut dyn ServerHost, pos: [i32; 3]) -> bool {
    match host.players().acting_player() {
        Some(player) => refused(host, player, pos),
        None => false,
    }
}

fn cancel_if(refused: bool) -> Flow {
    if refused {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

#[derive(Default)]
struct SpawnGuard;

#[mod_api::horizon_mod]
impl Hooks for SpawnGuard {
    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        let dir = std::env::current_dir().unwrap_or_default();
        guard().config = Config::load(&dir).unwrap_or_else(|e| {
            log::error!("spawn_guard: {e}; using the defaults");
            Config::default()
        });
    }

    /// Follows `/setworldspawn`.
    fn server_tick(&self, host: &mut dyn ServerHost, _: &mut ServerTickEvent<'_>) {
        let spawn = host
            .level(OVERWORLD)
            .and_then(|level| level.respawn_data(&*host))
            .map(|spawn| spawn.pos);
        guard().spawn = spawn;
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let tent = event.state.block().id(&*host).starts_with(TENTS);
        cancel_if(!tent && acting_refused(host, event.pos))
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        // A bed or a door is two blocks: one inside is enough.
        let mut blocks = vec![event.pos];
        if let Placement::Multi(all) = &event.placement {
            blocks.extend(all.iter().map(|block| block.pos));
        }
        let inside = blocks.iter().map(|p| [p.x, p.y, p.z]).find(|&p| holds(p));
        let (Some(pos), Some(placer)) = (inside, event.placer) else {
            return Flow::Continue;
        };
        let player = host
            .players()
            .server_players()
            .into_iter()
            .find(|p| p.entity().id() == placer.id());
        cancel_if(player.is_some_and(|player| refused(host, player, pos)))
    }

    fn fill_bucket(&self, host: &mut dyn ServerHost, event: &mut FillBucketEvent<'_>) -> Flow {
        cancel_if(acting_refused(host, event.pos))
    }

    fn hanging_place(&self, host: &mut dyn ServerHost, event: &mut HangingPlaceEvent<'_>) -> Flow {
        cancel_if(acting_refused(host, event.pos))
    }

    /// Item frames and paintings.
    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        let pos = event.pos.map(|c| c.floor() as i32);
        cancel_if(HANGING.contains(&event.kind) && acting_refused(host, pos))
    }

    /// Stripping logs, digging paths, tilling.
    fn block_tool_modification(
        &self,
        host: &dyn Host,
        event: &mut BlockToolModificationEvent<'_>,
    ) -> Flow {
        let player = event.tool.player.and_then(|id| {
            let level = host.entity(id)?.level(host)?;
            let players = level.online_players(host)?;
            players.into_iter().find(|p| p.entity().id() == id)
        });
        cancel_if(
            holds(event.tool.pos)
                && player.is_some_and(|player| {
                    in_overworld(host, player) && !player.is_creative(host).unwrap_or(false)
                }),
        )
    }

    fn bonemeal(&self, host: HostSide, event: &mut BonemealEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        cancel_if(event.player.is_some() && acting_refused(host, pos))
    }

    /// Flint and steel: `block_ignite` is not asked about a player's. The
    /// block clicked still answers (a door, a button).
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let lights = click
            .stack
            .is_some_and(|stack| FIRE_STARTERS.contains(&stack.item().id(&*host).as_str()));
        if !lights {
            return Flow::Continue;
        }
        let beyond = std::array::from_fn(|i| click.pos[i] + click.hit.face[i]);
        let inside = [click.pos, beyond].into_iter().find(|&p| holds(p));
        if let (Some(pos), Some(player)) = (inside, host.player(click.player))
            && refused(host, player, pos)
        {
            *event.use_item = TriState::False;
        }
        Flow::Continue
    }

    /// Fire lit outside stays outside.
    fn block_ignite(&self, _: &dyn LevelHost, event: &mut BlockIgniteEvent<'_>) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        cancel_if(event.dimension.key().id() == OVERWORLD && holds(pos))
    }

    fn block_burn(&self, _: &dyn LevelHost, event: &mut BlockBurnEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        cancel_if(event.dimension.key().id() == OVERWORLD && holds(pos))
    }

    /// Endermen and withers.
    fn living_destroy_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LivingDestroyBlockEvent<'_>,
    ) -> Flow {
        let _ = host;
        cancel_if(holds(event.pos))
    }

    /// Players and mobs are hurt as usual.
    fn explosion_detonate(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ExplosionDetonateEvent<'_>,
    ) {
        if event.dimension != OVERWORLD {
            return;
        }
        let guard = *guard();
        event.blocks.retain(|&pos| !guard.holds(pos));
        event.entities.retain(|entity| {
            let inside = entity
                .position(&*host)
                .is_some_and(|at| guard.holds(at.map(|c| c.floor() as i32)));
            let decoration = entity.kind(&*host).is_some_and(|kind| {
                let id = kind.id(&*host);
                id == ARMOR_STAND || HANGING.contains(&id.as_str())
            });
            !(inside && decoration)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_square_to_the_block() {
        let guard = Guard {
            config: Config::default(),
            spawn: Some([64, 64, -32]),
        };
        for inside in [
            [64, 64, -32],
            [16, 64, -80],
            [112, 64, 16],
            [64, 50, -32],
            [64, 319, -32],
        ] {
            assert!(guard.holds(inside), "{inside:?}");
        }
        for outside in [
            [15, 64, -32],
            [113, 64, -32],
            [64, 64, -81],
            [64, 64, 17],
            [64, 49, -32],
        ] {
            assert!(!guard.holds(outside), "{outside:?}");
        }
        let off = Guard {
            config: Config::parse("radius = 0").unwrap(),
            ..guard
        };
        assert!(!off.holds([64, 64, -32]));
    }
}
