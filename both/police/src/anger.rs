//! Officers who were hit, without the world: who joins the fight ([`rally`]),
//! and what an angry officer does next ([`Grudge::next`]). Time is counted in
//! server ticks.
use crate::patrol::{TICKS_PER_SECOND, flat_distance};

/// Officers this close to the one who was hit join the fight, whatever
/// their patrol.
pub const RALLY: f64 = 16.0;
/// Further than this, an officer lets the attacker go.
pub const GIVE_UP: f64 = 40.0;
/// Close enough to strike: across, and up or down.
pub const REACH: f64 = 2.0;
pub const REACH_UP: f64 = 1.5;
/// Ticks between two blows of one officer.
pub const BLOW_EVERY: u64 = TICKS_PER_SECOND;

/// An officer's anger at one attacker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grudge {
    /// The attacker's entity id.
    pub target: u32,
    /// Calm again at this tick, unless hit again before.
    pub until: u64,
    /// The next blow not before this tick.
    pub next_blow: u64,
}

/// What an angry officer does next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    /// The fight is over.
    Calm,
    /// Run after the attacker, where they stand.
    Chase([f64; 3]),
    /// Hit them, they are in reach.
    Strike([f64; 3]),
}

impl Grudge {
    /// Angry at `target` from `now`, for `anger` ticks; a grudge already
    /// held keeps its blow timing.
    pub fn provoke(held: Option<Grudge>, target: u32, now: u64, anger: u64) -> Grudge {
        Grudge {
            target,
            until: now + anger,
            next_blow: held.map_or(now, |g| g.next_blow),
        }
    }

    /// The officer at `me`, the attacker at `target` (None when dead, gone,
    /// in another dimension or out of play).
    pub fn next(&mut self, now: u64, me: [f64; 3], target: Option<[f64; 3]>) -> Move {
        let Some(at) = target else {
            return Move::Calm;
        };
        if now >= self.until || flat_distance(me, at) > GIVE_UP {
            return Move::Calm;
        }
        let in_reach = flat_distance(me, at) <= REACH && (at[1] - me[1]).abs() <= REACH_UP;
        if in_reach && now >= self.next_blow {
            self.next_blow = now + BLOW_EVERY;
            return Move::Strike(at);
        }
        Move::Chase(at)
    }
}

/// Which officers take up the fight when the one at `hit`, of patrol
/// `patrol`, is hit: every officer of that patrol and every one within
/// [`RALLY`] blocks. `officers` are each one's patrol and position.
pub fn rally(hit: [f64; 3], patrol: usize, officers: &[(usize, [f64; 3])]) -> Vec<usize> {
    officers
        .iter()
        .enumerate()
        .filter(|(_, (p, at))| *p == patrol || flat_distance(*at, hit) <= RALLY)
        .map(|(n, _)| n)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANGER: u64 = 30 * TICKS_PER_SECOND;

    #[test]
    fn the_patrol_and_officers_nearby_join_in() {
        let officers = [
            (0, [0.0, 64.0, 0.0]),
            (0, [100.0, 64.0, 0.0]),
            (1, [10.0, 64.0, 10.0]),
            (1, [30.0, 64.0, 0.0]),
        ];
        assert_eq!(rally([0.0, 64.0, 0.0], 0, &officers), [0, 1, 2]);
        assert_eq!(rally([30.0, 64.0, 0.0], 1, &officers), [2, 3]);
    }

    #[test]
    fn an_angry_officer_chases_then_strikes_once_a_second() {
        let mut g = Grudge::provoke(None, 7, 100, ANGER);
        let me = [0.0, 64.0, 0.0];
        let far = [10.0, 64.0, 0.0];
        assert_eq!(g.next(100, me, Some(far)), Move::Chase(far));
        let close = [1.5, 64.5, 0.0];
        assert_eq!(g.next(110, me, Some(close)), Move::Strike(close));
        assert_eq!(g.next(120, me, Some(close)), Move::Chase(close));
        assert_eq!(g.next(130, me, Some(close)), Move::Strike(close));
        // Above their head: out of reach.
        let up = [1.0, 67.0, 0.0];
        assert_eq!(g.next(200, me, Some(up)), Move::Chase(up));
    }

    #[test]
    fn anger_ends_with_time_distance_or_the_attacker_gone() {
        let me = [0.0, 64.0, 0.0];
        let near = [5.0, 64.0, 0.0];
        let mut g = Grudge::provoke(None, 7, 0, ANGER);
        assert_eq!(g.next(ANGER - 1, me, Some(near)), Move::Chase(near));
        assert_eq!(g.next(ANGER, me, Some(near)), Move::Calm);
        // Hit again: angry for another 30 s from then, the blow timing kept.
        let mut g = Grudge::provoke(None, 7, 0, ANGER);
        g.next_blow = 15;
        let g2 = Grudge::provoke(Some(g), 7, ANGER - 10, ANGER);
        assert_eq!((g2.until, g2.next_blow), (2 * ANGER - 10, 15));
        let mut g = g2;
        assert_eq!(g.next(ANGER + 5, me, Some(near)), Move::Chase(near));
        // Too far, or dead, disconnected, in another dimension, in creative.
        assert_eq!(g.next(50, me, Some([41.0, 64.0, 0.0])), Move::Calm);
        assert_eq!(g.next(50, me, None), Move::Calm);
    }
}
