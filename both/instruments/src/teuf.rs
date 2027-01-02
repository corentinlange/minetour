//! The "teuf": how hot a band is, with no top, worked out by the server
//! once a second and shown to its players.
//!
//! What it heads for:
//!
//! ```text
//! 10 × Σ musicians [ accuracy^1.5 × drunk ] × (1 + 0.1 × musicians)
//!    × (1 + 0.05 × dancers) × (0.85 + 0.05 × mean tone tier)
//!    × (1 + 0.1 × fireworks)
//! ```
//!
//! - `accuracy`, 0 to 1: the share of a musician's notes that came out right
//!   over the last 8 bars (what their instrument gives until they played
//!   any). To the power 1.5: precision pays.
//! - `drunk`: a little tipsy plays better, too drunk worse ([`DRUNK`]).
//! - `musicians`: the bigger the band, the more each one counts.
//! - `dancers`: players and listeners dancing within 16 blocks.
//! - `fireworks`: those that burst above the band in the last 20 s, 5 at
//!   most; a rocket with no star doesn't count.
//! - tone tier: the instruments, 0 Normal to 4 Legendary.
//!
//! One perfect sober musician with a Rare instrument makes 11, four make 56,
//! eight a little tipsy with ten dancers about 300. Each second it moves 15 %
//! of the way to that, so it never jumps.
use std::collections::HashMap;

/// What one musician is worth, perfect and sober.
pub const BASE: f64 = 10.0;
/// What each musician adds to the band's worth, as a share.
pub const PER_MUSICIAN: f64 = 0.1;
/// What each dancer adds, as a share.
pub const PER_DANCER: f64 = 0.05;
/// From this teuf on, the players standing by a band dance.
pub const DANCE_FROM: u32 = 20;
/// Dancers this close to a musician count.
pub const DANCE_RANGE: f64 = 16.0;
/// What each firework adds, as a share, how many count at once and for how
/// many ticks; and how far from a musician, as the map sees it.
pub const PER_FIREWORK: f64 = 0.1;
pub const FIREWORKS: usize = 5;
pub const FIREWORK_TICKS: i64 = 20 * 20;
pub const FIREWORK_RANGE: f64 = 32.0;
/// The instruments' factor: this, plus `PER_TIER` for each tone tier.
pub const TONE: f64 = 0.85;
pub const PER_TIER: f64 = 0.05;
/// Each second, the share of the way to the target it moves.
pub const EASE: f64 = 0.15;
/// How many bars a musician's accuracy looks back.
pub const ACCURACY_BARS: i64 = 8;
/// The factor of each drunkenness level, from sober; past the last, the last.
pub const DRUNK: [f64; 5] = [1.0, 1.25, 1.4, 1.3, 1.1];
/// One beer more is one level up; it goes down a level after this many
/// ticks (5 minutes).
pub const SOBERING: i64 = 5 * 60 * 20;
/// From this level on, each level more adds this chance of a wrong note.
pub const DRUNK_WRONG_FROM: u32 = 2;
pub const DRUNK_WRONG: f64 = 0.05;

/// A musician as the teuf counts them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Musician {
    /// Their share of right notes lately, 0 to 1.
    pub accuracy: f64,
    pub drunk: u32,
    /// Their instrument's tone tier, 0 to 4.
    pub tier: u8,
}

/// The teuf a band heads for.
pub fn target(musicians: &[Musician], dancers: usize, fireworks: usize) -> f64 {
    if musicians.is_empty() {
        return 0.0;
    }
    let n = musicians.len() as f64;
    let played: f64 = musicians
        .iter()
        .map(|m| m.accuracy.clamp(0.0, 1.0).powf(1.5) * drunk_factor(m.drunk))
        .sum();
    let tier = musicians.iter().map(|m| f64::from(m.tier)).sum::<f64>() / n;
    let band = 1.0 + PER_MUSICIAN * n;
    let crowd = 1.0 + PER_DANCER * dancers as f64;
    let sky = 1.0 + PER_FIREWORK * fireworks.min(FIREWORKS) as f64;
    BASE * played * band * crowd * sky * (TONE + PER_TIER * tier)
}

/// Whether a firework that burst at `at` is one a musician at `place` sees:
/// however high it went.
pub fn lights(at: [f64; 3], place: [f64; 3]) -> bool {
    (at[0] - place[0]).hypot(at[2] - place[2]) <= FIREWORK_RANGE
}

/// How drunkenness `level` changes how a musician plays.
pub fn drunk_factor(level: u32) -> f64 {
    DRUNK[(level as usize).min(DRUNK.len() - 1)]
}

/// The chance of a wrong note drunkenness `level` adds.
pub fn drunk_wrong(level: u32) -> f64 {
    f64::from(level.saturating_sub(DRUNK_WRONG_FROM)) * DRUNK_WRONG
}

/// One second later.
pub fn eased(teuf: f64, target: f64) -> f64 {
    teuf + (target - teuf) * EASE
}

/// The teuf as shown and kept: a whole number.
pub fn whole(teuf: f64) -> u32 {
    teuf.round().clamp(0.0, f64::from(u32::MAX)) as u32
}

/// The levels of teuf: from how much, and what the bar says.
pub const LEVELS: [(u32, &str); 18] = [
    (0, "calme"),
    (10, "on s'échauffe"),
    (20, "apéro syndical"),
    (30, "bonne ambiance"),
    (40, "ça groove"),
    (50, "préavis de teuf"),
    (65, "ça envoie"),
    (80, "grosse ambiance"),
    (90, "la teuf a commencé ?"),
    (100, "TEUF !"),
    (130, "RETAILLEAU ARRIVE !"),
    (160, "TEUF DE QUARTIER !"),
    (200, "TEUF DE OUF !"),
    (300, "49.3 SUR LA TEUF !"),
    (400, "PASCAL PRAUD PARLE DE VOUS !"),
    (500, "TEUF LÉGENDAIRE !"),
    (750, "EN BOUCLE SUR CNEWS !"),
    (1000, "TEUF DU SIÈCLE !"),
];

/// Which of the [`LEVELS`] `teuf` is at.
pub fn level(teuf: u32) -> usize {
    LEVELS
        .iter()
        .rposition(|(from, _)| *from <= teuf)
        .unwrap_or(0)
}

/// What the bar says.
pub fn label(teuf: u32) -> &'static str {
    LEVELS[level(teuf)].1
}

/// How far `teuf` is into its level, 0 to 1; the last one is full.
pub fn progress(teuf: u32) -> f32 {
    let at = level(teuf);
    let from = LEVELS[at].0;
    LEVELS
        .get(at + 1)
        .map_or(1.0, |(next, _)| (teuf - from) as f32 / (next - from) as f32)
}

/// How drunk each player is, by UUID: up a level with each beer, down one
/// every `SOBERING` ticks. Kept in memory only.
#[derive(Default)]
pub struct Drinks {
    /// Their level and the tick it was last set.
    levels: HashMap<u128, (u32, i64)>,
}

impl Drinks {
    pub fn drank(&mut self, uuid: u128, now: i64) {
        let level = self.level(uuid, now);
        self.levels.insert(uuid, (level + 1, now));
    }

    pub fn level(&self, uuid: u128, now: i64) -> u32 {
        let Some((level, at)) = self.levels.get(&uuid) else {
            return 0;
        };
        let gone = ((now - at) / SOBERING).clamp(0, i64::from(u32::MAX)) as u32;
        level.saturating_sub(gone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band(n: usize, accuracy: f64, drunk: u32, tier: u8) -> Vec<Musician> {
        let one = Musician {
            accuracy,
            drunk,
            tier,
        };
        vec![one; n]
    }

    #[test]
    fn the_sizes_corentin_asked_for() {
        // One perfect sober musician with a Rare instrument.
        assert_eq!(whole(target(&band(1, 1.0, 0, 3), 0, 0)), 11);
        // Four of them.
        assert_eq!(whole(target(&band(4, 1.0, 0, 3), 0, 0)), 56);
        // Eight a little tipsy, ten dancing.
        let party = target(&band(8, 1.0, 2, 3), 10, 0);
        assert!(party > 250.0, "{party}");
        assert_eq!(target(&[], 5, 0), 0.0);
        let lit = |n| whole(target(&band(4, 1.0, 0, 3), 0, n));
        assert_eq!((lit(1), lit(5), lit(50)), (62, 84, 84));
        assert!(lights([30.0, 110.0, 0.0], [0.0, 64.0, 0.0]));
        assert!(!lights([33.0, 64.0, 0.0], [0.0, 64.0, 0.0]));
    }

    #[test]
    fn no_top() {
        let mut last = 0.0;
        for n in [1, 4, 8, 16, 32] {
            let teuf = target(&band(n, 1.0, 2, 4), 2 * n, 0);
            assert!(teuf > last);
            last = teuf;
        }
        assert!(last > 1000.0, "{last}");
        assert_eq!(whole(1234.4), 1234);
    }

    #[test]
    fn wrong_notes_cost_more_than_their_share() {
        let right = target(&band(4, 1.0, 0, 2), 0, 0);
        let half = target(&band(4, 0.5, 0, 2), 0, 0);
        assert!((half / right - 0.5f64.powf(1.5)).abs() < 1e-9);
    }

    #[test]
    fn a_little_drunk_is_best() {
        let factors: Vec<f64> = (0..6).map(drunk_factor).collect();
        assert_eq!(factors, [1.0, 1.25, 1.4, 1.3, 1.1, 1.1]);
        assert_eq!(drunk_wrong(2), 0.0);
        assert!((drunk_wrong(4) - 0.1).abs() < 1e-9);
        let mut drinks = Drinks::default();
        drinks.drank(7, 0);
        drinks.drank(7, 100);
        assert_eq!(drinks.level(7, 200), 2);
        assert_eq!(drinks.level(7, 100 + SOBERING), 1);
        drinks.drank(7, 100 + SOBERING);
        assert_eq!(drinks.level(7, 100 + SOBERING), 2);
        assert_eq!(drinks.level(7, 100 + 4 * SOBERING), 0);
        assert_eq!(drinks.level(8, 0), 0);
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
    }

    #[test]
    fn each_level_has_its_name_and_fills_up_to_the_next() {
        assert!(LEVELS.is_sorted_by(|a, b| a.0 < b.0));
        assert_eq!(label(0), "calme");
        assert_eq!(label(32), "bonne ambiance");
        assert_eq!(label(89), "grosse ambiance");
        assert_eq!(label(450), "PASCAL PRAUD PARLE DE VOUS !");
        assert_eq!(label(100), "TEUF !");
        assert_eq!(label(5000), "TEUF DU SIÈCLE !");
        assert_eq!(progress(0), 0.0);
        assert_eq!(progress(35), 0.5);
        assert_eq!(progress(40), 0.0);
        assert_eq!(progress(5000), 1.0);
    }
}
