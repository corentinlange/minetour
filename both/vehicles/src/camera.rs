//! The view of someone seated. In the first person the game puts it in their
//! head already. Behind the vehicle (F5) or in front of it, the game would
//! put it four blocks from their eyes, inside a minibus when sitting at its
//! front: it goes as far as it takes to be `reach` blocks from the vehicle's
//! middle instead. The game still pulls it in where blocks are in the way.
use crate::kind::Spec;

/// How far from a vehicle's middle the camera stays, behind or in front.
pub fn reach(spec: &Spec) -> f64 {
    spec.body.length + 2.0
}

/// How far from `eye` along `out` (where the camera goes, of length 1) the
/// point `reach` away from `middle` is. `eye` is within `reach` of it.
pub fn distance(eye: [f64; 3], out: [f64; 3], middle: [f64; 3], reach: f64) -> f64 {
    let w: [f64; 3] = std::array::from_fn(|i| eye[i] - middle[i]);
    let along = dot(w, out);
    (along * along - dot(w, w) + reach * reach).sqrt() - along
}

/// Where a look at `yaw` and `pitch` (degrees, as the game turns entities) goes.
pub fn look(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::{EYE, Kind};
    use crate::seats::to_world;

    /// The camera of someone at `seat` of a vehicle at the origin facing
    /// `yaw`, looking `turn` degrees from its heading and `pitch` down; in
    /// front of them when `mirrored`. In the vehicle's frame.
    fn camera(
        kind: Kind,
        seat: usize,
        yaw: f32,
        turn: f32,
        pitch: f32,
        mirrored: bool,
    ) -> [f64; 3] {
        let spec = kind.spec();
        let s = spec.seats[seat];
        let eye = to_world([s[0], s[1] + EYE, s[2]], f64::from(yaw));
        let middle = [0.0, spec.body.height / 2.0, 0.0];
        let ahead = look(yaw + turn, pitch);
        let out = if mirrored { ahead } else { ahead.map(|c| -c) };
        let d = distance(eye, out, middle, reach(spec));
        let at: [f64; 3] = std::array::from_fn(|i| eye[i] + out[i] * d);
        crate::seats::to_local(at, f64::from(yaw))
    }

    fn inside(spec: &Spec, p: [f64; 3]) -> bool {
        let b = spec.body;
        p[0].abs() < b.width / 2.0 && p[1] > 0.0 && p[1] < b.height && p[2].abs() < b.length / 2.0
    }

    #[test]
    fn behind_the_vehicle_whatever_the_place() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            for seat in 0..spec.seats.len() {
                let at = camera(kind, seat, 30.0, 0.0, 15.0, false);
                let back = -spec.body.length / 2.0;
                // Well behind its back and above its eyes, about in line with it.
                assert!(at[2] < back - 2.0, "{kind:?} {seat}: {at:?}");
                assert!(at[1] > spec.seats[seat][1] + EYE, "{kind:?} {seat}");
                assert!(at[0].abs() < spec.body.width, "{kind:?} {seat}");
                let front = camera(kind, seat, 30.0, 0.0, -10.0, true);
                assert!(front[2] > -back + 2.0, "{kind:?} {seat}: {front:?}");
            }
        }
    }

    #[test]
    fn never_inside_the_body() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            for seat in 0..spec.seats.len() {
                for turn in (0..360).step_by(15) {
                    for pitch in [-60.0, -20.0, 0.0, 20.0, 60.0, 89.0] {
                        for mirrored in [false, true] {
                            let at = camera(kind, seat, -70.0, turn as f32, pitch, mirrored);
                            assert!(!inside(spec, at), "{kind:?} {seat} {turn} {pitch}");
                            let middle = [0.0, spec.body.height / 2.0, 0.0];
                            let away: f64 = (0..3).map(|i| (at[i] - middle[i]).powi(2)).sum();
                            assert!((away.sqrt() - reach(spec)).abs() < 1e-9);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn farther_from_the_minibus() {
        let car = camera(Kind::Car, 0, 0.0, 0.0, 15.0, false);
        let minibus = camera(Kind::Minibus, 0, 0.0, 0.0, 15.0, false);
        assert!(minibus[2] < car[2] - 1.0);
        // The game's own four blocks would leave the minibus' driver inside it.
        let s = Kind::Minibus.spec().seats[0];
        assert!(s[2] - 4.0 > -Kind::Minibus.spec().body.length / 2.0);
    }

    #[test]
    fn looks_go_the_game_s_way() {
        let close = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9);
        assert!(close(look(0.0, 0.0), [0.0, 0.0, 1.0]));
        assert!(close(look(90.0, 0.0), [-1.0, 0.0, 0.0]));
        assert!(close(look(0.0, 90.0), [0.0, -1.0, 0.0]));
    }
}
