//! Where a projector's picture lands, as each game finds it: on the first
//! block its beam meets ahead, within [`MAX_DISTANCE`] blocks, as large as
//! that distance and its zoom make it, and only on the blocks there: where
//! the wall stops, the picture stops. With no block ahead, there is no
//! picture, only a beam that fades out.
//!
//! The middle of the beam goes straight ahead from the lens, moved as the
//! picture is (its shift, by half blocks). The picture lies on the plane
//! of the first block that line meets, and shows on each block flush with
//! that plane.
//!
//! [`MAX_DISTANCE`]: crate::display::MAX_DISTANCE

/// A box in the world, in blocks: its lowest x, y and z, then its highest.
pub type Aabb = [f64; 6];

/// A rectangle on a picture, in blocks from its centre: its left, bottom,
/// right and top.
pub type Rect = [f64; 4];

/// The only axis `v` (one of the six directions) goes along, and which way.
fn axis(v: [i32; 3]) -> (usize, f64) {
    let i = v.iter().position(|&a| a != 0).unwrap_or(0);
    (i, f64::from(v[i].signum()))
}

/// The thin box along the line from `from`, `range` blocks `ahead`: what to
/// ask the level for the blocks the line meets.
pub fn line_box(from: [f64; 3], ahead: [i32; 3], range: f64) -> Aabb {
    let (i, sign) = axis(ahead);
    let mut b = [0.0; 6];
    for k in 0..3 {
        b[k] = from[k] - 0.01;
        b[k + 3] = from[k] + 0.01;
    }
    let end = from[i] + sign * range;
    b[i] = from[i].min(end);
    b[i + 3] = from[i].max(end);
    b
}

/// How far ahead of `from`, going `ahead`, the first of `boxes` the line
/// goes through is: the distance to its near face. A box the line starts
/// in, or behind `from`, doesn't count. None for none within `range`.
pub fn first_wall(boxes: &[Aabb], from: [f64; 3], ahead: [i32; 3], range: f64) -> Option<f64> {
    let (i, sign) = axis(ahead);
    let across = |b: &Aabb| (0..3).all(|k| k == i || (b[k] <= from[k] && from[k] <= b[k + 3]));
    boxes
        .iter()
        .filter(|b| across(b))
        .map(|b| {
            if sign > 0.0 {
                b[i] - from[i]
            } else {
                from[i] - b[i + 3]
            }
        })
        .filter(|d| (-1e-6..=range).contains(d))
        .map(|d| d.max(0.0))
        .min_by(f64::total_cmp)
}

/// The thin box just behind a picture `size` large, centred on `centre` on
/// its wall, whose right and up are `right` and `up` and which the beam
/// meets going `ahead`: the blocks there take the picture.
pub fn wall_box(
    centre: [f64; 3],
    right: [i32; 3],
    up: [i32; 3],
    ahead: [i32; 3],
    size: [f64; 2],
) -> Aabb {
    let [x, y, z] = centre;
    let mut b = [x, y, z, x, y, z];
    for (v, half) in [(right, size[0] / 2.0), (up, size[1] / 2.0)] {
        let (k, _) = axis(v);
        b[k] -= half;
        b[k + 3] += half;
    }
    let (k, sign) = axis(ahead);
    let (near, far) = (centre[k] + sign * 0.001, centre[k] + sign * 0.03);
    b[k] = near.min(far);
    b[k + 3] = near.max(far);
    b
}

/// The rectangle box `b` covers of a picture centred on `centre`, whose
/// right and up are `right` and `up`, in the picture's frame.
pub fn face(b: &Aabb, centre: [f64; 3], right: [i32; 3], up: [i32; 3]) -> Rect {
    let along = |v: [i32; 3]| {
        let (k, sign) = axis(v);
        let (lo, hi) = ((b[k] - centre[k]) * sign, (b[k + 3] - centre[k]) * sign);
        (lo.min(hi), lo.max(hi))
    };
    let (r0, r1) = along(right);
    let (u0, u1) = along(up);
    [r0, u0, r1, u1]
}

/// Close enough to be the same edge.
const EDGE: f64 = 1e-4;

/// The parts of a picture `size` large that `faces` cover: each cut to the
/// picture, those that line up side by side, then one above the other,
/// joined. The faces of a plain wall make a single rectangle.
pub fn pieces(faces: &[Rect], size: [f64; 2]) -> Vec<Rect> {
    let [w, h] = size.map(|n| n / 2.0);
    let mut cut: Vec<Rect> = faces
        .iter()
        .map(|f| [f[0].max(-w), f[1].max(-h), f[2].min(w), f[3].min(h)])
        .filter(|f| f[2] - f[0] > EDGE && f[3] - f[1] > EDGE)
        .collect();
    // Side by side: the same bottom and top, touching.
    cut.sort_by(|a, b| (a[1], a[3], a[0]).partial_cmp(&(b[1], b[3], b[0])).unwrap());
    let mut rows: Vec<Rect> = Vec::new();
    for f in cut {
        match rows.last_mut() {
            Some(last)
                if (last[1] - f[1]).abs() < EDGE
                    && (last[3] - f[3]).abs() < EDGE
                    && f[0] <= last[2] + EDGE =>
            {
                last[2] = last[2].max(f[2]);
            }
            _ => rows.push(f),
        }
    }
    // One above the other: the same left and right, touching.
    rows.sort_by(|a, b| (a[0], a[2], a[1]).partial_cmp(&(b[0], b[2], b[1])).unwrap());
    let mut joined: Vec<Rect> = Vec::new();
    for f in rows {
        match joined.last_mut() {
            Some(last)
                if (last[0] - f[0]).abs() < EDGE
                    && (last[2] - f[2]).abs() < EDGE
                    && f[1] <= last[3] + EDGE =>
            {
                last[3] = last[3].max(f[3]);
            }
            _ => joined.push(f),
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOUTH: [i32; 3] = [0, 0, 1];
    const NORTH: [i32; 3] = [0, 0, -1];
    /// Seen from a projector facing south, right is west.
    const WEST: [i32; 3] = [-1, 0, 0];
    const UP: [i32; 3] = [0, 1, 0];

    fn block(x: i32, y: i32, z: i32) -> Aabb {
        let [x, y, z] = [x, y, z].map(f64::from);
        [x, y, z, x + 1.0, y + 1.0, z + 1.0]
    }

    #[test]
    fn the_beam_stops_on_the_first_block_ahead() {
        let lens = [0.5, 0.5, 1.0];
        let wall = [block(0, 0, 7), block(0, 0, 5), block(3, 0, 2)];
        assert_eq!(first_wall(&wall, lens, SOUTH, 48.0), Some(4.0));
        // A slab: its face half way in.
        let slab = [[0.0, 0.0, 5.5, 1.0, 0.5, 6.0]];
        assert_eq!(first_wall(&slab, lens, SOUTH, 48.0), Some(4.5));
        // Out of reach, beside the line, or behind the lens: nothing.
        assert_eq!(first_wall(&wall, lens, SOUTH, 3.0), None);
        assert_eq!(first_wall(&[block(1, 0, 5)], lens, SOUTH, 48.0), None);
        assert_eq!(first_wall(&[block(0, 0, -4)], lens, SOUTH, 48.0), None);
        // A block right against the lens: a tiny picture, on it.
        assert_eq!(first_wall(&[block(0, 0, 1)], lens, SOUTH, 48.0), Some(0.0));
        // Facing north, from the north face of the projector.
        let north = [0.5, 0.5, 0.0];
        assert_eq!(
            first_wall(&[block(0, 0, -9)], north, NORTH, 48.0),
            Some(8.0)
        );
    }

    #[test]
    fn the_line_moved_up_meets_the_wall_over_a_bench() {
        // A bench 4 blocks ahead, the wall at 9: the picture moved up a
        // block and a half goes over the bench.
        let boxes = [
            block(0, 0, 5),
            block(0, 0, 10),
            block(0, 1, 10),
            block(0, 2, 10),
        ];
        assert_eq!(first_wall(&boxes, [0.5, 0.5, 1.0], SOUTH, 48.0), Some(4.0));
        assert_eq!(first_wall(&boxes, [0.5, 2.0, 1.0], SOUTH, 48.0), Some(9.0));
    }

    #[test]
    fn what_to_ask_the_level() {
        let b = line_box([0.5, 0.5, 0.0], NORTH, 48.0);
        assert_eq!([b[2], b[5]], [-48.0, 0.0]);
        assert!(b[3] - b[0] < 0.05);
        // Behind a picture 4 by 2 on a wall at z = 9, facing north.
        let b = wall_box([0.5, 1.0, 9.0], WEST, UP, SOUTH, [4.0, 2.0]);
        assert_eq!([b[0], b[3], b[1], b[4]], [-1.5, 2.5, 0.0, 2.0]);
        assert!(b[2] > 9.0 && b[5] < 9.05);
    }

    #[test]
    fn a_block_s_face_on_the_picture() {
        // The picture's right is west: a block east of its centre is left.
        let f = face(&block(2, 0, 9), [0.5, 1.0, 9.0], WEST, UP);
        assert_eq!(f, [-2.5, -1.0, -1.5, 0.0]);
    }

    #[test]
    fn a_plain_wall_takes_the_picture_whole() {
        let centre = [0.5, 1.0, 9.0];
        let wall: Vec<Rect> = (-3..4)
            .flat_map(|x| (-1..3).map(move |y| block(x, y, 9)))
            .map(|b| face(&b, centre, WEST, UP))
            .collect();
        assert_eq!(pieces(&wall, [4.0, 2.25]), vec![[-2.0, -1.125, 2.0, 1.125]]);
    }

    #[test]
    fn the_picture_stops_where_the_wall_does() {
        let centre = [0.5, 1.0, 9.0];
        // A wall two blocks wide, east of the picture's middle (its left,
        // seen from the lens), with a hole a block large.
        let mut blocks = vec![];
        for x in [1, 2] {
            for y in -1..3 {
                if (x, y) != (1, 0) {
                    blocks.push(block(x, y, 9));
                }
            }
        }
        let faces: Vec<Rect> = blocks.iter().map(|b| face(b, centre, WEST, UP)).collect();
        let got = pieces(&faces, [4.0, 2.25]);
        let area: f64 = got.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum();
        assert!((area - (1.5 * 2.25 - 1.0)).abs() < 1e-9, "{got:?}");
        let covers = |x: f64, y: f64| {
            got.iter()
                .any(|r| r[0] <= x && x <= r[2] && r[1] <= y && y <= r[3])
        };
        assert!(covers(-1.0, 0.5));
        assert!(covers(-1.75, -0.5));
        assert!(!covers(-1.0, -0.5), "the hole");
        assert!(!covers(0.0, 0.5), "past the wall");
        assert!(got.len() <= 4, "joined: {got:?}");
    }
}
