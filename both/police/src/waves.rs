//! Reinforcements against a player who keeps hitting officers, without the
//! world: their count, the waves it calls and when they forget ([`Fury`]).
//! Time is counted in server ticks.
use crate::patrol::TICKS_PER_SECOND;
use std::collections::{HashMap, VecDeque};

/// A killed officer counts for this many blows.
pub const KILL: u32 = 3;
/// The blows that call the first waves, and each wave's officers.
const FIRST: [(u32, usize); 4] = [(3, 2), (8, 3), (15, 4), (25, 6)];
/// Then a van of riot police, this many of them, every this many blows.
const RIOT: usize = 6;
const EVERY_BLOWS: u32 = 12;
/// Without a blow this long, all is forgotten.
pub const FORGET: u64 = 60 * TICKS_PER_SECOND;
/// A wave comes this long after its call, at the soonest and at the latest.
const SOONEST: u64 = 5 * TICKS_PER_SECOND;
const LATEST: u64 = 10 * TICKS_PER_SECOND;

/// Said as each wave comes, graver each time.
const LINES: [[&str; 3]; 5] = [
    [
        "Renforts demandés !",
        "Central, on a un agité. Envoyez deux collègues.",
        "Vous voulez jouer ? On appelle les copains.",
    ],
    [
        "Deuxième équipe en route. Ça commence à bien faire !",
        "Outrage et rébellion : on double la mise.",
        "Posez ça tout de suite, la suite arrive en courant !",
    ],
    [
        "Alerte générale au commissariat !",
        "Même le stagiaire a mis ses chaussures de course.",
        "Là, ce n'est plus drôle du tout.",
    ],
    [
        "Brigade anti-émeute engagée. Dernier avertissement !",
        "Le commissaire a reposé son café. Vous êtes prévenu.",
        "Toutes les unités, toutes !",
    ],
    [
        "Les CRS sont en route. On vous avait prévenu.",
        "Un minibus de CRS quitte la caserne. Ils ont sauté le dessert pour vous.",
        "Le préfet a dit oui. Les CRS n'attendaient que ça.",
    ],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wave {
    /// 0 for the first one.
    pub rank: usize,
    pub officers: usize,
    /// Riot police, in a van.
    pub riot: bool,
}

impl Wave {
    fn nth(rank: usize) -> Self {
        let first = FIRST.get(rank).map(|&(_, officers)| officers);
        Self {
            rank,
            officers: first.unwrap_or(RIOT),
            riot: first.is_none(),
        }
    }

    /// The blows that call it.
    fn blows(self) -> u32 {
        match FIRST.get(self.rank) {
            Some(&(blows, _)) => blows,
            None => FIRST[FIRST.len() - 1].0 + EVERY_BLOWS * (self.rank - FIRST.len() + 1) as u32,
        }
    }

    pub fn line(self, seed: u64) -> &'static str {
        let lines = &LINES[self.rank.min(LINES.len() - 1)];
        lines[seed as usize % lines.len()]
    }
}

#[derive(Default)]
struct Count {
    blows: u32,
    last: u64,
    /// Waves called so far.
    called: usize,
    /// Called and not there yet, each from its tick.
    due: VecDeque<(u64, Wave)>,
}

/// By player: what they did to the officers lately.
#[derive(Default)]
pub struct Fury {
    counts: HashMap<u128, Count>,
}

impl Fury {
    /// `player` strikes an officer at `now`, worth `blows`.
    pub fn strike(&mut self, player: u128, now: u64, blows: u32) {
        let count = self.counts.entry(player).or_default();
        if now.saturating_sub(count.last) >= FORGET {
            *count = Count::default();
        }
        count.blows += blows;
        count.last = now;
        while count.blows >= Wave::nth(count.called).blows() {
            let delay = SOONEST + (now + player as u64) % (LATEST - SOONEST + 1);
            count.due.push_back((now + delay, Wave::nth(count.called)));
            count.called += 1;
        }
    }

    /// The wave for `player` that is to come at `now`, if any.
    pub fn due(&self, player: u128, now: u64) -> Option<Wave> {
        let &(at, wave) = self.counts.get(&player)?.due.front()?;
        (now >= at).then_some(wave)
    }

    /// `player`'s wave from [`Fury::due`] has come.
    pub fn sent(&mut self, player: u128) {
        if let Some(count) = self.counts.get_mut(&player) {
            count.due.pop_front();
        }
    }

    pub fn players(&self) -> Vec<u128> {
        self.counts.keys().copied().collect()
    }

    /// The waves called against `player` so far.
    pub fn called(&self, player: u128) -> u32 {
        self.counts.get(&player).map_or(0, |c| c.called as u32)
    }

    /// Dead, gone or arrested.
    pub fn forget(&mut self, player: u128) {
        self.counts.remove(&player);
    }

    /// Forgets those who stopped long enough ago.
    pub fn tidy(&mut self, now: u64) {
        self.counts
            .retain(|_, c| now.saturating_sub(c.last) < FORGET);
    }

    pub fn clear(&mut self) {
        self.counts.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALEX: u128 = 1;

    /// Every wave come by `now`.
    fn waves(fury: &mut Fury, now: u64) -> Vec<(usize, usize)> {
        std::iter::from_fn(|| {
            let wave = fury.due(ALEX, now)?;
            fury.sent(ALEX);
            Some((wave.rank, wave.officers))
        })
        .collect()
    }

    #[test]
    fn more_blows_more_waves() {
        let mut fury = Fury::default();
        let mut got = Vec::new();
        for blow in 1..=61u32 {
            let now = u64::from(blow) * 20;
            fury.strike(ALEX, now, 1);
            for wave in waves(&mut fury, now + LATEST) {
                got.push((blow, wave.1));
            }
        }
        assert_eq!(
            got,
            [(3, 2), (8, 3), (15, 4), (25, 6), (37, 6), (49, 6), (61, 6)]
        );
    }

    #[test]
    fn the_waves_called_are_counted_until_forgotten() {
        let mut fury = Fury::default();
        fury.strike(1, 0, 2);
        assert_eq!(fury.called(1), 0);
        fury.strike(1, 1, 6);
        assert_eq!((fury.called(1), fury.called(2)), (2, 0));
        fury.forget(1);
        assert_eq!(fury.called(1), 0);
    }

    #[test]
    fn a_wave_comes_five_to_ten_seconds_later_and_only_once() {
        let mut fury = Fury::default();
        fury.strike(ALEX, 100, KILL);
        assert_eq!(fury.due(ALEX, 100 + SOONEST - 1), None);
        assert_eq!(waves(&mut fury, 100 + LATEST), [(0, 2)]);
        assert!(waves(&mut fury, 100 + FORGET).is_empty());
        // Nothing more without a new blow.
        fury.strike(ALEX, 200, 1);
        assert!(waves(&mut fury, 200 + LATEST).is_empty());
    }

    #[test]
    fn a_minute_without_a_blow_or_forgotten_starts_over() {
        let mut fury = Fury::default();
        fury.strike(ALEX, 0, 2);
        fury.tidy(FORGET - 1);
        fury.strike(ALEX, FORGET - 1, 1);
        assert_eq!(waves(&mut fury, FORGET + LATEST), [(0, 2)]);
        fury.strike(ALEX, 2 * FORGET, 2);
        assert!(waves(&mut fury, 2 * FORGET + LATEST).is_empty());
        fury.strike(ALEX, 2 * FORGET + 1, 1);
        fury.forget(ALEX);
        assert!(waves(&mut fury, 2 * FORGET + 1 + LATEST).is_empty());
        assert!(fury.players().is_empty());
        fury.strike(ALEX, 0, 3);
        fury.tidy(FORGET);
        assert!(fury.players().is_empty());
    }

    #[test]
    fn the_riot_police_come_after_the_first_waves() {
        let riot: Vec<bool> = (0..7).map(|rank| Wave::nth(rank).riot).collect();
        assert_eq!(riot, [false, false, false, false, true, true, true]);
    }

    #[test]
    fn graver_lines_then_the_last_ones() {
        assert_eq!(Wave::nth(0).line(0), "Renforts demandés !");
        assert_eq!(Wave::nth(4).line(1), Wave::nth(9).line(1));
        assert_ne!(Wave::nth(0).line(1), Wave::nth(1).line(1));
    }
}
