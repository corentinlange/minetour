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
/// A band that stops keeps its teuf this long, to start the next tune with;
/// then it falls by `COOLING` each second.
pub const HOLD: i64 = 10 * 20;
pub const COOLING: f64 = 0.8;
/// Each other tune a musician played lately, out of the last `VARIETY`.
pub const PER_TUNE: f64 = 0.1;
pub const VARIETY: usize = 4;
/// A tune counts once played this long, and until nothing was played for this
/// long.
pub const PLAYED: i64 = 30 * 20;
pub const FORGOTTEN: i64 = 20 * 60 * 20;
/// How many bars a musician's accuracy looks back.
pub const ACCURACY_BARS: i64 = 8;
/// The factor of each drunkenness level, from sober: a beer or two help, from
/// the fourth on they spoil it. Nobody gets past the last.
pub const DRUNK: [f64; 9] = [1.0, 1.25, 1.4, 1.2, 0.9, 0.7, 0.5, 0.35, 0.25];
/// One beer more is one level up. The first level lasts this many ticks (5
/// minutes), each one above it `SOBERING_MORE` longer than the one below.
pub const SOBERING: i64 = 5 * 60 * 20;
pub const SOBERING_MORE: i64 = 60 * 20;
/// From the level after this one, a beer makes one dizzy, this many ticks more
/// each time.
pub const DIZZY_FROM: u32 = 3;
pub const DIZZY: u32 = 10 * 20;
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
    /// How many other tunes they played lately.
    pub others: usize,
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
    let others: usize = musicians.iter().map(|m| m.others.min(VARIETY)).sum();
    let change = 1.0 + PER_TUNE * others as f64 / n;
    let sky = 1.0 + PER_FIREWORK * fireworks.min(FIREWORKS) as f64;
    BASE * played * band * crowd * sky * change * (TONE + PER_TIER * tier)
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

/// Ticks from drunkenness `level` to sober.
fn sobering(level: u32) -> i64 {
    let n = i64::from(level);
    n * SOBERING + n * (n - 1) / 2 * SOBERING_MORE
}

/// What a beer that took them to `level` tells its drinker, sober in `left`
/// ticks.
pub fn beer_line(level: u32, left: i64) -> String {
    let said = match level {
        0 | 1 => "Ça met en jambes",
        2 => "Pile ce qu'il faut",
        3 => "Une de plus et ça se gâte",
        4 => "Celle de trop",
        5 => "Tu vois deux trombones",
        6 => "Ton instrument est à l'envers",
        7 => "Tu joues un autre morceau que les autres",
        _ => "Même la bière a honte",
    };
    let percent = ((drunk_factor(level) - 1.0) * 100.0).round();
    let sign = if percent < 0.0 { "−" } else { "+" };
    let minutes = (left + 60 * 20 - 1) / (60 * 20);
    format!(
        "{said} : teuf {sign}{} %, sobre dans {minutes} min",
        percent.abs()
    )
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

/// What is left of a band's `teuf`, `ticks` after it stopped.
pub fn kept(teuf: f64, ticks: i64) -> f64 {
    teuf * COOLING.powf((ticks - HOLD).max(0) as f64 / 20.0)
}

/// What a player played lately, and how hot the last band was.
#[derive(Default)]
struct Recent {
    /// Session, tune and ticks played, the latest last.
    runs: Vec<(u32, usize, i64)>,
    teuf: f64,
    at: i64,
}

/// What each player played lately, by UUID. Kept in memory only.
#[derive(Default)]
pub struct Lately(HashMap<u128, Recent>);

impl Lately {
    /// Once a second of playing: in session `session`, whose players earn
    /// this `teuf`.
    pub fn plays(&mut self, uuid: u128, session: u32, tune: usize, teuf: f64, now: i64) {
        let recent = self.0.entry(uuid).or_default();
        if now - recent.at > FORGOTTEN {
            recent.runs.clear();
        }
        (recent.teuf, recent.at) = (teuf, now);
        if let Some(run) = recent.runs.last_mut().filter(|r| r.0 == session) {
            run.2 += 20;
            return;
        }
        recent.runs.retain(|r| r.2 >= PLAYED);
        let old = recent.runs.len().saturating_sub(VARIETY);
        recent.runs.drain(..old);
        recent.runs.push((session, tune, 20));
    }

    /// How many other tunes than `tune`, which they play in `session`, they
    /// played lately.
    pub fn others(&self, uuid: u128, session: u32, tune: usize, now: i64) -> usize {
        let Some(recent) = self.0.get(&uuid).filter(|r| now - r.at <= FORGOTTEN) else {
            return 0;
        };
        let before = recent.runs.iter().rev();
        let mut tunes: Vec<usize> = before
            .filter(|r| r.0 != session && r.2 >= PLAYED)
            .take(VARIETY)
            .map(|r| r.1)
            .filter(|t| *t != tune)
            .collect();
        tunes.sort_unstable();
        tunes.dedup();
        tunes.len()
    }

    /// The teuf they bring to a band they start or join.
    pub fn brings(&self, uuid: u128, now: i64) -> f64 {
        self.0.get(&uuid).map_or(0.0, |r| kept(r.teuf, now - r.at))
    }
}

/// How drunk each player is, by UUID: up a level with each beer, down one
/// level after the other. Kept in memory only.
#[derive(Default)]
pub struct Drinks {
    /// The tick they are sober at.
    sober: HashMap<u128, i64>,
}

impl Drinks {
    /// A beer: how drunk they are now, and the ticks until they are sober.
    pub fn drank(&mut self, uuid: u128, now: i64) -> (u32, i64) {
        let level = (self.level(uuid, now) + 1).min(DRUNK.len() as u32 - 1);
        self.sober.insert(uuid, now + sobering(level));
        (level, sobering(level))
    }

    pub fn level(&self, uuid: u128, now: i64) -> u32 {
        let left = self.sober.get(&uuid).map_or(0, |at| at - now);
        let most = DRUNK.len() as u32 - 1;
        (0..most).find(|n| sobering(*n) >= left).unwrap_or(most)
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
            others: 0,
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
    fn a_band_keeps_its_teuf_a_moment() {
        assert_eq!(kept(100.0, 5), 100.0);
        assert_eq!(kept(100.0, HOLD), 100.0);
        assert!((kept(100.0, HOLD + 20) - 80.0).abs() < 1e-9);
        assert!(kept(100.0, HOLD + 10 * 20) < 11.0);
    }

    #[test]
    fn a_change_of_tune_pays() {
        let mut lately = Lately::default();
        let mut now = 0;
        let mut play = |lately: &mut Lately, session, tune, seconds| {
            let others = lately.others(1, session, tune, now);
            for _ in 0..seconds {
                now += 20;
                lately.plays(1, session, tune, 50.0, now);
            }
            (others, lately.others(1, session, tune, now))
        };
        assert_eq!(play(&mut lately, 1, 7, 60), (0, 0));
        // The same one again, then others.
        assert_eq!(play(&mut lately, 2, 7, 60), (0, 0));
        assert_eq!(play(&mut lately, 3, 8, 60), (1, 1));
        assert_eq!(play(&mut lately, 4, 9, 10), (2, 2));
        // The last one was too short to count.
        assert_eq!(play(&mut lately, 5, 7, 60), (1, 1));
        for (session, tune) in [(6, 1), (7, 2), (8, 3), (9, 4)] {
            play(&mut lately, session, tune, 60);
        }
        assert_eq!(play(&mut lately, 10, 5, 60), (4, 4));
        // One tune over and over: nothing left.
        for session in 11..15 {
            play(&mut lately, session, 5, 60);
        }
        assert_eq!(play(&mut lately, 15, 5, 60), (0, 0));
        assert_eq!(lately.others(1, 99, 7, now), 1);
        assert_eq!(lately.others(1, 99, 7, now + FORGOTTEN + 1), 0);
        assert_eq!(lately.brings(1, now), 50.0);
        assert_eq!(lately.brings(2, now), 0.0);
        let mut varied = band(4, 1.0, 0, 3);
        varied[0].others = 4;
        varied[1].others = 4;
        let plain = target(&band(4, 1.0, 0, 3), 0, 0);
        assert!((target(&varied, 0, 0) / plain - 1.2).abs() < 1e-9);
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
        assert!(drunk_factor(2) > drunk_factor(1) && drunk_factor(1) > 1.0);
        // Too many: worse than sober, and worse with each.
        for level in 4..9 {
            assert!(drunk_factor(level) < drunk_factor(level - 1).min(1.0));
        }
        assert_eq!(drunk_factor(50), drunk_factor(8));
        assert_eq!(drunk_wrong(2), 0.0);
        assert!((drunk_wrong(4) - 0.1).abs() < 1e-9);
        let mut drinks = Drinks::default();
        assert_eq!(drinks.drank(7, 0), (1, SOBERING));
        assert_eq!(drinks.drank(7, 100).0, 2);
        assert_eq!(drinks.level(7, 200), 2);
        let down = 100 + SOBERING + SOBERING_MORE;
        assert_eq!(drinks.level(7, down - 1), 2);
        assert_eq!(drinks.level(7, down), 1);
        assert_eq!(drinks.level(7, down + SOBERING), 0);
        assert_eq!(drinks.level(8, 0), 0);
        // Each beer stays longer than the one before, up to a point.
        let minutes: Vec<i64> = (0..10).map(|_| drinks.drank(9, 0).1 / 1200).collect();
        assert_eq!(minutes, [5, 11, 18, 26, 35, 45, 56, 68, 68, 68]);
        assert_eq!(drinks.level(9, 0), 8);
        let line = beer_line(5, 35 * 1200 - 5);
        assert_eq!(
            line,
            "Tu vois deux trombones : teuf −30 %, sobre dans 35 min"
        );
        assert!(beer_line(2, 11 * 1200).contains("teuf +40 %"));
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
