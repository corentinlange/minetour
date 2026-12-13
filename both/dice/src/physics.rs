//! How a die moves, one tick at a time: thrown, falling, bouncing off the
//! blocks' collision boxes, rolling to a stop, tipping off an edge, running
//! down a staircase and settling on a face; in water, sinking slowly, slowed,
//! carried by the current (in lava, floating). Pure: the server hands it the
//! boxes and the fluids around the die.
//!
//! The body is a cube of edge `2 * HALF`, tested against the boxes along
//! each axis in turn, as the game moves its entities. What is drawn (how it
//! turns) follows: a die in the air spins as it was thrown, on the ground
//! it rolls with its speed, and slowing down it settles onto the face it
//! leans to.
use crate::orient::{self, Quat};

/// A box in the world: min x, y, z then max x, y, z.
pub type Aabb = [f64; 6];

/// Half the die's edge, in blocks: it is a quarter of a block wide.
pub const HALF: f64 = 0.125;
/// Gravity, blocks a second squared (the game's own is 32).
pub const GRAVITY: f64 = 26.0;
/// One game tick, in seconds.
pub const TICK: f64 = 0.05;
/// A tick is run in this many steps, so a fast die can't skip a wall.
const SUBSTEPS: usize = 4;
/// Impacts slower than this don't bounce: the die lies there.
const BOUNCE_MIN: f64 = 0.9;
/// How much speed a die keeps off the floor and off a wall.
const FLOOR_KEEP: f64 = 0.42;
const WALL_KEEP: f64 = 0.55;
/// Sliding and rolling friction on the ground, a fraction of gravity.
const FRICTION: f64 = 0.32;
/// The highest edge it rolls over without a bounce (a carpet).
const STEP: f64 = 0.0625;
/// What a rolling die turns at: its speed over this radius.
const ROLL_RADIUS: f64 = 0.15;
/// Below this speed a die is settling onto a face.
const SETTLING: f64 = 0.35;
/// A die moving this long is put down, whatever it does (ticks).
const MAX_AGE: u32 = 20 * 40;
/// Where the ground is looked at, ahead, to tell a staircase from an edge.
const SLOPE_NEAR: f64 = 0.55;
const SLOPE_FAR: f64 = 1.55;

/// A die's density, water's being 1 (resin or bone: it sinks, slowly).
const DIE_DENSITY: f64 = 1.3;
/// How fast a current carries a die along, blocks a second.
const CURRENT: f64 = 1.1;

/// What a fluid does to a die.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Medium {
    Water,
    Lava,
}

impl Medium {
    /// Its density, water's being 1.
    fn density(self) -> f64 {
        match self {
            Medium::Water => 1.0,
            Medium::Lava => 3.0,
        }
    }
    /// How fast it takes a die's speed (relative to the fluid), per second.
    fn drag(self) -> f64 {
        match self {
            Medium::Water => 7.0,
            Medium::Lava => 18.0,
        }
    }
    /// Its drag growing with the speed, per block: a fast die is braked hard
    /// as it goes in.
    fn brake(self) -> f64 {
        match self {
            Medium::Water => 3.0,
            Medium::Lava => 8.0,
        }
    }
}

/// The fluid in a block: what it is, how high it stands in the block (0 to
/// 1) and the way it flows (the game's own push, about 1 long where it flows).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fluid {
    pub medium: Medium,
    pub height: f64,
    pub flow: [f64; 3],
}

/// The fluid a die is in: what it is, how much of the die is under (0 to 1)
/// and the current there.
#[derive(Clone, Copy, Debug)]
struct Wet {
    medium: Medium,
    under: f64,
    flow: [f64; 3],
}

/// The most a die is thrown at, blocks a second: from eye height, on the
/// level, it ends (rolling included) just under six blocks away.
pub const THROW_MAX: f64 = 6.2;
/// The gentlest throw.
pub const THROW_MIN: f64 = 1.6;
/// Ticks of holding the click for the hardest throw.
pub const CHARGE_TICKS: u32 = 20;
/// No die is thrown further than this from the thrower (checked by the tests).
#[cfg(test)]
pub const RANGE: f64 = 6.0;

/// What the world offers a die: the collision boxes in a region.
pub trait Boxes {
    fn boxes(&self, region: Aabb) -> Vec<Aabb>;
    /// The fluid in the block `cell`, if any.
    fn fluid(&self, cell: [i32; 3]) -> Option<Fluid> {
        let _ = cell;
        None
    }
}

/// How the die at `pos` (its centre) is in a fluid: the blocks its bottom
/// and its top are in tell where the surface is.
fn wet(world: &dyn Boxes, pos: [f64; 3]) -> Option<Wet> {
    let bottom = pos[1] - HALF;
    let (x, z) = (pos[0].floor() as i32, pos[2].floor() as i32);
    let mut found: Option<(Fluid, f64)> = None;
    for y in [bottom + 0.01, pos[1] + HALF] {
        let cy = y.floor() as i32;
        if let Some(fluid) = world.fluid([x, cy, z]) {
            let surface = f64::from(cy) + fluid.height.clamp(0.0, 1.0);
            if found.is_none_or(|(_, s)| surface > s) {
                found = Some((fluid, surface));
            }
        }
    }
    let (fluid, surface) = found?;
    let under = ((surface - bottom) / (2.0 * HALF)).clamp(0.0, 1.0);
    (under > 0.0).then_some(Wet {
        medium: fluid.medium,
        under,
        flow: fluid.flow,
    })
}

/// A small, fast random number generator: dice are not cryptography.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0.max(1);
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// From -1 to 1.
    pub fn signed(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }

    /// From 0 to 1.
    pub fn unit(&mut self) -> f64 {
        (self.signed() + 1.0) / 2.0
    }

    fn vector(&mut self) -> [f64; 3] {
        [self.signed(), self.signed(), self.signed()]
    }
}

#[derive(Clone, Debug)]
pub struct Die {
    /// Its centre.
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub rot: Quat,
    /// Radians a second, about world axes.
    pub omega: [f64; 3],
    pub on_ground: bool,
    /// Ticks spent nearly still, settling.
    pub still: u32,
    /// Ticks since it was thrown.
    pub age: u32,
    /// Whether it was in a fluid at the last tick.
    pub wet: bool,
}

impl Die {
    pub fn at(pos: [f64; 3]) -> Die {
        Die {
            pos,
            vel: [0.0; 3],
            rot: orient::IDENTITY,
            omega: [0.0; 3],
            wet: false,
            on_ground: false,
            still: 0,
            age: 0,
        }
    }

    /// Thrown from `pos` with velocity `vel` and a spin of its own.
    pub fn thrown(pos: [f64; 3], vel: [f64; 3], rng: &mut Rng) -> Die {
        let mut die = Die::at(pos);
        die.vel = vel;
        die.rot = Quat::about(rng.vector(), rng.unit() * std::f64::consts::TAU);
        let spin = 8.0 + 14.0 * rng.unit();
        let axis = rng.vector();
        let len = norm(axis).max(1e-6);
        die.omega = axis.map(|c| c / len * spin);
        die
    }

    pub fn speed(&self) -> f64 {
        norm(self.vel)
    }

    fn horizontal(&self) -> f64 {
        self.vel[0].hypot(self.vel[2])
    }
}

/// What happened to a die during a tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    /// The hardest hit on the ground or a wall, blocks a second.
    pub impact: f64,
    /// It came to rest this tick.
    pub rested: bool,
    /// It fell into a fluid this tick, this fast (blocks a second).
    pub splash: Option<f64>,
}

fn norm(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// The way a player looks, as a unit vector: yaw 0 faces south (+z), 90
/// west; pitch positive looks down.
pub fn look(yaw: f64, pitch: f64) -> [f64; 3] {
    let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
    [
        -yaw.sin() * pitch.cos(),
        -pitch.sin(),
        yaw.cos() * pitch.cos(),
    ]
}

/// Where a ray from `from` along `dir` enters the box `min`..`max`: how far
/// along, in lengths of `dir`; 0 when it starts inside. None when it misses.
pub fn ray_box(from: [f64; 3], dir: [f64; 3], min: [f64; 3], max: [f64; 3]) -> Option<f64> {
    let (mut near, mut far) = (0.0_f64, f64::INFINITY);
    for a in 0..3 {
        if dir[a].abs() < 1e-12 {
            if from[a] < min[a] || from[a] > max[a] {
                return None;
            }
            continue;
        }
        let t1 = (min[a] - from[a]) / dir[a];
        let t2 = (max[a] - from[a]) / dir[a];
        near = near.max(t1.min(t2));
        far = far.min(t1.max(t2));
        if near > far {
            return None;
        }
    }
    Some(near)
}

/// How fast a throw held for `ticks` goes.
pub fn throw_speed(ticks: u32) -> f64 {
    let held = f64::from(ticks.min(CHARGE_TICKS)) / f64::from(CHARGE_TICKS);
    THROW_MIN + (THROW_MAX - THROW_MIN) * held
}

fn overlaps(a_min: f64, a_max: f64, b_min: f64, b_max: f64) -> bool {
    const EPS: f64 = 1e-7;
    a_min < b_max - EPS && a_max > b_min + EPS
}

/// How far the die at `pos` goes along `axis` for a wish of `d`, and
/// whether a box stopped it.
fn sweep(pos: [f64; 3], boxes: &[Aabb], axis: usize, d: f64) -> (f64, bool) {
    if d == 0.0 {
        return (0.0, false);
    }
    const EPS: f64 = 1e-7;
    let mut allowed = d;
    let (lo, hi) = (pos[axis] - HALF, pos[axis] + HALF);
    for b in boxes {
        let others_overlap = (0..3)
            .filter(|a| *a != axis)
            .all(|a| overlaps(pos[a] - HALF, pos[a] + HALF, b[a], b[a + 3]));
        if !others_overlap {
            continue;
        }
        if d > 0.0 {
            let gap = b[axis] - hi;
            if gap >= -EPS && gap < allowed {
                allowed = gap.max(0.0);
            }
        } else {
            let gap = b[axis + 3] - lo;
            if gap <= EPS && gap > allowed {
                allowed = gap.min(0.0);
            }
        }
    }
    (allowed, (allowed - d).abs() > 1e-12)
}

/// The height of the highest surface under (`x`, `z`) that is no higher
/// than `limit`; None when there is none in the boxes.
fn ground_at(boxes: &[Aabb], x: f64, z: f64, limit: f64) -> Option<f64> {
    boxes
        .iter()
        .filter(|b| b[0] <= x && x <= b[3] && b[2] <= z && z <= b[5] && b[4] <= limit)
        .map(|b| b[4])
        .fold(None, |best: Option<f64>, top| {
            Some(best.map_or(top, |b| b.max(top)))
        })
}

/// How the ground pulls a resting or rolling die sideways, blocks a
/// second squared: toward the open side when its centre hangs over an edge,
/// and down a staircase (steps going down, one after another, are a slope).
fn ground_pull(boxes: &[Aabb], pos: [f64; 3]) -> [f64; 2] {
    let bottom = pos[1] - HALF;
    let limit = bottom + STEP + 1e-6;
    let at = |dx: f64, dz: f64| ground_at(boxes, pos[0] + dx, pos[2] + dz, limit);
    // Held up there: a surface at the die's own level, not a floor far below.
    let held = |dx: f64, dz: f64| at(dx, dz).is_some_and(|h| h >= bottom - 0.03);
    const SIDES: [(f64, f64); 4] = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
    if !held(0.0, 0.0) {
        // Its centre is over nothing: it tips towards the open side, away from what holds it.
        let mut pull = [0.0, 0.0];
        for (dx, dz) in SIDES {
            if held(dx * HALF, dz * HALF) {
                pull[0] -= dx;
                pull[1] -= dz;
            }
        }
        let len = pull[0].hypot(pull[1]);
        if len < 1e-9 {
            return [0.0, 0.0];
        }
        let a = GRAVITY * 0.7 / len;
        return [pull[0] * a, pull[1] * a];
    }
    let here = at(0.0, 0.0).unwrap_or(bottom);
    let mut pull = [0.0, 0.0];
    for (dx, dz) in SIDES {
        let (Some(h1), Some(h2)) = (
            at(dx * SLOPE_NEAR, dz * SLOPE_NEAR),
            at(dx * SLOPE_FAR, dz * SLOPE_FAR),
        ) else {
            continue;
        };
        if h1 <= here - 0.2 && h2 <= h1 - 0.2 {
            let slope = ((here - h2) / SLOPE_FAR).min(1.2);
            let a = GRAVITY * slope / (1.0 + slope * slope).sqrt();
            pull[0] += dx * a;
            pull[1] += dz * a;
        }
    }
    pull
}

/// What the world is asked around a die: a bit round it, and three blocks
/// down, to see a staircase going down from it.
fn region(pos: [f64; 3], reach: f64) -> Aabb {
    [
        pos[0] - reach,
        pos[1] - 3.0,
        pos[2] - reach,
        pos[0] + reach,
        pos[1] + reach,
        pos[2] + reach,
    ]
}

/// Whether a die at rest at `pos` would stay put: held up, not on the
/// brink and not on a slope.
pub fn stable(world: &dyn Boxes, pos: [f64; 3]) -> bool {
    if let Some(w) = wet(world, pos) {
        let still = w.flow.iter().all(|c| c.abs() < 0.01);
        // Floating, in still lava; or carried, or sinking further.
        if w.medium.density() > DIE_DENSITY {
            return still;
        }
        if !still {
            return false;
        }
    }
    let boxes = world.boxes(region(pos, 1.8));
    let (moved, hit) = sweep(pos, &boxes, 1, -0.02);
    if !hit || moved < -0.015 {
        return false;
    }
    ground_pull(&boxes, pos) == [0.0, 0.0]
}

/// One tick of `die`.
pub fn step(die: &mut Die, world: &dyn Boxes, rng: &mut Rng) -> Report {
    let mut report = Report::default();
    die.age += 1;
    let boxes = world.boxes(region(die.pos, 1.8 + die.speed() * TICK));

    let pull = if die.on_ground {
        ground_pull(&boxes, die.pos)
    } else {
        [0.0, 0.0]
    };
    die.vel[0] += pull[0] * TICK;
    die.vel[2] += pull[1] * TICK;

    let wet = wet(world, die.pos);
    if wet.is_some() && !die.wet {
        report.splash = Some(die.speed());
    }
    die.wet = wet.is_some();
    // Held up by the fluid, as much as it is under; slowed towards its current.
    let (under, lift, drag, brake, current) = match wet {
        Some(w) => (
            w.under,
            w.under * w.medium.density() / DIE_DENSITY,
            w.medium.drag() * w.under,
            w.medium.brake() * w.under,
            w.flow.map(|c| c * CURRENT),
        ),
        None => (0.0, 0.0, 0.0, 0.0, [0.0; 3]),
    };
    let weight = 1.0 - lift;
    let floor_keep = FLOOR_KEEP * (1.0 - 0.8 * under);
    let wall_keep = WALL_KEEP * (1.0 - 0.6 * under);

    let dt = TICK / SUBSTEPS as f64;
    let mut touched = false;
    for _ in 0..SUBSTEPS {
        die.vel[1] -= GRAVITY * weight * dt;
        if drag > 0.0 {
            let relative = norm([0, 1, 2].map(|i| die.vel[i] - current[i]));
            let keep = (-drag * dt).exp() / (1.0 + brake * relative * dt);
            for (v, c) in die.vel.iter_mut().zip(current) {
                *v = c + (*v - c) * keep;
            }
            let spin_keep = (-0.8 * drag * dt).exp();
            die.omega = die.omega.map(|c| c * spin_keep);
        }

        let (moved, hit) = sweep(die.pos, &boxes, 1, die.vel[1] * dt);
        die.pos[1] += moved;
        let falling = die.vel[1] < 0.0;
        if hit {
            let impact = die.vel[1].abs();
            if impact > BOUNCE_MIN {
                die.vel[1] = -die.vel[1] * floor_keep;
                die.vel[0] *= 0.9;
                die.vel[2] *= 0.9;
                kick(die, rng, impact);
                report.impact = report.impact.max(impact);
            } else {
                die.vel[1] = 0.0;
            }
            if falling {
                touched = true;
            }
        }

        for axis in [0, 2] {
            let d = die.vel[axis] * dt;
            let (moved, hit) = sweep(die.pos, &boxes, axis, d);
            die.pos[axis] += moved;
            if !hit {
                continue;
            }
            // A low edge is rolled over; anything higher is a wall.
            if touched || die.on_ground {
                let (up, blocked) = sweep(die.pos, &boxes, 1, STEP);
                if !blocked && up > 0.0 {
                    let mut raised = die.pos;
                    raised[1] += up;
                    let (more, still_hit) = sweep(raised, &boxes, axis, d - moved);
                    if !still_hit {
                        die.pos = raised;
                        die.pos[axis] += more;
                        continue;
                    }
                }
            }
            let impact = die.vel[axis].abs();
            die.vel[axis] = -die.vel[axis] * wall_keep;
            if impact > 0.3 {
                kick(die, rng, impact);
            }
            report.impact = report.impact.max(impact);
        }

        if touched {
            let speed = die.horizontal();
            if speed > 0.0 {
                let slowed = (speed - FRICTION * GRAVITY * weight.max(0.0) * dt).max(0.0);
                die.vel[0] *= slowed / speed;
                die.vel[2] *= slowed / speed;
            }
        }
        die.rot = die.rot.spun(die.omega, dt);
        if !touched {
            // In the air: the spin stays.
            die.omega = die.omega.map(|c| c * 0.9995);
        }
    }
    die.on_ground = touched
        || (die.on_ground && die.vel[1].abs() < 0.2 && {
            let (_, hit) = sweep(die.pos, &boxes, 1, -0.02);
            hit
        });

    let speed = die.horizontal();
    if die.on_ground {
        // Rolling: it turns with the way it goes.
        let rolling = [-die.vel[2] / ROLL_RADIUS, 0.0, die.vel[0] / ROLL_RADIUS];
        for (spin, target) in die.omega.iter_mut().zip(rolling) {
            *spin += (target - *spin) * 0.35;
        }
        die.omega[1] *= 0.5;
    }

    let carried = current[0].hypot(current[2]) > 0.05;
    let pulled = carried || pull != [0.0, 0.0] || ground_pull(&boxes, die.pos) != [0.0, 0.0];
    // Floating (on lava): it rests where it bobs, once still enough.
    let floating = !die.on_ground && weight < 0.0 && !carried && die.speed() < 0.15;
    if (die.on_ground && speed < SETTLING && !pulled) || floating {
        // Slowing to a stop: lean onto the nearest face.
        let target = orient::settled(die.rot);
        die.rot = die.rot.slerp(target, 0.4);
        die.omega = die.omega.map(|c| c * 0.4);
        if speed < 0.05 {
            die.vel[0] = 0.0;
            die.vel[2] = 0.0;
            die.still += 1;
        }
        if die.still >= 4 && orient::tilt(die.rot) < 0.02 {
            die.rot = target;
            die.omega = [0.0; 3];
            die.vel = [0.0; 3];
            report.rested = true;
        }
    } else {
        die.still = 0;
    }
    if die.age > MAX_AGE && !report.rested {
        die.rot = orient::settled(die.rot);
        die.omega = [0.0; 3];
        die.vel = [0.0; 3];
        report.rested = true;
    }
    report
}

/// A hit sets the die turning some more, harder the harder it hit.
fn kick(die: &mut Die, rng: &mut Rng, impact: f64) {
    let v = rng.vector();
    for (spin, kick) in die.omega.iter_mut().zip(v) {
        *spin += kick * impact * 1.4;
    }
    let spin = norm(die.omega);
    if spin > 40.0 {
        die.omega = die.omega.map(|c| c * 40.0 / spin);
    }
}

/// Two dice meeting: pushed apart, and the speed they close at shared out.
/// Each is a vertical cylinder; one lying on the other stays on it. True
/// when they touched.
pub fn collide(a: &mut Die, b: &mut Die) -> bool {
    const RADIUS: f64 = 0.14;
    let dx = a.pos[0] - b.pos[0];
    let dz = a.pos[2] - b.pos[2];
    let dy = a.pos[1] - b.pos[1];
    let flat = dx.hypot(dz);
    let overlap_y = 2.0 * HALF - dy.abs();
    let overlap_flat = 2.0 * RADIUS - flat;
    if overlap_y <= 0.0 || overlap_flat <= 0.0 {
        return false;
    }
    if overlap_y < overlap_flat {
        // One on the other.
        let (top, bottom) = if dy > 0.0 { (a, b) } else { (b, a) };
        top.pos[1] = bottom.pos[1] + 2.0 * HALF;
        if top.vel[1] < 0.0 {
            top.vel[1] = 0.0;
        }
        top.on_ground = true;
        return true;
    }
    let (nx, nz) = if flat < 1e-9 {
        (1.0, 0.0)
    } else {
        (dx / flat, dz / flat)
    };
    let push = overlap_flat / 2.0;
    a.pos[0] += nx * push;
    a.pos[2] += nz * push;
    b.pos[0] -= nx * push;
    b.pos[2] -= nz * push;
    let closing = (a.vel[0] - b.vel[0]) * nx + (a.vel[2] - b.vel[2]) * nz;
    if closing < 0.0 {
        let j = -(1.0 + 0.5) * closing / 2.0;
        a.vel[0] += j * nx;
        a.vel[2] += j * nz;
        b.vel[0] -= j * nx;
        b.vel[2] -= j * nz;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world of boxes.
    struct Fixed(Vec<Aabb>);

    impl Boxes for Fixed {
        fn boxes(&self, r: Aabb) -> Vec<Aabb> {
            self.0
                .iter()
                .copied()
                .filter(|b| {
                    b[0] < r[3]
                        && b[3] > r[0]
                        && b[1] < r[4]
                        && b[4] > r[1]
                        && b[2] < r[5]
                        && b[5] > r[2]
                })
                .collect()
        }
    }

    /// A floor, its top at y = 0, a hundred blocks across.
    fn floor() -> Vec<Aabb> {
        vec![[-50.0, -1.0, -50.0, 50.0, 0.0, 50.0]]
    }

    fn run(die: &mut Die, world: &Fixed, rng: &mut Rng, ticks: u32) -> Option<u32> {
        (1..=ticks).find(|_| step(die, world, rng).rested)
    }

    #[test]
    fn a_die_dropped_on_the_floor_bounces_and_lies_still_on_a_face() {
        let world = Fixed(floor());
        let mut rng = Rng(7);
        let mut die = Die::thrown([0.0, 1.5, 0.0], [0.0; 3], &mut rng);
        let ticks = run(&mut die, &world, &mut rng, 400).expect("it comes to rest");
        assert!(ticks > 8, "it bounced a little first: {ticks}");
        assert!(
            (die.pos[1] - HALF).abs() < 0.01,
            "on the floor: {:?}",
            die.pos
        );
        assert_eq!(die.vel, [0.0; 3]);
        assert!(orient::tilt(die.rot) < 0.02, "flat on a face");
        assert!(stable(&world, die.pos));
    }

    #[test]
    fn the_faces_come_out_every_which_way() {
        let world = Fixed(floor());
        let mut seen = [0u32; 7];
        for seed in 1..=300u64 {
            let mut rng = Rng(seed * 7919);
            let mut die = Die::thrown([0.0, 1.6, 0.0], [3.0, 1.0, 0.5], &mut rng);
            run(&mut die, &world, &mut rng, 800).expect("rests");
            seen[usize::from(die.rot.top())] += 1;
        }
        for n in 1..=6 {
            assert!(
                seen[n] >= 20,
                "face {n} came up {} times out of 300: {seen:?}",
                seen[n]
            );
        }
    }

    #[test]
    fn a_die_bounces_off_a_wall() {
        let mut boxes = floor();
        boxes.push([2.0, 0.0, -5.0, 3.0, 3.0, 5.0]);
        let world = Fixed(boxes);
        let mut rng = Rng(3);
        let mut die = Die::thrown([0.5, 0.6, 0.0], [6.0, 0.0, 0.0], &mut rng);
        let mut bounced = false;
        for _ in 0..40 {
            let r = step(&mut die, &world, &mut rng);
            assert!(
                die.pos[0] + HALF <= 2.0 + 1e-6,
                "went through the wall: {:?}",
                die.pos
            );
            if die.vel[0] < 0.0 {
                bounced = true;
                assert!(r.impact > 3.0);
                break;
            }
        }
        assert!(bounced, "it came back");
        assert!(die.vel[0] > -6.0 * WALL_KEEP - 1e-6, "and lost some speed");
    }

    #[test]
    fn a_die_does_not_fall_through_a_thin_floor_from_high_up() {
        let world = Fixed(vec![[-5.0, -0.1, -5.0, 5.0, 0.0, 5.0]]);
        let mut rng = Rng(11);
        let mut die = Die::thrown([0.0, 40.0, 0.0], [0.0; 3], &mut rng);
        run(&mut die, &world, &mut rng, 800).expect("rests");
        assert!(die.pos[1] > 0.0, "{:?}", die.pos);
    }

    /// The farthest a die thrown at full strength ends from the thrower, on
    /// the level, over every way of looking up or down.
    fn farthest(ticks_held: u32) -> f64 {
        let world = Fixed(floor());
        let mut far: f64 = 0.0;
        for pitch in (-90..=90).step_by(5) {
            for seed in 1..=12u64 {
                let mut rng = Rng(seed * 104_729 + (pitch + 90) as u64);
                let dir = look(0.0, f64::from(pitch));
                let speed = throw_speed(ticks_held);
                let start = [0.0, 1.62 + dir[1] * 0.3, dir[2] * 0.3];
                let mut die = Die::thrown(start, dir.map(|c| c * speed), &mut rng);
                run(&mut die, &world, &mut rng, 1200).expect("rests");
                far = far.max(die.pos[0].hypot(die.pos[2]));
            }
        }
        far
    }

    #[test]
    fn no_throw_goes_further_than_six_blocks_and_the_hardest_nearly_does() {
        let hardest = farthest(CHARGE_TICKS);
        eprintln!("hardest throw ends {hardest:.2} blocks away");
        assert!(hardest <= RANGE, "went {hardest:.2} blocks");
        assert!(
            hardest >= RANGE - 1.0,
            "only {hardest:.2} blocks at full strength"
        );
        // Held longer than the full charge is no harder.
        assert_eq!(throw_speed(CHARGE_TICKS * 5), throw_speed(CHARGE_TICKS));
        assert!((throw_speed(CHARGE_TICKS) - THROW_MAX).abs() < 1e-9);
        // And a gentle throw stays near.
        assert!(farthest(0) < 2.5);
    }

    #[test]
    fn a_harder_throw_goes_further() {
        let mut last = 0.0;
        for held in [0, 5, 10, 15, 20] {
            let world = Fixed(floor());
            let mut rng = Rng(5);
            let dir = look(0.0, -25.0);
            let mut die = Die::thrown(
                [0.0, 1.62, 0.3],
                dir.map(|c| c * throw_speed(held)),
                &mut rng,
            );
            run(&mut die, &world, &mut rng, 1200).expect("rests");
            let far = die.pos[0].hypot(die.pos[2]);
            assert!(far > last, "{held} ticks: {far:.2} after {last:.2}");
            last = far;
        }
    }

    /// A staircase going down in +x: its top step at y = 3, one block each.
    fn stairs(steps: i32) -> Fixed {
        let mut boxes = floor();
        for i in 0..steps {
            let top = f64::from(steps - i);
            boxes.push([f64::from(i), 0.0, -2.0, f64::from(i + 1), top, 2.0]);
        }
        // The stairs' own half-steps would be finer; a step a block is enough here.
        Fixed(boxes)
    }

    #[test]
    fn a_die_on_a_staircase_runs_down_it_and_speeds_up() {
        let world = stairs(4);
        let mut rng = Rng(9);
        // Resting on the second step's middle, nothing pushing it.
        let mut die = Die::at([1.5, 3.0 + HALF, 0.0]);
        die.on_ground = true;
        assert!(!stable(&world, die.pos), "a slope is not stable");
        let mut fastest: f64 = 0.0;
        let mut rested = None;
        for t in 1..=600 {
            let r = step(&mut die, &world, &mut rng);
            fastest = fastest.max(die.horizontal());
            if r.rested {
                rested = Some(t);
                break;
            }
        }
        assert!(rested.is_some(), "it ends somewhere");
        assert!(die.pos[1] < 1.0, "at the bottom: {:?}", die.pos);
        assert!(fastest > 1.5, "it got going: {fastest:.2}");
    }

    #[test]
    fn a_die_on_the_flat_top_of_a_wide_block_stays() {
        let mut boxes = floor();
        boxes.push([0.0, 0.0, 0.0, 3.0, 1.0, 3.0]);
        let world = Fixed(boxes);
        let mut rng = Rng(2);
        let mut die = Die::at([1.5, 1.0 + HALF, 1.5]);
        die.on_ground = true;
        assert!(stable(&world, die.pos));
        let r = run(&mut die, &world, &mut rng, 200);
        assert!(r.is_some());
        assert!((die.pos[0] - 1.5).abs() < 0.01 && (die.pos[2] - 1.5).abs() < 0.01);
    }

    #[test]
    fn a_die_hanging_over_an_edge_by_its_centre_tips_off() {
        let mut boxes = floor();
        boxes.push([0.0, 0.0, 0.0, 3.0, 1.0, 3.0]);
        let world = Fixed(boxes);
        let mut rng = Rng(2);
        // Its centre just past the +x edge of the table.
        let mut die = Die::at([3.03, 1.0 + HALF, 1.5]);
        die.on_ground = true;
        assert!(!stable(&world, die.pos));
        run(&mut die, &world, &mut rng, 400).expect("rests");
        assert!(die.pos[1] < 0.3, "on the floor: {:?}", die.pos);
        assert!(die.pos[0] > 3.0);
        // Half its width over the edge is still held.
        let held = [2.95, 1.0 + HALF, 1.5];
        assert!(stable(&world, held));
    }

    #[test]
    fn a_die_rolls_over_a_carpet_but_not_a_slab() {
        let carpet = |height: f64| {
            let mut boxes = floor();
            boxes.push([1.0, 0.0, -5.0, 3.0, height, 5.0]);
            Fixed(boxes)
        };
        let mut rng = Rng(4);
        let mut over = Die::at([0.5, HALF, 0.0]);
        over.vel = [6.0, 0.0, 0.0];
        over.on_ground = true;
        for _ in 0..12 {
            step(&mut over, &carpet(0.0625), &mut rng);
        }
        assert!(over.pos[0] > 1.2, "over the carpet: {:?}", over.pos);
        let mut stopped = Die::at([0.5, HALF, 0.0]);
        stopped.vel = [6.0, 0.0, 0.0];
        stopped.on_ground = true;
        for _ in 0..12 {
            step(&mut stopped, &carpet(0.5), &mut rng);
        }
        assert!(
            stopped.pos[0] < 1.0,
            "stopped by the slab: {:?}",
            stopped.pos
        );
    }

    #[test]
    fn two_dice_do_not_share_a_place() {
        let mut a = Die::at([0.0, 0.5, 0.0]);
        let mut b = Die::at([0.1, 0.5, 0.0]);
        a.vel = [1.0, 0.0, 0.0];
        assert!(collide(&mut a, &mut b));
        let flat = (a.pos[0] - b.pos[0]).hypot(a.pos[2] - b.pos[2]);
        assert!(flat >= 0.27, "{flat}");
        assert!(b.vel[0] > 0.0 && a.vel[0] < 1.0, "the speed is shared out");
        // Far apart: nothing.
        let mut c = Die::at([5.0, 0.5, 0.0]);
        assert!(!collide(&mut a, &mut c));
        // One on the other stays on it.
        let mut low = Die::at([0.0, 0.5, 0.0]);
        let mut high = Die::at([0.02, 0.7, 0.0]);
        high.vel[1] = -2.0;
        assert!(collide(&mut low, &mut high));
        assert!((high.pos[1] - 0.75).abs() < 1e-9 && high.vel[1] == 0.0);
    }

    #[test]
    fn looking_gives_the_direction_a_player_faces() {
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        assert!(near(look(0.0, 0.0), [0.0, 0.0, 1.0]), "south");
        assert!(near(look(90.0, 0.0), [-1.0, 0.0, 0.0]), "west");
        assert!(near(look(0.0, 90.0), [0.0, -1.0, 0.0]), "looking down");
        assert!(near(look(0.0, -90.0), [0.0, 1.0, 0.0]), "looking up");
    }

    #[test]
    fn a_ray_finds_the_box_it_points_at() {
        let (min, max) = ([-0.5, -0.5, 2.0], [0.5, 0.5, 3.0]);
        let t = ray_box([0.0; 3], [0.0, 0.0, 1.0], min, max).unwrap();
        assert!((t - 2.0).abs() < 1e-9);
        assert_eq!(ray_box([0.0; 3], [0.0, 0.0, -1.0], min, max), None);
        assert_eq!(ray_box([0.0; 3], [1.0, 0.0, 0.0], min, max), None);
        assert_eq!(
            ray_box([0.0, 0.0, 2.5], [1.0, 0.0, 0.0], min, max),
            Some(0.0)
        );
    }

    /// A floor at y = 0 under a pool of `medium` two blocks deep, flowing `flow`.
    struct Pool {
        floor: Fixed,
        medium: Medium,
        flow: [f64; 3],
    }

    impl Boxes for Pool {
        fn boxes(&self, r: Aabb) -> Vec<Aabb> {
            self.floor.boxes(r)
        }
        fn fluid(&self, cell: [i32; 3]) -> Option<Fluid> {
            (0..2).contains(&cell[1]).then_some(Fluid {
                medium: self.medium,
                height: if cell[1] == 1 { 0.9 } else { 1.0 },
                flow: self.flow,
            })
        }
    }

    fn pool(medium: Medium, flow: [f64; 3]) -> Pool {
        Pool {
            floor: Fixed(floor()),
            medium,
            flow,
        }
    }

    #[test]
    fn in_water_a_die_sinks_slowly_and_lies_on_the_bottom() {
        let world = pool(Medium::Water, [0.0; 3]);
        let mut rng = Rng(3);
        let mut die = Die::thrown([0.0, 3.0, 0.0], [2.0, 0.0, 0.0], &mut rng);
        let mut splashed = false;
        let mut fastest_under = 0.0_f64;
        let mut rested = false;
        for _ in 0..600 {
            let report = step(&mut die, &world, &mut rng);
            splashed |= report.splash.is_some();
            if die.pos[1] + HALF < 1.4 {
                fastest_under = fastest_under.max(-die.vel[1]);
            }
            if report.rested {
                rested = true;
                break;
            }
        }
        assert!(splashed, "it made a splash");
        assert!(fastest_under < 1.5, "it sank slowly: {fastest_under}");
        assert!(rested, "it lay down at last");
        assert!(
            (die.pos[1] - HALF).abs() < 0.01,
            "on the bottom: {:?}",
            die.pos
        );
        assert!(die.pos[0] < 1.5, "the water stopped it: {:?}", die.pos);
    }

    #[test]
    fn a_current_carries_a_die_along_the_bottom() {
        let world = pool(Medium::Water, [1.0, 0.0, 0.0]);
        let mut rng = Rng(5);
        let mut die = Die::at([0.0, 1.0, 0.0]);
        for _ in 0..100 {
            assert!(
                !step(&mut die, &world, &mut rng).rested,
                "it never rests in a current"
            );
        }
        assert!(die.pos[0] > 2.0, "carried downstream: {:?}", die.pos);
        assert!(!stable(&world, die.pos));
    }

    #[test]
    fn on_lava_a_die_floats() {
        let world = pool(Medium::Lava, [0.0; 3]);
        let mut rng = Rng(9);
        let mut die = Die::thrown([0.0, 3.0, 0.0], [0.0; 3], &mut rng);
        let rested = (0..900).any(|_| step(&mut die, &world, &mut rng).rested);
        assert!(rested, "it comes to rest");
        assert!(die.pos[1] > 1.6, "afloat at the surface: {:?}", die.pos);
        assert!(stable(&world, die.pos), "and stays");
    }
}
