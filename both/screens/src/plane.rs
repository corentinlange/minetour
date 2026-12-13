//! Which way a screen block faces, and how screen blocks side by side on
//! one wall (or floor, or ceiling) join into screens.
//!
//! On a screen, columns go right and rows go down, as the player reading it
//! sees them. A block's place on its wall is `(u, v)`: `u` along the
//! screen's right, `v` along its up, both in blocks.

use std::collections::{HashMap, HashSet};

/// The largest screen, in blocks.
pub const MAX_WIDTH: i32 = 8;
pub const MAX_HEIGHT: i32 = 6;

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

    fn horizontal(self) -> bool {
        !matches!(self, Dir::Up | Dir::Down)
    }

    /// Where a player with this yaw looks, on the ground (Minecraft's yaw:
    /// 0 is south, 90 west).
    pub fn from_yaw(yaw: f32) -> Dir {
        let quarter = (f64::from(yaw) / 90.0 + 0.5).floor() as i64;
        [Dir::South, Dir::West, Dir::North, Dir::East][quarter.rem_euclid(4) as usize]
    }
}

/// How a screen block is turned: where its front faces and, on a floor or
/// a ceiling, which way is up on it. On a wall, up is up and `top` is
/// always north.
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

    /// A block placed by a player looking this way faces them: on a wall
    /// when they look ahead, on the floor when they look down, on the
    /// ceiling when they look up. On a floor the top is away from them, on
    /// a ceiling towards them, so they read it the right way up.
    pub fn placed(yaw: f32, pitch: f32) -> Facing {
        let ahead = Dir::from_yaw(yaw);
        if pitch > 50.0 {
            Facing::new(Dir::Up, ahead)
        } else if pitch < -50.0 {
            Facing::new(Dir::Down, ahead.opposite())
        } else {
            Facing::new(ahead.opposite(), Dir::North)
        }
    }

    pub fn up(self) -> [i32; 3] {
        if self.front.horizontal() {
            [0, 1, 0]
        } else {
            self.top.vec()
        }
    }

    /// Up crossed with front: right as the reader sees it.
    pub fn right(self) -> [i32; 3] {
        let [a, b, c] = self.up();
        let [x, y, z] = self.front.vec();
        [b * z - c * y, c * x - a * z, a * y - b * x]
    }

    /// The block's place on its wall, and how far the wall is along the
    /// front: blocks with the same depth are on the same wall.
    pub fn place(self, pos: [i32; 3]) -> (i32, i32, i32) {
        (
            dot(pos, self.right()),
            dot(pos, self.up()),
            dot(pos, self.front.vec()),
        )
    }

    /// The block `col` columns right and `row` rows down from `origin`.
    pub fn cell(self, origin: [i32; 3], col: i32, row: i32) -> [i32; 3] {
        let r = self.right();
        let u = self.up();
        [0, 1, 2].map(|i| origin[i] + col * r[i] - row * u[i])
    }

    /// The four blocks beside this one on its wall.
    pub fn beside(self, pos: [i32; 3]) -> [[i32; 3]; 4] {
        [
            self.cell(pos, 1, 0),
            self.cell(pos, -1, 0),
            self.cell(pos, 0, 1),
            self.cell(pos, 0, -1),
        ]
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

    /// The box a screen of `width` by `height` takes, from its top-left
    /// block's lower north-west corner, in blocks: what to tell the game so
    /// it isn't culled while any of it shows.
    pub fn bounds(self, width: i32, height: i32) -> [f32; 6] {
        let corners = [
            self.cell([0; 3], 0, 0),
            self.cell([0; 3], width - 1, height - 1),
        ];
        let mut b = [0.0; 6];
        for i in 0..3 {
            b[i] = corners[0][i].min(corners[1][i]) as f32 - 0.1;
            b[i + 3] = corners[0][i].max(corners[1][i]) as f32 + 1.1;
        }
        b
    }
}

fn dot(a: [i32; 3], b: [i32; 3]) -> i32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A screen on a wall: its top-left block's place and its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub u: i32,
    pub v: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    #[cfg(test)]
    pub fn contains(&self, u: i32, v: i32) -> bool {
        u >= self.u && u < self.u + self.width && v <= self.v && v > self.v - self.height
    }
}

/// Cuts the blocks of a wall into screens, from the top left: each takes as
/// many blocks to the right as it can, then as many rows down as are whole.
/// The same blocks always give the same screens.
pub fn tile(cells: &HashSet<(i32, i32)>) -> Vec<Rect> {
    let mut order: Vec<(i32, i32)> = cells.iter().copied().collect();
    order.sort_by_key(|&(u, v)| (-v, u));
    let mut taken: HashSet<(i32, i32)> = HashSet::new();
    let free =
        |taken: &HashSet<(i32, i32)>, c: (i32, i32)| cells.contains(&c) && !taken.contains(&c);
    let mut rects = Vec::new();
    for (u, v) in order {
        if taken.contains(&(u, v)) {
            continue;
        }
        let mut width = 1;
        while width < MAX_WIDTH && free(&taken, (u + width, v)) {
            width += 1;
        }
        let mut height = 1;
        while height < MAX_HEIGHT && (0..width).all(|i| free(&taken, (u + i, v - height))) {
            height += 1;
        }
        for i in 0..width {
            for j in 0..height {
                taken.insert((u + i, v - j));
            }
        }
        rects.push(Rect {
            u,
            v,
            width,
            height,
        });
    }
    rects
}

/// A screen's blocks: each with its column and row in it.
pub type Members<T> = Vec<(T, i32, i32)>;

/// The blocks of `cells` (place to position) by screen: each screen with
/// its blocks and their column and row in it.
pub fn screens<T: Copy>(cells: &HashMap<(i32, i32), T>) -> Vec<(Rect, Members<T>)> {
    let set: HashSet<(i32, i32)> = cells.keys().copied().collect();
    tile(&set)
        .into_iter()
        .map(|rect| {
            let mut members = Vec::new();
            for row in 0..rect.height {
                for col in 0..rect.width {
                    if let Some(&t) = cells.get(&(rect.u + col, rect.v - row)) {
                        members.push((t, col, row));
                    }
                }
            }
            (rect, members)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_facings() -> Vec<Facing> {
        let mut all = Vec::new();
        for front in Dir::ALL {
            for top in [Dir::North, Dir::South, Dir::East, Dir::West] {
                let f = Facing::new(front, top);
                if !all.contains(&f) {
                    all.push(f);
                }
            }
        }
        all
    }

    /// `rotate_about` as the game does it: right-handed, in degrees.
    fn turn(v: [f64; 3], axis: usize, degrees: f32) -> [f64; 3] {
        let (s, c) = f64::from(degrees).to_radians().sin_cos();
        let [x, y, z] = v;
        match axis {
            0 => [x, y * c - z * s, y * s + z * c],
            _ => [x * c + z * s, y, -x * s + z * c],
        }
    }

    /// What a drawing's x, y and z become after `turns`: the second turn is
    /// applied to it first, as with a pose stack.
    fn turned(f: Facing, v: [i32; 3]) -> [i32; 3] {
        let (yaw, pitch) = f.turns();
        let v = turn(v.map(f64::from), 0, pitch);
        turn(v, 1, yaw).map(|x| x.round() as i32)
    }

    #[test]
    fn the_drawing_turns_to_face_the_reader() {
        // 6 fronts, 4 tops each on a floor or a ceiling: 4 + 4 + 4 = 12.
        assert_eq!(all_facings().len(), 12);
        for f in all_facings() {
            assert_eq!(turned(f, [0, 0, 1]), f.front.vec(), "{f:?} front");
            assert_eq!(turned(f, [0, 1, 0]), f.up(), "{f:?} up");
            assert_eq!(turned(f, [1, 0, 0]), f.right(), "{f:?} right");
        }
    }

    #[test]
    fn right_is_on_the_readers_right() {
        // Facing south, the reader looks north: east is on their right.
        assert_eq!(Facing::new(Dir::South, Dir::North).right(), [1, 0, 0]);
        assert_eq!(Facing::new(Dir::North, Dir::North).right(), [-1, 0, 0]);
        assert_eq!(Facing::new(Dir::East, Dir::North).right(), [0, 0, -1]);
        // On the floor, read from the south looking north: east on the right.
        assert_eq!(Facing::new(Dir::Up, Dir::North).right(), [1, 0, 0]);
        // On the ceiling, read looking north and up: top is south, east on the right.
        assert_eq!(Facing::new(Dir::Down, Dir::South).right(), [1, 0, 0]);
    }

    #[test]
    fn placed_faces_the_player() {
        // Looking south (yaw 0): the screen faces north, back at them.
        assert_eq!(Facing::placed(0.0, 10.0).front, Dir::North);
        assert_eq!(Facing::placed(90.0, 0.0).front, Dir::East);
        assert_eq!(Facing::placed(-90.0, 0.0).front, Dir::West);
        assert_eq!(Facing::placed(181.0, 0.0).front, Dir::South);
        // Looking down while facing north: a floor screen, top to the north.
        let floor = Facing::placed(180.0, 70.0);
        assert_eq!(floor, Facing::new(Dir::Up, Dir::North));
        // Its right is east, as for the reader standing south of it.
        assert_eq!(floor.right(), [1, 0, 0]);
        let ceiling = Facing::placed(180.0, -70.0);
        assert_eq!(ceiling, Facing::new(Dir::Down, Dir::South));
        assert_eq!(ceiling.right(), [1, 0, 0]);
        // Walls ignore the top they are given.
        assert_eq!(Facing::new(Dir::East, Dir::West).top, Dir::North);
    }

    #[test]
    fn cells_and_places_agree() {
        for f in all_facings() {
            let origin = [10, 64, -3];
            let (u, v, d) = f.place(origin);
            let cell = f.cell(origin, 3, 2);
            assert_eq!(f.place(cell), (u + 3, v - 2, d), "{f:?}");
            for b in f.beside(origin) {
                let (bu, bv, bd) = f.place(b);
                assert_eq!(bd, d);
                assert_eq!((bu - u).abs() + (bv - v).abs(), 1);
            }
        }
    }

    #[test]
    fn bounds_hold_the_whole_screen() {
        for f in all_facings() {
            let b = f.bounds(3, 2);
            for col in 0..3 {
                for row in 0..2 {
                    let c = f.cell([0; 3], col, row);
                    for i in 0..3 {
                        assert!(
                            b[i] <= c[i] as f32 && c[i] as f32 + 1.0 <= b[i + 3],
                            "{f:?}"
                        );
                    }
                }
            }
        }
    }

    fn grid(rows: &[&str]) -> HashSet<(i32, i32)> {
        // Row 0 of the picture is the top: v = 0, then down.
        let mut cells = HashSet::new();
        for (j, row) in rows.iter().enumerate() {
            for (i, c) in row.chars().enumerate() {
                if c == '#' {
                    cells.insert((i as i32, -(j as i32)));
                }
            }
        }
        cells
    }

    fn rect(u: i32, v: i32, width: i32, height: i32) -> Rect {
        Rect {
            u,
            v,
            width,
            height,
        }
    }

    #[test]
    fn a_full_rectangle_is_one_screen() {
        assert_eq!(tile(&grid(&["###", "###"])), vec![rect(0, 0, 3, 2)]);
    }

    #[test]
    fn a_hole_splits_it_cleanly() {
        // The top middle block broken out of a 3 by 2.
        let rects = tile(&grid(&["#.#", "###"]));
        assert_eq!(
            rects,
            vec![rect(0, 0, 1, 2), rect(2, 0, 1, 2), rect(1, -1, 1, 1)]
        );
    }

    #[test]
    fn screens_stop_at_the_largest_size() {
        let wide = tile(&grid(&["##########"]));
        assert_eq!(wide, vec![rect(0, 0, 8, 1), rect(8, 0, 2, 1)]);
        let tall: Vec<&str> = vec!["#"; 7];
        assert_eq!(
            tile(&grid(&tall)),
            vec![rect(0, 0, 1, 6), rect(0, -6, 1, 1)]
        );
    }

    #[test]
    fn every_block_is_in_exactly_one_screen() {
        let cells = grid(&["##.###", "######", ".#####", "##..##"]);
        let rects = tile(&cells);
        for &(u, v) in &cells {
            let n = rects.iter().filter(|r| r.contains(u, v)).count();
            assert_eq!(n, 1, "block {u},{v}");
        }
        let area: i32 = rects.iter().map(|r| r.width * r.height).sum();
        assert_eq!(area as usize, cells.len());
    }

    #[test]
    fn members_know_their_column_and_row() {
        let mut cells = HashMap::new();
        for (u, v) in grid(&["##", "##"]) {
            cells.insert((u, v), (u, v));
        }
        let screens = screens(&cells);
        assert_eq!(screens.len(), 1);
        let (_, members) = &screens[0];
        assert!(members.contains(&((0, 0), 0, 0)));
        assert!(members.contains(&((1, -1), 1, 1)));
    }
}
