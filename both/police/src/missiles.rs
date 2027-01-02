//! The smoke canisters and stones the officers throw, in the world:
//! `throwing` has the rules. Each is a projectile of this mod's the game
//! flies as a snowball; it goes through everyone but the player a stone is
//! for. Never saved: nothing is left after a restart.
use crate::balls;
use crate::loot::Dice;
use crate::patrol::TICKS_PER_SECOND;
use crate::server::{EVERY, Police, fair_game, players_within};
use crate::throwing::{self, Chases, Rules, Throw};
use mod_api::{
    ActiveEffect, Compound, EffectKey, EntityRef, Flow, LevelRef, LivingRef, ParticleKey,
    ParticleOptions, PayloadBytes, PayloadId, PlayerRef, ProjectileImpactEvent, ServerHost,
    SoundSource,
};
use std::sync::{Mutex, OnceLock};

/// The canister in the air, and on the ground.
pub const SMOKE: &str = "police:smoke";
pub const SMOKE_LANDED: &str = "police:smoke_landed";
pub const STONE: &str = "police:stone";
/// Tells the clients of the players in the smoke that they are, each half
/// second.
pub const SMOKED: &str = "police:smoked";
/// One of them in the air longer than this is lost.
const FLIGHT: u64 = 5 * TICKS_PER_SECOND;
/// The cloud: how long, how far, and its middle above the canister.
const CLOUD: u64 = 10 * TICKS_PER_SECOND;
const RADIUS: f64 = 4.0;
const MIDDLE: f64 = 1.2;
/// Puffs each half second; each lasts 3 s (`particles/fumes.json`).
const PUFFS: i32 = 18;
/// The last ones are gone when the cloud is over.
const LAST_PUFFS: u64 = 3 * TICKS_PER_SECOND;
/// The effects last this long after the player has left the smoke: under 20
/// ticks the game lifts blindness little by little.
const LINGER: i32 = 32;
/// Ticks between two hisses.
const HISS: u64 = 2 * TICKS_PER_SECOND;
/// How far from the middle of a player a stone is aimed, at most.
const MISS: f64 = 0.6;
/// How hard a stone that takes nothing still pushes, in blocks a tick.
const PUSH: f64 = 0.35;
/// What the game multiplies a mob's blow by in Hard.
const HARD: f32 = 1.5;

pub struct Keys {
    pub puff: ParticleKey,
    pub trail: ParticleKey,
    pub blindness: EffectKey,
    pub slowness: EffectKey,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

pub fn set_keys(keys: Keys) {
    let _ = KEYS.set(keys);
}

/// Whether `kind` is one of these.
pub fn is_kind(kind: &str) -> bool {
    [SMOKE, SMOKE_LANDED, STONE].contains(&kind)
}

/// Where one of them ended.
struct Impact {
    projectile: u32,
    at: [f64; 3],
    face: [i32; 3],
    /// A stone on who it was for.
    hit: bool,
}

/// Apart from [`Police`], as `server::hit` is: the hook never waits for it.
static IMPACTS: Mutex<Vec<Impact>> = Mutex::new(Vec::new());
/// The stones in the air, and who each is for (entity ids).
static STONES: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

fn lock<T>(list: &Mutex<Vec<T>>) -> std::sync::MutexGuard<'_, Vec<T>> {
    list.lock().unwrap_or_else(|e| e.into_inner())
}

/// The impact hook: they fly through people and animals, but for a stone
/// through who it is for, and stop at blocks. The game's own impact never
/// happens.
pub fn impact(host: &mut dyn ServerHost, event: &ProjectileImpactEvent<'_>) -> Flow {
    if event.kind == SMOKE_LANDED {
        return Flow::Cancel;
    }
    let met = |id| lock(&STONES).contains(&(event.projectile, id));
    let hit = event.entity.is_some_and(met);
    if event.entity.is_none() || hit {
        lock(&IMPACTS).push(Impact {
            projectile: event.projectile,
            at: event.at,
            face: event.face,
            hit,
        });
        if let Some(missile) = host.entity(event.projectile) {
            missile.discard(host);
        }
    }
    Flow::Cancel
}

/// A canister or a stone in the air.
struct Missile {
    entity: EntityRef,
    level: LevelRef,
    throw: Throw,
    /// Who it is for, and who threw it.
    target: u32,
    thrower: EntityRef,
    since: u64,
}

struct Cloud {
    canister: Option<EntityRef>,
    level: LevelRef,
    at: [f64; 3],
    target: u32,
    since: u64,
}

#[derive(Default)]
pub struct Missiles {
    pub chases: Chases,
    flying: Vec<Missile>,
    clouds: Vec<Cloud>,
}

impl Missiles {
    /// What is to be thrown at `target` now: one canister at a time.
    pub fn due(&self, target: u32, now: u64, rules: Rules, perched: bool) -> Option<Throw> {
        let flying = |m: &Missile| m.target == target && m.throw == Throw::Smoke;
        let smoked =
            self.flying.iter().any(flying) || self.clouds.iter().any(|c| c.target == target);
        let rules = Rules {
            smoke_after: rules.smoke_after.filter(|_| !smoked),
            ..rules
        };
        self.chases.due(target, now, rules, perched)
    }

    /// `thrower` lets go of a `throw` at `target`, who stands at `to`.
    pub fn launch(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        throw: Throw,
        thrower: EntityRef,
        (target, to): (u32, [f64; 3]),
        now: u64,
    ) {
        let Some(eye) = thrower.eye_position(&*host) else {
            return;
        };
        let far = [0, 1, 2].map(|k| to[k] - eye[k]);
        let far = far.iter().map(|d| d * d).sum::<f64>().sqrt();
        let ticks = throwing::flight(throw, far);
        let (kind, to) = match throw {
            Throw::Smoke => (SMOKE, self.chases.ahead(target, to, ticks)),
            Throw::Stone => {
                let mut dice = Dice::new(thrower.id());
                let mut off = || (dice.roll() * 2.0 - 1.0) * MISS;
                (STONE, [to[0] + off(), to[1] + 1.0 + off(), to[2] + off()])
            }
        };
        let Some(entity) = summon(host, level, kind, eye, throwing::arc(eye, to, ticks)) else {
            log::warn!("police: could not throw {kind}");
            return;
        };
        if throw == Throw::Stone {
            lock(&STONES).push((entity.id(), target));
        }
        let pitch = if throw == Throw::Smoke { 0.5 } else { 0.8 };
        sound(
            host,
            level,
            "minecraft:entity.snowball.throw",
            eye,
            0.9,
            pitch,
        );
        self.flying.push(Missile {
            entity,
            level,
            throw,
            target,
            thrower,
            since: now,
        });
    }

    /// The canister of `missile` met a block: it lies there and smokes, or
    /// falls along it.
    fn land(&mut self, host: &mut dyn ServerHost, missile: Missile, impact: &Impact, now: u64) {
        let (level, face) = (missile.level, impact.face.map(f64::from));
        if impact.face[1] <= 0 {
            let at = [0, 1, 2].map(|k| impact.at[k] + face[k] * 0.3);
            if let Some(entity) = summon(host, level, SMOKE, at, [0.0; 3]) {
                self.flying.push(Missile { entity, ..missile });
            }
            return;
        }
        let canister = balls::summon_still(host, level, SMOKE_LANDED, impact.at);
        sound(
            host,
            level,
            "minecraft:block.chain.hit",
            impact.at,
            0.8,
            0.8,
        );
        self.clouds.push(Cloud {
            canister,
            level,
            at: impact.at,
            target: missile.target,
            since: now,
        });
    }

    fn clear(&mut self, host: &mut dyn ServerHost) {
        for missile in self.flying.drain(..) {
            missile.entity.discard(host);
        }
        for canister in self.clouds.drain(..).filter_map(|c| c.canister) {
            canister.discard(host);
        }
        self.chases.clear();
        lock(&STONES).clear();
        lock(&IMPACTS).clear();
    }
}

impl Police {
    /// Every tick, after `level`'s: what was thrown there.
    pub fn missiles_ticked(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let now = self.now;
        let missiles = &mut self.missiles;
        if missiles.flying.is_empty() && missiles.clouds.is_empty() {
            return;
        }
        let mut n = 0;
        while n < missiles.flying.len() {
            let m = &missiles.flying[n];
            if m.level != level {
                n += 1;
                continue;
            }
            let id = m.entity.id();
            let impact = {
                let mut impacts = lock(&IMPACTS);
                let here = impacts.iter().position(|i| i.projectile == id);
                here.map(|i| impacts.swap_remove(i))
            };
            let lost = now.saturating_sub(m.since) > FLIGHT || !host.entity_is_valid(m.entity);
            if impact.is_none() && !lost {
                if m.throw == Throw::Smoke
                    && now.is_multiple_of(2)
                    && let Some(at) = m.entity.position(&*host)
                {
                    trail(host, level, at);
                }
                n += 1;
                continue;
            }
            let missile = missiles.flying.swap_remove(n);
            missile.entity.discard(host);
            lock(&STONES).retain(|(stone, _)| *stone != id);
            let Some(impact) = impact else {
                continue;
            };
            match missile.throw {
                Throw::Smoke => missiles.land(host, missile, &impact, now),
                Throw::Stone => {
                    sound(
                        host,
                        level,
                        "minecraft:block.stone.hit",
                        impact.at,
                        0.9,
                        1.1,
                    );
                    if impact.hit {
                        stoned(host, &missile, self.config.stone_damage);
                    }
                }
            }
        }
        missiles.clouds.retain(|cloud| {
            let age = now.saturating_sub(cloud.since);
            if cloud.level != level {
                return true;
            }
            if age >= CLOUD {
                if let Some(canister) = cloud.canister {
                    canister.discard(host);
                }
                return false;
            }
            smoke(host, cloud, age);
            true
        });
    }

    pub fn missiles_stop(&mut self, host: &mut dyn ServerHost) {
        self.missiles.clear(host);
    }
}

/// A cloud's tick, `age` after it landed: its puffs, its hiss, and the
/// players in it.
fn smoke(host: &mut dyn ServerHost, cloud: &Cloud, age: u64) {
    let middle = [cloud.at[0], cloud.at[1] + MIDDLE, cloud.at[2]];
    if age.is_multiple_of(HISS) {
        let hiss = "minecraft:block.fire.extinguish";
        sound(host, cloud.level, hiss, cloud.at, 0.5, 0.7);
    }
    if !age.is_multiple_of(EVERY) {
        return;
    }
    // It spreads in a second and a half.
    let grown = ((age + EVERY) as f64 / 30.0).min(1.0);
    if age + LAST_PUFFS <= CLOUD {
        puffs(host, cloud.level, middle, 0.45 * RADIUS * grown, PUFFS);
    }
    let reach = RADIUS * grown;
    let mut inside = Vec::new();
    for player in players_within(&*host, cloud.level, middle, reach) {
        let Some(at) = player.entity().position(&*host) else {
            continue;
        };
        let [x, y, z] = [0, 1, 2].map(|k| at[k] - middle[k]);
        let y = y + 1.0;
        if x * x + y * y + z * z <= reach * reach && fair_game(&*host, player) {
            blind(host, player);
            inside.push(player);
        }
    }
    if !inside.is_empty() {
        let id = PayloadId(SMOKED.into());
        let _ = host.send_payload_to_players(&inside, &id, PayloadBytes(Vec::new()));
    }
}

/// `player` sees next to nothing and walks slower, for a moment.
fn blind(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(keys) = KEYS.get() else {
        return;
    };
    for key in [keys.blindness, keys.slowness] {
        let effect = ActiveEffect::new(key, LINGER, 0, false, false, true);
        let _ = LivingRef::new(player.entity()).add_effect(host, &effect);
    }
}

/// A stone is on who it was for: a little pain, and a push.
fn stoned(host: &mut dyn ServerHost, stone: &Missile, damage: f32) {
    let player = (host.players().server_players().into_iter())
        .find(|p| p.entity().id() == stone.target)
        .filter(|&p| fair_game(&*host, p));
    let Some(player) = player else {
        return;
    };
    let entity = player.entity();
    let health = host.living(entity).and_then(|l| l.health(&*host));
    let takes = throwing::hurt(health.unwrap_or(0.0), damage);
    if takes > 0.0 {
        // A mob's blow hurts more in Hard: a stone doesn't.
        let hard = entity.level(&*host).and_then(|l| l.difficulty(&*host)) == Some("hard");
        let asked = if hard { takes / HARD } else { takes };
        let _ = entity.hurt(host, "minecraft:thrown", asked, Some(stone.thrower), None);
    } else if let (Some(at), Some(from)) = (entity.position(&*host), stone.thrower.position(&*host))
    {
        let away = [at[0] - from[0], at[2] - from[2]];
        let far = (away[0] * away[0] + away[1] * away[1]).sqrt().max(0.1);
        let push = [away[0] / far * PUSH, PUSH * 0.6, away[1] / far * PUSH];
        entity.push(host, push);
    }
}

/// One of them at `at`, going at `speed`, never saved.
fn summon(
    host: &mut dyn ServerHost,
    level: LevelRef,
    kind: &str,
    at: [f64; 3],
    speed: [f64; 3],
) -> Option<EntityRef> {
    let dimension = level.dimension().id(&*host)?;
    let id = host.summon(&dimension, kind, at, Compound::new())?;
    let entity = host.entity(id)?;
    entity.set_saved(host, false);
    entity.set_velocity(host, speed);
    Some(entity)
}

/// What a canister leaves behind it in the air.
fn trail(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
    if let Some(keys) = KEYS.get() {
        let trail = ParticleOptions::simple(keys.trail);
        let _ = level.send_particles(host, &trail, None, at, [0.05; 3], 0.004, 1);
    }
}

fn puffs(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], spread: f64, count: i32) {
    if let Some(keys) = KEYS.get() {
        let puff = ParticleOptions::simple(keys.puff);
        let spread = [spread, spread * 0.6, spread];
        let _ = level.send_particles(host, &puff, None, at, spread, 0.004, count);
    }
}

fn sound(
    host: &mut dyn ServerHost,
    level: LevelRef,
    sound: &str,
    at: [f64; 3],
    volume: f32,
    pitch: f32,
) {
    let _ = level.play_sound(host, sound, at, SoundSource::Hostile, volume, pitch);
}
