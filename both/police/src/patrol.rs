//! The rules of a call, without the world: who may call ([`Desk`]), and what
//! a patrol does next ([`Timeline`]). Time is counted in server ticks.
use std::collections::{HashMap, HashSet};

pub const TICKS_PER_SECOND: u64 = 20;
/// The longest the officers walk towards the caller before they stay where
/// they got to.
pub const ARRIVE_TICKS: u64 = 90 * TICKS_PER_SECOND;
/// The longest they walk away before they vanish.
pub const LEAVE_TICKS: u64 = 30 * TICKS_PER_SECOND;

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
    /// `caller` calls at `now`: Err, with what to tell them, when they
    /// already have a patrol or called too recently.
    pub fn call(&mut self, caller: u128, now: u64) -> Result<(), String> {
        if self.busy.contains(&caller) {
            return Err("Une patrouille est déjà en route.".into());
        }
        if let Some(&until) = self.cooldown.get(&caller)
            && now < until
        {
            let seconds = (until - now).div_ceil(TICKS_PER_SECOND);
            return Err(format!("La police est occupée, rappelle dans {seconds} s."));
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
    /// Every officer is near the caller.
    pub arrived: bool,
    /// Every officer is far enough to vanish unseen.
    pub gone: bool,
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

    /// The phase at `now`, after what the patrol saw; `stay` is how many
    /// ticks they stay with the caller.
    pub fn step(&mut self, now: u64, seen: Seen, stay: u64) -> Phase {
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
    fn one_patrol_per_caller_then_a_cooldown() {
        let mut desk = Desk::default();
        desk.call(ALEX, 0).unwrap();
        assert!(desk.call(ALEX, 5).unwrap_err().contains("déjà en route"));
        desk.call(SAM, 5).unwrap();
        assert_eq!(desk.pending(), [ALEX, SAM]);
        desk.sent(ALEX);
        assert_eq!(desk.pending(), [SAM]);
        // Still out: refused.
        assert!(desk.call(ALEX, 100).is_err());
        desk.finished(ALEX, 1000, 60 * TICKS_PER_SECOND);
        let refused = desk.call(ALEX, 1000 + 20 * TICKS_PER_SECOND).unwrap_err();
        assert!(refused.contains("40 s"), "{refused}");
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
}
