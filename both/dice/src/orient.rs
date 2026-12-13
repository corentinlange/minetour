//! How a die is turned: a quaternion, the six faces' numbers, and the
//! twenty-four ways a die can lie still. Pure maths, tested without the game.
//!
//! The die's own axes: +Y shows 1, -Y 6, +Z 2, -Z 5, +X 3, -X 4 (opposite
//! faces add up to 7, and 1, 2, 3 turn the usual way round their corner).

/// A rotation, unit length: the die's own axes turned into the world's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub w: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const IDENTITY: Quat = Quat {
    w: 1.0,
    x: 0.0,
    y: 0.0,
    z: 0.0,
};

/// The die's local axis each number is on.
pub const FACES: [(u8, [f64; 3]); 6] = [
    (1, [0.0, 1.0, 0.0]),
    (6, [0.0, -1.0, 0.0]),
    (2, [0.0, 0.0, 1.0]),
    (5, [0.0, 0.0, -1.0]),
    (3, [1.0, 0.0, 0.0]),
    (4, [-1.0, 0.0, 0.0]),
];

impl Quat {
    pub fn new(w: f64, x: f64, y: f64, z: f64) -> Quat {
        Quat { w, x, y, z }
    }

    /// A turn of `angle` radians about `axis` (any length, not zero).
    pub fn about(axis: [f64; 3], angle: f64) -> Quat {
        let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        if len < 1e-12 {
            return IDENTITY;
        }
        let (s, c) = (angle / 2.0).sin_cos();
        let k = s / len;
        Quat::new(c, axis[0] * k, axis[1] * k, axis[2] * k)
    }

    pub fn dot(self, o: Quat) -> f64 {
        self.w * o.w + self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn normalized(self) -> Quat {
        let n = self.dot(self).sqrt();
        if n < 1e-12 {
            return IDENTITY;
        }
        Quat::new(self.w / n, self.x / n, self.y / n, self.z / n)
    }

    /// `self` after `o`: `o` turns first.
    pub fn then(self, o: Quat) -> Quat {
        // Hamilton product self * o.
        Quat::new(
            self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
            self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
        )
    }

    /// `v` turned.
    pub fn rotate(self, v: [f64; 3]) -> [f64; 3] {
        let p = Quat::new(0.0, v[0], v[1], v[2]);
        let c = Quat::new(self.w, -self.x, -self.y, -self.z);
        let r = self.then(p).then(c);
        [r.x, r.y, r.z]
    }

    /// After spinning at `omega` (radians a second, about a world axis) for
    /// `dt` seconds.
    pub fn spun(self, omega: [f64; 3], dt: f64) -> Quat {
        let speed = (omega[0] * omega[0] + omega[1] * omega[1] + omega[2] * omega[2]).sqrt();
        if speed < 1e-9 {
            return self;
        }
        Quat::about(omega, speed * dt).then(self).normalized()
    }

    /// Halfway (`t` 0 to 1) from `self` to `o`, by the short way.
    pub fn slerp(self, o: Quat, t: f64) -> Quat {
        let mut o = o;
        let mut d = self.dot(o);
        if d < 0.0 {
            o = Quat::new(-o.w, -o.x, -o.y, -o.z);
            d = -d;
        }
        if d > 0.9995 {
            return Quat::new(
                self.w + (o.w - self.w) * t,
                self.x + (o.x - self.x) * t,
                self.y + (o.y - self.y) * t,
                self.z + (o.z - self.z) * t,
            )
            .normalized();
        }
        let theta = d.clamp(-1.0, 1.0).acos();
        let s = theta.sin();
        let (a, b) = (((1.0 - t) * theta).sin() / s, (t * theta).sin() / s);
        Quat::new(
            self.w * a + o.w * b,
            self.x * a + o.x * b,
            self.y * a + o.y * b,
            self.z * a + o.z * b,
        )
        .normalized()
    }

    /// The number on the face that looks up.
    #[cfg(test)]
    pub fn top(self) -> u8 {
        let mut best = (1, f64::MIN);
        for (n, axis) in FACES {
            let up = self.rotate(axis)[1];
            if up > best.1 {
                best = (n, up);
            }
        }
        best.0
    }

    /// As four numbers `[-32767, 32767]`, for the network.
    pub fn pack(self) -> [i16; 4] {
        // Same sign convention on both sides: w never negative.
        let q = if self.w < 0.0 {
            Quat::new(-self.w, -self.x, -self.y, -self.z)
        } else {
            self
        };
        [q.w, q.x, q.y, q.z].map(|c| (c * 32767.0).round().clamp(-32767.0, 32767.0) as i16)
    }

    pub fn unpack(p: [i16; 4]) -> Quat {
        let [w, x, y, z] = p.map(|c| f64::from(c) / 32767.0);
        Quat::new(w, x, y, z).normalized()
    }
}

/// The twenty-four rotations that leave a cube standing on a face, each
/// built from a signed permutation of the axes with determinant +1.
pub fn rests() -> Vec<Quat> {
    let mut out = Vec::with_capacity(24);
    let perms = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for p in perms {
        for signs in 0..8u8 {
            let s = [
                if signs & 1 == 0 { 1.0 } else { -1.0 },
                if signs & 2 == 0 { 1.0 } else { -1.0 },
                if signs & 4 == 0 { 1.0 } else { -1.0 },
            ];
            // Column j of the matrix is s[j] * axis p[j].
            let mut m = [[0.0; 3]; 3];
            for j in 0..3 {
                m[p[j]][j] = s[j];
            }
            let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
                - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
                + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
            if det > 0.0 {
                out.push(from_matrix(m));
            }
        }
    }
    out
}

fn from_matrix(m: [[f64; 3]; 3]) -> Quat {
    let t = m[0][0] + m[1][1] + m[2][2];
    let q = if t > 0.0 {
        let s = (t + 1.0).sqrt() * 2.0;
        Quat::new(
            0.25 * s,
            (m[2][1] - m[1][2]) / s,
            (m[0][2] - m[2][0]) / s,
            (m[1][0] - m[0][1]) / s,
        )
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        Quat::new(
            (m[2][1] - m[1][2]) / s,
            0.25 * s,
            (m[0][1] + m[1][0]) / s,
            (m[0][2] + m[2][0]) / s,
        )
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        Quat::new(
            (m[0][2] - m[2][0]) / s,
            (m[0][1] + m[1][0]) / s,
            0.25 * s,
            (m[1][2] + m[2][1]) / s,
        )
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        Quat::new(
            (m[1][0] - m[0][1]) / s,
            (m[0][2] + m[2][0]) / s,
            (m[1][2] + m[2][1]) / s,
            0.25 * s,
        )
    };
    q.normalized()
}

/// The way of lying still nearest to `q`: what the die settles into.
pub fn settled(q: Quat) -> Quat {
    let mut best = (IDENTITY, -1.0);
    for r in rests() {
        let d = q.dot(r).abs();
        if d > best.1 {
            best = (r, d);
        }
    }
    best.0
}

/// How far `q` is from lying flat on a face, as the angle in radians its
/// top face is off vertical.
pub fn tilt(q: Quat) -> f64 {
    let mut best: f64 = 0.0;
    for (_, axis) in FACES {
        best = best.max(q.rotate(axis)[1]);
    }
    best.clamp(-1.0, 1.0).acos()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
    }

    #[test]
    fn opposite_faces_add_up_to_seven() {
        for (n, axis) in FACES {
            let opposite = axis.map(|c| -c);
            let other = FACES.iter().find(|(_, a)| *a == opposite).unwrap().0;
            assert_eq!(n + other, 7);
        }
    }

    #[test]
    fn the_face_up_is_the_one_turned_up() {
        assert_eq!(IDENTITY.top(), 1);
        // Tipped onto its side about x: +Z (2) comes up when +Z turns to +Y.
        let q = Quat::about([1.0, 0.0, 0.0], -FRAC_PI_2);
        assert!(close(q.rotate([0.0, 0.0, 1.0]), [0.0, 1.0, 0.0]));
        assert_eq!(q.top(), 2);
        assert_eq!(Quat::about([1.0, 0.0, 0.0], PI).top(), 6);
        assert_eq!(Quat::about([0.0, 0.0, 1.0], FRAC_PI_2).top(), 3);
        assert_eq!(Quat::about([0.0, 0.0, 1.0], -FRAC_PI_2).top(), 4);
    }

    #[test]
    fn there_are_twenty_four_distinct_resting_turns_and_each_face_is_up_four_times() {
        let all = rests();
        assert_eq!(all.len(), 24);
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert!(a.dot(*b).abs() < 0.999, "{a:?} and {b:?} are the same turn");
            }
            assert!(tilt(*a) < 1e-9, "{a:?} doesn't lie flat");
        }
        for n in 1..=6 {
            assert_eq!(all.iter().filter(|q| q.top() == n).count(), 4);
        }
    }

    #[test]
    fn a_tilted_die_settles_on_the_face_it_leans_to() {
        // Nearly face 1 up, leaning 20 degrees towards +Z: settles with 1 up.
        let q = Quat::about([1.0, 0.0, 0.0], -20f64.to_radians());
        assert_eq!(settled(q).top(), 1);
        // Leaning 60 degrees, +Z is nearer up: 2.
        let q = Quat::about([1.0, 0.0, 0.0], -60f64.to_radians());
        assert_eq!(settled(q).top(), 2);
        assert!(tilt(settled(q)) < 1e-9);
    }

    #[test]
    fn spinning_turns_about_the_given_axis() {
        let q = IDENTITY.spun([0.0, 0.0, PI], 1.0);
        assert!(close(q.rotate([1.0, 0.0, 0.0]), [-1.0, 0.0, 0.0]));
        let mut q = IDENTITY;
        for _ in 0..1000 {
            q = q.spun([1.0, 2.0, 3.0], 0.01);
        }
        assert!((q.dot(q) - 1.0).abs() < 1e-9, "stays a unit turn");
    }

    #[test]
    fn packing_loses_next_to_nothing() {
        let q = Quat::about([1.0, 2.0, 3.0], 1.234).normalized();
        let back = Quat::unpack(q.pack());
        assert!(q.dot(back).abs() > 1.0 - 1e-6);
        let flipped = Quat::new(-q.w, -q.x, -q.y, -q.z);
        assert!(flipped.dot(Quat::unpack(flipped.pack())).abs() > 1.0 - 1e-6);
        // A resting turn survives the network exactly enough to read its face.
        for r in rests() {
            assert_eq!(Quat::unpack(r.pack()).top(), r.top());
        }
    }

    #[test]
    fn slerp_goes_the_short_way() {
        let a = IDENTITY;
        let b = Quat::about([0.0, 1.0, 0.0], FRAC_PI_2);
        let mid = a.slerp(b, 0.5);
        assert!((mid.dot(Quat::about([0.0, 1.0, 0.0], FRAC_PI_2 / 2.0))).abs() > 1.0 - 1e-9);
        let minus = Quat::new(-b.w, -b.x, -b.y, -b.z);
        assert!((a.slerp(minus, 0.5).dot(mid)).abs() > 1.0 - 1e-9);
    }
}
