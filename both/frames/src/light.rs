//! A lit projector's light, drawn by the client: a faint beam from its
//! lens to its picture, and on the picture the shadow of whatever stands
//! in the beam (its box, seen from the lens).

/// A beam, in world coordinates: the lens, and the picture's corners in
/// a quad's order (top left, bottom left, bottom right, top right).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    pub lens: [f64; 3],
    pub corners: [[f64; 3]; 4],
}

/// How far in front of the picture a shadow is drawn, in blocks.
const LIFT: f64 = 0.004;

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: [f64; 3], b: [f64; 3], times: f64) -> [f64; 3] {
    [
        a[0] + b[0] * times,
        a[1] + b[1] * times,
        a[2] + b[2] * times,
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl Beam {
    /// Its four sides, from the lens to each edge of the picture: each a
    /// triangle, given as a quad whose last corner is its first.
    pub fn sides(&self) -> [[[f64; 3]; 4]; 4] {
        let c = self.corners;
        [0, 1, 2, 3].map(|i| [self.lens, c[i], c[(i + 1) % 4], self.lens])
    }

    /// The box from `min` to `max` holds a point of the beam: worth
    /// looking for a shadow.
    pub fn bounds(&self) -> ([f64; 3], [f64; 3]) {
        let mut min = self.lens;
        let mut max = self.lens;
        for p in self.corners {
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        (min, max)
    }

    /// The shadow of the box from `min` to `max` on the picture: the
    /// rectangle its corners make there, seen from the lens, cut to the
    /// picture. None when the box isn't wholly between the lens and the
    /// picture, or misses it.
    pub fn shadow(&self, min: [f64; 3], max: [f64; 3]) -> Option<[[f64; 3]; 4]> {
        let origin = self.corners[0];
        let right = sub(self.corners[3], origin);
        let down = sub(self.corners[1], origin);
        let normal = cross(right, down);
        // How far along a ray from the lens the picture is: 1 at `p`.
        let plane = dot(normal, sub(origin, self.lens));
        let (mut u0, mut v0, mut u1, mut v1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for i in 0..8 {
            let p = [
                if i & 1 == 0 { min[0] } else { max[0] },
                if i & 2 == 0 { min[1] } else { max[1] },
                if i & 4 == 0 { min[2] } else { max[2] },
            ];
            let ray = sub(p, self.lens);
            let along = dot(normal, ray);
            if along == 0.0 || plane / along <= 1.0 {
                return None;
            }
            let hit = add(self.lens, ray, plane / along);
            let from = sub(hit, origin);
            let u = dot(from, right) / dot(right, right);
            let v = dot(from, down) / dot(down, down);
            (u0, v0, u1, v1) = (u0.min(u), v0.min(v), u1.max(u), v1.max(v));
        }
        let (u0, v0, u1, v1) = (u0.max(0.0), v0.max(0.0), u1.min(1.0), v1.min(1.0));
        if u0 >= u1 || v0 >= v1 {
            return None;
        }
        // Just in front of the picture, towards the lens.
        let length = dot(normal, normal).sqrt();
        let lift = if plane > 0.0 { -LIFT } else { LIFT } / length;
        let at = |u: f64, v: f64| add(add(add(origin, right, u), down, v), normal, lift);
        Some([at(u0, v0), at(u0, v1), at(u1, v1), at(u1, v0)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lens at the origin and a 4 by 2 picture 8 blocks away along +z.
    fn beam() -> Beam {
        Beam {
            lens: [0.0, 0.0, 0.0],
            corners: [
                [-2.0, 1.0, 8.0],
                [-2.0, -1.0, 8.0],
                [2.0, -1.0, 8.0],
                [2.0, 1.0, 8.0],
            ],
        }
    }

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 0.01)
    }

    #[test]
    fn a_box_half_way_casts_a_shadow_twice_its_size() {
        let shadow = beam()
            .shadow([-0.25, -0.25, 3.9], [0.25, 0.25, 4.0])
            .unwrap();
        // Its far face, at 4, is half way: its shadow is twice as large,
        // and its near face's, larger still, sets the edges.
        let side = 0.25 * 8.0 / 3.9;
        assert!(near(shadow[0], [-side, side, 8.0]));
        assert!(near(shadow[2], [side, -side, 8.0]));
        // In front of the picture, on the lens's side.
        assert!(shadow.iter().all(|p| p[2] < 8.0 && p[2] > 7.99));
    }

    #[test]
    fn a_shadow_stays_on_the_picture() {
        let shadow = beam().shadow([1.0, -0.5, 5.0], [3.0, 0.5, 5.5]).unwrap();
        assert!(shadow.iter().all(|p| p[0] <= 2.0 + 1e-9));
        // Wholly beside the beam: none.
        assert_eq!(beam().shadow([5.0, 0.0, 4.0], [6.0, 1.0, 5.0]), None);
    }

    #[test]
    fn only_a_box_between_lens_and_picture_casts_one() {
        assert_eq!(beam().shadow([-0.3, -0.9, 9.0], [0.3, 0.9, 9.6]), None);
        assert_eq!(beam().shadow([-0.3, -0.9, -2.0], [0.3, 0.9, -1.0]), None);
        assert_eq!(beam().shadow([-0.3, -0.9, -0.5], [0.3, 0.9, 0.5]), None);
    }

    #[test]
    fn the_beam_has_four_sides_from_the_lens() {
        let sides = beam().sides();
        assert!(sides.iter().all(|s| s[0] == [0.0; 3] && s[3] == [0.0; 3]));
        assert_eq!(sides[3][1], beam().corners[3]);
        assert_eq!(sides[3][2], beam().corners[0]);
        assert_eq!(beam().bounds(), ([-2.0, -1.0, 0.0], [2.0, 1.0, 8.0]));
    }
}
