//! A vehicle's quality, one to five stars, drawn when it is first placed:
//! the worse it is, the more often its engine won't start.

pub const WORST: u8 = 1;
pub const BEST: u8 = 5;

/// How often a start fails, by quality.
const FAILS: [f64; 5] = [0.35, 0.20, 0.10, 0.05, 0.02];

/// How many vehicles in a hundred come out at each quality.
const ODDS: [u32; 5] = [25, 30, 25, 15, 5];

/// The chance, 0 to 1, that the engine coughs instead of starting.
pub fn fail_chance(quality: u8) -> f64 {
    FAILS[usize::from(quality.clamp(WORST, BEST) - 1)]
}

/// Whether a start with the draw `roll` (0 to 1) catches.
pub fn starts(quality: u8, roll: f64) -> bool {
    roll >= fail_chance(quality)
}

/// The quality the draw `roll` (0 to 1) gives.
pub fn draw(roll: f64) -> u8 {
    let total: u32 = ODDS.iter().sum();
    let mut at = roll.clamp(0.0, 0.999_999) * f64::from(total);
    for (i, odds) in ODDS.iter().enumerate() {
        at -= f64::from(*odds);
        if at < 0.0 {
            return i as u8 + 1;
        }
    }
    BEST
}

/// "★★★☆☆".
pub fn stars(quality: u8) -> String {
    let q = usize::from(quality.clamp(WORST, BEST));
    "★".repeat(q) + &"☆".repeat(usize::from(BEST) - q)
}

/// The colour its stars are shown in.
pub fn color(quality: u8) -> &'static str {
    match quality {
        0 | 1 => "red",
        2 => "gold",
        3 => "yellow",
        4 => "green",
        _ => "aqua",
    }
}

/// A number from 0 to 1, different each call.
pub fn roll() -> f64 {
    use std::hash::BuildHasher;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let bits =
        std::collections::hash_map::RandomState::new().hash_one((n, std::time::Instant::now()));
    (bits >> 11) as f64 / (1u64 << 53) as f64
}

/// A key's number: never 0, which means "no key".
pub fn new_key() -> u64 {
    loop {
        let high = (roll() * f64::from(u32::MAX)) as u64;
        let low = (roll() * f64::from(u32::MAX)) as u64;
        let k = (high << 32) | low;
        if k != 0 {
            return k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worse_the_more_it_fails() {
        assert_eq!(fail_chance(1), 0.35);
        assert_eq!(fail_chance(5), 0.02);
        for q in WORST..BEST {
            assert!(fail_chance(q) > fail_chance(q + 1));
        }
        assert!(!starts(1, 0.2));
        assert!(starts(5, 0.2));
        assert!(starts(1, 0.35));
        // Out of range, as the nearest.
        assert_eq!(fail_chance(0), fail_chance(1));
        assert_eq!(fail_chance(9), fail_chance(5));
    }

    #[test]
    fn draws_follow_the_odds() {
        assert_eq!(draw(0.0), 1);
        assert_eq!(draw(0.24), 1);
        assert_eq!(draw(0.25), 2);
        assert_eq!(draw(0.80), 4);
        assert_eq!(draw(0.97), 5);
        assert_eq!(draw(1.0), 5);
        let mut seen = [0; 5];
        for i in 0..1000 {
            seen[usize::from(draw(f64::from(i) / 1000.0)) - 1] += 1;
        }
        assert_eq!(seen, [250, 300, 250, 150, 50]);
    }

    #[test]
    fn rolls_and_keys() {
        for _ in 0..100 {
            let r = roll();
            assert!((0.0..1.0).contains(&r));
            assert_ne!(new_key(), 0);
        }
        assert_ne!(new_key(), new_key());
    }

    #[test]
    fn stars_show_the_quality() {
        assert_eq!(stars(3), "★★★☆☆");
        assert_eq!(stars(5), "★★★★★");
        assert_eq!(stars(0), "★☆☆☆☆");
    }
}
