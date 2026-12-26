//! The window's own player on foot near the vehicles: stopped by their
//! sides, standing on them and carried, pushed out of their way. The game
//! lets each client move its own player, so it is done here, right after the
//! player's own move of the tick (`player_tick_post`) and before anything is
//! drawn, against the vehicles as they are drawn. A hit is told to the
//! server, which hurts and throws.
use crate::client::send;
use crate::kind::Kind;
use crate::proto::{self, Act};
use crate::solid::{self, HARMLESS, Pose, Touch, Walk, add, sub};
use mod_api::{ClientHost, EntityRef, LevelRef};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};

/// Ticks without a touch before the same vehicle can hit again.
const APART: u64 = 10;
/// The server kicks who hovers for 80 ticks, and what it calls hovering ends
/// with a move down: standing on a vehicle, the game lets them fall this
/// fast for a tick of every `DIP_EVERY`, taken back before it is drawn.
const DIP: f64 = -0.08;
const DIP_EVERY: u64 = 20;

/// The player's id while standing on a vehicle, 0 otherwise.
static STANDING: AtomicU32 = AtomicU32::new(0);

/// Whether `player` stands on a vehicle: sneaking there, the game sees no
/// block under them and would hold them as at the edge of a cliff.
pub fn stands(player: u32) -> bool {
    player != 0 && STANDING.load(Ordering::Relaxed) == player
}

/// A vehicle near the player, where it was a tick ago.
pub struct Near {
    pub id: u32,
    pub kind: Kind,
    pub before: Pose,
}

#[derive(Default)]
pub struct Afoot {
    ticks: u64,
    /// The vehicle stood on, and how fast it carries.
    on: Option<(u32, [f64; 2])>,
    touched: HashMap<u32, u64>,
}

/// The player during the step: where, how fast, how big.
struct Body {
    me: EntityRef,
    level: LevelRef,
    at: [f64; 3],
    velocity: [f64; 3],
    half: f64,
    height: f64,
}

impl Afoot {
    pub fn step(&mut self, host: &mut dyn ClientHost, me: EntityRef, near: &[Near]) {
        self.ticks += 1;
        let was = self.on.take();
        let on_foot = me.vehicle(&*host).is_none() && me.spectator(&*host) != Some(true);
        let body = read(&*host, me).filter(|_| on_foot && (was.is_some() || !near.is_empty()));
        let (Some(mut body), Some(from)) = (body, me.previous_position(&*host)) else {
            STANDING.store(0, Ordering::Relaxed);
            return;
        };
        let flying = host.local_is_flying();
        let was = was.filter(|_| !flying);
        let mut touched = was.is_some();
        for v in near {
            touched |= self.meet(host, &mut body, from, was, flying, v);
        }
        if !touched {
            return;
        }
        // Off it, by a jump or over its edge, they keep the speed it gave.
        if let Some((id, c)) = was
            && self.on.is_none_or(|(on, _)| on != id)
        {
            body.velocity[0] += c[0];
            body.velocity[2] += c[1];
        }
        host.set_local_player_velocity(body.velocity);
        let grounded = self.on.is_some() || on_block(&*host, &body);
        host.set_local_player_on_ground(grounded);
        let standing = self.on.map_or(0, |_| me.id());
        STANDING.store(standing, Ordering::Relaxed);
    }

    /// One vehicle's say. True when it touched them.
    fn meet(
        &mut self,
        host: &mut dyn ClientHost,
        body: &mut Body,
        from: [f64; 3],
        was: Option<(u32, [f64; 2])>,
        flying: bool,
        v: &Near,
    ) -> bool {
        let Some(now) = pose(&*host, v.id) else {
            return false;
        };
        // Teleported: it went through nobody.
        let gone = sub(now.pos, v.before.pos).iter().any(|d| d.abs() > 4.0);
        let before = if gone { now } else { v.before };
        let held = was.filter(|(id, _)| *id == v.id).map(|(_, c)| c);
        let walk = Walk {
            from,
            to: body.at,
            half: body.half,
            height: body.height,
            rising: body.velocity[1] > 0.0,
            carried: held,
        };
        match solid::touch(v.kind.spec().solids, before, now, &walk) {
            Touch::Out { to, carried, side } => {
                if let Some(c) = carried {
                    body.velocity[1] = 0.0;
                    if !flying {
                        self.land(body, v.id, c, held.is_some());
                    }
                }
                body.go(host, sub(to, body.at));
                if let Some((out, speed)) = side {
                    let into = body.velocity[0] * out[0] + body.velocity[2] * out[1];
                    if into < 0.0 {
                        body.velocity[0] -= into * out[0];
                        body.velocity[2] -= into * out[1];
                    }
                    if !flying && held.is_none() {
                        self.hit(host, v.id, speed);
                    }
                    self.touched.insert(v.id, self.ticks);
                }
                carried.is_some() || side.is_some()
            }
            Touch::Inside(spots) => {
                self.touched.insert(v.id, self.ticks);
                let free = spots.into_iter().find(|s| body.fits(&*host, *s));
                if let Some(spot) = free {
                    body.go(host, solid::ease(body.at, spot));
                }
                true
            }
        }
    }

    /// Standing on `vehicle`, which carries at `c`: their own speed is then
    /// the one they walk on it with.
    fn land(&mut self, body: &mut Body, vehicle: u32, c: [f64; 2], already: bool) {
        if !already {
            body.velocity[0] -= c[0];
            body.velocity[2] -= c[1];
        }
        if self.ticks.is_multiple_of(DIP_EVERY) {
            body.velocity[1] = DIP;
        }
        self.on = Some((vehicle, c));
        STANDING.store(body.me.id(), Ordering::Relaxed);
    }

    /// Run into at `speed`: once, until they have been apart a moment.
    fn hit(&self, host: &mut dyn ClientHost, vehicle: u32, speed: f64) {
        let lately = self
            .touched
            .get(&vehicle)
            .is_some_and(|at| self.ticks - at < APART);
        if speed >= HARMLESS && !lately {
            let speed = (speed * 100.0).round().min(255.0) as u8;
            send(
                host,
                proto::ACT,
                proto::write_act(Act::Hit { vehicle, speed }),
            );
        }
    }

    pub fn left_the_world(&mut self) {
        *self = Afoot::default();
        STANDING.store(0, Ordering::Relaxed);
    }
}

impl Body {
    /// Moved by `by`, as far as the blocks let them.
    fn go(&mut self, host: &mut dyn ClientHost, by: [f64; 3]) {
        if by.iter().all(|d| d.abs() < 1e-9) {
            return;
        }
        if let Ok(Some(moved)) = host.move_local_player_by(by) {
            self.at = add(self.at, moved);
        }
    }

    fn fits(&self, host: &dyn ClientHost, at: [f64; 3]) -> bool {
        let room = solid::room(at, self.half, self.height);
        self.level.has_collisions(host, room) == Some(false)
    }
}

fn read(host: &dyn ClientHost, me: EntityRef) -> Option<Body> {
    let [low, high] = me.bounding_box(host)?;
    Some(Body {
        me,
        level: me.level(host)?,
        at: me.position(host)?,
        velocity: me.velocity(host)?,
        half: (high[0] - low[0]) / 2.0,
        height: high[1] - low[1],
    })
}

fn pose(host: &dyn ClientHost, id: u32) -> Option<Pose> {
    let entity = host.entity(id)?;
    Some(Pose {
        pos: entity.position(host)?,
        yaw: f64::from(entity.rotation(host)?[0]),
    })
}

/// Whether a block is right under the feet.
fn on_block(host: &dyn ClientHost, body: &Body) -> bool {
    let ([x, y, z], r) = (body.at, body.half);
    let under = [x - r, y - 0.02, z - r, x + r, y, z + r];
    body.velocity[1] <= 0.0 && body.level.has_collisions(host, under) == Some(true)
}
