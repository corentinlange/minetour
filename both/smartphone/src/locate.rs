//! Who sees whom on the map: a player asks another to share their
//! position, the other accepts or declines, and either can stop. Sharing
//! ends when one of them leaves the game.
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// How long a request waits for an answer.
pub const ASK_FOR: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Yourself,
    /// The viewer already sees them.
    Already,
    /// The viewer already asked, and waits.
    Waiting,
}

#[derive(Default)]
pub struct Sharing {
    /// `(viewer, target)`: the viewer sees where the target is.
    pairs: BTreeSet<(u128, u128)>,
    /// `(viewer, target)`: the viewer asked, at that time.
    asked: BTreeMap<(u128, u128), Instant>,
}

impl Sharing {
    pub fn ask(&mut self, viewer: u128, target: u128, now: Instant) -> Result<(), Refusal> {
        if viewer == target {
            return Err(Refusal::Yourself);
        }
        if self.pairs.contains(&(viewer, target)) {
            return Err(Refusal::Already);
        }
        if self.asked.contains_key(&(viewer, target)) {
            return Err(Refusal::Waiting);
        }
        self.asked.insert((viewer, target), now);
        Ok(())
    }

    /// `target` answers `viewer`'s request. False when there was none.
    pub fn answer(&mut self, target: u128, viewer: u128, accept: bool) -> bool {
        if self.asked.remove(&(viewer, target)).is_none() {
            return false;
        }
        if accept {
            self.pairs.insert((viewer, target));
        }
        true
    }

    /// `viewer` sees `target` no more. False when they didn't.
    pub fn stop(&mut self, viewer: u128, target: u128) -> bool {
        self.pairs.remove(&(viewer, target))
    }

    /// `who` left: everything they were part of ends. The others it
    /// concerned.
    pub fn forget(&mut self, who: u128) -> BTreeSet<u128> {
        let mut others = BTreeSet::new();
        let mut involved = |&(a, b): &(u128, u128)| {
            if a == who || b == who {
                others.insert(if a == who { b } else { a });
                false
            } else {
                true
            }
        };
        self.pairs.retain(|pair| involved(pair));
        self.asked.retain(|pair, _| involved(pair));
        others
    }

    /// Requests no one answered in time, dropped: `(viewer, target)`.
    pub fn tick(&mut self, now: Instant) -> Vec<(u128, u128)> {
        let late: Vec<(u128, u128)> = self
            .asked
            .iter()
            .filter(|(_, at)| now - **at >= ASK_FOR)
            .map(|(pair, _)| *pair)
            .collect();
        for pair in &late {
            self.asked.remove(pair);
        }
        late
    }

    /// Who `viewer` sees.
    pub fn seeing(&self, viewer: u128) -> Vec<u128> {
        let pairs = self.pairs.iter();
        pairs.filter(|p| p.0 == viewer).map(|p| p.1).collect()
    }

    /// Who sees `target`.
    pub fn shown_to(&self, target: u128) -> Vec<u128> {
        let pairs = self.pairs.iter();
        pairs.filter(|p| p.1 == target).map(|p| p.0).collect()
    }

    /// Who asked `target` to share.
    pub fn asked_by(&self, target: u128) -> Vec<u128> {
        let asked = self.asked.keys();
        asked.filter(|p| p.1 == target).map(|p| p.0).collect()
    }

    /// Whom `viewer` asked.
    pub fn asking(&self, viewer: u128) -> Vec<u128> {
        let asked = self.asked.keys();
        asked.filter(|p| p.0 == viewer).map(|p| p.1).collect()
    }

    /// Everyone with something to show in their app.
    pub fn involved(&self) -> BTreeSet<u128> {
        let pairs = self.pairs.iter().chain(self.asked.keys());
        pairs.flat_map(|&(a, b)| [a, b]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u128 = 1;
    const B: u128 = 2;
    const C: u128 = 3;

    #[test]
    fn sharing_never_ends_by_itself() {
        let mut sharing = Sharing::default();
        let start = Instant::now();
        sharing.ask(A, B, start).unwrap();
        assert!(sharing.answer(B, A, true));
        // Hours of ticks, the two of them close or not: still shared.
        for minute in 0..600 {
            let late = sharing.tick(start + Duration::from_secs(60 * minute));
            assert!(late.is_empty());
        }
        assert_eq!(sharing.seeing(A), [B]);
        assert_eq!(sharing.shown_to(B), [A]);
        // Only one of them ends it.
        assert!(sharing.stop(A, B));
        assert!(sharing.seeing(A).is_empty());
    }

    #[test]
    fn a_request_accepted_shows_the_position_until_stopped() {
        let mut sharing = Sharing::default();
        let t = Instant::now();
        assert_eq!(sharing.ask(A, A, t), Err(Refusal::Yourself));
        assert_eq!(sharing.ask(A, B, t), Ok(()));
        assert_eq!(sharing.ask(A, B, t), Err(Refusal::Waiting));
        assert_eq!(sharing.asked_by(B), [A]);
        assert_eq!(sharing.asking(A), [B]);
        assert!(sharing.seeing(A).is_empty());
        // Only the one asked answers.
        assert!(!sharing.answer(A, B, true));
        assert!(sharing.answer(B, A, true));
        assert_eq!(sharing.seeing(A), [B]);
        assert_eq!(sharing.shown_to(B), [A]);
        assert_eq!(sharing.ask(A, B, t), Err(Refusal::Already));
        // B stops sharing (or A stops looking): the same pair goes.
        assert!(sharing.stop(A, B));
        assert!(!sharing.stop(A, B));
        assert!(sharing.involved().is_empty());
    }

    #[test]
    fn declined_late_and_gone() {
        let mut sharing = Sharing::default();
        let t = Instant::now();
        sharing.ask(A, B, t).unwrap();
        assert!(sharing.answer(B, A, false));
        assert!(sharing.seeing(A).is_empty());

        sharing.ask(A, B, t).unwrap();
        assert!(sharing.tick(t + ASK_FOR / 2).is_empty());
        assert_eq!(sharing.tick(t + ASK_FOR), [(A, B)]);
        assert!(!sharing.answer(B, A, true));

        sharing.ask(A, B, t).unwrap();
        sharing.answer(B, A, true);
        sharing.ask(C, A, t).unwrap();
        sharing.ask(B, C, t).unwrap();
        assert_eq!(sharing.forget(A), BTreeSet::from([B, C]));
        assert!(sharing.seeing(A).is_empty() && sharing.asked_by(A).is_empty());
        assert_eq!(sharing.asking(B), [C]);
    }
}
