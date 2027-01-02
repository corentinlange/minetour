//! The rules of a call, without the world: who may call ([`Desk`], one for
//! the police and one for deliveries), and what a patrol does next
//! ([`Timeline`]). Time is counted in server ticks.
use std::collections::{HashMap, HashSet};

pub const TICKS_PER_SECOND: u64 = 20;
/// The longest the officers walk towards the caller before they stay where
/// they got to.
pub const ARRIVE_TICKS: u64 = 90 * TICKS_PER_SECOND;
/// After walking this long, those still far off (behind a shop, a wall)
/// appear closer, and again each time this much more goes by.
const LATE_TICKS: u64 = 12 * TICKS_PER_SECOND;
const LATE_AGAIN: u64 = 4 * TICKS_PER_SECOND;
/// The longest they walk away before they vanish.
pub const LEAVE_TICKS: u64 = 30 * TICKS_PER_SECOND;

/// Why a call is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The caller already has one on the way or around.
    Busy,
    /// The caller called too recently: this many seconds to wait.
    Wait(u64),
}

/// The calls: who waits for a patrol, who has one, who must wait to call again.
#[derive(Default)]
pub struct Desk {
    /// Called, the patrol not out yet.
    pending: Vec<u128>,
    /// Called and not done yet: pending or out.
    busy: HashSet<u128>,
    /// The tick from which each player may call again.
    cooldown: HashMap<u128, u64>,
}

impl Desk {
    /// `caller` calls at `now`: refused when they already have a patrol or
    /// called too recently.
    pub fn call(&mut self, caller: u128, now: u64) -> Result<(), Refusal> {
        if self.busy.contains(&caller) {
            return Err(Refusal::Busy);
        }
        if let Some(&until) = self.cooldown.get(&caller)
            && now < until
        {
            return Err(Refusal::Wait((until - now).div_ceil(TICKS_PER_SECOND)));
        }
        self.cooldown.remove(&caller);
        self.busy.insert(caller);
        self.pending.push(caller);
        Ok(())
    }

    pub fn pending(&self) -> &[u128] {
        &self.pending
    }

    /// The patrol for `caller` is out.
    pub fn sent(&mut self, caller: u128) {
        self.pending.retain(|&c| c != caller);
    }

    /// No patrol could go (no room to appear, the caller left): they may call again now.
    pub fn cancelled(&mut self, caller: u128) {
        self.pending.retain(|&c| c != caller);
        self.busy.remove(&caller);
    }

    /// The patrol left at `now`: the caller waits `cooldown` ticks to call again.
    pub fn finished(&mut self, caller: u128, now: u64, cooldown: u64) {
        self.busy.remove(&caller);
        if cooldown > 0 {
            self.cooldown.insert(caller, now + cooldown);
        }
    }

    /// Forgets the cooldowns that ran out, so the table doesn't grow.
    pub fn tidy(&mut self, now: u64) {
        self.cooldown.retain(|_, until| now < *until);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Walking to the caller.
    Arriving,
    /// Around the caller.
    Staying,
    /// Walking away, to vanish.
    Leaving,
    /// Gone: the officers are removed.
    Done,
}

/// What a patrol sees at a step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// The caller is online, in the patrol's dimension.
    pub caller_here: bool,
    /// Half the officers are near the caller: the others join them.
    pub arrived: bool,
    /// Every officer is far enough to vanish unseen.
    pub gone: bool,
    /// Some officer is fighting someone.
    pub angry: bool,
    /// No officer is left standing: all killed.
    pub fallen: bool,
}

/// A patrol's phase, and since when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeline {
    pub phase: Phase,
    pub since: u64,
}

impl Timeline {
    pub fn new(now: u64) -> Self {
        Self {
            phase: Phase::Arriving,
            since: now,
        }
    }

    /// Whether those still far from the caller appear closer, at a step taken
    /// every `every` ticks.
    pub fn late(&self, now: u64, every: u64) -> bool {
        let over = now.saturating_sub(self.since).checked_sub(LATE_TICKS);
        self.phase == Phase::Arriving && over.is_some_and(|t| t % LATE_AGAIN < every)
    }

    /// The phase at `now`, after what the patrol saw; `stay` is how many
    /// ticks they stay with the caller. A fight holds the phase: once it is
    /// over they go on (or leave, if the stay ran out meanwhile).
    pub fn step(&mut self, now: u64, seen: Seen, stay: u64) -> Phase {
        if seen.fallen {
            self.phase = Phase::Done;
        }
        if seen.angry && self.phase != Phase::Done {
            if self.phase == Phase::Leaving {
                // They leave out of sight again, not where the fight ended.
                self.since = now;
            }
            return self.phase;
        }
        let elapsed = now.saturating_sub(self.since);
        let next = match self.phase {
            Phase::Arriving | Phase::Staying if !seen.caller_here => Phase::Leaving,
            Phase::Arriving if seen.arrived || elapsed >= ARRIVE_TICKS => Phase::Staying,
            Phase::Staying if elapsed >= stay => Phase::Leaving,
            Phase::Leaving if seen.gone || elapsed >= LEAVE_TICKS => Phase::Done,
            phase => phase,
        };
        if next != self.phase {
            self.phase = next;
            self.since = now;
        }
        self.phase
    }
}

/// Where officer `index` of `count` stands around `center`: on a circle of
/// `radius` blocks, evenly spread.
pub fn slot(center: [f64; 3], index: usize, count: usize, radius: f64) -> [f64; 3] {
    let angle = index as f64 / count.max(1) as f64 * std::f64::consts::TAU;
    [
        center[0] + radius * angle.cos(),
        center[1],
        center[2] + radius * angle.sin(),
    ]
}

/// How far apart (radians) officers stand around the caller, at most.
const SPREAD: f64 = 0.9;

/// Where officer `index` of `count` stands, `radius` from `center`, on an
/// arc facing `from` (where they come from): none walks round the caller
/// to get there, nor stands where another does.
pub fn slot_towards(
    center: [f64; 3],
    from: [f64; 3],
    index: usize,
    count: usize,
    radius: f64,
) -> [f64; 3] {
    let count = count.max(1);
    let spread = (std::f64::consts::TAU / count as f64).min(SPREAD);
    let towards = (from[2] - center[2]).atan2(from[0] - center[0]);
    let angle = towards + (index as f64 - (count - 1) as f64 / 2.0) * spread;
    [
        center[0] + radius * angle.cos(),
        center[1],
        center[2] + radius * angle.sin(),
    ]
}

/// The horizontal distance between two points.
pub fn flat_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (dx, dz) = (a[0] - b[0], a[2] - b[2]);
    (dx * dx + dz * dz).sqrt()
}

/// The yaw, in degrees as Minecraft counts it (0 south, 90 west), of
/// someone at `from` looking at `to`.
pub fn yaw_towards(from: [f64; 3], to: [f64; 3]) -> f32 {
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    ((-dx).atan2(dz).to_degrees()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALEX: u128 = 1;
    const SAM: u128 = 2;

    #[test]
    fn who_is_still_far_off_appears_closer() {
        let mut t = Timeline::new(100);
        let late = |t: &Timeline| -> Vec<u64> {
            (0..500)
                .step_by(10)
                .filter(|n| t.late(100 + n, 10))
                .collect()
        };
        assert_eq!(late(&t), [240, 320, 400, 480]);
        t.phase = Phase::Staying;
        assert!(late(&t).is_empty());
    }

    #[test]
    fn one_patrol_per_caller_then_a_cooldown() {
        let mut desk = Desk::default();
        desk.call(ALEX, 0).unwrap();
        assert_eq!(desk.call(ALEX, 5), Err(Refusal::Busy));
        desk.call(SAM, 5).unwrap();
        assert_eq!(desk.pending(), [ALEX, SAM]);
        desk.sent(ALEX);
        assert_eq!(desk.pending(), [SAM]);
        // Still out: refused.
        assert!(desk.call(ALEX, 100).is_err());
        desk.finished(ALEX, 1000, 60 * TICKS_PER_SECOND);
        let refused = desk.call(ALEX, 1000 + 20 * TICKS_PER_SECOND);
        assert_eq!(refused, Err(Refusal::Wait(40)));
        assert!(desk.call(ALEX, 1000 + 60 * TICKS_PER_SECOND - 1).is_err());
        desk.call(ALEX, 1000 + 60 * TICKS_PER_SECOND).unwrap();
    }

    #[test]
    fn a_cancelled_call_has_no_cooldown_and_no_cooldown_means_none() {
        let mut desk = Desk::default();
        desk.call(ALEX, 0).unwrap();
        desk.cancelled(ALEX);
        assert!(desk.pending().is_empty());
        desk.call(ALEX, 1).unwrap();
        desk.sent(ALEX);
        desk.finished(ALEX, 10, 0);
        desk.call(ALEX, 10).unwrap();
        desk.cancelled(ALEX);
        desk.finished(SAM, 10, 100);
        desk.tidy(50);
        assert_eq!(desk.cooldown.len(), 1);
        desk.tidy(110);
        assert!(desk.cooldown.is_empty());
    }

    #[test]
    fn a_patrol_arrives_stays_and_leaves() {
        let stay = 120 * TICKS_PER_SECOND;
        let mut t = Timeline::new(0);
        let here = Seen {
            caller_here: true,
            ..Seen::default()
        };
        assert_eq!(t.step(100, here, stay), Phase::Arriving);
        let arrived = Seen {
            arrived: true,
            ..here
        };
        assert_eq!(t.step(400, arrived, stay), Phase::Staying);
        assert_eq!(t.since, 400);
        // Walking off a few steps doesn't end the stay.
        assert_eq!(t.step(400 + stay - 1, here, stay), Phase::Staying);
        assert_eq!(t.step(400 + stay, here, stay), Phase::Leaving);
        assert_eq!(t.step(400 + stay + 20, here, stay), Phase::Leaving);
        let gone = Seen { gone: true, ..here };
        assert_eq!(t.step(400 + stay + 40, gone, stay), Phase::Done);
        assert_eq!(t.step(400 + stay + 60, here, stay), Phase::Done);
    }

    #[test]
    fn stuck_or_abandoned_patrols_end_anyway() {
        let stay = 100;
        let here = Seen {
            caller_here: true,
            ..Seen::default()
        };
        // Never arriving: they stay where they got to.
        let mut t = Timeline::new(0);
        assert_eq!(t.step(ARRIVE_TICKS - 1, here, stay), Phase::Arriving);
        assert_eq!(t.step(ARRIVE_TICKS, here, stay), Phase::Staying);
        // The caller left the game or the dimension: they leave.
        let away = Seen::default();
        let mut t = Timeline::new(0);
        assert_eq!(t.step(10, away, stay), Phase::Leaving);
        // Never out of sight: they vanish after a while.
        assert_eq!(t.step(10 + LEAVE_TICKS - 1, away, stay), Phase::Leaving);
        assert_eq!(t.step(10 + LEAVE_TICKS, away, stay), Phase::Done);
    }

    #[test]
    fn a_fight_holds_the_patrol_and_all_killed_ends_it() {
        let stay = 100;
        let here = Seen {
            caller_here: true,
            ..Seen::default()
        };
        let angry = Seen {
            angry: true,
            ..here
        };
        let mut t = Timeline::new(0);
        assert_eq!(
            t.step(
                10,
                Seen {
                    arrived: true,
                    ..here
                },
                stay
            ),
            Phase::Staying
        );
        // Fighting past the end of the stay: they leave once it is over.
        assert_eq!(t.step(500, angry, stay), Phase::Staying);
        assert_eq!(t.step(510, here, stay), Phase::Leaving);
        // A fight while leaving starts the walk away over.
        assert_eq!(t.step(520 + LEAVE_TICKS, angry, stay), Phase::Leaving);
        assert_eq!(t.step(530 + LEAVE_TICKS, here, stay), Phase::Leaving);
        // The caller gone while they fight: they leave afterwards.
        let mut t = Timeline::new(0);
        assert_eq!(
            t.step(
                10,
                Seen {
                    angry: true,
                    ..Seen::default()
                },
                stay
            ),
            Phase::Arriving
        );
        assert_eq!(t.step(20, Seen::default(), stay), Phase::Leaving);
        // All killed: done at once, whatever they were doing.
        for phase in [Phase::Arriving, Phase::Staying, Phase::Leaving] {
            let mut t = Timeline { phase, since: 0 };
            let fallen = Seen {
                fallen: true,
                ..angry
            };
            assert_eq!(t.step(5, fallen, stay), Phase::Done);
        }
    }

    #[test]
    fn slots_ring_the_caller_and_officers_face_them() {
        let center = [10.0, 64.0, -5.0];
        let slots: Vec<_> = (0..4).map(|i| slot(center, i, 4, 3.0)).collect();
        for s in &slots {
            assert!((flat_distance(*s, center) - 3.0).abs() < 1e-9);
            assert_eq!(s[1], 64.0);
        }
        assert!(flat_distance(slots[0], slots[2]) > 5.9);
        // South of the caller, an officer looks north (180), east looks west (90).
        assert!((yaw_towards([0.0, 0.0, 5.0], [0.0, 0.0, 0.0]).abs() - 180.0).abs() < 1e-3);
        assert!((yaw_towards([5.0, 0.0, 0.0], [0.0, 0.0, 0.0]) - 90.0).abs() < 1e-3);
        assert!(yaw_towards([0.0, 0.0, 0.0], [0.0, 0.0, 5.0]).abs() < 1e-3);
    }

    #[test]
    fn officers_stand_apart_on_the_side_they_come_from() {
        let center = [0.0, 64.0, 0.0];
        let from = [30.0, 64.0, 0.0];
        for count in 1..=8 {
            let slots: Vec<_> = (0..count)
                .map(|i| slot_towards(center, from, i, count, 3.5))
                .collect();
            for (i, a) in slots.iter().enumerate() {
                assert!((flat_distance(*a, center) - 3.5).abs() < 1e-9);
                for b in &slots[i + 1..] {
                    assert!(flat_distance(*a, *b) > 2.5, "{count}: {a:?} {b:?}");
                }
            }
        }
        // One comes straight up, two flank the way they came.
        let one = slot_towards(center, from, 0, 1, 3.5);
        assert!((one[0] - 3.5).abs() < 1e-9 && one[2].abs() < 1e-9);
        let two = [0, 1].map(|i| slot_towards(center, from, i, 2, 3.5));
        assert!(two.iter().all(|s| s[0] > 0.0));
    }
}
