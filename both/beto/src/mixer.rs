//! The concrete mixer is two blocks wide, long and high: eight cells of one
//! block, each saying which part of the whole it is (`part`, as the offsets
//! from the lowest corner: `x1y0z1`). Where the cells go, and which part is
//! which, without the game, so it is tested here.

/// The cell a mixer set down at `pos` by someone looking towards `yaw`
/// stands on, and how far the lowest corner of the whole is from it: the
/// mixer reaches away from the placer, up and to the sides they look to, so
/// the cell they aim at is the one nearest them.
pub fn corner(yaw: f32, pos: [i32; 3]) -> [i32; 3] {
    // `Direction.fromYRot`: yaw 0 looks towards +z, 90 towards -x.
    let radians = f64::from(yaw).to_radians();
    let (looks_x, looks_z) = (-radians.sin(), radians.cos());
    // Looking along an axis, the other one counts as positive, whatever the rounding.
    let low = |look: f64, at: i32| if look > -1e-9 { at } else { at - 1 };
    [low(looks_x, pos[0]), pos[1], low(looks_z, pos[2])]
}

/// The eight cells of a mixer whose lowest corner is `corner`, in the order
/// of their parts.
pub fn cells(corner: [i32; 3]) -> [[i32; 3]; 8] {
    PARTS.map(|[x, y, z]| [corner[0] + x, corner[1] + y, corner[2] + z])
}

/// Each part's offsets from the lowest corner: x, y and z, 0 or 1.
pub const PARTS: [[i32; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [0, 1, 0],
    [1, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [0, 1, 1],
    [1, 1, 1],
];

/// The name of the part at `offset` (the value of the block's `part` property).
pub fn name(offset: [i32; 3]) -> String {
    format!("x{}y{}z{}", offset[0], offset[1], offset[2])
}

/// The offsets a part's name says.
pub fn offset(name: &str) -> Option<[i32; 3]> {
    let digits: Vec<i32> = name
        .strip_prefix('x')?
        .split(['y', 'z'])
        .map(|d| d.parse().ok().filter(|d| (0..=1).contains(d)))
        .collect::<Option<_>>()?;
    <[i32; 3]>::try_from(digits).ok()
}

/// Whether a block of this name is one a mixer may be set down in the place of.
pub fn free(block: &str) -> bool {
    matches!(
        block,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_named_by_its_offsets_and_back() {
        for part in PARTS {
            assert_eq!(offset(&name(part)), Some(part), "{part:?}");
        }
        assert_eq!(name([1, 0, 1]), "x1y0z1");
        for bad in ["", "x", "x2y0z0", "x0y0", "x0y0z0z0", "y0x0z0", "x-1y0z0"] {
            assert_eq!(offset(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_eight_cells_make_a_cube_from_the_corner() {
        let cells = cells([10, 64, -3]);
        assert_eq!(cells.len(), 8);
        for x in 10..=11 {
            for y in 64..=65 {
                for z in -3..=-2 {
                    assert_eq!(cells.iter().filter(|c| **c == [x, y, z]).count(), 1);
                }
            }
        }
    }

    #[test]
    fn it_reaches_away_from_who_sets_it_down() {
        let at = [0, 5, 0];
        assert_eq!(corner(0.0, at), [0, 5, 0], "looking +z");
        assert_eq!(corner(180.0, at), [0, 5, -1], "looking -z");
        assert_eq!(corner(90.0, at), [-1, 5, 0], "looking -x");
        assert_eq!(corner(-90.0, at), [0, 5, 0], "looking +x");
        assert_eq!(corner(135.0, at), [-1, 5, -1], "looking -x and -z");
        assert_eq!(corner(-45.0, at), [0, 5, 0], "looking +x and +z");
        // Whatever way, the cell aimed at is one of the eight.
        for yaw in (-360..360).step_by(15) {
            let corner = corner(yaw as f32, at);
            assert!(cells(corner).contains(&at), "yaw {yaw}");
            assert_eq!(corner[1], 5, "yaw {yaw}");
        }
    }

    #[test]
    fn only_air_and_small_plants_give_way() {
        assert!(free("minecraft:air"));
        assert!(free("minecraft:short_grass"));
        assert!(!free("minecraft:stone"));
        assert!(!free("beto:concrete_mixer"));
        assert!(!free("minecraft:water"));
    }
}
