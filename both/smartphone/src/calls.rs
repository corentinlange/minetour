//! Phone calls, as states: one calls, the other's phone rings, they talk;
//! anyone on the call can add someone, whose phone rings in turn. Leaving
//! keeps the others on the line; the call ends when one is left with
//! nobody ringing. The voice itself is [`crate::voice`]'s.
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long a phone rings before the call is given up.
pub const RING: Duration = Duration::from_secs(30);
/// The most players on one call, ringing ones included.
pub const MAX_MEMBERS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// On the line.
    Joined,
    /// Their phone rings.
    Ringing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub who: u128,
    pub state: State,
    /// Who called them in.
    pub by: u128,
    /// When their phone started ringing, or when they picked up.
    pub since: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// In the order they came.
    pub members: Vec<Member>,
    /// When a second player first picked up.
    pub live: Option<Instant>,
}

impl Call {
    fn joined(&self) -> impl Iterator<Item = u128> + '_ {
        self.members
            .iter()
            .filter(|m| m.state == State::Joined)
            .map(|m| m.who)
    }

    fn member(&self, who: u128) -> Option<&Member> {
        self.members.iter().find(|m| m.who == who)
    }
}

/// What changed, for the server to tell the players and the voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// This player's call changed: send them its state.
    Changed(u128),
    /// `to` can't call now, for `why`.
    Refused { to: u128, why: Refusal },
    /// `callee` didn't pick up `caller`'s call: it rang out, or everyone
    /// on it hung up first.
    Missed {
        caller: u128,
        callee: u128,
        rang_out: bool,
    },
    /// `callee` turned `caller`'s call down.
    Declined { caller: u128, callee: u128 },
    /// The first two on a call hear each other.
    Started(u128, u128),
    /// `new` joins `member`'s voice.
    Joined { member: u128, new: u128 },
    /// `who` hears the call no more.
    Left(u128),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The caller's own phone rings: they answer first.
    Ringing,
    /// The other player is on a call, or their phone rings.
    Busy,
    /// They are already on the caller's call.
    AlreadyThere,
    Full,
    Offline,
    Yourself,
}

#[derive(Default)]
pub struct Calls {
    calls: HashMap<u32, Call>,
    /// Which call each player is on, or rung by.
    of: HashMap<u128, u32>,
    next: u32,
}

impl Calls {
    /// The call `who` is on, or rung by.
    pub fn call_of(&self, who: u128) -> Option<&Call> {
        self.calls.get(self.of.get(&who)?)
    }

    pub fn member(&self, who: u128) -> Option<Member> {
        self.call_of(who)?.member(who).copied()
    }

    /// Everyone on a call, ringing or not.
    pub fn everyone(&self) -> Vec<u128> {
        self.of.keys().copied().collect()
    }

    /// `caller` calls `callee`: a new call, or `callee` added to the one
    /// `caller` is on.
    pub fn dial(&mut self, caller: u128, callee: u128, online: bool, now: Instant) -> Vec<Event> {
        let mine = self.of.get(&caller).copied();
        let why = if caller == callee {
            Some(Refusal::Yourself)
        } else if self
            .member(caller)
            .is_some_and(|m| m.state == State::Ringing)
        {
            Some(Refusal::Ringing)
        } else if !online {
            Some(Refusal::Offline)
        } else if mine.is_some() && self.of.get(&callee) == mine.as_ref() {
            Some(Refusal::AlreadyThere)
        } else if self.of.contains_key(&callee) {
            Some(Refusal::Busy)
        } else if mine.is_some_and(|id| self.calls[&id].members.len() >= MAX_MEMBERS) {
            Some(Refusal::Full)
        } else {
            None
        };
        if let Some(why) = why {
            return vec![Event::Refused { to: caller, why }];
        }
        let id = match mine {
            Some(id) => id,
            None => {
                self.next = self.next.wrapping_add(1);
                let id = self.next;
                let first = Member {
                    who: caller,
                    state: State::Joined,
                    by: caller,
                    since: now,
                };
                let call = Call {
                    members: vec![first],
                    live: None,
                };
                self.calls.insert(id, call);
                self.of.insert(caller, id);
                id
            }
        };
        if let Some(call) = self.calls.get_mut(&id) {
            call.members.push(Member {
                who: callee,
                state: State::Ringing,
                by: caller,
                since: now,
            });
        }
        self.of.insert(callee, id);
        self.changed(id)
    }

    /// `who`'s ringing phone is picked up, or the call turned down.
    pub fn answer(&mut self, who: u128, accept: bool, now: Instant) -> Vec<Event> {
        if self.member(who).is_none_or(|m| m.state != State::Ringing) {
            return Vec::new();
        }
        if !accept {
            return self.hang_up(who);
        }
        let id = self.of[&who];
        let Some(call) = self.calls.get_mut(&id) else {
            return Vec::new();
        };
        let on_line: Vec<u128> = call.joined().collect();
        for m in &mut call.members {
            if m.who == who {
                m.state = State::Joined;
                m.since = now;
            }
        }
        call.live.get_or_insert(now);
        let mut events = self.changed(id);
        match on_line.as_slice() {
            [] => {}
            [alone] => events.push(Event::Started(*alone, who)),
            [member, ..] => events.push(Event::Joined {
                member: *member,
                new: who,
            }),
        }
        events
    }

    /// `who` leaves their call, whatever its state: hanging up, turning it
    /// down, logging out, dropping the phone.
    pub fn hang_up(&mut self, who: u128) -> Vec<Event> {
        let Some(id) = self.of.remove(&who) else {
            return Vec::new();
        };
        let Some(call) = self.calls.get_mut(&id) else {
            return Vec::new();
        };
        let Some(at) = call.members.iter().position(|m| m.who == who) else {
            return Vec::new();
        };
        let gone = call.members.remove(at);
        let mut events = vec![Event::Changed(who)];
        match gone.state {
            State::Ringing => events.push(Event::Declined {
                caller: gone.by,
                callee: who,
            }),
            State::Joined if call.live.is_some() => events.push(Event::Left(who)),
            State::Joined => {}
        }
        events.extend(self.settle(id));
        events
    }

    /// Ends the call when one is left with nobody ringing, or nobody is on
    /// the line; else tells everyone on it what changed.
    fn settle(&mut self, id: u32) -> Vec<Event> {
        let Some(call) = self.calls.get(&id) else {
            return Vec::new();
        };
        let joined: Vec<u128> = call.joined().collect();
        let ringing = call.members.len() - joined.len();
        let over = joined.is_empty() || (joined.len() == 1 && ringing == 0);
        if !over {
            let mut events = self.changed(id);
            // Alone on the line, waiting for someone to pick up: no voice.
            if let [alone] = joined.as_slice()
                && call.live.is_some()
            {
                events.push(Event::Left(*alone));
            }
            return events;
        }
        let Some(call) = self.calls.remove(&id) else {
            return Vec::new();
        };
        let mut events = Vec::new();
        for m in call.members {
            self.of.remove(&m.who);
            events.push(Event::Changed(m.who));
            match m.state {
                State::Ringing => events.push(Event::Missed {
                    caller: m.by,
                    callee: m.who,
                    rang_out: false,
                }),
                State::Joined if call.live.is_some() => events.push(Event::Left(m.who)),
                State::Joined => {}
            }
        }
        events
    }

    /// Phones that rang too long stop ringing.
    pub fn tick(&mut self, now: Instant) -> Vec<Event> {
        let late: Vec<Member> = self
            .calls
            .values()
            .flat_map(|c| &c.members)
            .filter(|m| m.state == State::Ringing && now - m.since >= RING)
            .copied()
            .collect();
        let mut events = Vec::new();
        for m in late {
            let Some(id) = self.of.remove(&m.who) else {
                continue;
            };
            if let Some(call) = self.calls.get_mut(&id) {
                call.members.retain(|x| x.who != m.who);
            }
            events.push(Event::Changed(m.who));
            events.push(Event::Missed {
                caller: m.by,
                callee: m.who,
                rang_out: true,
            });
            events.extend(self.settle(id));
        }
        events
    }

    fn changed(&self, id: u32) -> Vec<Event> {
        self.calls.get(&id).map_or_else(Vec::new, |c| {
            c.members.iter().map(|m| Event::Changed(m.who)).collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u128 = 1;
    const B: u128 = 2;
    const C: u128 = 3;
    const D: u128 = 4;

    fn state(calls: &Calls, who: u128) -> Option<State> {
        calls.member(who).map(|m| m.state)
    }

    fn refused(to: u128, why: Refusal) -> Vec<Event> {
        vec![Event::Refused { to, why }]
    }

    #[test]
    fn a_call_rings_is_picked_up_and_ends() {
        let mut calls = Calls::default();
        let t = Instant::now();
        assert_eq!(
            calls.dial(A, B, true, t),
            [Event::Changed(A), Event::Changed(B)]
        );
        assert_eq!(state(&calls, A), Some(State::Joined));
        assert_eq!(state(&calls, B), Some(State::Ringing));
        assert!(calls.call_of(A).unwrap().live.is_none());
        // Only the one whose phone rings picks up.
        assert!(calls.answer(A, true, t).is_empty());
        let events = calls.answer(B, true, t);
        assert!(events.contains(&Event::Started(A, B)));
        assert!(calls.call_of(A).unwrap().live.is_some());
        let events = calls.hang_up(B);
        assert!(events.contains(&Event::Left(B)));
        assert!(events.contains(&Event::Left(A)));
        assert!(events.contains(&Event::Changed(A)));
        assert!(calls.member(A).is_none() && calls.member(B).is_none());
        assert!(calls.everyone().is_empty());
    }

    #[test]
    fn busy_offline_and_yourself_are_refused() {
        let mut calls = Calls::default();
        let t = Instant::now();
        calls.dial(A, B, true, t);
        assert_eq!(calls.dial(C, A, true, t), refused(C, Refusal::Busy));
        assert_eq!(calls.dial(C, B, true, t), refused(C, Refusal::Busy));
        assert_eq!(calls.dial(C, 9, false, t), refused(C, Refusal::Offline));
        assert_eq!(calls.dial(C, C, true, t), refused(C, Refusal::Yourself));
        assert_eq!(calls.dial(B, C, true, t), refused(B, Refusal::Ringing));
        assert_eq!(calls.dial(A, B, true, t), refused(A, Refusal::AlreadyThere));
    }

    #[test]
    fn declined_given_up_and_unanswered_calls() {
        let mut calls = Calls::default();
        let t = Instant::now();
        calls.dial(A, B, true, t);
        let events = calls.answer(B, false, t);
        assert!(events.contains(&Event::Declined {
            caller: A,
            callee: B
        }));
        assert!(calls.member(A).is_none());

        calls.dial(A, B, true, t);
        assert!(calls.hang_up(A).contains(&Event::Missed {
            caller: A,
            callee: B,
            rang_out: false
        }));
        assert!(calls.member(B).is_none());

        calls.dial(A, B, true, t);
        assert!(calls.tick(t + RING / 2).is_empty());
        let events = calls.tick(t + RING);
        assert!(events.contains(&Event::Missed {
            caller: A,
            callee: B,
            rang_out: true
        }));
        assert!(events.contains(&Event::Changed(A)));
        assert!(calls.member(A).is_none() && calls.member(B).is_none());
    }

    #[test]
    fn a_third_player_is_added_and_the_others_stay_when_one_leaves() {
        let mut calls = Calls::default();
        let t = Instant::now();
        calls.dial(A, B, true, t);
        calls.answer(B, true, t);
        // B adds C: C's phone rings, A and B go on talking.
        let events = calls.dial(B, C, true, t);
        assert!(events.contains(&Event::Changed(A)));
        assert_eq!(state(&calls, C), Some(State::Ringing));
        assert_eq!(calls.member(C).unwrap().by, B);
        let events = calls.answer(C, true, t);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Joined { new: C, .. }))
        );
        assert_eq!(calls.call_of(A).unwrap().members.len(), 3);

        // A leaves: B and C are still on.
        let events = calls.hang_up(A);
        assert!(events.contains(&Event::Left(A)));
        assert!(!events.contains(&Event::Left(B)));
        assert_eq!(state(&calls, B), Some(State::Joined));
        assert_eq!(state(&calls, C), Some(State::Joined));
        // C leaves: B is alone, the call ends.
        let events = calls.hang_up(C);
        assert!(events.contains(&Event::Left(B)));
        assert!(calls.member(B).is_none());
    }

    #[test]
    fn one_left_waits_for_the_one_ringing() {
        let mut calls = Calls::default();
        let t = Instant::now();
        calls.dial(A, B, true, t);
        calls.answer(B, true, t);
        calls.dial(A, C, true, t);
        // B leaves while C's phone rings: A waits, without voice.
        let events = calls.hang_up(B);
        assert!(events.contains(&Event::Left(A)));
        assert_eq!(state(&calls, A), Some(State::Joined));
        // C picks up: the voice starts again between A and C.
        let events = calls.answer(C, true, t);
        assert!(events.contains(&Event::Started(A, C)));
        // Someone on another call can't be added.
        calls.dial(D, B, true, t);
        assert_eq!(calls.dial(A, D, true, t), refused(A, Refusal::Busy));
    }

    #[test]
    fn a_call_holds_at_most_eight() {
        let mut calls = Calls::default();
        let t = Instant::now();
        for who in 2..=MAX_MEMBERS as u128 {
            let events = calls.dial(A, who, true, t);
            assert!(!matches!(events[0], Event::Refused { .. }));
        }
        assert_eq!(calls.dial(A, 99, true, t), refused(A, Refusal::Full));
    }

    #[test]
    fn logging_out_ends_the_call() {
        let mut calls = Calls::default();
        let t = Instant::now();
        calls.dial(A, B, true, t);
        calls.answer(B, true, t);
        assert!(calls.hang_up(A).contains(&Event::Left(A)));
        assert!(calls.hang_up(A).is_empty());
        assert!(calls.member(B).is_none());
    }
}
