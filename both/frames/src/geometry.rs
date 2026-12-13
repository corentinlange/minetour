//! Where a display's picture lies, laid out facing south ([`crate::facing`]):
//! on a frame, against its wall; on a television, in its case, on its stand
//! or against a wall; from a projector, on what it points at, facing back.
//! The server uses it to play a video's sound from the picture, clients to
//! draw it.

use crate::display::{Display, Kind};

/// A television's case: how deep, and its edge around the picture.
pub const TV_DEPTH: f32 = 1.5 / 16.0;
pub const TV_EDGE: f32 = 0.6 / 16.0;
/// The top of a television's stand, where its case rests.
pub const STAND_TOP: f32 = 4.0 / 16.0;
/// A frame's board against its wall, and its wooden edge.
pub const FRAME_DEPTH: f32 = 1.0 / 16.0;
pub const FRAME_EDGE: f32 = 1.0 / 16.0;

/// How a television stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mount {
    Stand,
    Wall,
}

impl Mount {
    pub fn parse(name: &str) -> Mount {
        if name == "wall" {
            Mount::Wall
        } else {
            Mount::Stand
        }
    }
}

/// A picture's rectangle: its centre, the way its right, its top and its
/// front go, and its width and height, in blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub centre: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub normal: [f32; 3],
    pub size: [f32; 2],
}

fn add(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

/// How far off its wall a projector's picture lies, towards it.
pub const OFF_WALL: f32 = 0.01;

/// Where `display`'s picture is (a projector's, about: as the server
/// guesses its wall).
pub fn place(display: &Display, mount: Mount) -> Placement {
    place_at(display, mount, display.projection())
}

/// Where `display`'s picture is, a projector's on a wall `depth` blocks
/// ahead of its front.
pub fn place_at(display: &Display, mount: Mount, depth: f32) -> Placement {
    let s = &display.settings;
    let size = if display.kind == Kind::Projector {
        display.projected(depth)
    } else {
        display.picture()
    };
    let (centre, right, normal) = match display.kind {
        Kind::Frame => (
            [0.5, 0.5, FRAME_DEPTH + 0.002],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        ),
        Kind::Tv => {
            let centre = match mount {
                Mount::Wall => [0.5, 0.5, TV_DEPTH + 0.002],
                Mount::Stand => [
                    0.5,
                    STAND_TOP + TV_EDGE + size[1] / 2.0,
                    0.5 + TV_DEPTH / 2.0 + 0.002,
                ],
            };
            (centre, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0])
        }
        // Facing back at the projector, a little off the surface.
        Kind::Projector => (
            [0.5, 0.5, 1.0 + depth - OFF_WALL],
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
        ),
    };
    let up = [0.0, 1.0, 0.0];
    let [ox, oy, oz] = s.offset.map(|o| f32::from(o) / 16.0);
    let centre = add(add(add(centre, right, ox), up, oy), normal, oz);
    Placement {
        centre,
        right,
        up,
        normal,
        size,
    }
}

impl Placement {
    /// The corners of a rectangle `w` by `h` at its centre, in a model
    /// face's order: top left, bottom left, bottom right, top right, as
    /// seen from its front.
    pub fn corners(&self, w: f32, h: f32) -> [[f32; 3]; 4] {
        let c = self.centre;
        let (r, u) = (self.right, self.up);
        [
            add(add(c, r, -w / 2.0), u, h / 2.0),
            add(add(c, r, -w / 2.0), u, -h / 2.0),
            add(add(c, r, w / 2.0), u, -h / 2.0),
            add(add(c, r, w / 2.0), u, h / 2.0),
        ]
    }

    /// The box the picture and `edge` around it take, and the block.
    pub fn bounds(&self, edge: f32) -> [f32; 6] {
        let [w, h] = self.size;
        let mut b = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        for p in self.corners(w + 2.0 * edge, h + 2.0 * edge) {
            for i in 0..3 {
                b[i] = f32::min(b[i], p[i] - 0.1);
                b[i + 3] = f32::max(b[i + 3], p[i] + 0.1);
            }
        }
        b
    }
}

/// Where a picture `content` pixels large shows in a rectangle `size`
/// blocks, turned `rotation` quarters clockwise: as large as fits, its
/// shape kept, in the middle. Its width and height, in blocks.
pub fn fit(size: [f32; 2], content: [u32; 2], rotation: u8) -> [f32; 2] {
    let [mut cw, mut ch] = content.map(|n| n.max(1) as f32);
    if rotation % 2 == 1 {
        (cw, ch) = (ch, cw);
    }
    let [w, h] = size;
    if w * ch > h * cw {
        [h * cw / ch, h]
    } else {
        [w, w * ch / cw]
    }
}

/// The corners to draw a picture with so it shows turned `rotation`
/// quarters clockwise: the first corner gets the picture's top left.
/// Turning the list keeps the face's front where it was.
pub fn turned(corners: [[f32; 3]; 4], rotation: u8) -> [[f32; 3]; 4] {
    let mut c = corners;
    c.rotate_right(usize::from(rotation % 4));
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::Display;

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    #[test]
    fn a_frame_lies_on_its_wall_and_moves_as_asked() {
        let mut frame = Display::new(Kind::Frame);
        let p = place(&frame, Mount::Stand);
        assert!(near(p.centre, [0.5, 0.5, FRAME_DEPTH + 0.002]));
        assert_eq!(p.size, [1.0, 1.0]);
        frame.settings.offset = [8, -16, 2];
        frame.settings.size = 48;
        frame.media.size = [300, 100];
        let p = place(&frame, Mount::Stand);
        assert!(near(p.centre, [1.0, -0.5, FRAME_DEPTH + 0.002 + 0.125]));
        assert_eq!(p.size, [3.0, 1.0]);
    }

    #[test]
    fn a_television_stands_on_its_foot_or_hangs() {
        let tv = Display::new(Kind::Tv);
        let stand = place(&tv, Mount::Stand);
        // Its bottom edge rests on the stand.
        let bottom = stand.centre[1] - stand.size[1] / 2.0 - TV_EDGE;
        assert!((bottom - STAND_TOP).abs() < 1e-5);
        let wall = place(&tv, Mount::Wall);
        assert!(near(wall.centre, [0.5, 0.5, TV_DEPTH + 0.002]));
    }

    #[test]
    fn a_projector_s_picture_faces_back_at_it() {
        let mut projector = Display::new(Kind::Projector);
        projector.reach = 6;
        let p = place(&projector, Mount::Stand);
        assert!(near(p.centre, [0.5, 0.5, 5.99]));
        assert_eq!(p.normal, [0.0, 0.0, -1.0]);
        // Seen from the projector, its right is west, -x.
        let [tl, _, _, tr] = p.corners(2.0, 1.0);
        assert!(tl[0] > tr[0]);
        // The box reaches it.
        assert!(p.bounds(0.0)[5] > 5.9);
        // Moved half a block right (west, seen from it) and one up, on a
        // wall 9.5 blocks ahead: larger.
        projector.settings.offset = [8, 16, 0];
        let p = place_at(&projector, Mount::Stand, 9.5);
        assert!(near(p.centre, [0.0, 1.5, 10.49]));
        assert_eq!(p.size, projector.projected(9.5));
    }

    #[test]
    fn corners_go_round_from_the_top_left() {
        let tv = Display::new(Kind::Tv);
        let p = place(&tv, Mount::Wall);
        let [tl, bl, br, tr] = p.corners(2.0, 1.0);
        assert!(tl[0] < tr[0] && tl[1] > bl[1]);
        assert!(near(br, [1.5, 0.0, tl[2]]));
        let b = p.bounds(TV_EDGE);
        assert!(b[0] < -0.5 && b[3] > 1.5 && b[2] <= 0.0 && b[5] >= 1.0);
    }

    #[test]
    fn a_picture_fits_its_rectangle_turned_or_not() {
        assert_eq!(fit([2.0, 1.125], [1920, 1080], 0), [2.0, 1.125]);
        assert_eq!(fit([2.0, 1.0], [100, 100], 0), [1.0, 1.0]);
        assert_eq!(fit([2.0, 2.0], [200, 100], 0), [2.0, 1.0]);
        assert_eq!(fit([2.0, 2.0], [200, 100], 1), [1.0, 2.0]);
        let c = [[0.0; 3], [1.0; 3], [2.0; 3], [3.0; 3]];
        assert_eq!(turned(c, 0), c);
        assert_eq!(turned(c, 1), [[3.0; 3], [0.0; 3], [1.0; 3], [2.0; 3]]);
        assert_eq!(turned(c, 5), turned(c, 1));
    }
}
