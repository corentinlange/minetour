//! Where the structure set puts the villages (`structure_set/bourgs.json`,
//! a `random_spread`), worked out as the game does: one place at most in
//! each cell of `SPACING` chunks, at a random chunk of its first
//! `SPACING - SEPARATION`. Two places are then always more than
//! `SEPARATION` chunks apart, and a grande ville goes only where every place
//! the cells around may hold is `TOWN_APART` blocks away or more.

/// The set's placement: the same numbers as `bourgs.json`.
pub const SPACING: i32 = 56;
pub const SEPARATION: i32 = 32;
pub const SALT: i32 = 418_230_977;
/// The least distance between two places, in blocks...
#[cfg(test)]
pub const APART: i32 = 500;
/// ...and between a grande ville and any other.
pub const TOWN_APART: i32 = 800;

/// `java.util.Random`, as the game's `LegacyRandomSource`.
struct JavaRandom(u64);

impl JavaRandom {
    const MASK: u64 = (1 << 48) - 1;

    fn new(seed: i64) -> Self {
        JavaRandom((seed as u64 ^ 0x5_DEEC_E66D) & Self::MASK)
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.0 = self.0.wrapping_mul(0x5_DEEC_E66D).wrapping_add(0xB) & Self::MASK;
        (self.0 >> (48 - bits)) as u32 as i32
    }

    fn next_int(&mut self, bound: i32) -> i32 {
        if bound & (bound - 1) == 0 {
            return ((i64::from(bound) * i64::from(self.next(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }
}

/// The cell a chunk is in.
pub fn cell_of(chunk: [i32; 2]) -> [i32; 2] {
    chunk.map(|c| c.div_euclid(SPACING))
}

/// The one chunk of `cell` that may hold a place, in the world of `seed`
/// (`RandomSpreadStructurePlacement.getPotentialStructureChunk`).
pub fn candidate(seed: i64, cell: [i32; 2]) -> [i32; 2] {
    let mixed = i64::from(cell[0])
        .wrapping_mul(341_873_128_712)
        .wrapping_add(i64::from(cell[1]).wrapping_mul(132_897_987_541))
        .wrapping_add(seed)
        .wrapping_add(i64::from(SALT));
    let mut random = JavaRandom::new(mixed);
    let room = SPACING - SEPARATION;
    let x = random.next_int(room);
    let z = random.next_int(room);
    [cell[0] * SPACING + x, cell[1] * SPACING + z]
}

/// The distance in blocks between the places of two chunks: each at its
/// chunk's middle.
pub fn blocks_apart(a: [i32; 2], b: [i32; 2]) -> f64 {
    let d = [0, 1].map(|i| f64::from(16 * (a[i] - b[i])));
    (d[0] * d[0] + d[1] * d[1]).sqrt()
}

/// Whether a grande ville may stand in `chunk`: whatever the cells around
/// hold, it is `TOWN_APART` blocks or more away. The cells farther than
/// these are, whatever their chunk (see the tests).
pub fn roomy(seed: i64, chunk: [i32; 2]) -> bool {
    let [cx, cz] = cell_of(chunk);
    (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dz| [cx + dx, cz + dz]))
        .filter(|&cell| cell != [cx, cz])
        .all(|cell| blocks_apart(candidate(seed, cell), chunk) >= f64::from(TOWN_APART))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_random_is_java_s() {
        assert_eq!(JavaRandom::new(0).next(32), -1_155_484_576);
        assert_eq!(JavaRandom::new(42).next(32), -1_170_105_035);
        let mut r = JavaRandom::new(-7);
        for bound in [1, 2, 16, 24, 1000, i32::MAX] {
            let n = r.next_int(bound);
            assert!((0..bound).contains(&n), "{n} of {bound}");
        }
    }

    /// A number of the set's file: `"key": 12`.
    fn number(json: &str, key: &str) -> i32 {
        let at = json.find(&format!("\"{key}\"")).unwrap() + key.len() + 2;
        let rest = json[at..].trim_start_matches([':', ' ']);
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap();
        rest[..end].parse().unwrap()
    }

    #[test]
    fn the_numbers_are_the_set_s() {
        let json = include_str!("../data/villages/worldgen/structure_set/bourgs.json");
        assert_eq!(number(json, "spacing"), SPACING);
        assert_eq!(number(json, "separation"), SEPARATION);
        assert_eq!(number(json, "salt"), SALT);
        assert!(json.contains("\"type\": \"minecraft:random_spread\""));
        assert!(
            !json.contains("spread_type"),
            "linear, as `candidate` reads it"
        );
    }

    /// Two chunks of different cells are more than `SEPARATION` chunks apart
    /// along x or z; a grande ville's check reaches far enough.
    #[test]
    fn the_numbers_keep_the_distances() {
        const { assert!(16 * (SEPARATION + 1) >= APART) };
        // The nearest chunk two cells away.
        const { assert!(16 * (2 * SPACING - (SPACING - SEPARATION - 1)) >= TOWN_APART) };
    }

    #[test]
    fn every_place_is_far_from_the_others() {
        for seed in [0, 1, -5, 123_456_789, i64::MAX, i64::MIN] {
            let mut places = Vec::new();
            for cx in -12..12 {
                for cz in -12..12 {
                    let chunk = candidate(seed, [cx, cz]);
                    assert_eq!(cell_of(chunk), [cx, cz]);
                    places.push((chunk, roomy(seed, chunk)));
                }
            }
            let towns = places.iter().filter(|p| p.1).count();
            // Rare, but there.
            assert!(
                (places.len() / 10..places.len() / 2).contains(&towns),
                "{towns}"
            );
            for (i, (a, town)) in places.iter().enumerate() {
                for (b, other) in &places[i + 1..] {
                    let d = blocks_apart(*a, *b);
                    assert!(d >= f64::from(APART), "{seed}: {a:?} {b:?} {d}");
                    if *town || *other {
                        assert!(d >= f64::from(TOWN_APART), "{seed}: {a:?} {b:?} {d}");
                    }
                }
            }
        }
    }
}
