//! Finding room for a tent: which way it faces, the cells it takes and
//! where, near the point its bag landed, the ground takes them.

/// Where the back of the tent points: the way it was thrown, so the door is
/// on the thrower's side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    South,
    West,
    North,
    East,
}

impl Facing {
    pub const ALL: [Facing; 4] = [Facing::South, Facing::West, Facing::North, Facing::East];

    /// Of a view's yaw, in degrees (0 is south, 90 west).
    pub fn from_yaw(yaw: f32) -> Facing {
        Facing::ALL[(yaw / 90.0).round().rem_euclid(4.0) as usize % 4]
    }

    pub fn parse(name: &str) -> Option<Facing> {
        Facing::ALL.into_iter().find(|f| f.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Facing::South => "south",
            Facing::West => "west",
            Facing::North => "north",
            Facing::East => "east",
        }
    }

    pub fn yaw(self) -> f32 {
        self as u8 as f32 * 90.0
    }

    pub fn forward(self) -> [i32; 3] {
        match self {
            Facing::South => [0, 0, 1],
            Facing::West => [-1, 0, 0],
            Facing::North => [0, 0, -1],
            Facing::East => [1, 0, 0],
        }
    }

    pub fn right(self) -> [i32; 3] {
        self.turned().forward()
    }

    pub fn turned(self) -> Facing {
        Facing::ALL[(self as usize + 1) % 4]
    }
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn times(a: [i32; 3], n: i32) -> [i32; 3] {
    a.map(|c| c * n)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Foot,
    Head,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Part {
    pub fn parse(name: &str) -> Option<Part> {
        [Part::Foot, Part::Head]
            .into_iter()
            .find(|p| p.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Part::Foot => "foot",
            Part::Head => "head",
        }
    }
}

impl Side {
    pub fn parse(name: &str) -> Option<Side> {
        [Side::Left, Side::Right]
            .into_iter()
            .find(|s| s.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// The four blocks of a tent; the first one keeps its bag.
pub const CELLS: [(Part, Side); 4] = [
    (Part::Foot, Side::Left),
    (Part::Foot, Side::Right),
    (Part::Head, Side::Left),
    (Part::Head, Side::Right),
];

/// A tent in the world. `origin` is its first block, left of the door as
/// one comes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    pub origin: [i32; 3],
    pub facing: Facing,
}

impl Site {
    /// The tent that has `part` and `side` at `pos`.
    pub fn around(pos: [i32; 3], facing: Facing, part: Part, side: Side) -> Site {
        let unmoved = Site {
            origin: [0; 3],
            facing,
        };
        Site {
            origin: add(pos, times(unmoved.cell(part, side), -1)),
            facing,
        }
    }

    pub fn cell(self, part: Part, side: Side) -> [i32; 3] {
        let ahead = i32::from(part == Part::Head);
        let across = i32::from(side == Side::Right);
        add(
            self.origin,
            add(
                times(self.facing.forward(), ahead),
                times(self.facing.right(), across),
            ),
        )
    }

    pub fn cells(self) -> [[i32; 3]; 4] {
        CELLS.map(|(part, side)| self.cell(part, side))
    }

    /// The two cells before the door.
    pub fn doorstep(self) -> [[i32; 3]; 2] {
        let back = times(self.facing.forward(), -1);
        [Side::Left, Side::Right].map(|side| add(self.cell(Part::Foot, side), back))
    }

    /// The middle of its floor.
    pub fn centre(self) -> [f64; 3] {
        let far = self.cell(Part::Head, Side::Right);
        [
            f64::from(self.origin[0] + far[0]) / 2.0 + 0.5,
            f64::from(self.origin[1]),
            f64::from(self.origin[2] + far[2]) / 2.0 + 0.5,
        ]
    }

    fn fits(self, ground: &impl Ground) -> bool {
        let free = |cell: [i32; 3]| ground.free(cell) && ground.free(add(cell, [0, 1, 0]));
        self.cells()
            .into_iter()
            .all(|cell| free(cell) && ground.floor(add(cell, [0, -1, 0])))
            && self.doorstep().into_iter().all(free)
    }
}

/// The terrain, as looking for a site asks for it.
pub trait Ground {
    /// Nothing solid nor any fluid there, or only what a tent may flatten.
    fn free(&self, cell: [i32; 3]) -> bool;
    /// Holds a tent put on top of it.
    fn floor(&self, cell: [i32; 3]) -> bool;
}

/// How far the middle of the tent may be from where the bag landed.
const REACH: f64 = 2.0;

/// The nearest site to `at` that `ground` takes: the way it was thrown if it
/// can, else turned.
pub fn find(ground: &impl Ground, at: [f64; 3], facing: Facing) -> Option<Site> {
    let y = (at[1] + 0.1).floor() as i32;
    let (x, z) = (at[0].floor() as i32, at[2].floor() as i32);
    let turns = [
        facing,
        facing.turned(),
        facing.turned().turned().turned(),
        facing.turned().turned(),
    ];
    let mut sites = Vec::new();
    for (turn, facing) in turns.into_iter().enumerate() {
        for dx in -3..=3 {
            for dz in -3..=3 {
                let site = Site {
                    origin: [x + dx, y, z + dz],
                    facing,
                };
                let centre = site.centre();
                let away = (centre[0] - at[0]).hypot(centre[2] - at[2]);
                if away <= REACH {
                    sites.push((turn, away, site));
                }
            }
        }
    }
    sites.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut sites = sites.into_iter().map(|(_, _, site)| site);
    sites.find(|site| site.fits(ground))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Solid up to a height that `height` gives, with fluid in some cells.
    struct Made<F: Fn(i32, i32) -> i32> {
        height: F,
        water: HashSet<[i32; 3]>,
    }

    impl<F: Fn(i32, i32) -> i32> Ground for Made<F> {
        fn free(&self, cell: [i32; 3]) -> bool {
            cell[1] >= (self.height)(cell[0], cell[2]) && !self.water.contains(&cell)
        }

        fn floor(&self, cell: [i32; 3]) -> bool {
            cell[1] == (self.height)(cell[0], cell[2]) - 1
        }
    }

    fn made<F: Fn(i32, i32) -> i32>(height: F) -> Made<F> {
        Made {
            height,
            water: HashSet::new(),
        }
    }

    const AT: [f64; 3] = [0.5, 64.0, 0.5];

    #[test]
    fn a_yaw_gives_the_side_looked_at() {
        assert_eq!(Facing::from_yaw(0.0), Facing::South);
        assert_eq!(Facing::from_yaw(100.0), Facing::West);
        assert_eq!(Facing::from_yaw(-179.0), Facing::North);
        assert_eq!(Facing::from_yaw(-90.0), Facing::East);
        assert_eq!(Facing::from_yaw(359.0), Facing::South);
        for facing in Facing::ALL {
            assert_eq!(Facing::from_yaw(facing.yaw()), facing);
            assert_eq!(Facing::parse(facing.name()), Some(facing));
        }
        assert_eq!(Facing::North.right(), [1, 0, 0]);
    }

    #[test]
    fn every_cell_knows_its_tent() {
        for facing in Facing::ALL {
            let site = Site {
                origin: [4, 70, -9],
                facing,
            };
            assert_eq!(HashSet::from(site.cells()).len(), 4);
            for (part, side) in CELLS {
                let cell = site.cell(part, side);
                assert_eq!(Site::around(cell, facing, part, side), site);
            }
        }
    }

    #[test]
    fn on_flat_ground_it_opens_where_it_lands() {
        for facing in Facing::ALL {
            let site = find(&made(|_, _| 64), AT, facing).expect("room");
            assert_eq!(site.facing, facing);
            assert!(site.cells().contains(&[0, 64, 0]), "{site:?}");
        }
    }

    #[test]
    fn a_step_moves_it_aside() {
        let ground = made(|x, _| if x >= 1 { 65 } else { 64 });
        let site = find(&ground, AT, Facing::South).expect("room");
        assert!(site.cells().iter().all(|c| c[0] <= 0));
    }

    #[test]
    fn a_steep_slope_has_no_room() {
        assert_eq!(find(&made(|x, _| 64 + x), AT, Facing::South), None);
        assert_eq!(find(&made(|x, z| 64 + x + z), AT, Facing::East), None);
    }

    #[test]
    fn in_a_corridor_it_turns_along_it() {
        let ground = made(|x, _| if (0..2).contains(&x) { 64 } else { 70 });
        let site = find(&ground, AT, Facing::East).expect("room");
        assert!(matches!(site.facing, Facing::South | Facing::North));
    }

    #[test]
    fn a_hole_of_one_block_has_no_room() {
        let ground = made(|x, z| if (x, z) == (0, 0) { 64 } else { 66 });
        assert_eq!(find(&ground, AT, Facing::South), None);
    }

    #[test]
    fn the_door_is_never_against_a_wall() {
        let ground = made(|_, z| if z < 0 { 70 } else { 64 });
        let site = find(&ground, AT, Facing::South).expect("room");
        assert!(site.doorstep().iter().all(|c| c[2] >= 0), "{site:?}");
    }

    #[test]
    fn never_in_water_nor_over_the_void() {
        let mut lake = made(|_, _| 64);
        for x in -6..=6 {
            for z in -6..=6 {
                lake.water.insert([x, 64, z]);
            }
        }
        assert_eq!(find(&lake, AT, Facing::South), None);
        let post = made(|x, z| if (x, z) == (0, 0) { 64 } else { i32::MIN + 1 });
        assert_eq!(find(&post, AT, Facing::South), None);
    }

    #[test]
    fn a_low_ceiling_keeps_it_folded() {
        struct Low;
        impl Ground for Low {
            fn free(&self, cell: [i32; 3]) -> bool {
                cell[1] == 64
            }
            fn floor(&self, cell: [i32; 3]) -> bool {
                cell[1] == 63
            }
        }
        assert_eq!(find(&Low, AT, Facing::South), None);
    }
}
