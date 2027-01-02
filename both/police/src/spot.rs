//! Where officers can appear: a block to stand on with room for a body
//! above it, no water, lava or fire, about `distance` blocks from the caller.
//! Where a band plays in a town, and where it can walk there from. Pure:
//! the world is read through [`Terrain`].
use std::collections::{HashMap, HashSet, VecDeque};

/// What a block of the world is, for someone standing on or in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Nothing to bump into: air, grass, flowers.
    Air,
    /// A block with a full top to stand on.
    Ground,
    /// Something in the way that can't be stood on (a slab's lower half, a fence).
    Blocked,
    /// Water or lava, or a block holding some.
    Liquid,
    /// Something that hurts or traps: fire, magma, cactus, berry bushes, cobwebs.
    Danger,
    /// Outside the loaded world.
    Unloaded,
}

pub trait Terrain {
    fn cell(&mut self, pos: [i32; 3]) -> Cell;
}

/// A terrain that reads each block once.
pub struct Cached<'a> {
    terrain: &'a mut dyn Terrain,
    cells: HashMap<[i32; 3], Cell>,
}

impl<'a> Cached<'a> {
    pub fn new(terrain: &'a mut dyn Terrain) -> Self {
        Self {
            terrain,
            cells: HashMap::new(),
        }
    }
}

impl Terrain for Cached<'_> {
    fn cell(&mut self, pos: [i32; 3]) -> Cell {
        let terrain = &mut self.terrain;
        *self.cells.entry(pos).or_insert_with(|| terrain.cell(pos))
    }
}

/// How far up and down from the caller's height a column is searched.
const HEIGHT: i32 = 12;
/// Directions tried around the caller.
const ANGLES: usize = 16;
/// The fractions of the distance tried, when nothing fits further out.
const RINGS: [f64; 5] = [1.0, 0.8, 0.6, 0.4, 0.25];

/// Whether a body fits standing at `pos`: ground under its feet, air at its
/// feet and head.
pub fn standable(terrain: &mut dyn Terrain, [x, y, z]: [i32; 3]) -> bool {
    terrain.cell([x, y - 1, z]) == Cell::Ground
        && terrain.cell([x, y, z]) == Cell::Air
        && terrain.cell([x, y + 1, z]) == Cell::Air
}

/// The spot in column (`x`, `z`) closest in height to `y`, if any.
pub fn in_column(terrain: &mut dyn Terrain, x: i32, y: i32, z: i32) -> Option<[i32; 3]> {
    (0..=HEIGHT)
        .flat_map(|d| if d == 0 { vec![0] } else { vec![d, -d] })
        .map(|d| [x, y + d, z])
        .find(|&pos| standable(terrain, pos))
}

/// A spot about `distance` blocks from `center`, trying `ANGLES` directions
/// from `start` (0 to 1, a fraction of a turn), then closer rings.
pub fn find(
    terrain: &mut dyn Terrain,
    center: [f64; 3],
    distance: f64,
    start: f64,
) -> Option<[i32; 3]> {
    let y = center[1].floor() as i32;
    for ring in RINGS {
        let radius = (distance * ring).max(4.0);
        for i in 0..ANGLES {
            let angle = (start + i as f64 / ANGLES as f64) * std::f64::consts::TAU;
            let x = (center[0] + radius * angle.cos()).floor() as i32;
            let z = (center[2] + radius * angle.sin()).floor() as i32;
            if let Some(spot) = in_column(terrain, x, y, z) {
                return Some(spot);
            }
        }
    }
    None
}

/// Up to `count` spots for a group appearing at `spot`: it first, then the
/// free ones around it, nearest first. Fewer when there is no room.
pub fn around(terrain: &mut dyn Terrain, spot: [i32; 3], count: usize) -> Vec<[i32; 3]> {
    let mut spots = vec![spot];
    let near = [
        [1, 0],
        [-1, 0],
        [0, 1],
        [0, -1],
        [1, 1],
        [-1, -1],
        [1, -1],
        [-1, 1],
        [2, 0],
        [-2, 0],
        [0, 2],
        [0, -2],
    ];
    for [dx, dz] in near {
        if spots.len() >= count {
            break;
        }
        if let Some(found) = in_column(terrain, spot[0] + dx, spot[1], spot[2] + dz)
            && (found[1] - spot[1]).abs() <= 1
        {
            spots.push(found);
        }
    }
    spots.truncate(count);
    spots
}

/// Where a walker at height `y` stands in column (`x`, `z`): up a block at
/// most, or down a few. On the level any floor will do, a path's or a slab's;
/// up or down, a whole block.
fn step(terrain: &mut dyn Terrain, x: i32, y: i32, z: i32) -> Option<[i32; 3]> {
    [0, 1, -1, -2].into_iter().find_map(|d| {
        let [feet, below] = [y + d, y + d - 1].map(|y| [x, y, z]);
        let floor = match terrain.cell(below) {
            Cell::Ground => true,
            Cell::Blocked => d == 0,
            _ => false,
        };
        let head = [x, y + d + 1, z];
        let room = terrain.cell(feet) == Cell::Air && terrain.cell(head) == Cell::Air;
        (floor && room).then_some(feet)
    })
}

/// Everywhere one can walk to from `from` without going further than
/// `distance` from it, the nearest first.
pub fn reach(terrain: &mut dyn Terrain, from: [i32; 3], distance: f64) -> Vec<[i32; 3]> {
    let mut found = vec![from];
    let mut seen = HashSet::from([[from[0], from[2]]]);
    let mut next = VecDeque::from([from]);
    while let Some([x, y, z]) = next.pop_front() {
        for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            let (x, z) = (x + dx, z + dz);
            let (ax, az) = (f64::from(x - from[0]), f64::from(z - from[2]));
            if ax * ax + az * az > distance * distance || seen.contains(&[x, z]) {
                continue;
            }
            if let Some(spot) = step(terrain, x, y, z) {
                seen.insert([x, z]);
                found.push(spot);
                next.push_back(spot);
            }
        }
    }
    found
}

/// How far from a town's middle a band may play, and how far apart the
/// places tried are.
const STAGE_REACH: i32 = 12;
const STAGE_STEP: usize = 3;

/// Where a band plays.
pub struct Stage {
    /// What it faces.
    pub at: [f64; 3],
    /// Which way from there it stands: 0 to 1, a fraction of a turn.
    pub way: f64,
    /// Where its musicians stand, those who have room.
    pub spots: Vec<[i32; 3]>,
}

/// Where a band plays around `middle`, `places` giving its musicians' spots
/// for a middle and a way. The closest place with room for everyone, else
/// the one with the most room; `start` is the first way tried.
pub fn stage(
    terrain: &mut dyn Terrain,
    middle: [f64; 3],
    start: f64,
    places: impl Fn([f64; 3], f64) -> Vec<[f64; 3]>,
) -> Option<Stage> {
    let tries = || (-STAGE_REACH..=STAGE_REACH).step_by(STAGE_STEP);
    let mut offsets: Vec<[i32; 2]> = tries().flat_map(|x| tries().map(move |z| [x, z])).collect();
    offsets.sort_by_key(|[x, z]| x * x + z * z);
    let mut best: Option<Stage> = None;
    for [dx, dz] in offsets {
        let at = [
            middle[0] + f64::from(dx),
            middle[1],
            middle[2] + f64::from(dz),
        ];
        for eighth in 0..8 {
            let way = (start + f64::from(eighth) / 8.0).fract();
            let wanted = places(at, way);
            let spots: Vec<[i32; 3]> = wanted
                .iter()
                .filter_map(|p| {
                    let [x, y, z] = p.map(|c| c.floor() as i32);
                    step(terrain, x, y, z)
                })
                .collect();
            if spots.len() > best.as_ref().map_or(0, |b| b.spots.len()) {
                let all = spots.len() == wanted.len();
                best = Some(Stage { at, way, spots });
                if all {
                    return best;
                }
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat world of grass at y = 63 (stand at 64), with exceptions.
    #[derive(Default)]
    struct Flat {
        cells: HashMap<[i32; 3], Cell>,
        asked: usize,
    }

    impl Terrain for Flat {
        fn cell(&mut self, pos: [i32; 3]) -> Cell {
            self.asked += 1;
            if let Some(cell) = self.cells.get(&pos) {
                return *cell;
            }
            if pos[1] <= 63 {
                Cell::Ground
            } else {
                Cell::Air
            }
        }
    }

    fn distance(a: [i32; 3], b: [f64; 3]) -> f64 {
        let (dx, dz) = (a[0] as f64 + 0.5 - b[0], a[2] as f64 + 0.5 - b[2]);
        (dx * dx + dz * dz).sqrt()
    }

    #[test]
    fn on_flat_ground_the_spot_is_at_the_distance() {
        let mut flat = Flat::default();
        let center = [0.5, 64.0, 0.5];
        let spot = find(&mut flat, center, 30.0, 0.0).unwrap();
        assert_eq!(spot[1], 64);
        assert!((distance(spot, center) - 30.0).abs() < 1.5, "{spot:?}");
    }

    #[test]
    fn water_lava_and_walls_are_skipped() {
        let mut world = Flat::default();
        let center = [0.5, 64.0, 0.5];
        // Water everywhere on the 30-block ring, at the feet's height.
        for x in -40..=40 {
            for z in -40..=40 {
                let d = ((x * x + z * z) as f64).sqrt();
                if d > 26.0 {
                    world.cells.insert([x, 63, z], Cell::Liquid);
                    world.cells.insert([x, 64, z], Cell::Liquid);
                }
            }
        }
        let spot = find(&mut world, center, 30.0, 0.0).unwrap();
        assert!(distance(spot, center) <= 26.0, "{spot:?}");
        assert_eq!(world.cells.get(&[spot[0], spot[1] - 1, spot[2]]), None);
        // A low ceiling or danger underfoot is no spot.
        let mut low = Flat::default();
        low.cells.insert([5, 65, 5], Cell::Blocked);
        assert!(!standable(&mut low, [5, 64, 5]));
        low.cells.insert([6, 63, 6], Cell::Danger);
        assert!(!standable(&mut low, [6, 64, 6]));
        assert!(standable(&mut low, [7, 64, 7]));
    }

    #[test]
    fn a_hill_or_a_hole_is_found_at_its_height() {
        let mut world = Flat::default();
        // A column 5 blocks higher where the first angle lands.
        world.cells.insert([30, 64, 0], Cell::Ground);
        for y in 65..=68 {
            world.cells.insert([30, y, 0], Cell::Ground);
        }
        let spot = find(&mut world, [0.5, 64.0, 0.5], 30.0, 0.0).unwrap();
        assert_eq!(spot, [30, 69, 0]);
    }

    #[test]
    fn nowhere_to_stand_gives_none_and_closer_rings_are_tried() {
        let mut void = Flat::default();
        for x in -40..=40 {
            for z in -40..=40 {
                for y in 50..=80 {
                    void.cells.insert([x, y, z], Cell::Liquid);
                }
            }
        }
        assert_eq!(find(&mut void, [0.5, 64.0, 0.5], 30.0, 0.25), None);
        // Every ring and angle was tried before giving up.
        assert!(void.asked >= RINGS.len() * ANGLES);
        // Only close to the caller is there ground.
        for x in -8..=8 {
            for z in -8..=8 {
                void.cells.remove(&[x, 63, z]);
                void.cells.remove(&[x, 64, z]);
                void.cells.remove(&[x, 65, z]);
            }
        }
        let spot = find(&mut void, [0.5, 64.0, 0.5], 30.0, 0.25).unwrap();
        assert!(spot[0].abs() <= 8 && spot[2].abs() <= 8, "{spot:?}");
    }

    #[test]
    fn a_group_spreads_around_its_spot() {
        let mut world = Flat::default();
        let spots = around(&mut world, [10, 64, 10], 4);
        assert_eq!(spots.len(), 4);
        assert_eq!(spots[0], [10, 64, 10]);
        let mut unique = spots.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 4);
        // Walled in: only the spot itself.
        for [dx, dz] in [
            [1, 0],
            [-1, 0],
            [0, 1],
            [0, -1],
            [1, 1],
            [-1, -1],
            [1, -1],
            [-1, 1],
        ] {
            for y in 64..=66 {
                world.cells.insert([20 + dx, y, 20 + dz], Cell::Blocked);
                world
                    .cells
                    .insert([20 + 2 * dx, y, 20 + 2 * dz], Cell::Blocked);
            }
        }
        assert_eq!(around(&mut world, [20, 64, 20], 4), vec![[20, 64, 20]]);
    }

    /// Four places in a row, three blocks from the middle.
    fn row(at: [f64; 3], way: f64) -> Vec<[f64; 3]> {
        let (sin, cos) = (way * std::f64::consts::TAU).sin_cos();
        (0..4)
            .map(|i| {
                let along = f64::from(i) - 1.5;
                [
                    at[0] + 3.0 * cos - along * sin,
                    at[1],
                    at[2] + 3.0 * sin + along * cos,
                ]
            })
            .collect()
    }

    #[test]
    fn a_band_plays_in_the_middle_or_where_there_is_room() {
        let middle = [0.5, 64.0, 0.5];
        let mut flat = Flat::default();
        let there = stage(&mut flat, middle, 0.25, row).unwrap();
        assert_eq!((there.at, there.way), (middle, 0.25));
        assert_eq!(there.spots.len(), 4);
        // A basin in the middle of the square: beside it.
        for x in -5..=5 {
            for z in -5..=5 {
                flat.cells.insert([x, 63, z], Cell::Liquid);
            }
        }
        let Stage { at, spots, .. } = stage(&mut flat, middle, 0.25, row).unwrap();
        assert!(distance([at[0] as i32, 64, at[2] as i32], middle) < 9.0);
        assert!(spots.len() == 4 && spots.iter().all(|s| s[0].abs() > 5 || s[2].abs() > 5));
        // Nowhere at all.
        let mut sea = Flat::default();
        for x in -40..=40 {
            for z in -40..=40 {
                sea.cells.insert([x, 63, z], Cell::Liquid);
            }
        }
        assert!(stage(&mut sea, middle, 0.0, row).is_none());
    }

    #[test]
    fn they_come_from_where_they_can_walk() {
        let mut town = Flat::default();
        // A wall across, three high, with a gate at z = 20 and a step up.
        for z in -40..=40 {
            for y in 64..67 {
                if z != 20 {
                    town.cells.insert([10, y, z], Cell::Blocked);
                }
            }
        }
        town.cells.insert([10, 64, 20], Cell::Ground);
        // A path's blocks, not whole, are walked on.
        town.cells.insert([-1, 63, 0], Cell::Blocked);
        let mut town = Cached::new(&mut town);
        let all = reach(&mut town, [0, 64, 0], 30.0);
        assert!(all.contains(&[10, 65, 20]) && all.contains(&[11, 64, 20]));
        assert!(all.contains(&[-1, 64, 0]));
        assert!(!all.iter().any(|s| s[0] == 10 && s[2] != 20));
        let from = [0.5, 64.0, 0.5];
        assert!(all.iter().all(|s| distance(*s, from) <= 31.0));
        // Shut in: only there.
        let mut shut = Flat::default();
        for [x, z] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            shut.cells.insert([x, 64, z], Cell::Blocked);
        }
        assert_eq!(reach(&mut shut, [0, 64, 0], 30.0), [[0, 64, 0]]);
    }
}
