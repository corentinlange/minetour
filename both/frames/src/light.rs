//! A lit projector's light, drawn by each game: a faint beam from its lens
//! to its picture, and on the picture the shadows of those who stand in
//! the beam. Without a wall ahead, the beam fades out and shows nothing.
//!
//! A shadow is the shape of what casts it: each box of a person (their
//! parts, what they hold, [`crate::body`]) seen from the lens, its corners
//! on the picture's plane round a convex outline. The outlines are filled
//! together, row by row, so that where they overlap is no darker, and only
//! where the picture shows on its wall.

use crate::body::Solid;
use crate::projection::Rect;

/// The beam: warm white, faint.
pub const BEAM: u32 = 0x16FF_F4D8;
/// A shadow on the picture.
pub const SHADOW: u32 = 0xB000_0000;
/// How far a beam with no wall goes before it is gone, in blocks.
pub const FADE: f64 = 8.0;
/// How far in front of the picture a shadow is drawn, in blocks.
const LIFT: f64 = 0.004;
/// The rows a shadow is filled in, at most, over the picture's height.
const ROWS: f64 = 96.0;

/// A beam, in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct Beam {
    pub lens: [f64; 3],
    /// The picture: its centre, the way its right and its top go (one
    /// block long each), its width and height. Without a wall, where the
    /// beam is [`FADE`] blocks ahead.
    pub centre: [f64; 3],
    pub right: [f64; 3],
    pub up: [f64; 3],
    pub size: [f64; 2],
    /// Where the picture shows on its wall, in its frame; None without one.
    pub wall: Option<Vec<Rect>>,
}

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

/// The points round `points`' convex outline, in order.
fn outline(mut points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let turns_left = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]) > 0.0
    };
    // The lower side left to right, then the upper side back.
    let mut hull: Vec<[f64; 2]> = Vec::new();
    for pass in [points.clone(), points.into_iter().rev().collect()] {
        let start = hull.len();
        for p in pass {
            while hull.len() >= start + 2 {
                let n = hull.len();
                if turns_left(hull[n - 2], hull[n - 1], p) {
                    break;
                }
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

/// Where the line at height `y` crosses the outline `hull`: its left and
/// right ends.
fn across(hull: &[[f64; 2]], y: f64) -> Option<(f64, f64)> {
    let mut ends: Option<(f64, f64)> = None;
    for (i, a) in hull.iter().enumerate() {
        let b = hull[(i + 1) % hull.len()];
        if (a[1] - y) * (b[1] - y) > 0.0 || a[1] == b[1] {
            continue;
        }
        let x = a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
        ends = Some(ends.map_or((x, x), |(l, r)| (l.min(x), r.max(x))));
    }
    ends
}

/// The outlines `hulls` filled together on a picture `size` large: in rows,
/// each row's runs joined. Rectangles in the picture's frame.
pub fn fill(hulls: &[Vec<[f64; 2]>], size: [f64; 2]) -> Vec<Rect> {
    let [w, h] = size.map(|n| n / 2.0);
    let row = (size[1] / ROWS).max(1.0 / 32.0);
    let low = hulls
        .iter()
        .flatten()
        .map(|p| p[1])
        .fold(f64::MAX, f64::min);
    let high = hulls
        .iter()
        .flatten()
        .map(|p| p[1])
        .fold(f64::MIN, f64::max);
    let mut out = Vec::new();
    if low > high {
        return out;
    }
    let first = ((low.max(-h) + h) / row).floor() as i64;
    let last = ((high.min(h) + h) / row).ceil() as i64;
    for k in first..last {
        let bottom = -h + k as f64 * row;
        let top = (bottom + row).min(h);
        let y = (bottom + top) / 2.0;
        let mut runs: Vec<(f64, f64)> = hulls.iter().filter_map(|hull| across(hull, y)).collect();
        runs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for (l, r) in runs {
            match joined.last_mut() {
                Some(last) if l <= last.1 => last.1 = last.1.max(r),
                _ => joined.push((l, r)),
            }
        }
        for (l, r) in joined {
            let (l, r) = (l.max(-w), r.min(w));
            if l < r {
                out.push([l, bottom, r, top]);
            }
        }
    }
    out
}

/// The parts of `shadow` on `pieces`.
pub fn on_pieces(shadow: &[Rect], pieces: &[Rect]) -> Vec<Rect> {
    let mut out = Vec::new();
    for s in shadow {
        for p in pieces {
            let r = [
                s[0].max(p[0]),
                s[1].max(p[1]),
                s[2].min(p[2]),
                s[3].min(p[3]),
            ];
            if r[0] < r[2] && r[1] < r[3] {
                out.push(r);
            }
        }
    }
    out
}

impl Beam {
    /// The picture's corners in a quad's order: top left, bottom left,
    /// bottom right, top right.
    pub fn corners(&self) -> [[f64; 3]; 4] {
        let [w, h] = self.size.map(|n| n / 2.0);
        let at = |x: f64, y: f64| add(add(self.centre, self.right, x), self.up, y);
        [at(-w, h), at(-w, -h), at(w, -h), at(w, h)]
    }

    /// Its sides, from the lens to each edge of the picture, each with its
    /// colour: to a wall, four triangles (quads whose last corner is their
    /// first); without one, in three lengths, fainter each.
    pub fn sides(&self) -> Vec<([[f64; 3]; 4], u32)> {
        let c = self.corners();
        let lens = self.lens;
        let along = |p: [f64; 3], t: f64| add(lens, sub(p, lens), t);
        let alpha = BEAM >> 24;
        let rgb = BEAM & 0xFF_FFFF;
        let lengths = if self.wall.is_some() {
            vec![(0.0, 1.0, BEAM)]
        } else {
            vec![
                (0.0, 1.0 / 3.0, BEAM),
                (1.0 / 3.0, 2.0 / 3.0, (alpha * 2 / 3) << 24 | rgb),
                (2.0 / 3.0, 1.0, (alpha / 3) << 24 | rgb),
            ]
        };
        let mut out = Vec::new();
        for (near, far, colour) in lengths {
            for i in 0..4 {
                let (a, b) = (c[i], c[(i + 1) % 4]);
                let quad = [along(a, near), along(a, far), along(b, far), along(b, near)];
                out.push((quad, colour));
            }
        }
        out
    }

    /// The box from `min` to `max` holds the beam: worth looking for a
    /// shadow in.
    pub fn bounds(&self) -> ([f64; 3], [f64; 3]) {
        let mut min = self.lens;
        let mut max = self.lens;
        for p in self.corners() {
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        (min, max)
    }

    /// The way from the lens to the picture, and how far that is along it.
    fn ahead(&self) -> ([f64; 3], f64) {
        let mut normal = cross(self.right, self.up);
        let to = sub(self.centre, self.lens);
        if dot(normal, to) < 0.0 {
            normal = normal.map(|n| -n);
        }
        (normal, dot(normal, to))
    }

    /// Where `p` falls on the picture seen from the lens, in its frame;
    /// None when it isn't between the lens and the picture.
    fn on_picture(&self, p: [f64; 3]) -> Option<[f64; 2]> {
        let (normal, plane) = self.ahead();
        let ray = sub(p, self.lens);
        let along = dot(normal, ray);
        if along <= 0.0 || along >= plane {
            return None;
        }
        let from = sub(add(self.lens, ray, plane / along), self.centre);
        Some([dot(from, self.right), dot(from, self.up)])
    }

    /// The shadow of `solids` on the picture, where it shows on its wall:
    /// quads just in front of it. A box not wholly between the lens and
    /// the picture casts none.
    pub fn shadow(&self, solids: &[Solid]) -> Vec<[[f64; 3]; 4]> {
        let Some(pieces) = &self.wall else {
            return Vec::new();
        };
        let hulls: Vec<Vec<[f64; 2]>> = solids
            .iter()
            .filter_map(|s| {
                let points: Option<Vec<[f64; 2]>> = s.iter().map(|p| self.on_picture(*p)).collect();
                points.map(outline).filter(|h| h.len() >= 3)
            })
            .collect();
        let rects = on_pieces(&fill(&hulls, self.size), pieces);
        let (normal, _) = self.ahead();
        let at = |x: f64, y: f64| {
            let p = add(add(self.centre, self.right, x), self.up, y);
            add(p, normal, -LIFT)
        };
        rects
            .iter()
            .map(|r| {
                [
                    at(r[0], r[3]),
                    at(r[0], r[1]),
                    at(r[2], r[1]),
                    at(r[2], r[3]),
                ]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{self, Person};

    /// A lens at the origin and a 4 by 2 picture 8 blocks away along +z,
    /// on a plain wall; its right is -x, as seen from the lens.
    fn beam() -> Beam {
        Beam {
            lens: [0.0, 0.0, 0.0],
            centre: [0.0, 0.0, 8.0],
            right: [-1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            size: [4.0, 2.0],
            wall: Some(vec![[-2.0, -1.0, 2.0, 1.0]]),
        }
    }

    fn cube(min: [f64; 3], max: [f64; 3]) -> Solid {
        std::array::from_fn(|i| [0, 1, 2].map(|k| if i & (1 << k) == 0 { min[k] } else { max[k] }))
    }

    fn area(quads: &[[[f64; 3]; 4]]) -> f64 {
        quads
            .iter()
            .map(|q| (q[2][0] - q[1][0]).abs() * (q[0][1] - q[1][1]).abs())
            .sum()
    }

    #[test]
    fn a_box_half_way_casts_a_shadow_twice_its_size() {
        let shadow = beam().shadow(&[cube([-0.25, -0.25, 3.9], [0.25, 0.25, 4.0])]);
        // Its near face, at 3.9, sets the edges.
        let side = 0.5 * 8.0 / 3.9;
        let got = area(&shadow);
        assert!((got - side * side).abs() < 0.05, "{got}");
        // In front of the picture, on the lens's side.
        assert!(shadow.iter().flatten().all(|p| p[2] < 8.0 && p[2] > 7.99));
    }

    #[test]
    fn overlapping_boxes_are_no_darker() {
        let a = cube([-0.5, -0.5, 4.0], [0.25, 0.5, 4.1]);
        let b = cube([-0.25, -0.5, 4.0], [0.5, 0.5, 4.1]);
        let both = beam().shadow(&[a, b]);
        let one = beam().shadow(&[cube([-0.5, -0.5, 4.0], [0.5, 0.5, 4.1])]);
        assert!((area(&both) - area(&one)).abs() < 1e-6);
    }

    #[test]
    fn a_shadow_stays_on_the_picture_and_its_wall() {
        let b = beam();
        let shadow = b.shadow(&[cube([1.0, -0.5, 5.0], [3.0, 0.5, 5.5])]);
        assert!(!shadow.is_empty());
        assert!(shadow.iter().flatten().all(|p| p[0] <= 2.0 + 1e-9));
        // Wholly beside the beam: none.
        assert!(
            b.shadow(&[cube([5.0, 0.0, 4.0], [6.0, 1.0, 5.0])])
                .is_empty()
        );
        // The wall only takes the picture's left half, seen from the lens
        // (+x): the shadow on the other half isn't drawn.
        let half = Beam {
            wall: Some(vec![[-2.0, -1.0, 0.0, 1.0]]),
            ..beam()
        };
        let middle = cube([-0.5, -0.5, 4.0], [0.5, 0.5, 4.1]);
        let shadow = half.shadow(&[middle]);
        assert!((area(&shadow) - area(&b.shadow(&[middle])) / 2.0).abs() < 1e-6);
        assert!(shadow.iter().flatten().all(|p| p[0] >= -1e-9));
        // No wall: no picture, no shadow.
        let lost = Beam { wall: None, ..b };
        assert!(lost.shadow(&[middle]).is_empty());
    }

    #[test]
    fn only_a_box_between_lens_and_picture_casts_one() {
        let b = beam();
        assert!(
            b.shadow(&[cube([-0.3, -0.9, 9.0], [0.3, 0.9, 9.6])])
                .is_empty()
        );
        assert!(
            b.shadow(&[cube([-0.3, -0.9, -2.0], [0.3, 0.9, -1.0])])
                .is_empty()
        );
        assert!(
            b.shadow(&[cube([-0.3, -0.9, -0.5], [0.3, 0.9, 0.5])])
                .is_empty()
        );
    }

    #[test]
    fn a_person_s_shadow_has_their_shape() {
        // A projector at a person's chest height, facing south to a wall 10
        // blocks away; the person 4 blocks ahead of it, facing it.
        let b = Beam {
            lens: [0.5, 65.5, 1.0],
            centre: [0.5, 65.5, 11.0],
            right: [-1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            size: [8.0, 8.0],
            wall: Some(vec![[-4.0, -4.0, 4.0, 4.0]]),
        };
        let person = Person {
            feet: [0.5, 64.0, 5.0],
            yaw: 180.0,
            scale: body::PLAYER_SCALE,
            parts: body::rest([0.0, 0.0], false),
            held: vec![],
        };
        let shadow = b.shadow(&person.solids());
        let width_at = |s: &[[[f64; 3]; 4]], y: f64| -> f64 {
            s.iter()
                .filter(|q| q[1][1] <= y && y <= q[0][1])
                .map(|q| (q[2][0] - q[1][0]).abs())
                .sum()
        };
        // Two and a half times as large on the wall: as wide as the arms
        // across the shoulders, as the head above, as the legs below.
        let k = 2.5;
        let at = |height: f64| 65.5 + (height - 1.5) * k;
        let wide = |w: f64, height: f64| {
            let got = width_at(&shadow, at(height));
            assert!((got - w * 0.9375 * k).abs() < 0.15, "{got} at {height}");
        };
        wide(1.0, 1.31);
        wide(0.5, 1.66);
        wide(0.4875, 0.31);
        // A sousaphone's bell shows over the head, wider than it.
        let mut band = person.clone();
        band.held = vec![body::held("instruments:sousaphone", true)];
        let with = b.shadow(&band.solids());
        let top = |s: &[[[f64; 3]; 4]]| s.iter().map(|q| q[0][1]).fold(f64::MIN, f64::max);
        assert!(top(&with) > top(&shadow) + 0.5 * k);
        assert!(width_at(&with, at(2.3)) > 0.7 * k);
    }

    #[test]
    fn a_beam_to_a_wall_or_lost() {
        let sides = beam().sides();
        assert_eq!(sides.len(), 4);
        assert!(
            sides
                .iter()
                .all(|(s, c)| s[0] == [0.0; 3] && s[3] == [0.0; 3] && *c == BEAM)
        );
        assert_eq!(beam().bounds(), ([-2.0, -1.0, 0.0], [2.0, 1.0, 8.0]));
        let lost = Beam {
            wall: None,
            ..beam()
        }
        .sides();
        assert_eq!(lost.len(), 12);
        // Fainter as it goes.
        let alpha = |c: u32| c >> 24;
        assert!(alpha(lost[0].1) > alpha(lost[4].1) && alpha(lost[4].1) > alpha(lost[8].1));
        assert!(alpha(lost[8].1) > 0);
    }

    #[test]
    fn outlines_and_rows() {
        let square = vec![[0.0, 0.0], [1.0, 1.0], [0.5, 0.5], [1.0, 0.0], [0.0, 1.0]];
        assert_eq!(outline(square).len(), 4, "the middle point is inside");
        let tri = outline(vec![[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]]);
        let (l, r) = across(&tri, 1.0).unwrap();
        assert!(l.abs() < 1e-9 && (r - 1.0).abs() < 1e-9);
        assert_eq!(across(&tri, 3.0), None);
    }
}
