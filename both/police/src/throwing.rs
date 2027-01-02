//! What angry officers throw when their baton isn't enough, without the
//! world: a smoke canister at whoever they have been after for too long
//! ([`Chases`]), stones at whoever they can't walk to ([`Reach`]), the arc of
//! both ([`arc`]) and what a stone may take ([`hurt`]). Time is counted in
//! server ticks.
use crate::patrol::{TICKS_PER_SECOND, flat_distance};
use std::collections::HashMap;

/// A thrown thing falls this much faster each tick, then keeps this much of
/// its speed: a snowball's.
const GRAVITY: f64 = 0.03;
const DRAG: f64 = 0.99;
/// How long the arm goes up before it lets go.
pub const WIND_UP: u64 = TICKS_PER_SECOND / 2;
/// How long picking up a stone takes before that.
pub const PICK_UP: u64 = TICKS_PER_SECOND / 2;
/// Blocks a tick, all along the way.
const STONE_SPEED: f64 = 0.75;
const SMOKE_SPEED: f64 = 0.6;
/// A throw at someone close still goes up in the air.
const SHORTEST: u32 = 8;
const LONGEST: u32 = 45;
/// Nobody throws further than this.
pub const RANGE: f64 = 22.0;
/// Nobody is after someone any more once this long has gone by.
const LOST: u64 = 2 * TICKS_PER_SECOND;
/// A canister is thrown ahead of a runner, by this many blocks at most.
const LEAD: f64 = 6.0;
/// Ticks between two stones of one officer, and two at one player.
const STONE_EVERY: u64 = 3 * TICKS_PER_SECOND;
const STONE_GAP: u64 = 2 * TICKS_PER_SECOND;
/// An officer looks for a way this often, or sooner when the other has moved
/// this far.
const ASK_EVERY: u64 = 2 * TICKS_PER_SECOND;
const MOVED: f64 = 2.0;
/// Up to this much higher or lower, the end of a way is where the other is.
const SAME_FLOOR: f64 = 1.5;
/// How far away the officers stand to throw stones: the further at each try
/// from where they don't see the other.
const BACK: f64 = 7.5;
const FURTHER: f64 = 2.0;
const ROUND: f64 = 0.35;
/// A stone leaves this much health.
const SPARED: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Throw {
    Smoke,
    Stone,
}

/// When officers throw, in ticks; None, never.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    pub smoke_after: Option<u64>,
    pub smoke_every: u64,
    pub stones_after: Option<u64>,
}

impl Rules {
    /// From the settings, in seconds, 0 for never.
    pub fn from_seconds(smoke: u32, cooldown: u32, stones: u32) -> Self {
        let ticks = |s: u32| u64::from(s) * TICKS_PER_SECOND;
        let after = |s: u32| (s > 0).then(|| ticks(s));
        Self {
            smoke_after: after(smoke),
            smoke_every: ticks(cooldown),
            stones_after: after(stones),
        }
    }
}

/// How long `throw` flies over `distance` blocks.
pub fn flight(throw: Throw, distance: f64) -> u32 {
    let speed = match throw {
        Throw::Smoke => SMOKE_SPEED,
        Throw::Stone => STONE_SPEED,
    };
    ((distance / speed).round() as u32).clamp(SHORTEST, LONGEST)
}

/// The speed at which something thrown from `from` is at `to` after `ticks`.
pub fn arc(from: [f64; 3], to: [f64; 3], ticks: u32) -> [f64; 3] {
    // What the first speed is worth in blocks, and how far gravity pulls.
    let (mut kept, mut reach, mut fall, mut dropped) = (1.0, 0.0, 0.0, 0.0);
    for _ in 0..ticks.max(1) {
        kept *= DRAG;
        reach += kept;
        fall = (fall + GRAVITY) * DRAG;
        dropped += fall;
    }
    [
        (to[0] - from[0]) / reach,
        (to[1] - from[1] + dropped) / reach,
        (to[2] - from[2]) / reach,
    ]
}

/// What a stone worth `damage` takes from someone with `health` left: it
/// never finishes them.
pub fn hurt(health: f32, damage: f32) -> f32 {
    damage.min(health - SPARED).max(0.0)
}

/// Where an officer at `me` goes to throw stones at someone at `target`:
/// back from them, then further and a little round them at each of their
/// `tries`, one way or the other (`left`).
pub fn post(target: [f64; 3], me: [f64; 3], tries: u32, left: bool) -> [f64; 3] {
    let away = (me[2] - target[2]).atan2(me[0] - target[0]);
    let round = match (tries, left) {
        (0, _) => 0.0,
        (_, true) => ROUND,
        (_, false) => -ROUND,
    };
    let back = BACK + FURTHER * f64::from(tries % 4);
    let angle = away + round;
    [
        target[0] + back * angle.cos(),
        me[1],
        target[2] + back * angle.sin(),
    ]
}

/// The officers after one player.
struct Chase {
    since: u64,
    /// The last tick an officer was after them, and where they were then.
    last: u64,
    at: [f64; 3],
    /// How fast they go, in blocks a tick.
    speed: [f64; 2],
    next_smoke: u64,
    next_stone: u64,
}

/// By player (entity id): how long officers have been after them.
#[derive(Default)]
pub struct Chases(HashMap<u32, Chase>);

impl Chases {
    /// An officer is after `target`, who is at `at`.
    pub fn after(&mut self, target: u32, now: u64, at: [f64; 3]) {
        let chase = self.0.entry(target).or_insert(Chase {
            since: now,
            last: now,
            at,
            speed: [0.0; 2],
            next_smoke: 0,
            next_stone: 0,
        });
        if now > chase.last {
            let ticks = (now - chase.last) as f64;
            chase.speed = [0, 2].map(|k| (at[k] - chase.at[k]) / ticks);
            (chase.last, chase.at) = (now, at);
        }
    }

    /// What is to be thrown at `target` now: smoke first, which comes once
    /// in a while. `perched` when the officer asking can't get to them.
    pub fn due(&self, target: u32, now: u64, rules: Rules, perched: bool) -> Option<Throw> {
        let chase = self.0.get(&target)?;
        let smoke = rules
            .smoke_after
            .is_some_and(|after| now >= chase.since + after && now >= chase.next_smoke);
        let stone = perched && rules.stones_after.is_some() && now >= chase.next_stone;
        match (smoke, stone) {
            (true, _) => Some(Throw::Smoke),
            (_, true) => Some(Throw::Stone),
            _ => None,
        }
    }

    /// `throw` is for `target`: the next one waits.
    pub fn thrown(&mut self, target: u32, now: u64, throw: Throw, rules: Rules) {
        if let Some(chase) = self.0.get_mut(&target) {
            match throw {
                Throw::Smoke => chase.next_smoke = now + rules.smoke_every,
                Throw::Stone => chase.next_stone = now + STONE_GAP,
            }
        }
    }

    /// Where `target` will be in `ticks`, if they run on.
    pub fn ahead(&self, target: u32, at: [f64; 3], ticks: u32) -> [f64; 3] {
        let Some(chase) = self.0.get(&target) else {
            return at;
        };
        let [x, z] = chase.speed.map(|v| v * f64::from(ticks));
        let far = (x * x + z * z).sqrt();
        let part = if far > LEAD { LEAD / far } else { 1.0 };
        [at[0] + x * part, at[1], at[2] + z * part]
    }

    /// Forgets those nobody is after any more.
    pub fn tidy(&mut self, now: u64) {
        self.0.retain(|_, c| now.saturating_sub(c.last) <= LOST);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// Whether an officer can walk to whom they are after, as they last found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach {
    /// No way to them since this tick.
    stuck: Option<u64>,
    /// When they last looked for a way, and where the other was.
    asked: Option<(u64, [f64; 3])>,
    next_stone: u64,
    /// The places tried to see them from.
    pub tries: u32,
}

impl Reach {
    /// Whether to look for a way to `target` at `now`.
    pub fn ask(&self, now: u64, target: [f64; 3]) -> bool {
        self.asked.is_none_or(|(asked, at)| {
            let moved = flat_distance(at, target) > MOVED || (at[1] - target[1]).abs() > MOVED;
            now >= asked + ASK_EVERY || moved
        })
    }

    /// A way to `target` was looked for: it ends at the height `end`, None
    /// when it doesn't get there.
    pub fn found(&mut self, now: u64, target: [f64; 3], end: Option<f64>) {
        self.asked = Some((now, target));
        if end.is_some_and(|y| (y - target[1]).abs() <= SAME_FLOOR) {
            self.stuck = None;
            self.tries = 0;
        } else {
            self.stuck.get_or_insert(now);
        }
    }

    /// No telling: to be looked for again later.
    pub fn unknown(&mut self, now: u64, target: [f64; 3]) {
        self.asked = Some((now, target));
    }

    /// The officer struck `target`, or is too far from them to tell.
    pub fn open(&mut self, now: u64, target: [f64; 3]) {
        self.found(now, target, Some(target[1]));
    }

    /// Whether there has been no way for long enough to throw stones.
    pub fn perched(&self, now: u64, rules: Rules) -> bool {
        match (self.stuck, rules.stones_after) {
            (Some(since), Some(after)) => now >= since + after,
            _ => false,
        }
    }

    pub fn rested(&self, now: u64) -> bool {
        now >= self.next_stone
    }

    pub fn threw(&mut self, now: u64) {
        self.next_stone = now + STONE_EVERY;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: Rules = Rules {
        smoke_after: Some(500),
        smoke_every: 600,
        stones_after: Some(80),
    };
    const ALEX: u32 = 7;
    const HERE: [f64; 3] = [0.5, 64.0, 0.5];

    /// Where something thrown is after `ticks`, as the game moves it.
    fn fly(from: [f64; 3], mut speed: [f64; 3], ticks: u32) -> [f64; 3] {
        let mut at = from;
        for _ in 0..ticks {
            speed[1] -= GRAVITY;
            speed = speed.map(|v| v * DRAG);
            at = [0, 1, 2].map(|k| at[k] + speed[k]);
        }
        at
    }

    #[test]
    fn an_arc_ends_where_it_is_aimed() {
        let from = [3.0, 65.6, -4.0];
        for (to, throw) in [
            ([12.0, 64.0, 1.0], Throw::Smoke),
            ([3.5, 71.0, -2.0], Throw::Stone),
            ([-8.0, 72.0, -12.0], Throw::Stone),
            (from, Throw::Smoke),
        ] {
            let d: [f64; 3] = [0, 1, 2].map(|k| to[k] - from[k]);
            let distance = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            let ticks = flight(throw, distance);
            let end = fly(from, arc(from, to, ticks), ticks);
            assert!((0..3).all(|k| (end[k] - to[k]).abs() < 1e-9), "{end:?}");
        }
        // It goes over the straight line.
        let to = [15.0, 64.0, -4.0];
        let half = fly(from, arc(from, to, 20), 10);
        assert!(half[1] > 65.5, "{half:?}");
    }

    #[test]
    fn a_stone_never_finishes_anyone() {
        assert_eq!(hurt(20.0, 1.0), 1.0);
        assert_eq!(hurt(2.5, 2.0), 1.5);
        assert_eq!(hurt(1.0, 2.0), 0.0);
        assert_eq!(hurt(0.5, 2.0), 0.0);
    }

    #[test]
    fn smoke_comes_after_a_long_chase_then_waits() {
        let mut chases = Chases::default();
        for now in (100..600).step_by(10) {
            assert_eq!(chases.due(ALEX, now, RULES, false), None, "{now}");
            chases.after(ALEX, now, HERE);
        }
        assert_eq!(chases.due(ALEX, 600, RULES, false), Some(Throw::Smoke));
        chases.thrown(ALEX, 600, Throw::Smoke, RULES);
        assert_eq!(chases.due(ALEX, 1199, RULES, false), None);
        assert_eq!(chases.due(ALEX, 1200, RULES, false), Some(Throw::Smoke));
        let never = Rules::from_seconds(0, 30, 4);
        assert_eq!(chases.due(ALEX, 1200, never, false), None);
    }

    #[test]
    fn a_chase_given_up_starts_over() {
        let mut chases = Chases::default();
        chases.after(ALEX, 0, HERE);
        chases.tidy(LOST);
        chases.after(ALEX, LOST, HERE);
        assert_eq!(chases.due(ALEX, 500, RULES, false), Some(Throw::Smoke));
        chases.tidy(2 * LOST + 1);
        chases.after(ALEX, 500, HERE);
        assert_eq!(chases.due(ALEX, 999, RULES, false), None);
    }

    #[test]
    fn stones_only_at_who_is_out_of_reach_and_smoke_first() {
        let mut chases = Chases::default();
        chases.after(ALEX, 0, HERE);
        assert_eq!(chases.due(ALEX, 100, RULES, false), None);
        assert_eq!(chases.due(ALEX, 100, RULES, true), Some(Throw::Stone));
        chases.thrown(ALEX, 100, Throw::Stone, RULES);
        assert_eq!(chases.due(ALEX, 100 + STONE_GAP - 1, RULES, true), None);
        assert_eq!(chases.due(ALEX, 500, RULES, true), Some(Throw::Smoke));
        chases.thrown(ALEX, 500, Throw::Smoke, RULES);
        assert_eq!(chases.due(ALEX, 500, RULES, true), Some(Throw::Stone));
        let no_stones = Rules::from_seconds(25, 30, 0);
        assert_eq!(chases.due(ALEX, 1100, no_stones, true), Some(Throw::Smoke));
        let nothing = Rules::from_seconds(0, 30, 0);
        assert_eq!(chases.due(ALEX, 5000, nothing, true), None);
    }

    #[test]
    fn a_canister_goes_ahead_of_a_runner() {
        let mut chases = Chases::default();
        chases.after(ALEX, 0, HERE);
        assert_eq!(chases.ahead(ALEX, HERE, 20), HERE);
        let there = [2.5, 64.0, 0.5];
        chases.after(ALEX, 10, there);
        // The other officers of the same half second change nothing.
        chases.after(ALEX, 10, there);
        assert_eq!(chases.ahead(ALEX, there, 20), [6.5, 64.0, 0.5]);
        assert_eq!(chases.ahead(ALEX, there, 40), [8.5, 64.0, 0.5]);
    }

    #[test]
    fn out_of_reach_for_a_while() {
        let mut reach = Reach::default();
        let up = [0.5, 70.0, 0.5];
        assert!(reach.ask(0, up));
        reach.found(0, up, None);
        assert!(!reach.ask(ASK_EVERY - 1, up) && reach.ask(ASK_EVERY, up));
        // They jumped down: looked for at once.
        assert!(reach.ask(10, HERE));
        // The way found ends under them, not where they are.
        reach.found(40, up, Some(64.0));
        assert!(!reach.perched(79, RULES) && reach.perched(80, RULES));
        assert!(!reach.perched(80, Rules::from_seconds(25, 30, 0)));
        reach.found(90, up, Some(70.0));
        assert!(!reach.perched(1000, RULES));
        reach.found(100, up, None);
        reach.open(110, up);
        assert!(!reach.perched(1000, RULES));
    }

    #[test]
    fn they_step_back_to_see_and_try_elsewhere() {
        let target = [0.0, 70.0, 0.0];
        let me = [1.0, 64.0, 0.0];
        let first = post(target, me, 0, true);
        assert!((first[0] - BACK).abs() < 1e-9 && first[2].abs() < 1e-9);
        assert_eq!(first[1], 64.0);
        let [left, right] = [true, false].map(|left| post(target, first, 1, left));
        assert!(left[2] > 1.0 && right[2] < -1.0);
        assert!(flat_distance(left, target) > BACK + 1.0);
        assert!((0..20).all(|n| flat_distance(post(target, me, n, true), target) < RANGE));
    }
}
