//! Who is around a vehicle, for the server: the mobs it stops, carries,
//! pushes and hits, once a tick, and the players standing on it, whose falls
//! end there (their clients move them, `afoot.rs`).
use crate::kind::{Kind, SEAT, Spec};
use crate::physics::{Body, Footprint};
use crate::solid::{self, HARMLESS, Pose, Touch, Walk, sub};
use mod_api::{EntityRef, LevelRef, MoveCause, PlayerRef, ServerHost};
use std::collections::HashMap;

/// Ticks without a touch before a mob can be hit again, and between two hits
/// of a player.
const APART: u64 = 10;
const AGAIN: u64 = 20;
/// A vehicle standing with nobody around looks for them this often.
const IDLE: u64 = 5;
/// What the game takes from a fall.
const SAFE_FALL: f64 = 3.0;

#[derive(Default)]
pub struct Crowd {
    /// The mobs standing on it, and how fast it carries them.
    carried: HashMap<u32, [f64; 2]>,
    touched: HashMap<u32, u64>,
    /// Players hit, and when.
    hit: HashMap<u32, u64>,
    someone: bool,
}

/// A vehicle over a tick.
pub struct Passing {
    pub level: LevelRef,
    pub spec: &'static Spec,
    pub before: Pose,
    pub now: Pose,
    /// 1 going ahead, -1 back.
    pub way: f64,
    pub driver: Option<EntityRef>,
}

impl Crowd {
    /// A tick of `v` among them, at tick `now`. True when it hit one.
    pub fn step(&mut self, host: &mut dyn ServerHost, v: &Passing, now: u64) -> bool {
        if v.before == v.now && !self.someone && !now.is_multiple_of(IDLE) {
            return false;
        }
        let was = std::mem::take(&mut self.carried);
        self.someone = false;
        self.touched.retain(|_, at| now - *at < APART);
        self.hit.retain(|_, at| now - *at < AGAIN);
        let mut hit = false;
        for e in around(&*host, v) {
            let kind = e.kind(&*host).map(|k| k.id(&*host));
            let Some(kind) = kind.filter(|k| k != SEAT && Kind::from_id(k).is_none()) else {
                continue;
            };
            if host.living(e).is_none() || e.vehicle(&*host).is_some() {
                continue;
            }
            self.someone = true;
            if kind == "minecraft:player" {
                end_fall(host, e, v);
            } else {
                hit |= self.mob(host, e, was.get(&e.id()).copied(), v, now);
            }
        }
        hit
    }

    fn mob(
        &mut self,
        host: &mut dyn ServerHost,
        mob: EntityRef,
        carried: Option<[f64; 2]>,
        v: &Passing,
        now: u64,
    ) -> bool {
        let (Some([low, high]), Some(at), Some(mut velocity)) = (
            mob.bounding_box(&*host),
            mob.position(&*host),
            mob.velocity(&*host),
        ) else {
            return false;
        };
        let walk = Walk {
            from: mob.previous_position(&*host).unwrap_or(at),
            to: at,
            half: (high[0] - low[0]) / 2.0,
            height: high[1] - low[1],
            rising: velocity[1] > 0.0,
            carried,
        };
        match solid::touch(v.spec.solids, v.before, v.now, &walk) {
            Touch::Out { to, carried, side } => {
                go(host, mob, at, sub(to, at));
                if let Some(c) = carried {
                    self.carried.insert(mob.id(), c);
                    velocity[1] = 0.0;
                    mob.set_velocity(host, velocity);
                    mob.reset_fall_distance(host);
                }
                let Some((_, speed)) = side else {
                    return false;
                };
                let lately = self.touched.insert(mob.id(), now).is_some();
                if speed < HARMLESS || lately || walk.carried.is_some() {
                    return false;
                }
                hurt(host, mob, speed, v.driver);
                mob.set_velocity(host, solid::knock(v.now, v.way, at, speed));
                true
            }
            Touch::Inside(spots) => {
                self.touched.insert(mob.id(), now);
                let free = spots.iter().find(|s| {
                    let room = solid::room(**s, walk.half, walk.height);
                    v.level.has_collisions(&*host, room) == Some(false)
                });
                if let Some(spot) = free {
                    go(host, mob, at, solid::ease(at, *spot));
                }
                false
            }
        }
    }

    /// `player` says `v` ran into them at `speed`: hurt and thrown, unless
    /// that was just done. True when it was.
    pub fn hit_player(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        v: &Passing,
        speed: f64,
        now: u64,
    ) -> bool {
        let who = player.entity();
        let Some(at) = who.position(&*host) else {
            return false;
        };
        let again = self.hit.get(&who.id()).is_some_and(|t| now - t < AGAIN);
        if speed < HARMLESS || again {
            return false;
        }
        self.hit.insert(who.id(), now);
        hurt(host, who, speed, v.driver);
        // After the hurt, which tells their client a speed of its own.
        player.set_velocity(host, solid::knock(v.now, v.way, at, speed));
        true
    }
}

/// The entities within reach of the vehicle this tick. A player's place
/// here is a little late on their screen's: looked for farther ahead of a
/// fast vehicle.
fn around(host: &dyn ServerHost, v: &Passing) -> Vec<EntityRef> {
    let moved = sub(v.now.pos, v.before.pos);
    let r = 1.0 + 4.0 * moved[0].hypot(moved[2]);
    let Body { height, .. } = v.spec.body;
    let [x0, z0, x1, z1] = Footprint::of(&v.spec.body, v.now.pos, v.now.yaw).bounds();
    let y = v.now.pos[1];
    let min = [x0 - r, y - 1.0, z0 - r];
    let max = [x1 + r, y + height + 1.0, z1 + r];
    v.level.entities_in(host, min, max).unwrap_or_default()
}

/// A player on the vehicle has landed: the server, which knows no ground
/// there, would count all their fall when they next touch a block.
fn end_fall(host: &mut dyn ServerHost, player: EntityRef, v: &Passing) {
    let Some(at) = player.position(&*host) else {
        return;
    };
    let (low, up) = (v.spec.solids[0][4], at[1] - v.now.pos[1]);
    let fallen = player.fall_distance(&*host).unwrap_or(0.0);
    if fallen <= 0.0 || up < low - 0.5 || up > v.spec.body.height + 0.5 {
        return;
    }
    let harm = (fallen - SAFE_FALL).ceil();
    if harm > 0.0 {
        player.hurt(host, "minecraft:fall", harm as f32, None, None);
    }
    player.reset_fall_distance(host);
}

/// Flying into a wall, as the game calls it: it throws nobody by itself and
/// says who drove.
fn hurt(host: &mut dyn ServerHost, who: EntityRef, speed: f64, driver: Option<EntityRef>) {
    let harm = solid::damage(speed);
    if harm > 0.0 {
        who.hurt(host, "minecraft:fly_into_wall", harm, driver, driver);
    }
}

/// Moves `mob` by `by`, stopped by blocks; one that is ridden, whose rider
/// moves it, is put there.
fn go(host: &mut dyn ServerHost, mob: EntityRef, at: [f64; 3], by: [f64; 3]) {
    if by.iter().all(|d| d.abs() < 1e-6) {
        return;
    }
    if mob.displace(host, by, MoveCause::SelfMovement).is_none() {
        mob.teleport_to(host, solid::add(at, by), None);
    }
}
