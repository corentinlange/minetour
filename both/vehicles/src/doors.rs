//! How the doors open, the same for the renderer and for a look: turned
//! about their hinge, slid back along the side or lifted, and where their
//! panel then is.
use crate::physics::Aabb;
use crate::shapes::{DoorShape, Opening};

/// How a door `open` (0 shut, 1 open) is moved from where it is shut, about
/// its hinge: moved by `offset` (blocks), then turned by `degrees` about
/// `axis` (counterclockwise seen from the axis' end, as the renderer turns).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    pub offset: [f32; 3],
    pub axis: [f32; 3],
    pub degrees: f32,
}

pub fn moved(opening: Opening, open: f32) -> Moved {
    let (offset, axis, degrees) = match opening {
        // The back edge out to its side, about the front edge.
        Opening::Swing(side) => ([0.0; 3], [0.0, 1.0, 0.0], -side * 65.0 * open),
        // Out a little, then back along the side.
        Opening::Slide(side) => {
            let out = (open * 4.0).min(1.0) * 1.5 / 16.0;
            let back = ((open - 0.25) / 0.75).max(0.0) * 15.0 / 16.0;
            ([side * out, 0.0, -back], [0.0, 1.0, 0.0], 0.0)
        }
        // Up about the top edge.
        Opening::Lift => ([0.0; 3], [1.0, 0.0, 0.0], 80.0 * open),
    };
    Moved {
        offset,
        axis,
        degrees,
    }
}

/// The hinge, in blocks in the vehicle's frame.
fn hinge(door: &DoorShape) -> [f64; 3] {
    door.hinge.map(|c| f64::from(c) / 16.0)
}

/// `p` turned by `degrees` about `axis` (x or y).
fn turn(p: [f64; 3], axis: [f32; 3], degrees: f32) -> [f64; 3] {
    let (s, c) = f64::from(degrees).to_radians().sin_cos();
    if axis[0] != 0.0 {
        [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
    } else {
        [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]
    }
}

/// Where a point of the shut door (vehicle frame) is once it is `open`.
pub fn to_open(door: &DoorShape, open: f32, p: [f64; 3]) -> [f64; 3] {
    let m = moved(door.opening, open);
    let h = hinge(door);
    let r = turn([p[0] - h[0], p[1] - h[1], p[2] - h[2]], m.axis, m.degrees);
    std::array::from_fn(|i| h[i] + f64::from(m.offset[i]) + r[i])
}

/// Where a point of the door `open` was when it was shut: `to_open` undone.
pub fn to_shut(door: &DoorShape, open: f32, p: [f64; 3]) -> [f64; 3] {
    let m = moved(door.opening, open);
    let h = hinge(door);
    let d: [f64; 3] = std::array::from_fn(|i| p[i] - h[i] - f64::from(m.offset[i]));
    let r = turn(d, m.axis, -m.degrees);
    std::array::from_fn(|i| h[i] + r[i])
}

/// A direction turned back as `to_shut` turns points.
pub fn dir_to_shut(door: &DoorShape, open: f32, dir: [f64; 3]) -> [f64; 3] {
    let m = moved(door.opening, open);
    turn(dir, m.axis, -m.degrees)
}

/// The panel as drawn, shut, in the vehicle's frame, a little thicker all
/// round to be easy to click.
pub fn panel(door: &DoorShape) -> Aabb {
    let h = hinge(door);
    let mut out = [f64::MAX, f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN];
    for c in door.parts {
        // The model's frame: y down, z backwards.
        let lo = [
            c.origin[0],
            -(c.origin[1] + c.size[1]),
            -(c.origin[2] + c.size[2]),
        ];
        let hi = [c.origin[0] + c.size[0], -c.origin[1], -c.origin[2]];
        for i in 0..3 {
            out[i] = out[i].min(h[i] + f64::from(lo[i]) / 16.0 - 0.05);
            out[i + 3] = out[i + 3].max(h[i] + f64::from(hi[i]) / 16.0 + 0.05);
        }
    }
    out
}

/// The eight corners of `area`, in the order `client.rs` draws them.
pub fn corners(area: &Aabb) -> [[f64; 3]; 8] {
    std::array::from_fn(|i| {
        [
            if i & 1 == 0 { area[0] } else { area[3] },
            if i & 2 == 0 { area[1] } else { area[4] },
            if i & 4 == 0 { area[2] } else { area[5] },
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    #[test]
    fn shut_doors_stay_where_they_are() {
        for kind in Kind::ALL {
            for door in kind.spec().shape.doors {
                let p = [0.3, 1.1, -0.4];
                assert!(close(to_open(door, 0.0, p), p));
                assert!(close(to_shut(door, 0.7, to_open(door, 0.7, p)), p));
            }
        }
    }

    #[test]
    fn panels_lie_in_their_click_areas() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            for (door, shape) in spec.doors.iter().zip(spec.shape.doors) {
                let p = panel(shape);
                let a = door.area;
                // Shut, the panel is in the door's area, give or take its margin.
                for i in 0..3 {
                    assert!(p[i] >= a[i] - 0.15, "{}: {p:?}", door.name);
                    assert!(p[i + 3] <= a[i + 3] + 0.15, "{}: {p:?}", door.name);
                }
            }
        }
    }

    #[test]
    fn open_doors_go_out_back_or_up() {
        let car = Kind::Car.spec().shape;
        // The front left door: its back edge swings out to the left (+x)
        // and a little forward; its front edge stays at the hinge.
        let front_left = &car.doors[0];
        let h = hinge(front_left);
        let back_edge = [h[0], 1.0, h[2] - 0.9];
        let open = to_open(front_left, 1.0, back_edge);
        assert!(open[0] > h[0] + 0.7, "{open:?}");
        assert!(open[2] > back_edge[2] + 0.4, "{open:?}");
        assert!(close(
            to_open(front_left, 1.0, [h[0], 1.0, h[2]]),
            [h[0], 1.0, h[2]]
        ));
        // The right one to the right.
        let front_right = &car.doors[1];
        let h = hinge(front_right);
        assert!(to_open(front_right, 1.0, [h[0], 1.0, h[2] - 0.9])[0] < h[0] - 0.7);
        // The boot's lower edge comes up and back.
        let boot = &car.doors[4];
        let h = hinge(boot);
        let low = to_open(boot, 1.0, [0.0, h[1] - 0.75, h[2]]);
        assert!(low[1] > h[1] - 0.2 && low[2] < h[2] - 0.6, "{low:?}");
        // The minibus' sliding door goes out and back along its side.
        let slide = &Kind::Minibus.spec().shape.doors[2];
        let p = [-1.15, 1.0, 0.5];
        let moved = to_open(slide, 1.0, p);
        assert!(moved[0] < p[0] && (moved[2] - (p[2] - 15.0 / 16.0)).abs() < 1e-9);
    }
}
