//! What an officer killed by a player drops, without the world.

use std::time::{SystemTime, UNIX_EPOCH};

pub const BATON: &str = "police:baton";
pub const KEPI: &str = "police:kepi";
pub const RIOT_BATON: &str = "police:riot_baton";
pub const RIOT_HELMET: &str = "police:riot_helmet";
const SCHMEG: &str = "bar:schmeg";
const BEER: &str = "instruments:beer";

/// The chance of each, a draw for each.
const OFFICER: [(&str, f64); 4] = [(BATON, 0.15), (KEPI, 0.12), (SCHMEG, 0.04), (BEER, 0.04)];
const RIOT: [(&str, f64); 4] = [
    (RIOT_BATON, 0.12),
    (RIOT_HELMET, 0.1),
    (SCHMEG, 0.04),
    (BEER, 0.04),
];

/// Numbers that change from one death to the next.
pub struct Dice(u64);

impl Dice {
    pub fn new(entity: u32) -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        Self(now.map_or(0, |t| t.as_nanos() as u64) ^ u64::from(entity) << 32)
    }

    /// 0 to 1 (splitmix64).
    pub fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// What one of them leaves, `roll` giving a new number (0 to 1) each time.
pub fn draw(riot: bool, mut roll: impl FnMut() -> f64) -> Vec<&'static str> {
    let table = if riot { &RIOT } else { &OFFICER };
    table
        .iter()
        .filter(|(_, chance)| roll() < *chance)
        .map(|(item, _)| *item)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gear_sometimes_and_a_drink_rarely() {
        assert_eq!(draw(false, || 0.0), [BATON, KEPI, SCHMEG, BEER]);
        assert_eq!(draw(false, || 0.05), [BATON, KEPI]);
        assert_eq!(draw(true, || 0.05), [RIOT_BATON, RIOT_HELMET]);
        assert!(draw(true, || 0.5).is_empty());
    }

    #[test]
    fn about_one_baton_in_seven_officers() {
        let mut dice = Dice(1);
        let batons = (0..10_000)
            .filter(|_| draw(false, || dice.roll()).contains(&BATON))
            .count();
        assert!((1300..1700).contains(&batons), "{batons}");
    }
}
