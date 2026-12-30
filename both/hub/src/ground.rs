//! The square set down on the ground (`/hub poser <x y z> sol`): the land
//! around it brought up or down to the square's level in a gentle slope,
//! and its lane going on as a path. Pure: the server reads the heights and
//! writes the columns.

/// How far the slope reaches from the square's edge.
pub const SLOPE: i32 = 24;
/// How far the path goes on past the slope.
pub const PATH: i32 = 40;
/// The path's half width.
const LANE: i32 = 2;
/// How much of a column above its new top is cleared: trees and bushes.
pub const CLEARED: i32 = 24;

/// What a column is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Top {
    Grass,
    Path,
}

/// A column to set: its top block at `top`, earth below it down to `from`
/// (natural ground under that), air above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    pub x: i32,
    pub z: i32,
    pub from: i32,
    pub top: i32,
    pub kind: Top,
}

/// The area around the square: `corner` its lowest corner, `size` its width
/// and depth. Its lane leaves it southwards, `lane` blocks east of `corner`.
#[derive(Clone, Copy, Debug)]
pub struct Square {
    pub corner: [i32; 2],
    pub size: [i32; 2],
    pub lane: i32,
    /// The y of the square's top block.
    pub ground: i32,
}

impl Square {
    /// The columns read and written: the slope all around, and the path.
    pub fn area(&self) -> ([i32; 2], [i32; 2]) {
        let [x, z] = self.corner;
        let [w, d] = self.size;
        (
            [x - SLOPE, z - SLOPE],
            [x + w - 1 + SLOPE, z + d - 1 + SLOPE + PATH],
        )
    }

    /// How far `(x, z)` is from the square, 0 on it.
    fn distance(&self, x: i32, z: i32) -> f64 {
        let [cx, cz] = self.corner;
        let [w, d] = self.size;
        let dx = (cx - x).max(x - (cx + w - 1)).max(0);
        let dz = (cz - z).max(z - (cz + d - 1)).max(0);
        f64::from(dx * dx + dz * dz).sqrt()
    }

    fn on_path(&self, x: i32, z: i32) -> bool {
        let [cx, cz] = self.corner;
        (x - (cx + self.lane)).abs() <= LANE && z >= cz + self.size[1]
    }

    /// The columns to set, from each one's natural top block (`natural`,
    /// None where nothing was read: left as it is).
    pub fn columns(&self, natural: &dyn Fn(i32, i32) -> Option<i32>) -> Vec<Column> {
        let ([x0, z0], [x1, z1]) = self.area();
        let mut out = Vec::new();
        for x in x0..=x1 {
            for z in z0..=z1 {
                let d = self.distance(x, z);
                let path = self.on_path(x, z);
                if d == 0.0 || (d > f64::from(SLOPE) && !path) {
                    continue;
                }
                let Some(here) = smoothed(natural, x, z) else {
                    continue;
                };
                let top = if d > f64::from(SLOPE) {
                    here
                } else {
                    let u = d / f64::from(SLOPE);
                    let s = u * u * (3.0 - 2.0 * u);
                    (f64::from(self.ground) + f64::from(here - self.ground) * s).round() as i32
                };
                out.push(Column {
                    x,
                    z,
                    from: top.min(here + 1),
                    top,
                    kind: if path { Top::Path } else { Top::Grass },
                });
            }
        }
        out
    }
}

/// The ground under trees: the middle of the 5 × 5 columns around, so a
/// trunk or a lone rock doesn't count.
fn smoothed(natural: &dyn Fn(i32, i32) -> Option<i32>, x: i32, z: i32) -> Option<i32> {
    let mut around: Vec<i32> = (-2..=2)
        .flat_map(|i| (-2..=2).map(move |k| (i, k)))
        .filter_map(|(i, k)| natural(x + i, z + k))
        .collect();
    if around.len() < 13 {
        return natural(x, z);
    }
    around.sort_unstable();
    Some(around[around.len() / 2])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(ground: i32) -> Square {
        Square {
            corner: [0, 0],
            size: [97, 97],
            lane: 48,
            ground,
        }
    }

    #[test]
    fn the_slope_starts_at_the_square_and_ends_on_the_land() {
        let land = |_: i32, _: i32| Some(80);
        let columns = square(70).columns(&land);
        let at = |x, z| columns.iter().find(|c| c.x == x && c.z == z).copied();
        // Next to the square: its level, or one above.
        assert!((70..=71).contains(&at(-1, 40).unwrap().top));
        // At the end of the slope: the land's.
        assert_eq!(at(-SLOPE, 40).unwrap().top, 80);
        // Cut into the land: nothing to fill under the new top.
        let c = at(-1, 40).unwrap();
        assert_eq!(c.from, c.top);
        // Never on the square, nor past the slope off the path.
        assert!(at(10, 10).is_none() && at(-SLOPE - 1, 40).is_none());
        // Steps of one block at most going out.
        for x in -SLOPE..-1 {
            let (a, b) = (at(x, 40).unwrap().top, at(x + 1, 40).unwrap().top);
            assert!((a - b).abs() <= 1, "{x}: {a} {b}");
        }
    }

    #[test]
    fn the_land_comes_down_to_a_square_above_it() {
        let land = |_: i32, _: i32| Some(60);
        let columns = square(70).columns(&land);
        let c = columns.iter().find(|c| c.x == 48 && c.z == -2).unwrap();
        assert!(c.top > 60 && c.top <= 70);
        assert_eq!(c.from, 61);
        assert_eq!(c.kind, Top::Grass);
    }

    #[test]
    fn the_lane_goes_on_as_a_path_and_follows_the_land() {
        let land = |_: i32, z: i32| Some(70 + z / 20);
        let columns = square(74).columns(&land);
        let path: Vec<&Column> = columns.iter().filter(|c| c.kind == Top::Path).collect();
        // Five wide, out to the end.
        let last = 96 + SLOPE + PATH;
        for x in 46..=50 {
            assert!(path.iter().any(|c| c.x == x && c.z == last));
        }
        assert!(path.iter().all(|c| (46..=50).contains(&c.x) && c.z > 96));
        let end = path.iter().find(|c| c.x == 48 && c.z == last).unwrap();
        assert_eq!(end.top, 70 + last / 20);
    }

    #[test]
    fn a_tree_is_not_ground() {
        let land = |x: i32, z: i32| Some(if (x, z) == (-5, 30) { 75 } else { 64 });
        let columns = square(64).columns(&land);
        let c = columns.iter().find(|c| (c.x, c.z) == (-5, 30)).unwrap();
        assert_eq!(c.top, 64);
    }

    #[test]
    fn unread_columns_are_left_alone() {
        let land = |x: i32, _: i32| (x > -10).then_some(64);
        let columns = square(64).columns(&land);
        assert!(columns.iter().all(|c| c.x > -13));
    }
}
