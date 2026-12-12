//! The server half: the patrols out, what their officers do each half
//! second, and where they appear.
use crate::config::Config;
use crate::patrol::{self, Desk, Phase, Seen, TICKS_PER_SECOND, Timeline, flat_distance};
use crate::spot::{self, Cell, Terrain};
use mod_api::{
    BlockFace, Compound, EntityRef, LeashHolder, LevelRef, MobRef, PlayerRef, ServerHost,
    SupportType, Tag, Text,
};

/// The officers' entity types, one per skin (`data/police/horizon/entity_type/`).
pub const KINDS: [&str; 4] = [
    "police:officer_1",
    "police:officer_2",
    "police:officer_3",
    "police:officer_4",
];
/// Patrols act every this many ticks.
const EVERY: u64 = 10;
/// How far around the caller the officers stand.
const RING: f64 = 2.5;
/// Closer than this to the caller, an officer has arrived.
const ARRIVED: f64 = 5.0;
/// Further than this from the caller, an officer leaving may vanish.
const OUT_OF_SIGHT: f64 = 24.0;
/// Walking speeds, as multiples of the officers' own.
const HURRY: f64 = 0.65;
const WALK: f64 = 0.5;
/// The goals officers keep of their template's: no wandering, fleeing, trading or drinking.
const KEPT_GOALS: [&str; 2] = ["float", "look_at_player"];
/// Blocks nobody should be sent onto or into.
const DANGER: [&str; 14] = [
    "minecraft:fire",
    "minecraft:soul_fire",
    "minecraft:lava",
    "minecraft:magma_block",
    "minecraft:campfire",
    "minecraft:soul_campfire",
    "minecraft:cactus",
    "minecraft:sweet_berry_bush",
    "minecraft:cobweb",
    "minecraft:powder_snow",
    "minecraft:wither_rose",
    "minecraft:pointed_dripstone",
    "minecraft:nether_portal",
    "minecraft:end_portal",
];

struct Officer {
    entity: EntityRef,
    mob: MobRef,
}

struct Patrol {
    caller: u128,
    level: LevelRef,
    officers: Vec<Officer>,
    timeline: Timeline,
    /// Where they appeared, and go back to.
    origin: [f64; 3],
}

#[derive(Default)]
pub struct Police {
    pub config: Config,
    /// Whether the server started: calls wait for it.
    pub running: bool,
    /// Server ticks since the start.
    pub now: u64,
    pub desk: Desk,
    patrols: Vec<Patrol>,
}

impl Police {
    pub fn call(&mut self, caller: u128) -> Result<(), String> {
        if !self.running {
            return Err("La police ne répond pas.".into());
        }
        self.desk.call(caller, self.now)
    }

    /// At the end of every server tick.
    pub fn tick(&mut self, host: &dyn ServerHost) {
        self.now += 1;
        if !self.now.is_multiple_of(EVERY) {
            return;
        }
        // Calls from players who left before their patrol went out.
        let gone: Vec<u128> = self
            .desk
            .pending()
            .iter()
            .copied()
            .filter(|&c| host.player(c).is_none())
            .collect();
        for caller in gone {
            self.desk.cancelled(caller);
        }
        self.desk.tidy(self.now);
    }

    /// After `level` ticked: the patrols called there go out, those there act.
    pub fn level_ticked(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        if !self.now.is_multiple_of(EVERY) {
            return;
        }
        let callers: Vec<u128> = self.desk.pending().to_vec();
        for caller in callers {
            let Some(player) = host.player(caller) else {
                continue;
            };
            if player.level(&*host) != Some(level) {
                continue;
            }
            self.desk.sent(caller);
            match self.send(host, level, player) {
                Some(patrol) => {
                    log::info!(
                        "police: {} officers sent to {caller:032x}",
                        patrol.officers.len()
                    );
                    tell(host, player, "Police secours : une patrouille arrive.");
                    self.patrols.push(patrol);
                }
                None => {
                    self.desk.cancelled(caller);
                    tell(
                        host,
                        player,
                        "Police secours : aucune patrouille ne peut venir jusqu'ici.",
                    );
                }
            }
        }
        let stay = u64::from(self.config.stay_seconds) * TICKS_PER_SECOND;
        let cooldown = u64::from(self.config.cooldown_seconds) * TICKS_PER_SECOND;
        let now = self.now;
        let mut i = 0;
        while i < self.patrols.len() {
            let patrol = &mut self.patrols[i];
            if patrol.level != level {
                i += 1;
                continue;
            }
            if act(host, patrol, now, stay) == Phase::Done {
                let patrol = self.patrols.swap_remove(i);
                for officer in &patrol.officers {
                    officer.entity.discard(host);
                }
                log::info!("police: the patrol of {:032x} left", patrol.caller);
                self.desk.finished(patrol.caller, now, cooldown);
            } else {
                i += 1;
            }
        }
    }

    /// Removes every officer: the server stops.
    pub fn stop(&mut self, host: &mut dyn ServerHost) {
        for patrol in self.patrols.drain(..) {
            for officer in &patrol.officers {
                officer.entity.discard(host);
            }
        }
        self.running = false;
    }

    /// Officers appear about `distance` blocks from `player`, and set off.
    fn send(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        player: PlayerRef,
    ) -> Option<Patrol> {
        let center = player.entity().position(&*host)?;
        let dimension = player.dimension(&*host)?.to_string();
        // A direction and skins that change from call to call.
        let seed = self.now / EVERY + (player.uuid() as u64 & 0xffff);
        let start = (seed % 16) as f64 / 16.0;
        let spots = {
            let mut world = World {
                host: &*host,
                level,
            };
            let spot = spot::find(&mut world, center, self.config.distance, start)?;
            spot::around(&mut world, spot, self.config.officers)
        };
        let origin = spots[0].map(f64::from);
        let mut officers = Vec::new();
        for n in 0..self.config.officers {
            let at = spots[n % spots.len()];
            let at = [
                f64::from(at[0]) + 0.5,
                f64::from(at[1]),
                f64::from(at[2]) + 0.5,
            ];
            let kind = KINDS[(seed as usize + n) % KINDS.len()];
            match spawn(host, &dimension, kind, at, center) {
                Some(officer) => officers.push(officer),
                None => log::warn!("police: could not summon {kind} at {at:?}"),
            }
        }
        if officers.is_empty() {
            return None;
        }
        Some(Patrol {
            caller: player.uuid(),
            level,
            officers,
            timeline: Timeline::new(self.now),
            origin: [origin[0] + 0.5, origin[1], origin[2] + 0.5],
        })
    }
}

/// One officer, unsaved and invulnerable, with only the goals it needs.
fn spawn(
    host: &mut dyn ServerHost,
    dimension: &str,
    kind: &str,
    at: [f64; 3],
    facing: [f64; 3],
) -> Option<Officer> {
    let nbt = Compound::from([
        ("Invulnerable".into(), Tag::Byte(1)),
        ("PersistenceRequired".into(), Tag::Byte(1)),
        ("CanPickUpLoot".into(), Tag::Byte(0)),
    ]);
    let id = host.summon(dimension, kind, at, nbt)?;
    let entity = host.entity(id)?;
    let Some(mob) = host.mob(entity) else {
        entity.discard(host);
        return None;
    };
    // Never written with the chunk: a restart leaves no officer behind.
    entity.set_saved(host, false);
    entity.set_invulnerable(host, true);
    for goal in mob.goals(&*host).unwrap_or_default() {
        if !KEPT_GOALS.contains(&goal.id) {
            mob.remove_goal(host, goal.id);
        }
    }
    for goal in mob.target_goals(&*host).unwrap_or_default() {
        mob.remove_target_goal(host, goal.id);
    }
    if let Some(living) = host.living(entity) {
        // Paths as long as the walk to the caller.
        living.set_attribute_base(host, "minecraft:follow_range", 48.0);
    }
    let yaw = patrol::yaw_towards(at, facing);
    entity.set_rotation(host, yaw, 0.0);
    entity.set_head_yaw(host, yaw);
    Some(Officer { entity, mob })
}

/// A patrol's half second: what it sees, its phase, each officer's walk.
fn act(host: &mut dyn ServerHost, patrol: &mut Patrol, now: u64, stay: u64) -> Phase {
    patrol
        .officers
        .retain(|o| host.entity_is_valid(o.entity) && o.entity.position(&*host).is_some());
    if patrol.officers.is_empty() {
        return Phase::Done;
    }
    let caller = host
        .player(patrol.caller)
        .filter(|&p| p.level(&*host) == Some(patrol.level))
        .and_then(|p| p.entity().position(&*host));
    let mut seen = Seen {
        caller_here: caller.is_some(),
        arrived: true,
        gone: true,
    };
    for officer in &patrol.officers {
        let Some(at) = officer.entity.position(&*host) else {
            continue;
        };
        let near_origin = flat_distance(at, patrol.origin) < 2.0;
        match caller {
            Some(c) => {
                seen.arrived &= flat_distance(at, c) < ARRIVED;
                seen.gone &= near_origin || flat_distance(at, c) > OUT_OF_SIGHT;
            }
            None => seen.gone &= near_origin,
        }
    }
    let phase = patrol.timeline.step(now, seen, stay);
    let count = patrol.officers.len();
    for (n, officer) in patrol.officers.iter().enumerate() {
        keep_free(host, officer.entity);
        let Some(at) = officer.entity.position(&*host) else {
            continue;
        };
        let idle = officer.mob.is_done(&*host).unwrap_or(true);
        // Paths are asked for again now and then: the caller moves.
        let repath = idle || now.is_multiple_of(2 * EVERY);
        let target = match (phase, caller) {
            (Phase::Arriving | Phase::Staying, Some(c)) => patrol::slot(c, n, count, RING),
            (Phase::Leaving, _) => patrol::slot(patrol.origin, n, count, 1.0),
            _ => continue,
        };
        match (phase, caller) {
            (Phase::Staying, Some(c)) if flat_distance(at, target) <= 2.0 => {
                if !idle {
                    officer.mob.stop(host);
                }
                officer.mob.look_at(host, [c[0], c[1] + 1.6, c[2]]);
            }
            _ if repath => {
                let speed = if phase == Phase::Arriving {
                    HURRY
                } else {
                    WALK
                };
                officer.mob.move_to(host, target, speed);
            }
            _ => {}
        }
    }
    phase
}

/// No officer is led away on a lead or carried off in a boat.
fn keep_free(host: &mut dyn ServerHost, entity: EntityRef) {
    if !matches!(
        entity.leash_holder(&*host),
        None | Some(LeashHolder::Unleashed)
    ) {
        entity.detach_leash(host, true);
    }
    if entity.is_passenger(&*host) == Some(true) {
        entity.stop_riding(host);
    }
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.tell(host, Text::literal(line));
}

/// The world as the spot search reads it.
struct World<'a> {
    host: &'a dyn ServerHost,
    level: LevelRef,
}

impl Terrain for World<'_> {
    fn cell(&mut self, pos: [i32; 3]) -> Cell {
        let (host, level) = (self.host, self.level);
        if !level.is_loaded(host, pos) {
            return Cell::Unloaded;
        }
        if level.fluid_state(host, pos).is_some_and(|f| !f.is_empty()) {
            return Cell::Liquid;
        }
        if let Some(block) = level.block(host, pos)
            && DANGER.contains(&block.id(host).as_str())
        {
            return Cell::Danger;
        }
        let [x, y, z] = pos.map(f64::from);
        let solid = level.has_collisions(host, [x, y, z, x + 1.0, y + 1.0, z + 1.0]);
        match solid {
            Some(false) => Cell::Air,
            Some(true) => {
                let top = level.block_face_sturdy(host, pos, BlockFace::Up, SupportType::Full);
                if top == Some(true) {
                    Cell::Ground
                } else {
                    Cell::Blocked
                }
            }
            None => Cell::Unloaded,
        }
    }
}
