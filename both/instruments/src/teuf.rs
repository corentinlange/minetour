//! The "teuf": how hot a band is, 0 to 100, worked out by the server once a
//! second and shown to its players as a little bar.
//!
//! What it heads for, with `n` players playing, their mean chance of a
//! wrong note `w` (reading a tune makes it much higher) and their
//! instruments' mean tone tier `t` (0 Normal to 4 Legendary):
//!
//! ```text
//! 100 × (1 − e^(−n / 2.5)) × max(0, 1 − w / 0.5) × (0.7 + 0.075 × t)
//! ```
//!
//! More players warm it up the most (1: 33, 2: 55, 3: 70, 4: 80, 6: 91
//! with the best instruments); wrong notes and poor instruments cool it.
//! Each second it moves 15 % of the way to that, so it never jumps.
use crate::instrument::Quality;

/// Players at which the band gets 63 % of what more of them would give.
const SIZE: f64 = 2.5;
/// A rate of wrong notes this high leaves nothing.
const WRONG: f64 = 0.5;
/// Each second, the share of the way to the target it moves.
const EASE: f64 = 0.15;

/// The teuf a band heads for.
pub fn target(players: &[Quality]) -> f64 {
    if players.is_empty() {
        return 0.0;
    }
    let n = players.len() as f64;
    let wrong = players.iter().map(|q| q.wrong).sum::<f64>() / n;
    let tier = players.iter().map(|q| f64::from(q.tier)).sum::<f64>() / n;
    let size = 1.0 - (-n / SIZE).exp();
    let accuracy = (1.0 - wrong / WRONG).max(0.0);
    let tone = 0.7 + 0.075 * tier;
    (100.0 * size * accuracy * tone).clamp(0.0, 100.0)
}

/// One second later.
pub fn eased(teuf: f64, target: f64) -> f64 {
    teuf + (target - teuf) * EASE
}

/// What the bar says.
pub fn label(teuf: u8) -> &'static str {
    match teuf {
        0..25 => "calme",
        25..50 => "ambiance",
        50..75 => "ça chauffe",
        _ => "TEUF !",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::{Rarity, Wear};

    fn band(n: usize, rarity: Rarity) -> Vec<Quality> {
        vec![Quality::of(rarity, 0, 0, Wear::Fine); n]
    }

    #[test]
    fn more_and_better_players_make_more_teuf() {
        let best = |n| target(&band(n, Rarity::Legendary)).round() as u8;
        assert_eq!(
            [best(1), best(2), best(3), best(4), best(6)],
            [33, 55, 70, 80, 91]
        );
        assert_eq!(label(best(4)), "TEUF !");
        let normal = target(&band(6, Rarity::Normal));
        assert!((45.0..50.0).contains(&normal), "{normal}");
        assert_eq!(target(&[]), 0.0);
    }

    #[test]
    fn readers_cool_it_down() {
        let mut players = band(4, Rarity::Rare);
        let before = target(&players);
        players[0] = players[0].reading();
        let after = target(&players);
        assert!(after < before - 8.0, "{before} {after}");
    }

    #[test]
    fn it_moves_smoothly() {
        let mut teuf = 0.0;
        teuf = eased(teuf, 80.0);
        assert!((teuf - 12.0).abs() < 1e-9);
        for _ in 0..30 {
            teuf = eased(teuf, 80.0);
        }
        assert!(teuf > 79.0 && teuf <= 80.0);
        assert_eq!(label(0), "calme");
        assert_eq!(label(30), "ambiance");
        assert_eq!(label(60), "ça chauffe");
    }
}
