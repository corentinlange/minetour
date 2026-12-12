//! Phone calls between two players, as states: one calls, the other's
//! phone rings, they talk, one hangs up. The voice itself is
//! [`crate::call_voice`]'s.
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long a phone rings before the call is given up.
pub const RING: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Calling `peer`, whose phone rings.
    Calling,
    /// `peer` is calling.
    Ringing,
    Active,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub peer: u128,
    pub state: State,
    /// When it started ringing, or when it was picked up.
    pub since: Instant,
}

/// What changed, for the server to tell the players and the voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// This player's call changed: send them its state.
    Changed(u128),
    /// `to` can't be called now, for `why`.
    Refused { to: u128, why: Refusal },
    /// `callee` didn't pick up `caller`'s call.
    Missed { caller: u128, callee: u128 },
    /// The callee turned the call down.
    Declined { caller: u128 },
    /// The two can hear each other.
    Started(u128, u128),
    /// They can't any more.
    Ended(u128, u128),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The caller is already in a call.
    InCall,
    /// The other player is.
    Busy,
    Offline,
    Yourself,
}

#[derive(Default)]
pub struct Calls {
    lines: HashMap<u128, Line>,
}

impl Calls {
    pub fn line(&self, who: u128) -> Option<Line> {
        self.lines.get(&who).copied()
    }

    pub fn dial(&mut self, caller: u128, callee: u128, online: bool, now: Instant) -> Vec<Event> {
        let why = if caller == callee {
            Some(Refusal::Yourself)
        } else if self.lines.contains_key(&caller) {
            Some(Refusal::InCall)
        } else if !online {
            Some(Refusal::Offline)
        } else if self.lines.contains_key(&callee) {
            Some(Refusal::Busy)
        } else {
            None
        };
        if let Some(why) = why {
            return vec![Event::Refused { to: caller, why }];
        }
        let line = |peer, state| Line {
            peer,
            state,
            since: now,
        };
        self.lines.insert(caller, line(callee, State::Calling));
        self.lines.insert(callee, line(caller, State::Ringing));
        vec![Event::Changed(caller), Event::Changed(callee)]
    }

    /// The ringing phone is picked up, or the call turned down.
    pub fn answer(&mut self, callee: u128, accept: bool, now: Instant) -> Vec<Event> {
        let Some(line) = self.line(callee) else {
            return Vec::new();
        };
        if line.state != State::Ringing {
            return Vec::new();
        }
        let caller = line.peer;
        if !accept {
            self.lines.remove(&callee);
            self.lines.remove(&caller);
            return vec![
                Event::Changed(caller),
                Event::Changed(callee),
                Event::Declined { caller },
            ];
        }
        for (who, peer) in [(caller, callee), (callee, caller)] {
            self.lines.insert(
                who,
                Line {
                    peer,
                    state: State::Active,
                    since: now,
                },
            );
        }
        vec![
            Event::Changed(caller),
            Event::Changed(callee),
            Event::Started(caller, callee),
        ]
    }

    /// Ends `who`'s call, whatever its state: hanging up, logging out.
    pub fn hang_up(&mut self, who: u128) -> Vec<Event> {
        let Some(line) = self.lines.remove(&who) else {
            return Vec::new();
        };
        self.lines.remove(&line.peer);
        let mut events = vec![Event::Changed(who), Event::Changed(line.peer)];
        match line.state {
            State::Active => events.push(Event::Ended(who, line.peer)),
            // The caller gave up: the other one missed it.
            State::Calling => events.push(Event::Missed {
                caller: who,
                callee: line.peer,
            }),
            State::Ringing => events.push(Event::Declined { caller: line.peer }),
        }
        events
    }

    /// Calls that rang too long, given up.
    pub fn tick(&mut self, now: Instant) -> Vec<Event> {
        let late: Vec<u128> = self
            .lines
            .iter()
            .filter(|(_, l)| l.state == State::Calling && now - l.since >= RING)
            .map(|(&who, _)| who)
            .collect();
        late.into_iter().flat_map(|who| self.hang_up(who)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u128 = 1;
    const B: u128 = 2;
    const C: u128 = 3;

    #[test]
    fn a_call_rings_is_picked_up_and_ends() {
        let mut calls = Calls::default();
        let t = Instant::now();
        assert_eq!(
            calls.dial(A, B, true, t),
            [Event::Changed(A), Event::Changed(B)]
        );
        assert_eq!(calls.line(A).unwrap().state, State::Calling);
        assert_eq!(calls.line(B).unwrap().state, State::Ringing);
        // Only the one whose phone rings picks up.
        assert!(calls.answer(A, true, t).is_empty());
        let events = calls.answer(B, true, t);
        assert!(events.contains(&Event::Started(A, B)));
        assert_eq!(calls.line(A).unwrap().state, State::Active);
        let events = calls.hang_up(B);
        assert!(events.contains(&Event::Ended(B, A)));
        assert!(calls.line(A).is_none() && calls.line(B).is_none());
    }

    #[test]
    fn busy_offline_and_yourself_are_refused() {
        let mut calls = Calls::default();
        let t = Instant::now();
        calls.dial(A, B, true, t);
        let refused = |why| vec![Event::Refused { to: C, why }];
        assert_eq!(calls.dial(C, A, true, t), refused(Refusal::Busy));
        assert_eq!(calls.dial(C, B, true, t), refused(Refusal::Busy));
        assert_eq!(calls.dial(C, 9, false, t), refused(Refusal::Offline));
        assert_eq!(calls.dial(C, C, true, t), refused(Refusal::Yourself));
        assert_eq!(
            calls.dial(A, C, true, t),
            vec![Event::Refused {
                to: A,
                why: Refusal::InCall
            }]
        );
    }

    #[test]
    fn declined_given_up_and_unanswered_calls() {
        let mut calls = Calls::default();
        let t = Instant::now();
        calls.dial(A, B, true, t);
        assert!(
            calls
                .answer(B, false, t)
                .contains(&Event::Declined { caller: A })
        );
        assert!(calls.line(A).is_none());

        calls.dial(A, B, true, t);
        assert!(calls.hang_up(A).contains(&Event::Missed {
            caller: A,
            callee: B
        }));

        calls.dial(A, B, true, t);
        assert!(calls.tick(t + RING / 2).is_empty());
        assert!(calls.tick(t + RING).contains(&Event::Missed {
            caller: A,
            callee: B
        }));
        assert!(calls.line(B).is_none());
    }

    #[test]
    fn logging_out_ends_the_call() {
        let mut calls = Calls::default();
        let t = Instant::now();
        calls.dial(A, B, true, t);
        calls.answer(B, true, t);
        assert!(calls.hang_up(A).contains(&Event::Ended(A, B)));
        assert!(calls.hang_up(A).is_empty());
    }
}
