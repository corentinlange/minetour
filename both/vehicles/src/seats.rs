//! The places in a vehicle: which one a click picks, and where someone
//! getting out stands.
use crate::kind::{Seat, Spec};
use crate::physics::{Aabb, Body, forward, left};

/// A point in the vehicle's frame (x to its left, y up, z forward), from
/// its feet, as an offset in the world.
pub fn to_world(local: [f64; 3], yaw: f64) -> [f64; 3] {
    let (f, l) = (forward(yaw), left(yaw));
    [
        l[0] * local[0] + f[0] * local[2],
        local[1],
        l[1] * local[0] + f[1] * local[2],
    ]
}

/// An offset in the world from the vehicle's feet, in its frame.
pub fn to_local(offset: [f64; 3], yaw: f64) -> [f64; 3] {
    let (f, l) = (forward(yaw), left(yaw));
    [
        l[0] * offset[0] + l[1] * offset[2],
        offset[1],
        f[0] * offset[0] + f[1] * offset[2],
    ]
}

/// A ray in the vehicle's frame: where a player looks from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub from: [f64; 3],
    pub dir: [f64; 3],
}

/// How far a look reaches into a vehicle, from the eyes.
pub const REACH: f64 = 6.0;

impl Ray {
    /// A player's look, from `eye` along their `yaw` and `pitch` (degrees,
    /// as the game has them), in the frame of a vehicle at `at` facing `yaw`.
    pub fn of_look(eye: [f64; 3], look: [f32; 2], at: [f64; 3], yaw: f64) -> Ray {
        let (y, p) = (
            f64::from(look[0]).to_radians(),
            f64::from(look[1]).to_radians(),
        );
        let dir = [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()];
        let offset = [eye[0] - at[0], eye[1] - at[1], eye[2] - at[2]];
        Ray {
            from: to_local(offset, yaw),
            dir: to_local(dir, yaw),
        }
    }

    /// How far along the ray it enters `area`, if it does within `REACH`
    /// (0 when it starts inside).
    pub fn hits(&self, area: &Aabb) -> Option<f64> {
        let (mut near, mut far) = (0.0f64, REACH);
        for i in 0..3 {
            let (lo, hi) = (area[i], area[i + 3]);
            if self.dir[i].abs() < 1e-12 {
                if self.from[i] < lo || self.from[i] > hi {
                    return None;
                }
                continue;
            }
            let a = (lo - self.from[i]) / self.dir[i];
            let b = (hi - self.from[i]) / self.dir[i];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return None;
            }
        }
        Some(near)
    }

    /// How far `point` is from the ray (from its start, if behind it).
    pub fn miss(&self, point: [f64; 3]) -> f64 {
        let d = [
            point[0] - self.from[0],
            point[1] - self.from[1],
            point[2] - self.from[2],
        ];
        let t = (d[0] * self.dir[0] + d[1] * self.dir[1] + d[2] * self.dir[2]).max(0.0);
        let off = [
            d[0] - t * self.dir[0],
            d[1] - t * self.dir[1],
            d[2] - t * self.dir[2],
        ];
        (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt()
    }
}

/// The room a seated player takes, in the vehicle's frame: what a look
/// picks, and the outline shown.
pub fn seat_area(seat: Seat) -> Aabb {
    [
        seat[0] - 0.33,
        seat[1] - 0.35,
        seat[2] - 0.4,
        seat[0] + 0.33,
        seat[1] + 0.95,
        seat[2] + 0.4,
    ]
}

/// What a look at a vehicle is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// A free place, to sit in.
    Seat(usize),
    /// A door: sneaking at the side doors, or at the back.
    Door(usize),
    /// Places only, all taken.
    Full,
}

/// What `ray` aims at in a vehicle of `spec` whose places `taken` are.
/// Sneaking, the doors only. Else the back door if it comes first, or the
/// free place the ray goes through first, else the one it passes nearest.
pub fn aim(spec: &Spec, taken: &[bool], ray: &Ray, sneaking: bool) -> Option<Aim> {
    let first = |areas: &mut dyn Iterator<Item = (usize, Aabb)>| {
        areas
            .filter_map(|(i, a)| ray.hits(&a).map(|t| (i, t)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    };
    let doors = &mut spec.doors.iter().map(|d| d.area).enumerate();
    if sneaking {
        return first(doors).map(|(i, _)| Aim::Door(i));
    }
    let back = spec.doors.len() - 1;
    let free = |i: &usize| !taken.get(*i).copied().unwrap_or(false);
    let any_seat = first(&mut spec.seats.iter().map(|s| seat_area(*s)).enumerate());
    if let Some(t) = ray.hits(&spec.doors[back].area)
        && any_seat.is_none_or(|(_, s)| t < s)
    {
        return Some(Aim::Door(back));
    }
    let hit = first(
        &mut spec
            .seats
            .iter()
            .map(|s| seat_area(*s))
            .enumerate()
            .filter(|(i, _)| free(i)),
    );
    if let Some((i, _)) = hit {
        return Some(Aim::Seat(i));
    }
    let nearest = (0..spec.seats.len()).filter(free).min_by(|a, b| {
        ray.miss(spec.seats[*a])
            .total_cmp(&ray.miss(spec.seats[*b]))
    });
    Some(nearest.map_or(Aim::Full, Aim::Seat))
}

/// Which place is at `local` (a seat's position in the vehicle's frame),
/// going by x and z: its height is the seat's own business.
pub fn index_at(spec: &Spec, local: [f64; 3]) -> Option<usize> {
    let distance = |s: &Seat| (s[0] - local[0]).powi(2) + (s[2] - local[2]).powi(2);
    (0..spec.seats.len())
        .min_by(|a, b| distance(&spec.seats[*a]).total_cmp(&distance(&spec.seats[*b])))
        .filter(|i| distance(&spec.seats[*i]) < 0.25)
}

/// Where someone leaving `seat` could stand, best first, in the vehicle's
/// frame: outside its door, the other side, behind, in front. The last
/// resort, on the roof, is the caller's.
pub fn exits(body: &Body, seat: Seat, door: Option<[f64; 2]>) -> [[f64; 3]; 4] {
    let beside = body.width / 2.0 + 0.45;
    let out = body.length / 2.0 + 0.5;
    let side = if seat[0] > 0.01 { beside } else { -beside };
    let [x, z] = door.unwrap_or([side, seat[2]]);
    [
        [x, 0.0, z],
        [-x, 0.0, z],
        [seat[0], 0.0, -out],
        [seat[0], 0.0, out],
    ]
}

/// The heights tried at each exit, from the vehicle's feet: level, a step
/// up or down, then two.
pub const EXIT_HEIGHTS: [f64; 5] = [0.0, 1.0, -1.0, 2.0, -2.0];

/// The first of `spots` (world positions of feet) where a player stands
/// safely, trying `EXIT_HEIGHTS` at each: `stand` gives where they would
/// stand near a point, if they can.
pub fn pick_exit(
    spots: &[[f64; 3]],
    stand: impl Fn([f64; 3]) -> Option<[f64; 3]>,
) -> Option<[f64; 3]> {
    spots.iter().find_map(|s| {
        EXIT_HEIGHTS
            .iter()
            .find_map(|dy| stand([s[0], s[1] + dy, s[2]]))
    })
}

/// "1 · Volant".
pub fn label(spec: &Spec, index: usize) -> String {
    match spec.seat_names.get(index) {
        Some(name) => format!("{} · {name}", index + 1),
        None => (index + 1).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    #[test]
    fn frames_go_both_ways() {
        for yaw in [0.0, 37.0, 90.0, -120.0, 180.0] {
            let p = [0.4, 0.5, -1.2];
            assert!(close(to_local(to_world(p, yaw), yaw), p));
        }
        // Facing south, its left is east and its front south.
        assert!(close(to_world([1.0, 0.0, 0.0], 0.0), [1.0, 0.0, 0.0]));
        assert!(close(to_world([0.0, 0.0, 1.0], 0.0), [0.0, 0.0, 1.0]));
        // Facing west (90), its front is -x and its left is south.
        assert!(close(to_world([0.0, 0.0, 1.0], 90.0), [-1.0, 0.0, 0.0]));
        assert!(close(to_world([1.0, 0.0, 0.0], 90.0), [0.0, 0.0, 1.0]));
    }

    /// A car facing south at the origin, looked at from `eye` towards `at`.
    fn look(eye: [f64; 3], at: [f64; 3]) -> Ray {
        let d = [at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        Ray {
            from: eye,
            dir: [d[0] / len, d[1] / len, d[2] / len],
        }
    }

    #[test]
    fn a_look_is_turned_into_the_vehicle() {
        // Facing south (yaw 0) along +z, from 3 blocks west of a vehicle facing west.
        let ray = Ray::of_look([-3.0, 1.62, 0.0], [-90.0, 0.0], [0.0; 3], 90.0);
        // Looking east, at a vehicle whose front is west: towards its back.
        assert!(close(ray.dir, [0.0, 0.0, -1.0]));
        // Standing west of it is standing in front of it.
        assert!(close(ray.from, [0.0, 1.62, 3.0]));
    }

    #[test]
    fn a_seat_is_known_by_where_it_sits() {
        let spec = Kind::Minibus.spec();
        for (i, s) in spec.seats.iter().enumerate() {
            assert_eq!(
                index_at(spec, [s[0] + 0.05, s[1] - 0.4, s[2] - 0.05]),
                Some(i)
            );
        }
        assert_eq!(index_at(spec, [5.0, 0.0, 0.0]), None);
    }

    #[test]
    fn rays_hit_boxes() {
        let area = [-1.0, 0.0, -1.0, 1.0, 1.0, 1.0];
        let ray = look([-3.0, 0.5, 0.0], [0.0, 0.5, 0.0]);
        assert!((ray.hits(&area).unwrap() - 2.0).abs() < 1e-9);
        assert_eq!(look([-3.0, 2.0, 0.0], [3.0, 2.0, 0.0]).hits(&area), None);
        // Away from it, or too far.
        assert_eq!(look([-3.0, 0.5, 0.0], [-6.0, 0.5, 0.0]).hits(&area), None);
        assert_eq!(look([-9.0, 0.5, 0.0], [0.0, 0.5, 0.0]).hits(&area), None);
        assert_eq!(
            look([0.0, 0.5, 0.0], [5.0, 0.5, 0.0]).hits(&area),
            Some(0.0)
        );
    }

    #[test]
    fn a_look_picks_the_place_it_is_on() {
        let spec = Kind::Car.spec();
        let none = [false; 5];
        // From the left (+x), at each place on that side.
        let at = |s: Seat| look([4.0, 1.6, s[2]], [s[0], s[1] + 0.3, s[2]]);
        assert_eq!(
            aim(spec, &none, &at(spec.seats[0]), false),
            Some(Aim::Seat(0))
        );
        assert_eq!(
            aim(spec, &none, &at(spec.seats[2]), false),
            Some(Aim::Seat(2))
        );
        // From the right, the places on the right.
        let right = |s: Seat| look([-4.0, 1.6, s[2]], [s[0], s[1] + 0.3, s[2]]);
        assert_eq!(
            aim(spec, &none, &right(spec.seats[1]), false),
            Some(Aim::Seat(1))
        );
        assert_eq!(
            aim(spec, &none, &right(spec.seats[4]), false),
            Some(Aim::Seat(4))
        );
        // The driver's taken: the passenger's, across, along the same look.
        let mut taken = none;
        taken[0] = true;
        assert_eq!(
            aim(spec, &taken, &at(spec.seats[0]), false),
            Some(Aim::Seat(1))
        );
        // A look past the places: the free one nearest it.
        let above = look([4.0, 3.5, 0.2], [0.0, 3.5, 0.2]);
        assert_eq!(aim(spec, &taken, &above, false), Some(Aim::Seat(1)));
        assert_eq!(aim(spec, &[true; 5], &above, false), Some(Aim::Full));
    }

    #[test]
    fn a_look_at_the_back_or_sneaking_picks_a_door() {
        let spec = Kind::Car.spec();
        let none = [false; 5];
        let back = look([0.0, 1.6, -5.0], [0.0, 1.2, 0.0]);
        assert_eq!(aim(spec, &none, &back, false), Some(Aim::Door(4)));
        let side = look([4.0, 1.6, -0.1], [0.0, 1.0, -0.1]);
        assert_eq!(aim(spec, &none, &side, true), Some(Aim::Door(0)));
        let rear_right = look([-4.0, 1.6, -1.0], [0.0, 1.0, -1.0]);
        assert_eq!(aim(spec, &none, &rear_right, true), Some(Aim::Door(3)));
        // Sneaking, a look at nothing.
        assert_eq!(
            aim(spec, &none, &look([4.0, 5.0, 0.0], [0.0, 5.0, 0.0]), true),
            None
        );
    }

    #[test]
    fn people_get_out_by_their_door() {
        let spec = Kind::Minibus.spec();
        let by = |i: usize| {
            exits(
                &spec.body,
                spec.seats[i],
                spec.doors[spec.seat_doors[i]].outside,
            )
        };
        assert!(
            by(0)[0][0] > spec.body.width / 2.0,
            "the driver on the left"
        );
        assert!(by(2)[0][0] < -spec.body.width / 2.0);
        // The back rows by the sliding door, on the right.
        assert!(by(6)[0][0] < -spec.body.width / 2.0);
        assert!(by(6)[2][2] < -spec.body.length / 2.0);
        // With no door, by its side.
        assert!(exits(&spec.body, spec.seats[0], None)[0][0] > 0.0);
    }

    #[test]
    fn the_first_safe_spot_wins() {
        let spots = [[5.0, 64.0, 0.0], [-5.0, 64.0, 0.0]];
        // Nothing fits on the left; on the right, one block up, on a slab.
        let stand = |p: [f64; 3]| (p[0] < 0.0 && p[1] == 65.0).then_some([p[0], 64.5, p[2]]);
        assert_eq!(pick_exit(&spots, stand), Some([-5.0, 64.5, 0.0]));
        assert_eq!(pick_exit(&spots, |_| None), None);
        assert_eq!(pick_exit(&spots, Some), Some(spots[0]));
    }

    #[test]
    fn seat_labels() {
        assert_eq!(label(Kind::Car.spec(), 0), "1 · Volant");
        assert_eq!(label(Kind::Minibus.spec(), 8), "9 · Rang 3 droite");
    }
}
