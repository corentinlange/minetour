//! How a vehicle moves, one tick at a time: its speed and steering, its body
//! against the blocks' collision boxes and the other vehicles, steps of up
//! to two blocks climbed a little each tick (up a ramp before them, so it
//! doesn't stop to climb), slopes followed down, gravity and water. Pure:
//! the server hands it the boxes around the vehicle.
//!
//! The body is a box turned with the vehicle (`Footprint`), tested against
//! the blocks' boxes on the four axes that can separate them.

use crate::boost;

/// A box in the world: min x, y, z then max x, y, z.
pub type Aabb = [f64; 6];

/// Overlaps smaller than this don't count: a body resting on a block or
/// touching a wall isn't in it.
const EPS: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub length: f64,
    pub width: f64,
    pub height: f64,
}

/// How a vehicle drives, in blocks and blocks per tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handling {
    pub max_speed: f64,
    pub reverse_speed: f64,
    pub accel: f64,
    pub brake: f64,
    /// Slowing down with the pedals up.
    pub coast: f64,
    /// Degrees a tick, wheels turned all the way, at speed.
    pub turn: f64,
    /// The highest step it climbs.
    pub step: f64,
    /// How fast it climbs one.
    pub climb: f64,
}

impl Handling {
    /// While boosting: a higher top speed, reached sooner.
    pub fn boosted(&self) -> Handling {
        Handling {
            max_speed: self.max_speed * boost::SPEED,
            accel: self.accel * boost::ACCEL,
            ..*self
        }
    }

    /// The fastest it ever goes, boosting: the server holds it to that.
    pub fn limit(&self) -> f64 {
        self.max_speed * boost::SPEED
    }
}

/// What the driver holds down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controls {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub brake: bool,
}

/// Where a vehicle is and how it moves. `yaw` in degrees as the game turns
/// entities: 0 faces south (+z), 90 west.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub pos: [f64; 3],
    pub yaw: f64,
    /// Along its heading, backwards below 0.
    pub speed: f64,
    pub vy: f64,
    pub on_ground: bool,
}

impl Motion {
    pub fn at(pos: [f64; 3], yaw: f64) -> Motion {
        Motion {
            pos,
            yaw,
            speed: 0.0,
            vy: 0.0,
            on_ground: true,
        }
    }
}

/// What happened during a tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    /// It hit something it can't climb, fast.
    pub crashed: bool,
    /// It rose onto a step.
    pub climbing: bool,
}

/// The vehicle's way forward, as `[x, z]`.
pub fn forward(yaw: f64) -> [f64; 2] {
    let r = yaw.to_radians();
    [-r.sin(), r.cos()]
}

/// Its left, as `[x, z]`.
pub fn left(yaw: f64) -> [f64; 2] {
    let r = yaw.to_radians();
    [r.cos(), r.sin()]
}

/// The ground plan of a body, turned with its vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    pub center: [f64; 2],
    pub yaw: f64,
    /// Half its length and half its width.
    pub half: [f64; 2],
}

impl Footprint {
    pub fn of(body: &Body, pos: [f64; 3], yaw: f64) -> Footprint {
        Footprint {
            center: [pos[0], pos[2]],
            yaw,
            half: [body.length / 2.0, body.width / 2.0],
        }
    }

    fn moved(&self, by: [f64; 2]) -> Footprint {
        Footprint {
            center: [self.center[0] + by[0], self.center[1] + by[1]],
            ..*self
        }
    }

    /// Its extent along `axis` (a unit vector): centre and half width.
    fn project(&self, axis: [f64; 2]) -> (f64, f64) {
        let [f, l] = [forward(self.yaw), left(self.yaw)];
        let c = self.center[0] * axis[0] + self.center[1] * axis[1];
        let r = self.half[0] * (f[0] * axis[0] + f[1] * axis[1]).abs()
            + self.half[1] * (l[0] * axis[0] + l[1] * axis[1]).abs();
        (c, r)
    }

    /// The square around it, as `[min x, min z, max x, max z]`.
    pub fn bounds(&self) -> [f64; 4] {
        let (_, rx) = self.project([1.0, 0.0]);
        let (_, rz) = self.project([0.0, 1.0]);
        [
            self.center[0] - rx,
            self.center[1] - rz,
            self.center[0] + rx,
            self.center[1] + rz,
        ]
    }

    /// Whether it overlaps a box's ground plan.
    pub fn overlaps_box(&self, b: &Aabb) -> bool {
        let center = [(b[0] + b[3]) / 2.0, (b[2] + b[5]) / 2.0];
        let half = [(b[3] - b[0]) / 2.0, (b[5] - b[2]) / 2.0];
        let axes = [[1.0, 0.0], [0.0, 1.0], forward(self.yaw), left(self.yaw)];
        axes.iter().all(|&a| {
            let (c, r) = self.project(a);
            let bc = center[0] * a[0] + center[1] * a[1];
            let br = half[0] * a[0].abs() + half[1] * a[1].abs();
            (c - bc).abs() < r + br - EPS
        })
    }

    /// How far to move a box (an entity's) out of the body this footprint
    /// stands for, from `bottom` to `top`: onto its roof when its feet are
    /// near the top, else the shortest way out sideways. None when the box
    /// isn't in the body.
    pub fn push_out(&self, bottom: f64, top: f64, b: &Aabb) -> Option<[f64; 3]> {
        if b[1] >= top - EPS || b[4] <= bottom + EPS || !self.overlaps_box(b) {
            return None;
        }
        if b[1] >= top - 0.6 {
            return Some([0.0, top - b[1], 0.0]);
        }
        let center = [(b[0] + b[3]) / 2.0, (b[2] + b[5]) / 2.0];
        let half = [(b[3] - b[0]) / 2.0, (b[5] - b[2]) / 2.0];
        let axes = [[1.0, 0.0], [0.0, 1.0], forward(self.yaw), left(self.yaw)];
        let mut best: Option<(f64, [f64; 2])> = None;
        for a in axes {
            let (c, r) = self.project(a);
            let bc = center[0] * a[0] + center[1] * a[1];
            let br = half[0] * a[0].abs() + half[1] * a[1].abs();
            let depth = r + br - (c - bc).abs();
            let away = if bc >= c { 1.0 } else { -1.0 } * (depth + 0.02);
            if best.is_none_or(|(d, _)| depth < d) {
                best = Some((depth, [a[0] * away, a[1] * away]));
            }
        }
        best.map(|(_, v)| [v[0], 0.0, v[1]])
    }

    /// Whether it overlaps another footprint.
    pub fn overlaps(&self, other: &Footprint) -> bool {
        let axes = [
            forward(self.yaw),
            left(self.yaw),
            forward(other.yaw),
            left(other.yaw),
        ];
        axes.iter().all(|&a| {
            let (c, r) = self.project(a);
            let (oc, or) = other.project(a);
            (c - oc).abs() < r + or - EPS
        })
    }
}

/// Another vehicle nearby: it can't be driven into or climbed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    pub footprint: Footprint,
    pub bottom: f64,
    pub top: f64,
}

/// What is around the vehicle this tick.
pub struct Surroundings<'a> {
    /// The blocks' collision boxes in `region`.
    pub blocks: &'a [Aabb],
    pub others: &'a [Obstacle],
    /// How deep the water is from the vehicle's bottom.
    pub water: f64,
}

/// The part of the world a tick of `step` can look at: ask for the blocks'
/// boxes there.
pub fn region(body: &Body, handling: &Handling, m: &Motion) -> Aabb {
    let ahead = m.speed.abs() + ramp_length(handling);
    let reach = (body.length.powi(2) + body.width.powi(2)).sqrt() / 2.0 + ahead + 0.5;
    let [x, y, z] = m.pos;
    [
        x - reach,
        y - 2.2 + m.vy.min(0.0),
        z - reach,
        x + reach,
        y + body.height + handling.step + 0.5,
        z + reach,
    ]
}

/// Whether the body, standing at height `y`, is in a block.
fn hits_blocks(blocks: &[Aabb], fp: &Footprint, y: f64, height: f64) -> bool {
    blocks
        .iter()
        .any(|b| b[4] > y + EPS && b[1] < y + height - EPS && fp.overlaps_box(b))
}

fn hits_others(others: &[Obstacle], fp: &Footprint, y: f64, height: f64) -> bool {
    others
        .iter()
        .any(|o| o.top > y + EPS && o.bottom < y + height - EPS && fp.overlaps(&o.footprint))
}

fn free(env: &Surroundings, fp: &Footprint, y: f64, height: f64) -> bool {
    !hits_blocks(env.blocks, fp, y, height) && !hits_others(env.others, fp, y, height)
}

/// The highest top of the blocks under the body between heights `low` and
/// `high`: the ground it stands on.
fn ground(blocks: &[Aabb], fp: &Footprint, high: f64, low: f64) -> Option<f64> {
    blocks
        .iter()
        .filter(|b| b[4] <= high + EPS && b[4] >= low - EPS && fp.overlaps_box(b))
        .map(|b| b[4])
        .fold(None, |best: Option<f64>, top| {
            Some(best.map_or(top, |b| b.max(top)))
        })
}

/// How high the body must rise to stand at `to`, coming from `from` at
/// height `y`: the lowest block top within `max` that leaves it free there,
/// with room above it where it stands now.
fn step_up(
    env: &Surroundings,
    from: &Footprint,
    to: &Footprint,
    y: f64,
    height: f64,
    max: f64,
) -> Option<f64> {
    let mut tops: Vec<f64> = env
        .blocks
        .iter()
        .filter(|b| b[4] > y + EPS && b[4] <= y + max + EPS && to.overlaps_box(b))
        .map(|b| b[4])
        .collect();
    tops.sort_by(f64::total_cmp);
    tops.dedup();
    tops.into_iter()
        .find(|&top| free(env, to, top, height) && free(env, from, top, height))
        .map(|top| top - y)
}

/// How far, in blocks, a vehicle rises a block on its way up a step: at
/// its top speed, `climb` a tick.
fn ramp_slope(h: &Handling) -> f64 {
    h.climb / h.max_speed
}

/// How far before a step its ramp starts, for the highest step.
fn ramp_length(h: &Handling) -> f64 {
    h.step / ramp_slope(h)
}

/// Where along its way it looks for steps, in blocks.
const RAMP_STEP: f64 = 0.25;

/// The height the body should already be at, standing at `fp` at height
/// `y` and going `way` (of length 1): as if each step ahead it can climb
/// had a ramp before it, `ramp_slope` steep. None when no ramp is above it.
fn ramp(
    env: &Surroundings,
    fp: &Footprint,
    way: [f64; 2],
    y: f64,
    height: f64,
    h: &Handling,
) -> Option<f64> {
    let slope = ramp_slope(h);
    let tops: Vec<Aabb> = env
        .blocks
        .iter()
        .filter(|b| b[4] > y + EPS && b[4] <= y + h.step + EPS)
        .copied()
        .collect();
    if tops.is_empty() {
        return None;
    }
    let mut best: Option<f64> = None;
    let samples = (ramp_length(h) / RAMP_STEP).ceil() as usize;
    for i in 1..=samples {
        let along = i as f64 * RAMP_STEP;
        let to = fp.moved([way[0] * along, way[1] * along]);
        let Some(top) = ground(&tops, &to, y + h.step, y) else {
            continue;
        };
        let at = top - along * slope;
        if at > y + EPS && best.is_none_or(|b| at > b) && free(env, &to, top, height) {
            best = Some(at);
        }
    }
    best
}

/// The speed after a tick of pedals.
fn accelerate(speed: f64, throttle: i8, brake: bool, h: &Handling, top: f64) -> f64 {
    let toward = |v: f64, target: f64, by: f64| {
        if v > target {
            (v - by).max(target)
        } else {
            (v + by).min(target)
        }
    };
    if brake {
        return toward(speed, 0.0, h.brake);
    }
    match throttle {
        1 if speed < 0.0 => toward(speed, 0.0, h.brake),
        1 if speed > top => toward(speed, top, h.coast * 3.0),
        1 => (speed + h.accel).min(top),
        -1 if speed > 0.0 => toward(speed, 0.0, h.brake),
        -1 => toward(speed, -h.reverse_speed, h.accel * 0.6),
        _ if speed.abs() > top => toward(speed, 0.0, h.coast * 3.0),
        _ => toward(speed, 0.0, h.coast),
    }
}

/// One tick of driving. `engine` false: no throttle, it only rolls on.
pub fn step(
    m: &mut Motion,
    body: &Body,
    h: &Handling,
    controls: Controls,
    engine: bool,
    env: &Surroundings,
) -> Report {
    let mut report = Report::default();
    let wet = env.water > 0.4;
    let top = if wet { h.max_speed * 0.35 } else { h.max_speed };
    let throttle = if engine {
        i8::from(controls.forward) - i8::from(controls.back)
    } else {
        0
    };
    let grounded = m.on_ground || wet;
    if grounded {
        m.speed = accelerate(m.speed, throttle, controls.brake, h, top);
    } else {
        m.speed *= 0.99;
    }

    let height = body.height;
    let y = m.pos[1];
    let here = Footprint::of(body, m.pos, m.yaw);
    if hits_blocks(env.blocks, &here, y, height) {
        // Pushed into a block (flowing water, a piston, a command): rise out of
        // it if there is room above, else drive on as if it weren't there.
        if let Some(rise) = step_up(env, &here, &here, y, height, h.step) {
            m.pos[1] += rise.min(h.climb);
            m.vy = 0.0;
            m.on_ground = true;
            report.climbing = true;
            return report;
        }
        let f = forward(m.yaw);
        m.pos[0] += f[0] * m.speed;
        m.pos[2] += f[1] * m.speed;
        return report;
    }

    // Steering turns it as it rolls, the other way in reverse.
    let steer = f64::from(i8::from(controls.right) - i8::from(controls.left));
    if steer != 0.0 && grounded {
        let grip = (m.speed.abs() / 0.15).min(1.0);
        let yaw = m.yaw + steer * h.turn * grip * m.speed.signum();
        let turned = Footprint::of(body, m.pos, yaw);
        if free(env, &turned, y, height) {
            m.yaw = wrap(yaw);
        }
    }

    let here = Footprint::of(body, m.pos, m.yaw);
    let f = forward(m.yaw);
    let d = [f[0] * m.speed, f[1] * m.speed];
    let mut climbed = false;
    if m.speed != 0.0 {
        let to = here.moved(d);
        if free(env, &to, y, height) {
            m.pos[0] += d[0];
            m.pos[2] += d[1];
            // A step ahead: it goes up a ramp to it instead of stopping in
            // front of it to climb.
            let way = [f[0] * m.speed.signum(), f[1] * m.speed.signum()];
            if m.on_ground
                && let Some(at) = ramp(env, &to, way, y, height, h)
            {
                let lift = (at - y).min(h.climb);
                if free(env, &to, y + lift, height) {
                    m.pos[1] += lift;
                    m.vy = 0.0;
                    climbed = true;
                    report.climbing = true;
                }
            }
        } else if hits_others(env.others, &to, y, height) {
            stop(m, env, &here, d, height, &mut report);
        } else if let Some(rise) = step_up(env, &here, &to, y, height, h.step) {
            // A little higher each tick: it goes on once it is high enough.
            let lift = rise.min(h.climb);
            m.pos[1] += lift;
            if lift >= rise - EPS {
                m.pos[0] += d[0];
                m.pos[2] += d[1];
            }
            if m.speed.abs() > 0.1 {
                m.speed *= 0.97;
            }
            m.vy = 0.0;
            m.on_ground = true;
            climbed = true;
            report.climbing = true;
        } else if d[0].abs() > EPS && free(env, &here.moved([d[0], 0.0]), y, height) {
            // Along the wall.
            m.pos[0] += d[0];
            m.speed *= 0.8;
        } else if d[1].abs() > EPS && free(env, &here.moved([0.0, d[1]]), y, height) {
            m.pos[2] += d[1];
            m.speed *= 0.8;
        } else {
            stop(m, env, &here, d, height, &mut report);
        }
    }
    if !climbed {
        fall(m, body, h, env);
    }
    report
}

/// Stopped by something: it goes as far as it can, up against it.
fn stop(
    m: &mut Motion,
    env: &Surroundings,
    fp: &Footprint,
    d: [f64; 2],
    height: f64,
    report: &mut Report,
) {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..8 {
        let mid = (lo + hi) / 2.0;
        if free(env, &fp.moved([d[0] * mid, d[1] * mid]), m.pos[1], height) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    m.pos[0] += d[0] * lo;
    m.pos[2] += d[1] * lo;
    report.crashed = m.speed.abs() > 0.3;
    m.speed = 0.0;
}

/// Gravity, and the wheels following the ground down a step or a slope
/// instead of jumping off it.
fn fall(m: &mut Motion, body: &Body, h: &Handling, env: &Surroundings) {
    let fp = Footprint::of(body, m.pos, m.yaw);
    let y = m.pos[1];
    if m.on_ground
        && let Some(g) = ground(env.blocks, &fp, y, y - 1.05)
    {
        m.pos[1] = (y - h.climb).max(g);
        m.vy = 0.0;
        return;
    }
    let wet = env.water > 0.2;
    let (gravity, slowest) = if wet { (0.02, -0.15) } else { (0.08, -2.0) };
    m.vy = ((m.vy - gravity) * 0.98).max(slowest);
    let to = y + m.vy;
    match ground(env.blocks, &fp, y, to) {
        Some(g) => {
            m.pos[1] = g;
            m.vy = 0.0;
            m.on_ground = true;
        }
        None => {
            m.pos[1] = to;
            m.on_ground = false;
        }
    }
}

/// Where a vehicle put down at `pos` stands: on the highest ground under it
/// from three blocks down to a block up that leaves room for its body, or
/// at `pos` itself in the air. None when it doesn't fit there at all.
pub fn settle(body: &Body, pos: [f64; 3], yaw: f64, blocks: &[Aabb]) -> Option<f64> {
    let fp = Footprint::of(body, pos, yaw);
    let y = pos[1];
    let mut tops: Vec<f64> = blocks
        .iter()
        .filter(|b| b[4] >= y - 3.0 && b[4] <= y + 1.0 && fp.overlaps_box(b))
        .map(|b| b[4])
        .collect();
    tops.sort_by(|a, b| b.total_cmp(a));
    tops.into_iter()
        .chain([y])
        .find(|&top| !hits_blocks(blocks, &fp, top, body.height))
}

/// An angle in degrees, from -180 to 180.
pub fn wrap(yaw: f64) -> f64 {
    let a = (yaw + 180.0).rem_euclid(360.0) - 180.0;
    if a == -180.0 { 180.0 } else { a }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: Body = Body {
        length: 4.0,
        width: 2.0,
        height: 1.9,
    };
    const HANDLING: Handling = Handling {
        max_speed: 0.75,
        reverse_speed: 0.2,
        accel: 0.03,
        brake: 0.07,
        coast: 0.01,
        turn: 5.0,
        step: 2.1,
        climb: 0.3,
    };
    const GAS: Controls = Controls {
        forward: true,
        back: false,
        left: false,
        right: false,
        brake: false,
    };

    /// A flat floor with its top at y 0, and the blocks given as `[x, y, z]`.
    fn world(blocks: &[[i32; 3]]) -> Vec<Aabb> {
        let mut boxes = Vec::new();
        for x in -40..40 {
            for z in -40..40 {
                let (x, z) = (f64::from(x), f64::from(z));
                boxes.push([x, -1.0, z, x + 1.0, 0.0, z + 1.0]);
            }
        }
        for &[x, y, z] in blocks {
            let [x, y, z] = [f64::from(x), f64::from(y), f64::from(z)];
            boxes.push([x, y, z, x + 1.0, y + 1.0, z + 1.0]);
        }
        boxes
    }

    /// A wall `height` blocks high across the way south, from z = `at`.
    fn wall(at: i32, height: i32) -> Vec<[i32; 3]> {
        let mut blocks = Vec::new();
        for x in -6..6 {
            for z in at..at + 60 {
                for y in 0..height {
                    blocks.push([x, y, z]);
                }
            }
        }
        blocks
    }

    fn drive(m: &mut Motion, controls: Controls, blocks: &[Aabb], ticks: usize) -> Vec<Report> {
        (0..ticks)
            .map(|_| {
                let env = Surroundings {
                    blocks,
                    others: &[],
                    water: 0.0,
                };
                step(m, &BODY, &HANDLING, controls, true, &env)
            })
            .collect()
    }

    #[test]
    fn it_speeds_up_to_its_top_speed_and_coasts_to_a_stop() {
        let blocks = world(&[]);
        let mut m = Motion::at([0.5, 0.0, -30.0], 0.0);
        drive(&mut m, GAS, &blocks, 60);
        assert!((m.speed - HANDLING.max_speed).abs() < 1e-9);
        assert!(m.pos[2] > -10.0, "it went south");
        assert!(m.pos[1].abs() < 1e-9 && m.on_ground);
        drive(&mut m, Controls::default(), &blocks, 200);
        assert_eq!(m.speed, 0.0);
    }

    #[test]
    fn a_boost_goes_faster_but_never_past_its_limit() {
        let blocks = world(&[]);
        let env = Surroundings {
            blocks: &blocks,
            others: &[],
            water: 0.0,
        };
        // Kept on the floor: each tick starts back at the same place.
        let run = |m: &mut Motion, h: &Handling, ticks: u64| {
            let mut fastest = 0.0f64;
            for _ in 0..ticks {
                m.pos = [0.5, 0.0, -20.0];
                step(m, &BODY, h, GAS, true, &env);
                fastest = fastest.max(m.speed);
            }
            fastest
        };
        let boosted = HANDLING.boosted();
        let mut m = Motion::at([0.5, 0.0, -20.0], 0.0);
        run(&mut m, &HANDLING, 40);
        assert!((m.speed - HANDLING.max_speed).abs() < 1e-9);
        let fastest = run(&mut m, &boosted, 200);
        assert!(fastest > HANDLING.max_speed * 1.3);
        assert!(fastest <= HANDLING.limit() + 1e-9);
        // Once it ends, it slows back down to its usual top speed.
        run(&mut m, &HANDLING, 60);
        assert!((m.speed - HANDLING.max_speed).abs() < 1e-9);
        // Within a boost's length it gains clearly more than without.
        let (mut a, mut b) = (m, m);
        a.speed = 0.3;
        b.speed = 0.3;
        run(&mut a, &boosted, boost::LENGTH);
        run(&mut b, &HANDLING, boost::LENGTH);
        assert!(a.speed > b.speed + 0.2, "{} {}", a.speed, b.speed);
    }

    #[test]
    fn without_its_engine_it_doesnt_go() {
        let blocks = world(&[]);
        let mut m = Motion::at([0.5, 0.0, 0.0], 0.0);
        let env = Surroundings {
            blocks: &blocks,
            others: &[],
            water: 0.0,
        };
        for _ in 0..20 {
            step(&mut m, &BODY, &HANDLING, GAS, false, &env);
        }
        assert_eq!(m.pos, [0.5, 0.0, 0.0]);
    }

    #[test]
    fn braking_and_reversing() {
        let blocks = world(&[]);
        let mut m = Motion::at([0.5, 0.0, 0.0], 0.0);
        m.speed = 0.6;
        let brake = Controls {
            brake: true,
            ..Controls::default()
        };
        drive(&mut m, brake, &blocks, 9);
        assert_eq!(m.speed, 0.0);
        let back = Controls {
            back: true,
            ..Controls::default()
        };
        drive(&mut m, back, &blocks, 40);
        assert!((m.speed + HANDLING.reverse_speed).abs() < 1e-9);
    }

    #[test]
    fn it_steers_while_rolling_and_the_other_way_in_reverse() {
        let blocks = world(&[]);
        let mut m = Motion::at([0.5, 0.0, 0.0], 0.0);
        let left = Controls {
            left: true,
            ..Controls::default()
        };
        drive(&mut m, left, &blocks, 5);
        assert_eq!(m.yaw, 0.0, "standing still, the wheels turn nothing");
        m.speed = 0.5;
        drive(&mut m, left, &blocks, 3);
        assert!(m.yaw < 0.0, "turning left from south is towards east");
        let yaw = m.yaw;
        m.speed = -0.2;
        drive(&mut m, left, &blocks, 3);
        assert!(m.yaw > yaw);
    }

    /// One and two blocks are climbed, a little each tick, never more than
    /// `climb` at once, and it ends on top.
    #[test]
    fn it_climbs_one_and_two_blocks_smoothly() {
        for height in [1, 2] {
            let blocks = world(&wall(6, height));
            let mut m = Motion::at([0.5, 0.0, 0.0], 0.0);
            m.speed = 0.5;
            let mut last = m.pos[1];
            let mut climbing = 0;
            for _ in 0..60 {
                let report = drive(&mut m, GAS, &blocks, 1)[0];
                assert!(m.pos[1] - last <= HANDLING.climb + 1e-9, "no jump");
                assert!(!report.crashed);
                climbing += usize::from(report.climbing);
                last = m.pos[1];
            }
            assert!((m.pos[1] - f64::from(height)).abs() < 1e-9, "on top");
            assert!(m.pos[2] > 12.0, "and on its way");
            assert!(climbing >= height as usize * 3);
        }
    }

    /// It doesn't stop in front of a step to climb it: it goes up a ramp
    /// to it and on all the way, never in a block.
    #[test]
    fn it_keeps_going_as_it_climbs() {
        for height in [1, 2] {
            let blocks = world(&wall(6, height));
            let mut m = Motion::at([0.5, 0.0, 0.0], 0.0);
            m.speed = 0.5;
            for _ in 0..30 {
                let before = m.pos;
                let report = drive(&mut m, GAS, &blocks, 1)[0];
                assert!(
                    m.pos[2] - before[2] > 0.4,
                    "{height}: stopped at {before:?}"
                );
                assert!(m.pos[1] - before[1] <= HANDLING.climb + 1e-9, "no jump");
                assert!(!report.crashed);
                let fp = Footprint::of(&BODY, m.pos, m.yaw);
                assert!(!hits_blocks(&blocks, &fp, m.pos[1], BODY.height));
            }
            assert!((m.pos[1] - f64::from(height)).abs() < 1e-9, "on top");
        }
    }

    /// Stopped on the way up to a step, it comes back down.
    #[test]
    fn short_of_the_step_it_comes_back_down() {
        let blocks = world(&wall(8, 2));
        let mut m = Motion::at([0.5, 0.0, 0.0], 0.0);
        m.speed = 0.5;
        while m.pos[1] < 0.5 {
            drive(&mut m, GAS, &blocks, 1);
        }
        let brake = Controls {
            brake: true,
            ..Controls::default()
        };
        drive(&mut m, brake, &blocks, 30);
        assert!(m.pos[2] + BODY.length / 2.0 < 8.0, "short of the step");
        assert!(m.pos[1].abs() < 1e-9 && m.on_ground);
    }

    #[test]
    fn a_three_block_wall_stops_it() {
        let blocks = world(&wall(6, 3));
        let mut m = Motion::at([0.5, 0.0, 0.0], 0.0);
        m.speed = 0.75;
        let reports = drive(&mut m, GAS, &blocks, 40);
        assert!(reports.iter().any(|r| r.crashed));
        let front = m.pos[2] + BODY.length / 2.0;
        assert!(front <= 6.0 + 1e-9 && front > 5.99, "up against the wall");
        assert!(m.pos[1].abs() < 1e-9);
    }

    #[test]
    fn a_low_ceiling_stops_the_climb() {
        // A step of one block, with a roof two blocks over it.
        let mut blocks = wall(6, 1);
        for x in -6..6 {
            for z in 2..26 {
                blocks.push([x, 2, z]);
            }
        }
        let blocks = world(&blocks);
        let mut m = Motion::at([0.5, 0.0, 0.0], 0.0);
        m.speed = 0.4;
        drive(&mut m, GAS, &blocks, 40);
        assert!(m.pos[1].abs() < 1e-9);
        assert!(m.pos[2] + BODY.length / 2.0 <= 6.0 + 1e-9);
    }

    #[test]
    fn it_follows_the_ground_down_and_falls_off_cliffs() {
        // A one block high plateau it drives off.
        let mut plateau = Vec::new();
        for x in -6..6 {
            for z in -20..0 {
                plateau.push([x, 0, z]);
            }
        }
        let blocks = world(&plateau);
        let mut m = Motion::at([0.5, 1.0, -10.0], 0.0);
        m.speed = 0.5;
        let mut last = m.pos[1];
        for _ in 0..30 {
            drive(&mut m, GAS, &blocks, 1);
            assert!(last - m.pos[1] <= HANDLING.climb + 1e-9, "down gently");
            last = m.pos[1];
        }
        assert!(m.pos[1].abs() < 1e-9 && m.on_ground);

        // From high up, it falls.
        let blocks = world(&[]);
        let mut m = Motion::at([0.5, 10.0, 0.0], 0.0);
        m.on_ground = false;
        drive(&mut m, Controls::default(), &blocks, 3);
        assert!(m.vy < -0.2 && !m.on_ground);
        drive(&mut m, Controls::default(), &blocks, 40);
        assert!(m.pos[1].abs() < 1e-9 && m.on_ground);
    }

    #[test]
    fn it_slides_along_a_wall_it_meets_at_an_angle() {
        // A wall along z, east of the vehicle, met heading south-east.
        let mut blocks = Vec::new();
        for z in -30..30 {
            for y in 0..4 {
                blocks.push([3, y, z]);
            }
        }
        let blocks = world(&blocks);
        let mut m = Motion::at([0.0, 0.0, 0.0], -30.0);
        m.speed = 0.5;
        drive(&mut m, GAS, &blocks, 30);
        assert!(m.pos[2] > 5.0, "it went on along the wall");
        let fp = Footprint::of(&BODY, m.pos, m.yaw);
        assert!(fp.bounds()[2] <= 3.0 + 1e-9, "never in it");
    }

    #[test]
    fn other_vehicles_block_and_cant_be_climbed() {
        let blocks = world(&[]);
        let other = Obstacle {
            footprint: Footprint::of(&BODY, [0.5, 0.0, 6.0], 90.0),
            bottom: 0.0,
            top: 1.9,
        };
        let mut m = Motion::at([0.5, 0.0, 0.0], 0.0);
        m.speed = 0.5;
        for _ in 0..30 {
            let env = Surroundings {
                blocks: &blocks,
                others: &[other],
                water: 0.0,
            };
            step(&mut m, &BODY, &HANDLING, GAS, true, &env);
        }
        assert!(m.pos[1].abs() < 1e-9);
        assert!(!Footprint::of(&BODY, m.pos, m.yaw).overlaps(&other.footprint));
        assert!(m.pos[2] > 2.0, "it got close");
    }

    #[test]
    fn water_slows_it_down() {
        let blocks = world(&[]);
        let mut m = Motion::at([0.5, 0.0, 0.0], 0.0);
        m.speed = 0.75;
        for _ in 0..80 {
            let env = Surroundings {
                blocks: &blocks,
                others: &[],
                water: 0.8,
            };
            step(&mut m, &BODY, &HANDLING, GAS, true, &env);
        }
        assert!((m.speed - HANDLING.max_speed * 0.35).abs() < 1e-9);
    }

    #[test]
    fn stuck_in_a_block_it_rises_out() {
        let blocks = world(&[[0, 0, 0]]);
        let mut m = Motion::at([0.5, 0.0, 0.5], 0.0);
        drive(&mut m, Controls::default(), &blocks, 10);
        assert!((m.pos[1] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn footprints_overlap_as_turned_boxes() {
        let fp = Footprint::of(&BODY, [0.0, 0.0, 0.0], 45.0);
        // The corner of the square around it, but not of the body.
        assert!(!fp.overlaps_box(&[1.6, 0.0, 1.6, 2.0, 1.0, 2.0]));
        assert!(fp.overlaps_box(&[0.0, 0.0, 0.0, 0.2, 1.0, 0.2]));
        // Along its length, at 45 degrees: x and z both negative going forward.
        assert!(fp.overlaps_box(&[-1.3, 0.0, 1.0, -1.1, 1.0, 1.2]));
        // Touching isn't overlapping.
        let straight = Footprint::of(&BODY, [0.0, 0.0, 0.0], 0.0);
        assert!(!straight.overlaps_box(&[1.0, 0.0, -1.0, 2.0, 1.0, 1.0]));
        assert!(straight.overlaps_box(&[0.9, 0.0, -1.0, 2.0, 1.0, 1.0]));
        let b = straight.bounds();
        assert!((b[0] + 1.0).abs() < 1e-9 && (b[3] - 2.0).abs() < 1e-9);
        let other = Footprint::of(&BODY, [3.5, 0.0, 0.0], 90.0);
        assert!(!straight.overlaps(&other));
        assert!(straight.overlaps(&Footprint::of(&BODY, [2.9, 0.0, 0.0], 90.0)));
    }

    #[test]
    fn people_are_put_out_of_the_body() {
        let fp = Footprint::of(&BODY, [0.0, 64.0, 0.0], 0.0);
        let (bottom, top) = (64.0, 65.9);
        // A player walking into its left side is put back out on that side.
        let player = |x: f64, y: f64, z: f64| [x - 0.3, y, z - 0.3, x + 0.3, y + 1.8, z + 0.3];
        let out = fp.push_out(bottom, top, &player(0.8, 64.0, 0.0)).unwrap();
        assert!(out[0] > 0.0 && out[1] == 0.0 && out[2] == 0.0);
        assert!(0.8 + out[0] >= 1.0 + 0.3);
        // At its front, out the front.
        let out = fp.push_out(bottom, top, &player(0.0, 64.0, 1.9)).unwrap();
        assert!(out[2] > 0.0 && 1.9 + out[2] >= 2.0 + 0.3);
        // Feet sinking into the roof: back on it.
        let out = fp.push_out(bottom, top, &player(0.0, 65.7, 0.0)).unwrap();
        assert!((out[1] - 0.2).abs() < 1e-9);
        // Beside it, on it, or under the ground: left alone.
        assert_eq!(fp.push_out(bottom, top, &player(1.4, 64.0, 0.0)), None);
        assert_eq!(fp.push_out(bottom, top, &player(0.0, 65.9, 0.0)), None);
        assert_eq!(fp.push_out(bottom, top, &player(0.0, 62.0, 0.0)), None);
        // Turned a quarter, its left is south.
        let turned = Footprint::of(&BODY, [0.0, 64.0, 0.0], 90.0);
        let out = turned
            .push_out(bottom, top, &player(0.0, 64.0, 0.8))
            .unwrap();
        assert!(out[2] > 0.0 && out[0].abs() < 1e-9);
    }

    #[test]
    fn the_region_holds_everything_a_tick_looks_at() {
        let mut m = Motion::at([10.0, 64.0, -5.0], 30.0);
        m.speed = 0.75;
        let r = region(&BODY, &HANDLING, &m);
        let fp = Footprint::of(&BODY, m.pos, m.yaw);
        // As far as it looks for a step.
        let far = 0.75 + ramp_length(&HANDLING);
        let ahead = fp.moved([forward(30.0)[0] * far, forward(30.0)[1] * far]);
        for b in [fp.bounds(), ahead.bounds()] {
            assert!(b[0] > r[0] && b[1] > r[2] && b[2] < r[3] && b[3] < r[5]);
        }
        assert!(r[1] < 64.0 - 1.05 && r[4] > 64.0 + BODY.height + HANDLING.step);
    }

    #[test]
    fn a_vehicle_put_down_stands_on_the_ground() {
        let blocks = world(&[]);
        assert_eq!(settle(&BODY, [0.5, 0.0, 0.5], 0.0, &blocks), Some(0.0));
        // Clicked on the side of a block: down onto the floor.
        assert_eq!(settle(&BODY, [0.5, 1.5, 0.5], 0.0, &blocks), Some(0.0));
        // On a one-block step under part of it: on top of it.
        let step = world(&[[0, 0, 0]]);
        assert_eq!(settle(&BODY, [0.5, 0.0, 0.5], 0.0, &step), Some(1.0));
        // Under a low roof: nowhere.
        let mut roof = Vec::new();
        for x in -3..3 {
            for z in -3..3 {
                roof.push([x, 1, z]);
            }
        }
        assert_eq!(settle(&BODY, [0.5, 0.0, 0.5], 0.0, &world(&roof)), None);
    }

    #[test]
    fn angles_wrap() {
        assert_eq!(wrap(190.0), -170.0);
        assert_eq!(wrap(-190.0), 170.0);
        assert_eq!(wrap(180.0), 180.0);
        assert_eq!(wrap(-180.0), 180.0);
    }
}
