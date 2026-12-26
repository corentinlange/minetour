//! Where officers can appear: a block to stand on with room for a body
//! above it, no water, lava or fire, about `distance` blocks from the caller.
//! Pure: the world is read through [`Terrain`].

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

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
}
