//! A vehicle's body for whoever walks: what stops them, what they stand on
//! and are carried by, and what knocks them away. Pure: each player's client
//! asks it for its own player, the server for the mobs.
//!
//! All of it happens in the vehicle's frame, where its boxes are straight
//! (`Spec::solids`). The person's box is taken turned with the vehicle, so
//! what is left is a point going through boxes grown by the person's size,
//! from where they were beside the vehicle a tick ago to where they are now:
//! however fast either goes, neither passes through the other.
use crate::physics::Aabb;
use crate::seats::{to_local, to_world};

const EPS: f64 = 1e-5;
/// How far below their feet someone standing still finds the body.
const HOLD: f64 = 0.1;
/// The change of speed the feet hold to, in blocks a tick per tick: a little
/// less than braking hard.
const GRIP: f64 = 0.06;
/// A body going down faster than this leaves behind who stands on it.
const DROP: f64 = -0.35;
/// How far someone found inside is moved a tick.
const EASE: f64 = 0.4;
/// Pushed slowly by the front, one is also moved to the side, this fast.
const ASIDE: f64 = 0.12;
/// Hit slower than this (in blocks a tick), one is only pushed.
pub const HARMLESS: f64 = 0.25;

/// Where a vehicle is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub pos: [f64; 3],
    pub yaw: f64,
}

impl Pose {
    fn local(&self, p: [f64; 3]) -> [f64; 3] {
        to_local(sub(p, self.pos), self.yaw)
    }

    fn world(&self, p: [f64; 3]) -> [f64; 3] {
        add(self.pos, to_world(p, self.yaw))
    }
}

/// Someone near a vehicle, over a tick.
#[derive(Clone, Copy, Debug)]
pub struct Walk {
    /// Their feet at the start of the tick, and where they went by themselves.
    pub from: [f64; 3],
    pub to: [f64; 3],
    /// Half their width, and their height.
    pub half: f64,
    pub height: f64,
    /// Going up by themselves: a jump.
    pub rising: bool,
    /// Standing on the vehicle at the start of the tick, how fast it carried
    /// them (x, z).
    pub carried: Option<[f64; 2]>,
}

/// What the vehicle did to them.
#[derive(Clone, Debug, PartialEq)]
pub enum Touch {
    /// Beside it, or stopped by it: they end the tick at `to`.
    Out {
        to: [f64; 3],
        /// Standing on it, how fast it carries them.
        carried: Option<[f64; 2]>,
        /// The way out of the side that stopped them (x, z), and how fast
        /// that side came at them.
        side: Option<([f64; 2], f64)>,
    },
    /// Inside it already: the spots just out of it, the nearest first.
    Inside(Vec<[f64; 3]>),
}

/// What a vehicle that went from `before` to `now` does to someone.
pub fn touch(solids: &[Aabb], before: Pose, now: Pose, walk: &Walk) -> Touch {
    let boxes: Vec<Aabb> = solids
        .iter()
        .map(|b| grown(b, walk.half, walk.height))
        .collect();
    let start = before.local(walk.from);
    // How the body moved where they are.
    let moved = sub(now.world(start), before.world(start));
    let mut to = walk.to;
    let mut hold = None;
    if let Some(was) = walk.carried {
        let slip = [moved[0] - was[0], moved[2] - was[1]];
        let grip = (GRIP / slip[0].hypot(slip[1]).max(1e-9)).min(1.0);
        let carried = [was[0] + slip[0] * grip, was[1] + slip[1] * grip];
        let up = if moved[1] < DROP { 0.0 } else { moved[1] };
        to = add(to, [carried[0], up, carried[1]]);
        hold = Some(carried);
    }
    let end = now.local(to);
    if inside(&boxes, start) {
        return if inside(&boxes, end) {
            Touch::Inside(
                ways_out(&boxes, end)
                    .into_iter()
                    .map(|p| now.world(p))
                    .collect(),
            )
        } else {
            Touch::Out {
                to,
                carried: None,
                side: None,
            }
        };
    }
    let (mut at, stopped) = sweep(&boxes, start, end);
    let mut side = None;
    for axis in [0, 2] {
        if stopped[axis] == 0.0 {
            continue;
        }
        let mut out = [0.0; 3];
        out[axis] = stopped[axis];
        let out = to_world(out, now.yaw);
        let along = |v: [f64; 3]| v[0] * out[0] + v[2] * out[2];
        // Running into a parked vehicle is no hit, running away softens one.
        let speed = along(moved).min(along(sub(moved, sub(to, walk.from))));
        side = Some(([out[0], out[2]], speed.max(0.0)));
        if axis == 2 && speed > 0.01 {
            let mut aside = at;
            aside[0] += speed.min(ASIDE) * if at[0] < 0.0 { -1.0 } else { 1.0 };
            at = sweep(&boxes, at, aside).0;
        }
    }
    let mut standing = stopped[1] > 0.0;
    if !standing
        && !walk.rising
        && hold.is_some()
        && let Some(top) = support(&boxes, at)
    {
        at[1] = top;
        standing = true;
    }
    Touch::Out {
        to: now.world(at),
        carried: standing.then(|| hold.unwrap_or([moved[0], moved[2]])),
        side,
    }
}

/// The part of the way to `spot` someone found inside goes this tick.
pub fn ease(from: [f64; 3], spot: [f64; 3]) -> [f64; 3] {
    let way = sub(spot, from);
    let length = way.iter().map(|c| c * c).sum::<f64>().sqrt();
    let part = (EASE / length.max(1e-9)).min(1.0);
    way.map(|c| c * part)
}

/// What a hit at `speed` takes, in half hearts: none at a walk, four hearts
/// from a car at its top speed.
pub fn damage(speed: f64) -> f32 {
    ((speed - HARMLESS) * 16.0).max(0.0) as f32
}

/// How someone at `at`, hit at `speed` by a vehicle at `pose` going `way`
/// (1 ahead, -1 back), flies off: along with it, to the side they are on
/// and a little up.
pub fn knock(pose: Pose, way: f64, at: [f64; 3], speed: f64) -> [f64; 3] {
    let side = if pose.local(at)[0] < 0.0 { -1.0 } else { 1.0 };
    let local = [
        side * 0.3,
        (0.2 + 0.25 * speed).min(0.45),
        way * speed * 1.15,
    ];
    to_world(local, pose.yaw)
}

/// Whether someone standing at `p` would be in the body.
pub fn holds(solids: &[Aabb], pose: Pose, p: [f64; 3], half: f64, height: f64) -> bool {
    let at = pose.local(p);
    solids.iter().any(|b| inside(&[grown(b, half, height)], at))
}

/// The room someone takes with their feet at `at`, a hair smaller all round.
pub fn room(at: [f64; 3], half: f64, height: f64) -> Aabb {
    let r = half - 0.01;
    [
        at[0] - r,
        at[1] + 0.01,
        at[2] - r,
        at[0] + r,
        at[1] + height - 0.01,
        at[2] + r,
    ]
}

/// The places of someone's feet at which their box would be in `b`.
fn grown(b: &Aabb, half: f64, height: f64) -> Aabb {
    [
        b[0] - half,
        b[1] - height,
        b[2] - half,
        b[3] + half,
        b[4],
        b[5] + half,
    ]
}

fn within(b: &Aabb, p: [f64; 3], axis: usize) -> bool {
    p[axis] > b[axis] + EPS && p[axis] < b[axis + 3] - EPS
}

fn inside(boxes: &[Aabb], p: [f64; 3]) -> bool {
    boxes.iter().any(|b| (0..3).all(|i| within(b, p, i)))
}

/// As far as one gets from `from` to `to`, up or down first then the longest
/// way, sliding along what stops them; and the way out of what did, by axis.
fn sweep(boxes: &[Aabb], from: [f64; 3], to: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let mut at = from;
    let mut stopped = [0.0; 3];
    let flat = if (to[0] - from[0]).abs() > (to[2] - from[2]).abs() {
        [0, 2]
    } else {
        [2, 0]
    };
    for axis in [1, flat[0], flat[1]] {
        let (start, mut end) = (from[axis], to[axis]);
        let across = |b: &&Aabb| (0..3).all(|i| i == axis || within(b, at, i));
        for b in boxes.iter().filter(across) {
            let (low, high) = (b[axis], b[axis + 3]);
            if start <= low + EPS && end > low {
                end = low;
                stopped[axis] = -1.0;
            } else if start >= high - EPS && end < high {
                end = high;
                stopped[axis] = 1.0;
            }
        }
        at[axis] = end;
    }
    (at, stopped)
}

/// The highest top within `HOLD` under the feet.
fn support(boxes: &[Aabb], at: [f64; 3]) -> Option<f64> {
    boxes
        .iter()
        .filter(|b| within(b, at, 0) && within(b, at, 2))
        .map(|b| b[4])
        .filter(|top| (-EPS..=HOLD).contains(&(at[1] - top)))
        .max_by(f64::total_cmp)
}

/// The spots just out of the boxes someone at `at` is in, onto them or to a
/// side, the nearest first.
fn ways_out(boxes: &[Aabb], at: [f64; 3]) -> Vec<[f64; 3]> {
    let mut spots: Vec<[f64; 3]> = boxes
        .iter()
        .flat_map(|b| [(0, b[0]), (0, b[3]), (2, b[2]), (2, b[5]), (1, b[4])])
        .map(|(axis, face)| {
            let mut spot = at;
            spot[axis] = face;
            spot
        })
        .filter(|spot| !inside(boxes, *spot))
        .collect();
    let away = |p: &[f64; 3]| (0..3).map(|i| (p[i] - at[i]).abs()).sum::<f64>();
    spots.sort_by(|a, b| away(a).total_cmp(&away(b)));
    spots
}

pub fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;
    use crate::physics::{forward, left};

    const YAWS: [f64; 8] = [0.0, 30.0, 45.0, 90.0, 135.0, 180.0, -100.0, -45.0];

    fn car() -> &'static [Aabb] {
        Kind::Car.spec().solids
    }

    fn pose(yaw: f64) -> Pose {
        Pose {
            pos: [100.0, 64.0, -50.0],
            yaw,
        }
    }

    fn walk(from: [f64; 3], to: [f64; 3]) -> Walk {
        Walk {
            from,
            to,
            half: 0.3,
            height: 1.8,
            rising: false,
            carried: None,
        }
    }

    type Out = ([f64; 3], Option<[f64; 2]>, Option<([f64; 2], f64)>);

    fn out(touch: Touch) -> Out {
        match touch {
            Touch::Out { to, carried, side } => (to, carried, side),
            Touch::Inside(_) => panic!("inside"),
        }
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
    }

    #[test]
    fn a_parked_one_is_a_wall_one_slides_along() {
        for yaw in YAWS {
            let p = pose(yaw);
            // From its left, walking in and forward.
            let (from, to) = (p.world([1.4, 0.0, 0.0]), p.world([1.0, 0.0, 0.3]));
            let (to, carried, side) = out(touch(car(), p, p, &walk(from, to)));
            assert!(close(p.local(to), [0.95 + 0.3, 0.0, 0.3]), "{yaw}: {to:?}");
            assert_eq!(carried, None);
            let (way, speed) = side.unwrap();
            assert!((way[0] - left(yaw)[0]).abs() < 1e-9 && speed == 0.0);
            // Beside it, nothing changes.
            let beside = p.world([1.5, 0.0, 0.5]);
            let (to, _, side) = out(touch(car(), p, p, &walk(from, beside)));
            assert!(close(to, beside) && side.is_none());
        }
    }

    #[test]
    fn one_lands_on_the_bonnet_and_on_the_roof() {
        for (z, top) in [(1.4, 1.125), (-0.5, 1.875)] {
            let p = pose(60.0);
            let from = p.world([0.2, top + 0.4, z]);
            let to = p.world([0.2, top - 0.6, z]);
            let (to, carried, _) = out(touch(car(), p, p, &walk(from, to)));
            assert!(close(p.local(to), [0.2, top, z]));
            assert_eq!(carried, Some([0.0, 0.0]));
        }
        // On the bonnet, the windscreen is a wall.
        let p = pose(0.0);
        let mut w = walk(p.world([0.0, 1.125, 1.0]), p.world([0.0, 1.125, 0.6]));
        w.carried = Some([0.0; 2]);
        let (to, carried, side) = out(touch(car(), p, p, &w));
        assert!(close(p.local(to), [0.0, 1.125, 0.8]));
        assert!(carried.is_some() && side.is_some());
    }

    #[test]
    fn standing_still_on_it_stays_still() {
        let p = pose(33.0);
        let at = p.world([0.3, 1.875, -0.4]);
        let mut w = walk(at, at);
        w.carried = Some([0.0; 2]);
        for _ in 0..200 {
            let (to, carried, side) = out(touch(car(), p, p, &w));
            assert!(close(to, at) && side.is_none());
            (w.from, w.to, w.carried) = (to, to, carried);
            assert_eq!(w.carried, Some([0.0; 2]));
        }
        // The game's small falls are taken back, a jump isn't.
        w.to[1] -= 0.08;
        assert!(close(out(touch(car(), p, p, &w)).0, at));
        w.to[1] = at[1] + 0.05;
        w.rising = true;
        assert_eq!(out(touch(car(), p, p, &w)).1, None);
        // Walking off its edge, one falls.
        w.rising = false;
        w.to = p.world([1.5, 1.875, -0.4]);
        assert_eq!(out(touch(car(), p, p, &w)).1, None);
    }

    /// Driving in a circle at half speed, across 180 degrees and up a slope:
    /// whoever stands on the roof keeps their place on it.
    #[test]
    fn one_is_carried_through_a_turn() {
        let place = [0.4, 1.875, -0.9];
        let mut before = pose(170.0);
        let mut at = before.world(place);
        let mut carried = Some({
            let f = forward(170.0);
            [f[0] * 0.4, f[1] * 0.4]
        });
        for _ in 0..80 {
            let yaw = crate::physics::wrap(before.yaw + 4.0);
            let f = forward(yaw);
            let now = Pose {
                pos: add(before.pos, [f[0] * 0.4, 0.05, f[1] * 0.4]),
                yaw,
            };
            let mut w = walk(at, at);
            w.carried = carried;
            (at, carried, _) = out(touch(car(), before, now, &w));
            let local = now.local(at);
            assert!(
                (0..3).all(|i| (local[i] - place[i]).abs() < 0.1),
                "{local:?}"
            );
            assert!((local[1] - place[1]).abs() < 1e-9);
            before = now;
        }
    }

    #[test]
    fn stopping_dead_throws_them_off_the_front() {
        let mut before = pose(0.0);
        let mut at = before.world([0.0, 1.875, -0.5]);
        let mut carried = Some([0.0, 0.75]);
        let mut ticks = 0;
        while carried.is_some() && ticks < 40 {
            let mut w = walk(at, at);
            w.carried = carried;
            (at, carried, _) = out(touch(car(), before, before, &w));
            ticks += 1;
        }
        assert!((1..10).contains(&ticks), "{ticks}");
        // Braking gently, they stay.
        let mut speed = 0.4;
        at = before.world([0.0, 1.875, -0.5]);
        carried = Some([0.0, speed]);
        while speed > 0.0 {
            speed = (speed - 0.03f64).max(0.0);
            let now = Pose {
                pos: add(before.pos, [0.0, 0.0, speed]),
                yaw: 0.0,
            };
            let mut w = walk(at, at);
            w.carried = carried;
            (at, carried, _) = out(touch(car(), before, now, &w));
            before = now;
        }
        assert!(carried.is_some());
        assert!((before.local(at)[2] + 0.5).abs() < 1e-6);
    }

    /// At its fastest, whatever the angle, it never passes over someone, and
    /// says how fast it came.
    #[test]
    fn nobody_is_passed_through() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            let speed = spec.handling.limit();
            let front = spec.body.length / 2.0 + 0.3;
            for yaw in YAWS {
                let f = forward(yaw);
                for gap in [0.01, 0.3, speed - 0.01] {
                    let before = pose(yaw);
                    let now = Pose {
                        pos: add(before.pos, [f[0] * speed, 0.0, f[1] * speed]),
                        yaw,
                    };
                    let at = before.world([0.5, 0.0, front + gap]);
                    let (to, _, side) = out(touch(spec.solids, before, now, &walk(at, at)));
                    let local = now.local(to);
                    assert!((local[2] - front).abs() < 1e-6, "{kind:?} {yaw} {gap}");
                    assert!(local[0] > 0.5, "moved aside too");
                    let (way, hit) = side.unwrap();
                    assert!((hit - speed).abs() < 1e-6);
                    assert!(way[0] * f[0] + way[1] * f[1] > 0.999);
                }
            }
        }
    }

    #[test]
    fn found_inside_one_goes_out_the_shortest_way() {
        let p = pose(120.0);
        let at = p.world([0.8, 0.0, 0.2]);
        let Touch::Inside(spots) = touch(car(), p, p, &walk(at, at)) else {
            panic!("not inside");
        };
        assert!(close(p.local(spots[0]), [1.25, 0.0, 0.2]));
        // Never the top of the lower body, which is inside the cabin there.
        assert!(spots.iter().all(|s| (p.local(*s)[1] - 1.125).abs() > 0.1));
        assert!(spots.iter().any(|s| (p.local(*s)[1] - 1.875).abs() < 1e-9));
        // Gently: not all at once when it is far.
        let deep = p.world([0.0, 0.0, 0.0]);
        let step = ease(deep, p.world([1.25, 0.0, 0.0]));
        assert!((step[0].hypot(step[2]) - EASE).abs() < 1e-9);
        assert!(close(
            add(at, ease(at, add(at, [0.1, 0.0, 0.0]))),
            add(at, [0.1, 0.0, 0.0])
        ));
    }

    #[test]
    fn hits_hurt_with_their_speed() {
        assert_eq!(damage(0.0), 0.0);
        assert_eq!(damage(HARMLESS), 0.0);
        assert!((damage(Kind::Car.spec().handling.max_speed) - 8.0).abs() < 1e-6);
        assert!(damage(1.05) > damage(0.75) && damage(1.05) < 20.0);
        // Running away softens it, running into a parked one is none.
        let p = pose(0.0);
        let now = Pose {
            pos: add(p.pos, [0.0, 0.0, 0.5]),
            yaw: 0.0,
        };
        let from = p.world([0.0, 0.0, 2.35]);
        let away = walk(from, add(from, [0.0, 0.0, 0.28]));
        let (_, _, side) = out(touch(car(), p, now, &away));
        assert!((side.unwrap().1 - 0.22).abs() < 1e-9);
        let into = walk(from, add(from, [0.0, 0.0, -0.28]));
        let (_, _, side) = out(touch(car(), p, p, &into));
        assert_eq!(side.unwrap().1, 0.0);
    }

    #[test]
    fn one_flies_off_ahead_aside_and_up() {
        for yaw in YAWS {
            let p = pose(yaw);
            for x in [-0.5, 0.5] {
                let v = to_local(knock(p, 1.0, p.world([x, 0.0, 2.3]), 0.75), yaw);
                assert!(v[2] > 0.75 && v[0] * x > 0.0 && v[1] > 0.2 && v[1] < 0.5);
                let v = to_local(knock(p, -1.0, p.world([x, 0.0, -2.3]), 0.3), yaw);
                assert!(v[2] < 0.0);
            }
        }
    }
}
