//! The places in a vehicle: which one a click picks, and where someone
//! getting out stands.
use crate::kind::Seat;
use crate::physics::{Body, forward, left};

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

/// The free place nearest `point` (in the vehicle's frame), if any.
pub fn nearest_free(seats: &[Seat], taken: &[bool], point: [f64; 3]) -> Option<usize> {
    let distance = |s: &Seat| {
        let d = [s[0] - point[0], s[1] - point[1], s[2] - point[2]];
        d[0] * d[0] + d[1] * d[1] * 0.25 + d[2] * d[2]
    };
    seats
        .iter()
        .enumerate()
        .filter(|(i, _)| !taken.get(*i).copied().unwrap_or(false))
        .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))
        .map(|(i, _)| i)
}

/// Where someone leaving `seat` could stand, best first, in the vehicle's
/// frame: beside their door (the right one for the middle seats), the other
/// side, behind, in front. The last resort, on the roof, is the caller's.
pub fn exits(body: &Body, seat: Seat) -> [[f64; 3]; 4] {
    let side = if seat[0] > 0.01 { 1.0 } else { -1.0 };
    let beside = body.width / 2.0 + 0.45;
    let out = body.length / 2.0 + 0.5;
    [
        [side * beside, 0.0, seat[2]],
        [-side * beside, 0.0, seat[2]],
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

/// "1, conducteur", "3".
pub fn label(index: usize) -> String {
    if index == 0 {
        "1, conducteur".to_owned()
    } else {
        (index + 1).to_string()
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

    #[test]
    fn a_click_picks_the_nearest_free_seat() {
        let seats = Kind::Car.spec().seats;
        let none = [false; 5];
        // At the driver's door.
        assert_eq!(nearest_free(seats, &none, [1.0, 0.8, 0.2]), Some(0));
        // At the back on the right.
        assert_eq!(nearest_free(seats, &none, [-1.0, 0.8, -1.0]), Some(4));
        // The driver's seat taken: the one behind.
        let driver = [true, false, false, false, false];
        assert_eq!(nearest_free(seats, &driver, [1.0, 0.8, 0.2]), Some(2));
        assert_eq!(nearest_free(seats, &[true; 5], [0.0; 3]), None);
    }

    #[test]
    fn people_get_out_by_their_door() {
        let spec = Kind::Minibus.spec();
        let driver = exits(&spec.body, spec.seats[0]);
        assert!(
            driver[0][0] > spec.body.width / 2.0,
            "the driver on the left"
        );
        assert_eq!(driver[0][2], spec.seats[0][2]);
        let right = exits(&spec.body, spec.seats[2]);
        assert!(right[0][0] < -spec.body.width / 2.0);
        let middle = exits(&spec.body, spec.seats[4]);
        assert!(middle[0][0] < 0.0, "the middle on the right, by the kerb");
        assert!(middle[2][2] < -spec.body.length / 2.0);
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
        assert_eq!(label(0), "1, conducteur");
        assert_eq!(label(4), "5");
    }
}
