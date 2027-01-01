//! Playing music at night by the world spawn, without the world: a neighbor
//! shouts from their window, then a patrol comes ([`Watch`]). Time is counted
//! in server ticks.
use crate::patrol::{Phase, TICKS_PER_SECOND};

/// How far from the world spawn, on a square, the neighbors hear.
#[cfg_attr(not(feature = "instruments"), allow(dead_code))]
pub const RADIUS: f64 = 48.0;
/// ...and how far below it.
#[cfg_attr(not(feature = "instruments"), allow(dead_code))]
pub const DEPTH: f64 = 14.0;

/// Shouted at the players, one at random.
pub const WARNINGS: [&str; 6] = [
    "Y en a qui bossent demain ! Rangez-moi ce biniou ou j'appelle les flics !",
    "C'est pas bientôt fini, cette fanfare ? Mon chat a fait ses valises !",
    "Très joli, Mozart. Vraiment. Maintenant au lit, ou j'appelle la police !",
    "J'ai un seau d'eau et je n'ai pas peur de m'en servir ! Dernière sommation !",
    "Ça fait trois fois que je recompte mes moutons ! Un couac de plus et j'appelle !",
    "Ma belle-mère dort chez moi. Si elle se réveille, je vous l'envoie... après la police !",
];
/// Said by the officers once there.
pub const SCOLDING: &str =
    "Police : « Bonsoir. Tapage nocturne : on range les instruments, s'il vous plaît. »";
/// Said by the officers when the music stopped.
pub const THANKS: &str = "Police : « Voilà qui est mieux, merci ! Bonne nuit, les artistes. »";

pub fn night(day_time: i64) -> bool {
    (13_000..23_000).contains(&day_time.rem_euclid(24_000))
}

#[cfg_attr(not(feature = "instruments"), allow(dead_code))]
/// Whether music at `at` disturbs the neighbors of the block `spawn`.
pub fn heard(spawn: [i32; 3], at: [f64; 3]) -> bool {
    let [x, y, z] = spawn.map(f64::from);
    (at[0] - (x + 0.5)).abs() <= RADIUS && (at[2] - (z + 0.5)).abs() <= RADIUS && at[1] >= y - DEPTH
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
}

impl Times {
    pub fn from_seconds([warn, call, silence, cooldown]: [u32; 4]) -> Self {
        let ticks = |s: u32| u64::from(s) * TICKS_PER_SECOND;
        Self {
            warn: ticks(warn),
            call: ticks(call),
            silence: ticks(silence),
            cooldown: ticks(cooldown),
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
    Called {
        scolded: bool,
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
    /// What to do at `now`: `playing` is whether a player plays within
    /// earshot, `patrol` the phase of the patrol called for it, if it is out.
    pub fn step(
        &mut self,
        now: u64,
        night: bool,
        playing: bool,
        patrol: Option<Phase>,
        times: Times,
    ) -> Action {
        let stopped = !playing && now.saturating_sub(self.last_heard) >= times.silence;
        if playing {
            self.last_heard = now;
        }
        if let State::Called { scolded } = self.state {
            match patrol {
                None => self.state = State::Quiet,
                Some(Phase::Staying) if stopped => return Action::Thank,
                Some(Phase::Staying) if !scolded => {
                    self.state = State::Called { scolded: true };
                    return Action::Scold;
                }
                Some(_) => {}
            }
            return Action::Nothing;
        }
        if !night || stopped || now < self.next {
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
                self.state = State::Called { scolded: false };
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
    fn the_zone_and_the_night() {
        let spawn = [100, 70, -20];
        assert!(heard(spawn, [100.5, 70.0, -19.5]));
        assert!(heard(spawn, [148.5, 320.0, -67.5]));
        assert!(heard(spawn, [52.5, 56.0, 28.5]));
        assert!(!heard(spawn, [149.0, 70.0, -19.5]));
        assert!(!heard(spawn, [100.5, 70.0, -68.0]));
        assert!(!heard(spawn, [100.5, 55.9, -19.5]));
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
