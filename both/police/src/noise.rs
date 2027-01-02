//! Playing music at night, or for too long by day, without the world: a
//! neighbor shouts from their window, then a patrol comes ([`Watch`]), at
//! each place where someone plays ([`Place`]). Time is counted in server
//! ticks.
use crate::patrol::{Phase, TICKS_PER_SECOND};

/// Players this close, on a square, play at the same place.
const RADIUS: f64 = 48.0;

/// Shouted at the players at night, one at random.
pub const WARNINGS: [&str; 6] = [
    "Y en a qui bossent demain ! Rangez-moi ce biniou ou j'appelle les flics !",
    "C'est pas bientôt fini, cette fanfare ? Mon chat a fait ses valises !",
    "Très joli, Mozart. Vraiment. Maintenant au lit, ou j'appelle la police !",
    "J'ai un seau d'eau et je n'ai pas peur de m'en servir ! Dernière sommation !",
    "Ça fait trois fois que je recompte mes moutons ! Un couac de plus et j'appelle !",
    "Ma belle-mère dort chez moi. Si elle se réveille, je vous l'envoie... après la police !",
];
/// ...and by day, after they played for long.
pub const DAY_WARNINGS: [&str; 4] = [
    "Ça n'arrête jamais ! Même mon aspirateur fait des pauses ! J'appelle la police !",
    "C'est bon, on a compris, vous savez jouer ! Une pause, ou j'appelle les flics !",
    "Je suis en visio, moi ! Mon chef croit que je suis à la feria ! J'appelle !",
    "C'est un concert ou une prise d'otages ? Une pause, ou j'appelle la police !",
];
/// Said by the officers once there.
pub const SCOLDING: &str =
    "Police : « Bonsoir. Tapage nocturne : on range les instruments, ou on sort les matraques. »";
pub const DAY_SCOLDING: &str = "Police : « Bonjour. Vous jouez sans arrêt depuis un moment : une petite pause, s'il vous plaît. »";
/// Said when they get their batons out.
pub const STRIKING: &str = "Police : « Bon. On vous aura prévenus. »";
/// Said by the officers when the music stopped.
pub const THANKS: &str = "Police : « Voilà qui est mieux, merci ! Bonne nuit, les artistes. »";

pub fn night(day_time: i64) -> bool {
    (13_000..23_000).contains(&day_time.rem_euclid(24_000))
}

pub const DAY_THANKS: &str =
    "Police : « Voilà qui est mieux, merci ! Bonne journée, les artistes. »";

/// Where someone plays: a place of its own, that follows them.
pub struct Place {
    pub id: u32,
    at: [f64; 3],
    pub watch: Watch,
    /// Whether someone plays there now.
    pub playing: bool,
    /// Who last played there.
    pub offenders: Vec<u128>,
}

/// The players `playing` now put at their `places`, new ones where there
/// was none; `last` is the last number given to one.
pub fn gather(places: &mut Vec<Place>, playing: &[(u128, [f64; 3])], last: &mut u32) {
    for place in places.iter_mut() {
        place.playing = false;
    }
    for &(player, at) in playing {
        let near =
            |p: &&mut Place| (p.at[0] - at[0]).abs() <= RADIUS && (p.at[2] - at[2]).abs() <= RADIUS;
        match places.iter_mut().find(near) {
            Some(place) if place.playing => place.offenders.push(player),
            Some(place) => {
                place.playing = true;
                place.at = at;
                place.offenders = vec![player];
            }
            None => {
                *last = last.wrapping_add(1);
                places.push(Place {
                    id: *last,
                    at,
                    watch: Watch::default(),
                    playing: true,
                    offenders: vec![player],
                });
            }
        }
    }
}

/// The durations, in ticks.
#[derive(Clone, Copy, Debug)]
pub struct Times {
    /// Music before the neighbor shouts.
    pub warn: u64,
    /// Then before they call the police.
    pub call: u64,
    /// A silence shorter than this changes nothing.
    pub silence: u64,
    /// From one call to the next warning.
    pub cooldown: u64,
    /// Music after the officers spoke before they strike; None: never.
    pub strike: Option<u64>,
}

impl Times {
    pub fn from_seconds([warn, call, silence, cooldown]: [u32; 4], strike: Option<u32>) -> Self {
        let ticks = |s: u32| u64::from(s) * TICKS_PER_SECOND;
        Self {
            warn: ticks(warn),
            call: ticks(call),
            silence: ticks(silence),
            cooldown: ticks(cooldown),
            strike: strike.map(ticks),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Nothing,
    /// The neighbor shouts.
    Warn,
    /// The police is called.
    Call,
    /// The officers, there, ask to put the instruments away.
    Scold,
    /// Still playing: the officers hit whoever does, `first` the first time.
    Strike {
        first: bool,
    },
    /// The music stopped: the officers say so and leave.
    Thank,
}

#[derive(Clone, Copy, Debug, Default)]
enum State {
    /// No music.
    #[default]
    Quiet,
    Playing {
        since: u64,
    },
    Warned {
        at: u64,
    },
    /// The patrol is called.
    Called,
    /// They spoke then, and may have struck since.
    Scolded {
        at: u64,
        struck: bool,
    },
}

#[derive(Default)]
pub struct Watch {
    state: State,
    last_heard: u64,
    /// No warning before this tick.
    next: u64,
}

impl Watch {
    /// No patrol could get there: one is called again after as long.
    pub fn missed(&mut self, now: u64) {
        self.state = State::Warned { at: now };
        self.next = 0;
    }

    /// Nothing to remember any more.
    pub fn over(&self, now: u64) -> bool {
        matches!(self.state, State::Quiet) && now >= self.next
    }

    /// What to do at `now`: `minded` is whether music disturbs at this hour,
    /// `playing` whether a player plays there, `patrol` the phase of the
    /// patrol called for it, if it is out.
    pub fn step(
        &mut self,
        now: u64,
        minded: bool,
        playing: bool,
        patrol: Option<Phase>,
        times: Times,
    ) -> Action {
        let stopped = !playing && now.saturating_sub(self.last_heard) >= times.silence;
        if playing {
            self.last_heard = now;
        }
        if matches!(self.state, State::Called | State::Scolded { .. }) {
            return match (self.state, patrol) {
                (_, None) => {
                    self.state = State::Quiet;
                    Action::Nothing
                }
                (_, Some(Phase::Staying)) if stopped => Action::Thank,
                (State::Called, Some(Phase::Staying)) => {
                    self.state = State::Scolded {
                        at: now,
                        struck: false,
                    };
                    Action::Scold
                }
                (State::Scolded { at, struck }, Some(Phase::Staying))
                    if playing && times.strike.is_some_and(|t| now - at >= t) =>
                {
                    self.state = State::Scolded { at, struck: true };
                    Action::Strike { first: !struck }
                }
                _ => Action::Nothing,
            };
        }
        if !minded || stopped || now < self.next {
            self.state = State::Quiet;
            return Action::Nothing;
        }
        match self.state {
            State::Quiet if playing => self.state = State::Playing { since: now },
            State::Playing { since } if playing && now - since >= times.warn => {
                self.state = State::Warned { at: now };
                return Action::Warn;
            }
            State::Warned { at } if playing && now - at >= times.call => {
                self.state = State::Called;
                self.next = now + times.cooldown;
                return Action::Call;
            }
            _ => {}
        }
        Action::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMES: Times = Times {
        warn: 1200,
        call: 600,
        silence: 200,
        cooldown: 12_000,
        strike: None,
    };

    /// The actions from `from` to `to`, a step every half second.
    fn run(
        watch: &mut Watch,
        from: u64,
        to: u64,
        playing: bool,
        patrol: Option<Phase>,
    ) -> Vec<(u64, Action)> {
        (from..to)
            .step_by(10)
            .map(|now| (now, watch.step(now, true, playing, patrol, TIMES)))
            .filter(|(_, action)| *action != Action::Nothing)
            .collect()
    }

    #[test]
    fn the_players_gather_at_their_places() {
        let (mut places, mut last) = (Vec::new(), 0);
        let (here, beside, far) = ([0.5, 70.0, 0.5], [40.5, 64.0, 0.5], [500.5, 70.0, 0.5]);
        gather(&mut places, &[(1, here), (2, far), (3, beside)], &mut last);
        let who = |places: &[Place]| -> Vec<(u32, bool, Vec<u128>)> {
            let all = places.iter();
            all.map(|p| (p.id, p.playing, p.offenders.clone()))
                .collect()
        };
        assert_eq!(who(&places), [(1, true, vec![1, 3]), (2, true, vec![2])]);
        // Silence: who played there last is remembered.
        gather(&mut places, &[(2, far)], &mut last);
        assert_eq!(who(&places), [(1, false, vec![1, 3]), (2, true, vec![2])]);
        // A place follows its players, step by step.
        for step in 1..10 {
            let at = [500.5 + 20.0 * f64::from(step), 70.0, 0.5];
            gather(&mut places, &[(2, at)], &mut last);
        }
        assert_eq!(places.len(), 2);
        // Nothing happened at the first one: it may be forgotten.
        assert!(places[0].watch.over(0));
    }

    #[test]
    fn a_patrol_that_cannot_come_is_called_again() {
        let mut w = Watch::default();
        run(&mut w, 0, 1810, true, None);
        w.missed(1810);
        assert!(!w.over(1810));
        assert_eq!(run(&mut w, 1820, 2500, true, None), [(2410, Action::Call)]);
    }

    #[test]
    fn they_strike_who_plays_on() {
        let times = Times {
            strike: Some(100),
            ..TIMES
        };
        let mut w = Watch::default();
        run(&mut w, 0, 1810, true, None);
        let mut step = |now, playing| w.step(now, true, playing, Some(Phase::Staying), times);
        assert_eq!(step(2000, true), Action::Scold);
        assert_eq!(step(2090, true), Action::Nothing);
        assert_eq!(step(2100, true), Action::Strike { first: true });
        assert_eq!(step(2110, true), Action::Strike { first: false });
        // A short silence: no blow. Playing again: at once.
        assert_eq!(step(2120, false), Action::Nothing);
        assert_eq!(step(2200, true), Action::Strike { first: false });
        assert_eq!(step(2400, false), Action::Thank);
    }

    #[test]
    fn the_night() {
        assert!(night(13_000) && night(22_999) && night(24_000 * 5 + 18_000));
        assert!(!night(12_999) && !night(23_000) && !night(24_000 + 1_000));
    }

    #[test]
    fn a_warning_then_the_police() {
        let mut w = Watch::default();
        assert_eq!(
            run(&mut w, 0, 2000, true, None),
            [(1200, Action::Warn), (1800, Action::Call)]
        );
    }

    #[test]
    fn short_silences_count_and_long_ones_start_over() {
        let mut w = Watch::default();
        assert!(run(&mut w, 0, 600, true, None).is_empty());
        assert!(run(&mut w, 600, 790, false, None).is_empty());
        assert_eq!(run(&mut w, 790, 1300, true, None), [(1200, Action::Warn)]);
        let mut w = Watch::default();
        assert!(run(&mut w, 0, 600, true, None).is_empty());
        assert!(run(&mut w, 600, 810, false, None).is_empty());
        assert_eq!(run(&mut w, 810, 2100, true, None), [(2010, Action::Warn)]);
    }

    #[test]
    fn stopping_after_the_warning_brings_nobody() {
        let mut w = Watch::default();
        assert_eq!(run(&mut w, 0, 1210, true, None), [(1200, Action::Warn)]);
        assert!(run(&mut w, 1210, 3000, false, None).is_empty());
        // Playing again starts over with a warning.
        assert_eq!(run(&mut w, 3000, 4210, true, None), [(4200, Action::Warn)]);
        // Stopped just before the police is called: nobody either.
        assert!(run(&mut w, 4210, 4700, true, None).is_empty());
        assert!(run(&mut w, 4700, 6000, false, None).is_empty());
    }

    #[test]
    fn nothing_by_day_and_dawn_starts_over() {
        let mut w = Watch::default();
        for now in (0..4000).step_by(10) {
            assert_eq!(w.step(now, false, true, None, TIMES), Action::Nothing);
        }
    }

    #[test]
    fn the_officers_scold_then_thank_and_wait_ten_minutes() {
        let mut w = Watch::default();
        run(&mut w, 0, 1810, true, None);
        assert!(run(&mut w, 1810, 2000, true, Some(Phase::Arriving)).is_empty());
        let scold = run(&mut w, 2000, 2400, true, Some(Phase::Staying));
        assert_eq!(scold, [(2000, Action::Scold)]);
        assert!(run(&mut w, 2400, 2590, false, Some(Phase::Staying)).is_empty());
        assert_eq!(
            w.step(2600, true, false, Some(Phase::Staying), TIMES),
            Action::Thank
        );
        assert!(run(&mut w, 2610, 3000, false, Some(Phase::Leaving)).is_empty());
        // Gone: no new warning until ten minutes after the call, then the
        // music counts from then.
        assert_eq!(
            run(&mut w, 3000, 15_100, true, None),
            [(15_000, Action::Warn)]
        );
    }
}
