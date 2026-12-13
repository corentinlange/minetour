//! Which way a display block faces, as its block state says, and how a
//! drawing made facing south turns to face that way.
//!
//! Everything a display draws is first laid out facing south: x to the
//! right, y up, its front towards +z, in blocks from the block's lower
//! north-west corner. [`Facing::turns`] then turns it about the block's
//! centre, as the block entity's pose does.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    North,
    South,
    East,
    West,
    Up,
    Down,
}

impl Dir {
    pub const ALL: [Dir; 6] = [
        Dir::North,
        Dir::South,
        Dir::East,
        Dir::West,
        Dir::Up,
        Dir::Down,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Dir::North => "north",
            Dir::South => "south",
            Dir::East => "east",
            Dir::West => "west",
            Dir::Up => "up",
            Dir::Down => "down",
        }
    }

    pub fn parse(name: &str) -> Option<Dir> {
        Dir::ALL.into_iter().find(|d| d.name() == name)
    }

    pub fn vec(self) -> [i32; 3] {
        match self {
            Dir::North => [0, 0, -1],
            Dir::South => [0, 0, 1],
            Dir::East => [1, 0, 0],
            Dir::West => [-1, 0, 0],
            Dir::Up => [0, 1, 0],
            Dir::Down => [0, -1, 0],
        }
    }

    pub fn opposite(self) -> Dir {
        match self {
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::East => Dir::West,
            Dir::West => Dir::East,
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
        }
    }

    pub fn horizontal(self) -> bool {
        !matches!(self, Dir::Up | Dir::Down)
    }

    /// Where a player with this yaw looks, on the ground (Minecraft's yaw:
    /// 0 is south, 90 west).
    pub fn from_yaw(yaw: f32) -> Dir {
        let quarter = (f64::from(yaw) / 90.0 + 0.5).floor() as i64;
        [Dir::South, Dir::West, Dir::North, Dir::East][quarter.rem_euclid(4) as usize]
    }
}

/// How a display is turned: where its front faces and, facing up or down,
/// which way is the top of its picture. Facing a side, up is up and `top`
/// is always north.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Facing {
    pub front: Dir,
    pub top: Dir,
}

impl Facing {
    /// From the block state's `facing` and `top`.
    pub fn new(front: Dir, top: Dir) -> Facing {
        let top = if front.horizontal() || !top.horizontal() {
            Dir::North
        } else {
            top
        };
        Facing { front, top }
    }

    /// A frame hung on the face `face` of a block (the side clicked), by a
    /// player with this yaw: it faces out from there. On a floor its top is
    /// away from the player, on a ceiling towards them, so they see it the
    /// right way up.
    pub fn hung(face: Dir, yaw: f32) -> Facing {
        let ahead = Dir::from_yaw(yaw);
        match face {
            Dir::Up => Facing::new(Dir::Up, ahead),
            Dir::Down => Facing::new(Dir::Down, ahead.opposite()),
            side => Facing::new(side, Dir::North),
        }
    }

    /// A projector placed by a player looking this way points where they
    /// look: ahead, or at the floor or the ceiling when they look down or
    /// up (more than 50 degrees). What it shows there reads the right way
    /// up for them.
    pub fn aimed(yaw: f32, pitch: f32) -> Facing {
        let ahead = Dir::from_yaw(yaw);
        if pitch > 50.0 {
            Facing::new(Dir::Down, ahead)
        } else if pitch < -50.0 {
            Facing::new(Dir::Up, ahead.opposite())
        } else {
            Facing::new(ahead, Dir::North)
        }
    }

    /// How to turn a drawing made facing south (+z, up +y, right +x) so it
    /// faces this way: about y by the first angle, then about x by the
    /// second, both through the block's centre and in degrees, as
    /// `rotate_about` takes them (called in that order).
    pub fn turns(self) -> (f32, f32) {
        let yaw = |d: Dir| match d {
            Dir::South => 0.0,
            Dir::East => 90.0,
            Dir::North => 180.0,
            _ => -90.0,
        };
        match self.front {
            Dir::Up => (yaw(self.top.opposite()), -90.0),
            Dir::Down => (yaw(self.top), 90.0),
            front => (yaw(front), 0.0),
        }
    }

    /// Where the point `p` of a drawing made facing south ends up once
    /// turned ([`Facing::turns`]), in blocks from the block's corner.
    pub fn apply(self, p: [f32; 3]) -> [f32; 3] {
        let (yaw, pitch) = self.turns();
        let [x, y, z] = [p[0] - 0.5, p[1] - 0.5, p[2] - 0.5];
        // About x first: the pose applies the last rotation first.
        let (s, c) = pitch.to_radians().sin_cos();
        let (y, z) = (y * c - z * s, y * s + z * c);
        let (s, c) = yaw.to_radians().sin_cos();
        let (x, z) = (x * c + z * s, -x * s + z * c);
        [x + 0.5, y + 0.5, z + 0.5]
    }

    /// Where the way `v` of a drawing made facing south (one of the six)
    /// goes once turned.
    pub fn way(self, v: [i32; 3]) -> [i32; 3] {
        let o = self.apply([0.5; 3]);
        let p = self.apply([0, 1, 2].map(|i| 0.5 + v[i] as f32));
        [0, 1, 2].map(|i| (p[i] - o[i]).round() as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f32; 3], b: [i32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i] as f32).abs() < 1e-4)
    }

    /// A direction as the drawing's turns carry it.
    fn turned(f: Facing, v: [f32; 3]) -> [f32; 3] {
        let o = f.apply([0.5; 3]);
        let p = f.apply([0.5 + v[0], 0.5 + v[1], 0.5 + v[2]]);
        [p[0] - o[0], p[1] - o[1], p[2] - o[2]]
    }

    #[test]
    fn a_drawing_faces_where_the_block_faces() {
        for front in Dir::ALL {
            for top in [Dir::North, Dir::South, Dir::East, Dir::West] {
                let f = Facing::new(front, top);
                assert!(near(turned(f, [0.0, 0.0, 1.0]), front.vec()), "{f:?}");
                let up = if front.horizontal() {
                    [0, 1, 0]
                } else {
                    top.vec()
                };
                assert!(near(turned(f, [0.0, 1.0, 0.0]), up), "{f:?}");
            }
        }
        // A projector facing east, seen from behind: its right is south.
        let east = Facing::new(Dir::East, Dir::North);
        assert_eq!(east.way([0, 0, 1]), [1, 0, 0]);
        assert_eq!(east.way([-1, 0, 0]), [0, 0, 1]);
        // The centre stays where it is.
        let centre = Facing::new(Dir::Down, Dir::East).apply([0.5; 3]);
        assert!(centre.iter().all(|c| (c - 0.5).abs() < 1e-5));
    }

    #[test]
    fn a_frame_hangs_out_from_the_face_clicked() {
        assert_eq!(
            Facing::hung(Dir::East, 0.0),
            Facing::new(Dir::East, Dir::North)
        );
        // On the floor, looking north: its top is north, away from them.
        assert_eq!(
            Facing::hung(Dir::Up, 180.0),
            Facing::new(Dir::Up, Dir::North)
        );
        // On the ceiling, looking north: its top is south, towards them.
        assert_eq!(
            Facing::hung(Dir::Down, 180.0),
            Facing::new(Dir::Down, Dir::South)
        );
    }

    #[test]
    fn a_projector_points_where_the_player_looks() {
        assert_eq!(Facing::aimed(0.0, 10.0).front, Dir::South);
        assert_eq!(Facing::aimed(90.0, 0.0).front, Dir::West);
        assert_eq!(
            Facing::aimed(180.0, 80.0),
            Facing::new(Dir::Down, Dir::North)
        );
        assert_eq!(
            Facing::aimed(180.0, -80.0),
            Facing::new(Dir::Up, Dir::South)
        );
        assert_eq!(Facing::new(Dir::East, Dir::West).top, Dir::North);
    }
}
