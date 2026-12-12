//! Phone calls, started and changed by other mods (the smartphone). While a
//! call lasts its members hear each other at full volume wherever they are,
//! the way the Voice Chat client plays a group's voice. A call holds two
//! players or more; one left alone is hung up.
//!
//! ```ignore
//! voice_server::calls::start(alex, steve);
//! voice_server::calls::add(alex, sam);   // Sam joins Alex's call
//! voice_server::calls::members(sam);     // [alex, steve, sam]
//! voice_server::calls::leave(steve);     // Alex and Sam go on
//! ```
use std::sync::Mutex;

static CALLS: Calls = Calls::new();

/// Starts a call between `a` and `b`. False when they are the same player or
/// one of them is already in a call.
pub fn start(a: u128, b: u128) -> bool {
    CALLS.start(a, b)
}

/// Adds `new` to `member`'s call. False when `member` is in no call or `new`
/// is already in one.
pub fn add(member: u128, new: u128) -> bool {
    CALLS.add(member, new)
}

/// `player` hangs up; the others go on talking if at least two remain.
pub fn leave(player: u128) {
    CALLS.leave(player);
}

/// `player` hangs up, as [`leave`], and gets who was still in the call.
pub fn end(player: u128) -> Vec<u128> {
    CALLS.end(player)
}

/// Everyone in `player`'s call, `player` included; empty when not in one.
pub fn members(player: u128) -> Vec<u128> {
    CALLS.members(player)
}

/// Someone else in `player`'s call: the other end of a call between two.
pub fn in_call(player: u128) -> Option<u128> {
    CALLS.in_call(player)
}

/// The calls under way, each a list of two players or more.
pub struct Calls(Mutex<Vec<Vec<u128>>>);

impl Calls {
    pub const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    /// The table every hub reads, the one the functions above change.
    pub fn global() -> &'static Calls {
        &CALLS
    }

    pub fn start(&self, a: u128, b: u128) -> bool {
        let mut calls = self.0.lock().unwrap();
        if a == b || find(&calls, a).is_some() || find(&calls, b).is_some() {
            return false;
        }
        calls.push(vec![a, b]);
        true
    }

    pub fn add(&self, member: u128, new: u128) -> bool {
        let mut calls = self.0.lock().unwrap();
        if find(&calls, new).is_some() {
            return false;
        }
        match find(&calls, member) {
            Some(i) => {
                calls[i].push(new);
                true
            }
            None => false,
        }
    }

    pub fn leave(&self, player: u128) {
        self.end(player);
    }

    pub fn end(&self, player: u128) -> Vec<u128> {
        let mut calls = self.0.lock().unwrap();
        let Some(i) = find(&calls, player) else {
            return Vec::new();
        };
        calls[i].retain(|&p| p != player);
        let rest = calls[i].clone();
        if rest.len() < 2 {
            calls.swap_remove(i);
        }
        rest
    }

    pub fn members(&self, player: u128) -> Vec<u128> {
        let calls = self.0.lock().unwrap();
        find(&calls, player).map_or_else(Vec::new, |i| calls[i].clone())
    }

    pub fn in_call(&self, player: u128) -> Option<u128> {
        self.members(player).into_iter().find(|&p| p != player)
    }
}

impl Default for Calls {
    fn default() -> Self {
        Self::new()
    }
}

fn find(calls: &[Vec<u128>], player: u128) -> Option<usize> {
    calls.iter().position(|call| call.contains(&player))
}

#[cfg(test)]
mod tests {
    use super::Calls;

    #[test]
    fn a_call_joins_two_players_until_either_hangs_up() {
        let calls = Calls::new();
        assert!(calls.start(1, 2));
        assert_eq!((calls.in_call(1), calls.in_call(2)), (Some(2), Some(1)));
        assert!(!calls.start(2, 3), "2 is busy");
        assert!(!calls.start(3, 3));
        assert_eq!(calls.end(2), vec![1]);
        assert_eq!((calls.in_call(1), calls.in_call(2)), (None, None));
        assert_eq!(calls.end(1), Vec::<u128>::new());
        assert!(calls.start(2, 3));
    }

    #[test]
    fn a_call_takes_more_players_and_goes_on_without_those_who_leave() {
        let calls = Calls::new();
        assert!(!calls.add(1, 3), "1 is in no call");
        assert!(calls.start(1, 2));
        assert!(calls.add(2, 3));
        assert!(!calls.add(1, 3), "3 is already in it");
        assert!(calls.start(4, 5));
        assert!(!calls.add(1, 4), "4 is in another call");
        assert_eq!(calls.members(3), vec![1, 2, 3]);

        calls.leave(1);
        assert_eq!(calls.members(2), vec![2, 3]);
        assert_eq!(calls.members(1), Vec::<u128>::new());
        assert_eq!(calls.in_call(3), Some(2));

        calls.leave(3);
        assert_eq!(calls.members(2), Vec::<u128>::new(), "alone: hung up");
        assert_eq!(calls.members(4), vec![4, 5]);
    }
}
