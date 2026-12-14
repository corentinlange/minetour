//! The places in a vehicle: which one a click picks, and where someone
//! getting out stands.
use crate::doors;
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
}

/// How far `point` is from `area` (0 inside it).
pub fn distance_to(area: &Aabb, point: [f64; 3]) -> f64 {
    let d: [f64; 3] =
        std::array::from_fn(|i| (area[i] - point[i]).max(point[i] - area[i + 3]).max(0.0));
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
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
    /// A free place, its door open, to sit in.
    Seat(usize),
    /// A door, to open or shut; the last one is the boot.
    Door(usize),
    /// A place taken, seen through its open door, with no free one behind.
    Taken(usize),
    /// The body, where nothing is clicked.
    Body,
}

/// Where a look meets door `door` of `spec`, if it does, from the door's
/// side only (never across the vehicle): shut, its area; open, its panel
/// where it swung, slid or lifted to. The boot is its area, open or shut:
/// a click there opens its chest.
pub fn door_hit(spec: &Spec, door: usize, open: bool, ray: &Ray) -> Option<f64> {
    let area = spec.doors[door].area;
    let back = door + 1 == spec.doors.len();
    let middle = [(area[0] + area[3]) / 2.0, (area[2] + area[5]) / 2.0];
    let outside = if back {
        ray.from[2] < middle[1]
    } else {
        (ray.from[0] - middle[0]) * middle[0] > 0.0
    };
    if !outside {
        return None;
    }
    if !open || back {
        return ray.hits(&area);
    }
    let shape = &spec.shape.doors[door];
    let turned = Ray {
        from: doors::to_shut(shape, 1.0, ray.from),
        dir: doors::dir_to_shut(shape, 1.0, ray.dir),
    };
    turned.hits(&doors::panel(shape))
}

/// The vehicle's body, in its frame.
pub fn body_area(spec: &Spec) -> Aabb {
    let b = spec.body;
    [
        -b.width / 2.0,
        0.0,
        -b.length / 2.0,
        b.width / 2.0,
        b.height,
        b.length / 2.0,
    ]
}

/// What `ray` aims at in a vehicle of `spec` whose places `taken` are and
/// whose doors `open` are, and how far along the ray: the first door or
/// free place it meets. A place is only reached through its open door
/// (`seat_doors`); a taken one passes the look on to the next free one
/// behind it. Sneaking, the doors only.
pub fn aim(
    spec: &Spec,
    taken: &[bool],
    open: &[bool],
    ray: &Ray,
    sneaking: bool,
) -> Option<(Aim, f64)> {
    let is_open = |door: usize| open.get(door).copied().unwrap_or(false);
    let mut first: Option<(Aim, f64)> = None;
    let mut keep = |aim: Aim, t: f64| {
        if first.is_none_or(|(_, best)| t < best) {
            first = Some((aim, t));
        }
    };
    for door in 0..spec.doors.len() {
        if let Some(t) = door_hit(spec, door, is_open(door), ray) {
            keep(Aim::Door(door), t);
        }
    }
    let mut seen_taken: Option<(Aim, f64)> = None;
    for (i, seat) in spec.seats.iter().enumerate() {
        if sneaking || !is_open(spec.seat_doors[i]) {
            continue;
        }
        let Some(t) = ray.hits(&seat_area(*seat)) else {
            continue;
        };
        if !taken.get(i).copied().unwrap_or(false) {
            keep(Aim::Seat(i), t);
        } else if seen_taken.is_none_or(|(_, best)| t < best) {
            seen_taken = Some((Aim::Taken(i), t));
        }
    }
    first
        .or(seen_taken)
        .or_else(|| ray.hits(&body_area(spec)).map(|t| (Aim::Body, t)))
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

    /// The doors of a car, all shut but `open`.
    fn opened(open: &[usize]) -> Vec<bool> {
        (0..5).map(|d| open.contains(&d)).collect()
    }

    #[test]
    fn shut_doors_are_clicked_where_they_are() {
        let spec = Kind::Car.spec();
        let none = [false; 5];
        let shut = opened(&[]);
        // From the left, at each place on that side: its door.
        let at = |s: Seat| look([4.0, 1.6, s[2]], [s[0], s[1] + 0.3, s[2]]);
        let pick = |ray: &Ray| aim(spec, &none, &shut, ray, false).map(|(a, _)| a);
        assert_eq!(pick(&at(spec.seats[0])), Some(Aim::Door(0)));
        assert_eq!(pick(&at(spec.seats[2])), Some(Aim::Door(2)));
        // From the right, the doors on the right.
        let right = |s: Seat| look([-4.0, 1.6, s[2]], [s[0], s[1] + 0.3, s[2]]);
        assert_eq!(pick(&right(spec.seats[1])), Some(Aim::Door(1)));
        assert_eq!(pick(&right(spec.seats[4])), Some(Aim::Door(3)));
        // Anywhere on a door's panel, high or low, front or back.
        let low = look([4.0, 1.0, 0.3], [0.9, 0.45, 0.3]);
        assert_eq!(pick(&low), Some(Aim::Door(0)));
        let rear = look([4.0, 1.6, -1.4], [0.9, 1.7, -1.4]);
        assert_eq!(pick(&rear), Some(Aim::Door(2)));
        // The back, the boot.
        let back = look([0.0, 1.6, -5.0], [0.0, 1.2, 0.0]);
        assert_eq!(pick(&back), Some(Aim::Door(4)));
        // The hood: the body, where nothing is clicked; nothing above it.
        let hood = look([0.0, 2.5, 5.0], [0.0, 1.0, 1.5]);
        assert_eq!(pick(&hood), Some(Aim::Body));
        assert_eq!(pick(&look([4.0, 3.5, 0.2], [0.0, 3.5, 0.2])), None);
    }

    #[test]
    fn an_open_door_lets_the_look_in_to_its_places() {
        let spec = Kind::Car.spec();
        let none = [false; 5];
        let pick = |open: &[bool], taken: &[bool], ray: &Ray| {
            aim(spec, taken, open, ray, false).map(|(a, _)| a)
        };
        // A little behind the open driver's door, at the wheel.
        let driver = look([3.0, 1.6, -0.6], [0.47, 0.9, 0.0]);
        assert_eq!(pick(&opened(&[0]), &none, &driver), Some(Aim::Seat(0)));
        // Sneaking, only the doors: the look goes in and finds none.
        assert_eq!(
            aim(spec, &none, &opened(&[0]), &driver, true).map(|(a, _)| a),
            Some(Aim::Body)
        );
        // The back left place, through its own open door.
        let back_left = look([3.0, 1.6, -1.6], [0.5, 0.9, -1.06]);
        assert_eq!(pick(&opened(&[2]), &none, &back_left), Some(Aim::Seat(2)));
        // The driver's taken, the passenger's door open: across, the
        // passenger's place.
        let mut taken = none;
        taken[0] = true;
        let across = look([3.0, 1.6, -0.6], [0.0, 0.9, 0.0]);
        assert_eq!(pick(&opened(&[0, 1]), &taken, &across), Some(Aim::Seat(1)));
        // Its door shut, the passenger's place can't be reached: the look
        // stops at the place taken (never the far door, from inside).
        assert_eq!(pick(&opened(&[0]), &taken, &across), Some(Aim::Taken(0)));
        // Both taken, both doors open: not the far door, across the car.
        taken[1] = true;
        assert_eq!(pick(&opened(&[0, 1]), &taken, &across), Some(Aim::Taken(0)));
    }

    #[test]
    fn a_shut_door_keeps_its_places() {
        let spec = Kind::Car.spec();
        let none = [false; 5];
        // From the right, through the open passenger's door, at the
        // driver's place: its door is shut, so the passenger's is taken.
        let mut taken = none;
        taken[1] = true;
        let ray = look([-3.0, 1.6, -0.6], [0.47, 0.9, 0.0]);
        let pick = |open: &[bool]| aim(spec, &taken, open, &ray, false).map(|(a, _)| a);
        assert_eq!(pick(&opened(&[1])), Some(Aim::Taken(1)));
        assert_eq!(pick(&opened(&[0, 1])), Some(Aim::Seat(0)));
        // The minibus' second row through the sliding door: shut, the door.
        let bus = Kind::Minibus.spec();
        let none = [false; 9];
        let row2 = look([-3.5, 2.0, 0.4], [-0.6875, 1.1, 0.125]);
        let pick =
            |open: &[bool], taken: &[bool]| aim(bus, taken, open, &row2, false).map(|(a, _)| a);
        let slid = [false, false, true, false];
        assert_eq!(pick(&[false; 4], &none), Some(Aim::Door(2)));
        assert_eq!(pick(&slid, &none), Some(Aim::Seat(5)));
        // Taken, the look goes on to the middle one behind it.
        let mut taken = none;
        taken[5] = true;
        assert_eq!(pick(&slid, &taken), Some(Aim::Seat(4)));
        // The front doors don't open the back rows.
        assert_eq!(pick(&[true, true, false, false], &none), Some(Aim::Door(2)));
    }

    #[test]
    fn an_open_door_is_clicked_where_it_swung() {
        let spec = Kind::Car.spec();
        let none = [false; 5];
        let open = opened(&[0]);
        let shape = &spec.shape.doors[0];
        // The middle of the panel, swung out.
        let p = doors::panel(shape);
        let middle = [
            (p[0] + p[3]) / 2.0,
            (p[1] + p[4]) / 2.0,
            (p[2] + p[5]) / 2.0,
        ];
        let swung = doors::to_open(shape, 1.0, middle);
        let at_panel = look([swung[0] + 2.5, 1.6, swung[2] + 1.5], swung);
        assert_eq!(
            aim(spec, &none, &open, &at_panel, false).map(|(a, _)| a),
            Some(Aim::Door(0))
        );
        // Where it was shut there is nothing but the doorway, onto the place.
        let doorway = look([3.0, 1.6, -0.6], [0.95, 1.2, -0.2]);
        assert_eq!(
            aim(spec, &none, &open, &doorway, false).map(|(a, _)| a),
            Some(Aim::Seat(0))
        );
        // Sneaking at the open panel shuts it too.
        assert_eq!(
            aim(spec, &none, &open, &at_panel, true).map(|(a, _)| a),
            Some(Aim::Door(0))
        );
    }

    #[test]
    fn distances_to_boxes() {
        let area = [-1.0, 0.0, -1.0, 1.0, 1.0, 1.0];
        assert_eq!(distance_to(&area, [0.0, 0.5, 0.0]), 0.0);
        assert!((distance_to(&area, [4.0, 0.5, 0.0]) - 3.0).abs() < 1e-9);
        assert!((distance_to(&area, [4.0, 5.0, 0.0]) - 5.0).abs() < 1e-9);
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
