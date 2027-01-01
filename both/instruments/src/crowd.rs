//! How much a group of players playing interests passers-by, and what it
//! earns them: pure formulas over the numbers of `config/instruments.toml`.
//!
//! The interest of a show, 0 to 1, is the product of three terms:
//! - its size: 1 − e^(−players / size_scale), so 28 % alone, 49 % for two,
//!   74 % for four, 86 % for six (with the default scale of 3);
//! - its instruments: 1 − wrong / wrong_tolerance, at least accuracy_floor,
//!   `wrong` being the players' mean chance of a wrong note (quality,
//!   Justesse, wear); so 40 % for Normal instruments, 85 % for Rare ones,
//!   100 % for Legendary ones;
//! - its slips: the wrong notes actually played in the last seconds, beyond
//!   what the instruments would give, each point of them taking
//!   slip_weight points off, down to half.
//!
//! The band's teuf warms it up: up to half of what it lacks, at 100
//! ([`warmed`]), so a party that gets going draws people by itself.
//!
//! Everyone who comes stops to listen. With a chance of
//! interest^stay_exponent they are taken: they dance with a chance of
//! √interest, else watch a while. The others listen for a moment, and may
//! still be taken when it is over.
//!
//! Tips, in caps an hour for each player: tips_peak_per_hour × size^1.5 ×
//! instruments^0.5 × slips, then less in a place played for hours, and never
//! more than tips_max_per_hour. With the defaults: about 8 an hour alone with
//! a Normal instrument, 11 with a Rare one, 47 each for four players with
//! Rare ones, 51 with Legendary ones.
use crate::config::Config;
use std::collections::VecDeque;

/// Ticks in an hour.
pub const HOUR: i64 = 20 * 3600;

/// A group of players playing, as the people around see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Show {
    pub players: usize,
    /// The players' mean chance of a wrong note.
    pub wrong: f64,
    /// The share of wrong notes among those played in the last seconds.
    pub slips: f64,
}

fn size(show: &Show, c: &Config) -> f64 {
    1.0 - (-(show.players as f64) / c.size_scale).exp()
}

fn accuracy(show: &Show, c: &Config) -> f64 {
    (1.0 - show.wrong / c.wrong_tolerance).clamp(c.accuracy_floor, 1.0)
}

fn slips(show: &Show, c: &Config) -> f64 {
    let beyond = (show.slips - show.wrong).max(0.0);
    (1.0 - c.slip_weight * beyond).max(0.5)
}

/// How much the show interests people, 0 to 1.
pub fn interest(show: &Show, c: &Config) -> f64 {
    if show.players == 0 {
        return 0.0;
    }
    size(show, c) * accuracy(show, c) * slips(show, c)
}

/// The teuf from which a band draws people the most.
const HOT: f64 = 100.0;

/// A show's interest once its band's `teuf` is counted. Tips don't feel it.
pub fn warmed(interest: f64, teuf: f64) -> f64 {
    interest + (1.0 - interest) * 0.5 * (teuf / HOT).clamp(0.0, 1.0)
}

/// What someone coming by does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Stops for a moment, a little further away.
    Curious,
    /// Stops a few blocks away, watches a while, leaves.
    Watcher,
    /// Stays and dances as long as the music goes on.
    Dancer,
}

/// The role of someone coming by a show of `interest`, from two dice
/// (0 to 1).
pub fn role(interest: f64, c: &Config, stay: f64, dance: f64) -> Role {
    if stay >= interest.powf(c.stay_exponent) {
        Role::Curious
    } else if dance < interest.sqrt() {
        Role::Dancer
    } else {
        Role::Watcher
    }
}

/// How many people always stay while the music goes on.
pub fn faithful(interest: f64, c: &Config) -> usize {
    crowd(interest, c).div_ceil(3)
}

/// How many people may be around the show at once.
pub fn crowd(interest: f64, c: &Config) -> usize {
    (2 + (c.audience_max as f64 * interest).round() as usize).min(c.audience_max)
}

/// Ticks until the next one comes: shorter for a better show.
pub fn arrival_ticks(interest: f64, c: &Config) -> i64 {
    (c.arrival_seconds * 20.0 * 1.25 / (0.25 + interest)).round() as i64
}

/// Caps an hour each player of the show earns, before the place's wear and
/// the hourly cap.
pub fn tips_per_hour(show: &Show, c: &Config) -> f64 {
    if show.players == 0 {
        return 0.0;
    }
    c.tips_peak_per_hour * size(show, c).powf(1.5) * accuracy(show, c).sqrt() * slips(show, c)
}

/// The share of tips left in a place played for `hours`.
pub fn farm_factor(hours: f64, c: &Config) -> f64 {
    let over = (hours - c.farm_free_hours).max(0.0);
    0.5f64.powf(over / c.farm_halving_hours).max(c.farm_floor)
}

/// How long a place has been played: it grows while someone plays there and
/// comes back down, half as fast, when nobody does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub hours: f64,
    pub last: i64,
}

impl Place {
    /// `now`, after playing there for `ticks` (0 when only looked at).
    pub fn played(&mut self, now: i64, ticks: i64) {
        let idle = (now - self.last - ticks).max(0) as f64 / HOUR as f64;
        self.hours = (self.hours - idle * 0.5).max(0.0) + ticks as f64 / HOUR as f64;
        self.last = now;
    }
}

/// The tips one player got in the last hour, to keep them under the cap.
#[derive(Clone, Debug, Default)]
pub struct Purse {
    times: VecDeque<i64>,
}

impl Purse {
    /// Whether one more tip fits under `max` an hour at `now`; if so, it is counted.
    pub fn take(&mut self, now: i64, max: u32) -> bool {
        while self.times.front().is_some_and(|t| now - t >= HOUR) {
            self.times.pop_front();
        }
        if self.times.len() >= max as usize {
            return false;
        }
        self.times.push_back(now);
        true
    }

    pub fn is_empty(&self) -> bool {
        self.times.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::{Quality, Rarity, Wear};

    fn wrong(rarity: Rarity, wear: Wear) -> f64 {
        Quality::of(rarity, 0, 0, wear).wrong
    }

    fn show(players: usize, rarity: Rarity) -> Show {
        let wrong = wrong(rarity, Wear::Fine);
        Show {
            players,
            wrong,
            slips: wrong,
        }
    }

    #[test]
    fn more_players_and_better_instruments_interest_more() {
        let c = Config::default();
        let mut last = 0.0;
        for players in 1..=8 {
            let now = interest(&show(players, Rarity::Rare), &c);
            assert!(now > last);
            last = now;
        }
        let mut last = 0.0;
        for rarity in Rarity::ALL {
            let now = interest(&show(3, rarity), &c);
            assert!(now > last);
            last = now;
        }
        assert_eq!(interest(&show(0, Rarity::Legendary), &c), 0.0);
        assert!(interest(&show(50, Rarity::Legendary), &c) <= 1.0);
    }

    #[test]
    fn alone_or_two_few_stop_a_good_group_keeps_many() {
        let c = Config::default();
        let stays = |s: Show| interest(&s, &c).powf(c.stay_exponent);
        assert!(stays(show(1, Rarity::Normal)) < 0.15);
        assert!(stays(show(2, Rarity::Normal)) < 0.25);
        assert!(stays(show(1, Rarity::Legendary)) < 0.3);
        assert!(stays(show(4, Rarity::Rare)) > 0.4);
        assert!(stays(show(6, Rarity::Legendary)) > 0.7);
        // The crowd allowed grows with the interest, within the cap.
        assert_eq!(crowd(0.0, &c), 2);
        assert_eq!(crowd(1.0, &c), c.audience_max);
        assert!(arrival_ticks(1.0, &c) < arrival_ticks(0.1, &c));
    }

    #[test]
    fn four_beginners_get_a_crowd_going() {
        let c = Config::default();
        let wrong = wrong(Rarity::Normal, Wear::VeryDented);
        let band = Show {
            players: 4,
            wrong,
            slips: wrong,
        };
        let cold = interest(&band, &c);
        let warm = warmed(cold, 30.0);
        assert!(arrival_ticks(warm, &c) < 10 * 20);
        assert!(crowd(warm, &c) >= 7, "{}", crowd(warm, &c));
        assert!(warmed(cold, 100.0) > warm);
        assert_eq!(warmed(cold, 0.0), cold);
        assert_eq!(warmed(cold, 1000.0), warmed(cold, 100.0));
        assert!(warmed(1.0, 1000.0) <= 1.0);
    }

    #[test]
    fn the_dice_give_each_role() {
        let c = Config::default();
        assert_eq!(role(0.5, &c, 0.99, 0.0), Role::Curious);
        assert_eq!(role(0.5, &c, 0.0, 0.1), Role::Dancer);
        assert_eq!(role(0.5, &c, 0.0, 0.9), Role::Watcher);
        assert_eq!(role(0.0, &c, 0.0, 0.0), Role::Curious);
    }

    #[test]
    fn someone_always_stays_but_not_the_whole_crowd() {
        let c = Config::default();
        for interest in [0.0, 0.1, 0.5, 1.0] {
            assert!(faithful(interest, &c) >= 1);
            assert!(faithful(interest, &c) < crowd(interest, &c));
        }
    }

    #[test]
    fn a_streak_of_wrong_notes_puts_people_off_for_a_while() {
        let c = Config::default();
        let good = show(4, Rarity::Rare);
        let bad = Show { slips: 0.3, ..good };
        assert!(interest(&bad, &c) < interest(&good, &c) * 0.7);
        assert!(interest(&bad, &c) >= interest(&good, &c) * 0.5);
        // Fewer slips than the instruments would give cost nothing.
        let lucky = Show { slips: 0.0, ..good };
        assert_eq!(interest(&lucky, &c), interest(&good, &c));
    }

    #[test]
    fn tips_match_the_economy_aimed_at() {
        let c = Config::default();
        let solo = tips_per_hour(&show(1, Rarity::Normal), &c);
        assert!((5.0..=10.0).contains(&solo), "{solo}");
        // A new player's very dented first instrument earns a little less.
        let dented = wrong(Rarity::Normal, Wear::VeryDented);
        let starter = Show {
            players: 1,
            wrong: dented,
            slips: dented,
        };
        assert!(tips_per_hour(&starter, &c) < solo);
        assert!(tips_per_hour(&starter, &c) > 2.0);
        for rarity in [Rarity::Rare, Rarity::Epic, Rarity::Legendary] {
            let four = tips_per_hour(&show(4, rarity), &c);
            assert!((40.0..=60.0).contains(&four), "{rarity:?}: {four}");
        }
        assert!(tips_per_hour(&show(1, Rarity::Rare), &c) < 15.0);
        assert!(tips_per_hour(&show(12, Rarity::Legendary), &c) <= c.tips_peak_per_hour);
        assert_eq!(tips_per_hour(&show(0, Rarity::Rare), &c), 0.0);
    }

    #[test]
    fn a_place_played_for_hours_gives_less() {
        let c = Config::default();
        assert_eq!(farm_factor(0.5, &c), 1.0);
        assert_eq!(farm_factor(1.0, &c), 1.0);
        assert!((farm_factor(2.0, &c) - 0.5).abs() < 1e-9);
        assert!((farm_factor(3.0, &c) - 0.25).abs() < 1e-9);
        assert_eq!(farm_factor(100.0, &c), c.farm_floor);
        // Three hours of playing, then three of rest: half of it is forgotten.
        let mut place = Place::default();
        for second in 1..=3 * 3600 {
            place.played(second * 20, 20);
        }
        assert!((place.hours - 3.0).abs() < 1e-6);
        place.played(6 * HOUR, 0);
        assert!((place.hours - 1.5).abs() < 1e-3, "{}", place.hours);
        place.played(20 * HOUR, 0);
        assert_eq!(place.hours, 0.0);
    }

    #[test]
    fn no_more_tips_than_the_hourly_cap() {
        let mut purse = Purse::default();
        let max = 60;
        let given = (0..200).filter(|n| purse.take(n * 100, max)).count();
        assert_eq!(given, 60);
        // An hour after the first ones, there is room again.
        assert!(purse.take(HOUR + 50, max));
        assert!(!purse.take(HOUR + 60, max));
        assert!(purse.take(3 * HOUR, max));
    }
}
