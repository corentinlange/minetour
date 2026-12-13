//! A lit projector's light, drawn by each game: a faint beam from its lens
//! to its picture, and on the picture the shadows of those who stand in
//! the beam. Without a wall ahead, the beam fades out and shows nothing.
//!
//! A shadow is the shape of what casts it: each box of a person (their
//! parts, what they hold, [`crate::body`]) seen from the lens, its corners
//! on the picture's plane round a convex outline. The outlines are filled
//! together, row by row, so that where they overlap is no darker, and only
//! where the picture shows on its wall; a few rings round them, lighter
//! outwards, soften the edge.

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
/// The rings of a shadow's soft edge, each a row wide and lighter.
const SOFT: usize = 2;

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

/// `hulls` grown by `by` all round, still convex.
fn grown(hulls: &[Vec<[f64; 2]>], by: f64) -> Vec<Vec<[f64; 2]>> {
    if by <= 0.0 {
        return hulls.to_vec();
    }
    let d = by * std::f64::consts::FRAC_1_SQRT_2;
    let around = [
        [by, 0.0],
        [-by, 0.0],
        [0.0, by],
        [0.0, -by],
        [d, d],
        [d, -d],
        [-d, d],
        [-d, -d],
    ];
    hulls
        .iter()
        .map(|hull| {
            let points = hull
                .iter()
                .flat_map(|p| around.map(|a| [p[0] + a[0], p[1] + a[1]]))
                .collect();
            outline(points)
        })
        .collect()
}

/// A row's height on a picture `size` large.
fn row_height(size: [f64; 2]) -> f64 {
    (size[1] / ROWS).max(1.0 / 32.0)
}

/// The outlines `hulls` filled together on a picture `size` large: in rows
/// counted from its bottom, each with its runs, joined, left to right.
fn rows(hulls: &[Vec<[f64; 2]>], size: [f64; 2]) -> Vec<(i64, Vec<(f64, f64)>)> {
    let [w, h] = size.map(|n| n / 2.0);
    let row = row_height(size);
    let ys = hulls.iter().flatten().map(|p| p[1]);
    let low = ys.clone().fold(f64::MAX, f64::min);
    let high = ys.fold(f64::MIN, f64::max);
    let mut out = Vec::new();
    if low > high {
        return out;
    }
    let first = ((low.max(-h) + h) / row).floor() as i64;
    let last = ((high.min(h) + h) / row).ceil() as i64;
    for k in first..last {
        let bottom = -h + k as f64 * row;
        let y = (bottom + (bottom + row).min(h)) / 2.0;
        let mut runs: Vec<(f64, f64)> = hulls.iter().filter_map(|hull| across(hull, y)).collect();
        runs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for (l, r) in runs {
            let (l, r) = (l.max(-w), r.min(w));
            if l >= r {
                continue;
            }
            match joined.last_mut() {
                Some(last) if l <= last.1 => last.1 = last.1.max(r),
                _ => joined.push((l, r)),
            }
        }
        if !joined.is_empty() {
            out.push((k, joined));
        }
    }
    out
}

/// What of the runs `a` the runs `b` leave out; both left to right, apart.
fn minus(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for &(mut l, r) in a {
        for &(bl, br) in b {
            if br <= l || bl >= r {
                continue;
            }
            if bl > l {
                out.push((l, bl));
            }
            l = l.max(br);
        }
        if l < r {
            out.push((l, r));
        }
    }
    out
}

/// Rows of runs as rectangles in the picture's frame.
fn rects(rows: &[(i64, Vec<(f64, f64)>)], size: [f64; 2]) -> Vec<Rect> {
    let h = size[1] / 2.0;
    let row = row_height(size);
    let mut out = Vec::new();
    for (k, runs) in rows {
        let bottom = -h + *k as f64 * row;
        let top = (bottom + row).min(h);
        out.extend(runs.iter().map(|&(l, r)| [l, bottom, r, top]));
    }
    out
}

/// The shadow of the outlines `hulls`, filled together so that where they
/// overlap is no darker: its core, then each ring of its soft edge out
/// from it, each a row wide; rectangles in the picture's frame.
pub fn soft(hulls: &[Vec<[f64; 2]>], size: [f64; 2]) -> Vec<Vec<Rect>> {
    let row = row_height(size);
    let mut inner: Vec<(i64, Vec<(f64, f64)>)> = Vec::new();
    let mut out = Vec::new();
    for ring in 0..=SOFT {
        let outer = rows(&grown(hulls, ring as f64 * row), size);
        let band: Vec<(i64, Vec<(f64, f64)>)> = outer
            .iter()
            .map(|(k, runs)| {
                let under = inner
                    .iter()
                    .find(|(i, _)| i == k)
                    .map_or(&[][..], |(_, r)| r);
                (*k, minus(runs, under))
            })
            .collect();
        out.push(rects(&band, size));
        inner = outer;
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
    /// quads just in front of it, each with its colour, its edge softer.
    /// A box not wholly between the lens and the picture casts none.
    pub fn shadow(&self, solids: &[Solid]) -> Vec<([[f64; 3]; 4], u32)> {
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
        if hulls.is_empty() {
            return Vec::new();
        }
        let (normal, _) = self.ahead();
        let at = |x: f64, y: f64| {
            let p = add(add(self.centre, self.right, x), self.up, y);
            add(p, normal, -LIFT)
        };
        let alpha = SHADOW >> 24;
        let mut out = Vec::new();
        for (ring, rects) in soft(&hulls, self.size).into_iter().enumerate() {
            let left = (SOFT + 1 - ring) as u32;
            let colour = (alpha * left / (SOFT as u32 + 1)) << 24 | SHADOW & 0xFF_FFFF;
            for r in on_pieces(&rects, pieces) {
                let quad = [
                    at(r[0], r[3]),
                    at(r[0], r[1]),
                    at(r[2], r[1]),
                    at(r[2], r[3]),
                ];
                out.push((quad, colour));
            }
        }
        out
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

    /// The darkest part of the shadow of `solids`, without its soft edge.
    fn core(b: &Beam, solids: &[Solid]) -> Vec<[[f64; 3]; 4]> {
        b.shadow(solids)
            .into_iter()
            .filter(|(_, c)| *c == SHADOW)
            .map(|(q, _)| q)
            .collect()
    }

    fn area(quads: &[[[f64; 3]; 4]]) -> f64 {
        quads
            .iter()
            .map(|q| (q[2][0] - q[1][0]).abs() * (q[0][1] - q[1][1]).abs())
            .sum()
    }

    #[test]
    fn a_box_half_way_casts_a_shadow_twice_its_size() {
        let shadow = core(&beam(), &[cube([-0.25, -0.25, 3.9], [0.25, 0.25, 4.0])]);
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
        let both = core(&beam(), &[a, b]);
        let one = core(&beam(), &[cube([-0.5, -0.5, 4.0], [0.5, 0.5, 4.1])]);
        assert!((area(&both) - area(&one)).abs() < 1e-6);
    }

    #[test]
    fn a_shadow_stays_on_the_picture_and_its_wall() {
        let b = beam();
        let shadow = core(&b, &[cube([1.0, -0.5, 5.0], [3.0, 0.5, 5.5])]);
        assert!(!shadow.is_empty());
        assert!(shadow.iter().flatten().all(|p| p[0] <= 2.0 + 1e-9));
        // Wholly beside the beam: none.
        assert!(core(&b, &[cube([5.0, 0.0, 4.0], [6.0, 1.0, 5.0])]).is_empty());
        // The wall only takes the picture's left half, seen from the lens
        // (+x): the shadow on the other half isn't drawn.
        let half = Beam {
            wall: Some(vec![[-2.0, -1.0, 0.0, 1.0]]),
            ..beam()
        };
        let middle = cube([-0.5, -0.5, 4.0], [0.5, 0.5, 4.1]);
        let shadow = core(&half, &[middle]);
        assert!((area(&shadow) - area(&core(&b, &[middle])) / 2.0).abs() < 1e-6);
        assert!(shadow.iter().flatten().all(|p| p[0] >= -1e-9));
        // No wall: no picture, no shadow.
        let lost = Beam { wall: None, ..b };
        assert!(core(&lost, &[middle]).is_empty());
    }

    #[test]
    fn only_a_box_between_lens_and_picture_casts_one() {
        let b = beam();
        assert!(core(&b, &[cube([-0.3, -0.9, 9.0], [0.3, 0.9, 9.6])]).is_empty());
        assert!(core(&b, &[cube([-0.3, -0.9, -2.0], [0.3, 0.9, -1.0])]).is_empty());
        assert!(core(&b, &[cube([-0.3, -0.9, -0.5], [0.3, 0.9, 0.5])]).is_empty());
    }

    /// A projector at a person's chest height, facing south to a wall 10
    /// blocks away; its picture's right is west, as seen from the lens.
    fn south() -> Beam {
        Beam {
            lens: [0.5, 65.5, 1.0],
            centre: [0.5, 65.5, 11.0],
            right: [-1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            size: [8.0, 8.0],
            wall: Some(vec![[-4.0, -4.0, 4.0, 4.0]]),
        }
    }

    /// Someone standing `z` blocks south of the lens, facing `yaw`.
    fn someone(z: f64, yaw: f32) -> Person {
        Person {
            feet: [0.5, 64.0, 1.0 + z],
            yaw,
            scale: body::PLAYER_SCALE,
            parts: body::rest([0.0, 0.0], false),
            skin: body::Skin {
                outer: [false; 6],
                ..body::Skin::default()
            },
            held: vec![],
            placed: None,
        }
    }

    /// How wide a shadow is across the line at height `y`.
    fn width_at(s: &[[[f64; 3]; 4]], y: f64) -> f64 {
        s.iter()
            .filter(|q| q[1][1] <= y && y <= q[0][1])
            .map(|q| (q[2][0] - q[1][0]).abs())
            .sum()
    }

    /// Where on the wall the line at height `y` crosses a shadow: its
    /// westmost and eastmost x.
    fn ends_at(s: &[[[f64; 3]; 4]], y: f64) -> (f64, f64) {
        s.iter()
            .filter(|q| q[1][1] <= y && y <= q[0][1])
            .flat_map(|q| [q[1][0], q[2][0]])
            .fold((f64::MAX, f64::MIN), |(l, r), x| (l.min(x), r.max(x)))
    }

    /// The height on the wall of a point `height` above the feet of
    /// someone 4 blocks from the lens: two and a half times as far.
    fn on_wall(height: f64) -> f64 {
        65.5 + (height - 1.5) * 2.5
    }

    #[test]
    fn a_person_s_shadow_has_their_shape() {
        let shadow = core(&south(), &someone(4.0, 180.0).solids());
        // Two and a half times as large on the wall: as wide as the arms
        // across the shoulders, as the head above, as the legs below.
        let wide = |w: f64, height: f64| {
            let got = width_at(&shadow, on_wall(height));
            assert!((got - w * 0.9375 * 2.5).abs() < 0.15, "{got} at {height}");
        };
        wide(1.0, 1.31);
        wide(0.5, 1.66);
        wide(0.4875, 0.31);
    }

    #[test]
    fn a_raised_left_arm_is_on_their_left_not_mirrored() {
        // Their back to the projector, facing the wall (south): their left
        // is east, +x, and so is their left arm's shadow, on the left of
        // the picture as the lens and they both see it.
        let mut person = someone(4.0, 0.0);
        person.parts[body::LEFT_ARM].turn[0] = -std::f32::consts::PI;
        let shadow = core(&south(), &person.solids());
        // Beside the head, the arm only reaches out on one side.
        let (west, east) = ends_at(&shadow, on_wall(1.72));
        assert!(east - 0.5 > 0.5 - west + 0.3, "{west} {east}");
        let b = south();
        let seen = b.on_picture([east - 0.1, on_wall(1.72), 10.99]).unwrap();
        assert!(seen[0] < 0.0, "on the picture's left: {seen:?}");
        // Facing the projector, their left is west.
        person.yaw = 180.0;
        let shadow = core(&south(), &person.solids());
        let (west, east) = ends_at(&shadow, on_wall(1.72));
        assert!(0.5 - west > east - 0.5 + 0.3, "{west} {east}");
    }

    #[test]
    fn a_person_in_profile_casts_a_profile() {
        let front = core(&south(), &someone(4.0, 0.0).solids());
        let side = core(&south(), &someone(4.0, 90.0).solids());
        // Across the shoulders: arms and body side by side, 16 texels,
        // against an arm's depth, 4 texels, from the side.
        let shoulders = on_wall(1.31);
        assert!((width_at(&front, shoulders) - 2.34).abs() < 0.15);
        assert!(
            width_at(&side, shoulders) < 0.9,
            "{}",
            width_at(&side, shoulders)
        );
        // The head is as wide either way.
        let head = on_wall(1.66);
        assert!((width_at(&front, head) - width_at(&side, head)).abs() < 0.1);
    }

    /// Someone's parts placed as the animations mod places them
    /// (`animations::DrawnPart::to_world`), standing `z` blocks south of the
    /// lens, facing `yaw`.
    fn animated(z: f64, yaw: f32) -> Person {
        let (sin, cos) = f64::from(180.0 - yaw).to_radians().sin_cos();
        let s = 0.9375 / 16.0;
        let at = [0.5, 64.0, 1.0 + z];
        let pivots = [
            [0.0; 3],
            [0.0; 3],
            [-5.0, 2.0, 0.0],
            [5.0, 2.0, 0.0],
            [-1.9, 12.0, 0.0],
            [1.9, 12.0, 0.0],
        ];
        let boxes = [
            ([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0]),
            ([-4.0, 0.0, -2.0], [8.0, 12.0, 4.0]),
            ([-3.0, -2.0, -2.0], [4.0, 12.0, 4.0]),
            ([-1.0, -2.0, -2.0], [4.0, 12.0, 4.0]),
            ([-2.0, 0.0, -2.0], [4.0, 12.0, 4.0]),
            ([-2.0, 0.0, -2.0], [4.0, 12.0, 4.0]),
        ];
        let placed = std::array::from_fn(|i| {
            let p = pivots[i].map(f64::from);
            body::Placed {
                from: boxes[i].0,
                size: boxes[i].1,
                to_world: [
                    [
                        -cos * s,
                        0.0,
                        sin * s,
                        at[0] - cos * s * p[0] + sin * s * p[2],
                    ],
                    [0.0, -s, 0.0, at[1] + 0.9375 * 1.501 - s * p[1]],
                    [
                        sin * s,
                        0.0,
                        cos * s,
                        at[2] + sin * s * p[0] + cos * s * p[2],
                    ],
                ],
                ..body::Placed::default()
            }
        });
        Person {
            placed: Some(placed),
            ..someone(z, yaw)
        }
    }

    #[test]
    fn facing_or_turned_away_a_shadow_is_wide_side_on_narrow() {
        // Across the shoulders, arms and body side by side are 16 texels;
        // side on, an arm's depth, 4.
        let shoulders = on_wall(1.31);
        let full = 16.0 / 16.0 * 0.9375 * 2.5;
        for person in [someone, animated] {
            for yaw in [0.0, 180.0, -180.0, 360.0] {
                let wide = width_at(&core(&south(), &person(4.0, yaw).solids()), shoulders);
                assert!((wide - full).abs() < 0.15, "{wide} facing {yaw}");
            }
            for yaw in [90.0, -90.0, 270.0] {
                let narrow = width_at(&core(&south(), &person(4.0, yaw).solids()), shoulders);
                assert!(narrow < full / 2.5, "{narrow} facing {yaw}");
            }
            // Half turned, in between.
            let half = width_at(&core(&south(), &person(4.0, 45.0).solids()), shoulders);
            assert!(half > full / 2.5 && half < full + 0.3, "{half}");
        }
    }

    #[test]
    fn nearer_the_lens_a_shadow_is_larger() {
        let height = |s: &[[[f64; 3]; 4]]| {
            let top = s.iter().map(|q| q[0][1]).fold(f64::MIN, f64::max);
            let bottom = s.iter().map(|q| q[1][1]).fold(f64::MAX, f64::min);
            top - bottom
        };
        let b = Beam {
            size: [16.0, 16.0],
            wall: Some(vec![[-8.0, -8.0, 8.0, 8.0]]),
            ..south()
        };
        let far = core(&b, &someone(6.0, 0.0).solids());
        let near = core(&b, &someone(3.0, 0.0).solids());
        // Their height, 1.876 blocks, times 10/6 then 10/3, to the nearest
        // face of each box: a little more.
        let (h_far, h_near) = (height(&far), height(&near));
        assert!(
            h_far > 1.876 * 10.0 / 6.0 && h_far < 1.876 * 10.0 / 5.8,
            "{h_far}"
        );
        assert!(
            h_near > 1.876 * 10.0 / 3.0 && h_near < 1.876 * 10.0 / 2.8,
            "{h_near}"
        );
    }

    #[test]
    fn an_instrument_worn_shows_over_the_head() {
        let plain = core(&south(), &someone(4.0, 180.0).solids());
        let mut band = someone(4.0, 180.0);
        let bell = r#"{"elements": [{"from": [2, 18, 8], "to": [14, 30, 16]}]}"#;
        band.held = vec![body::Held::Worn(std::sync::Arc::new(body::model_boxes(
            bell,
        )))];
        let with = core(&south(), &band.solids());
        let top = |s: &[[[f64; 3]; 4]]| s.iter().map(|q| q[0][1]).fold(f64::MIN, f64::max);
        assert!(top(&with) > top(&plain) + 0.5 * 2.5);
        assert!(width_at(&with, on_wall(2.2)) > 0.6 * 2.5);
    }

    #[test]
    fn a_shadow_s_edge_is_soft() {
        let b = beam();
        let solids = [cube([-0.25, -0.25, 4.0], [0.25, 0.25, 4.1])];
        let all = b.shadow(&solids);
        let alphas: Vec<u32> = all.iter().map(|(_, c)| c >> 24).collect();
        let darkest = SHADOW >> 24;
        assert!(alphas.contains(&darkest));
        assert!(alphas.iter().any(|a| *a < darkest && *a > darkest / 2));
        assert!(alphas.iter().any(|a| *a < darkest / 2 && *a > 0));
        // The rings go round the core, not over it.
        let inner = core(&b, &solids);
        let total: f64 = all
            .iter()
            .map(|(q, _)| (q[2][0] - q[1][0]).abs() * (q[0][1] - q[1][1]).abs())
            .sum();
        let side = 0.5 * 8.0 / 4.0;
        let ring = 1.0 / 32.0;
        assert!((area(&inner) - side * side).abs() < 0.1);
        let expected = (side + 4.0 * ring).powi(2);
        assert!((total - expected).abs() < 0.1, "{total} {expected}");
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
        let runs = [(0.0, 4.0), (5.0, 6.0)];
        assert_eq!(
            minus(&runs, &[(1.0, 2.0), (3.5, 5.5)]),
            vec![(0.0, 1.0), (2.0, 3.5), (5.5, 6.0)]
        );
        assert_eq!(minus(&runs, &[]), runs.to_vec());
    }
}
