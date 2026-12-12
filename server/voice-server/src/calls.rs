//! Phone calls between two players, started and ended by other mods (the
//! smartphone). While a call lasts the two hear each other at full volume
//! wherever they are, the way the Voice Chat client plays a group's voice.
//!
//! ```ignore
//! voice_server::calls::start(caller, callee);
//! voice_server::calls::in_call(callee); // Some(caller)
//! voice_server::calls::end(caller);
//! ```
use std::sync::Mutex;

static CALLS: Calls = Calls::new();

/// Starts a call between `a` and `b`. False when they are the same player or
/// one of them is already in a call: end that one first.
pub fn start(a: u128, b: u128) -> bool {
    CALLS.start(a, b)
}

/// Ends `player`'s call, if any, and returns who was on the other end.
pub fn end(player: u128) -> Option<u128> {
    CALLS.end(player)
}

/// Who `player` is on the phone with.
pub fn in_call(player: u128) -> Option<u128> {
    CALLS.in_call(player)
}

/// The calls under way, each pair once.
pub struct Calls(Mutex<Vec<(u128, u128)>>);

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
        let busy = |id| calls.iter().any(|&(x, y)| x == id || y == id);
        if a == b || busy(a) || busy(b) {
            return false;
        }
        calls.push((a, b));
        true
    }

    pub fn end(&self, player: u128) -> Option<u128> {
        let mut calls = self.0.lock().unwrap();
        let i = calls
            .iter()
            .position(|&(a, b)| a == player || b == player)?;
        let (a, b) = calls.swap_remove(i);
        Some(if a == player { b } else { a })
    }

    pub fn in_call(&self, player: u128) -> Option<u128> {
        let calls = self.0.lock().unwrap();
        calls.iter().find_map(|&(a, b)| match player {
            _ if a == player => Some(b),
            _ if b == player => Some(a),
            _ => None,
        })
    }
}

impl Default for Calls {
    fn default() -> Self {
        Self::new()
    }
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
        assert_eq!(calls.end(2), Some(1));
        assert_eq!((calls.in_call(1), calls.in_call(2)), (None, None));
        assert_eq!(calls.end(1), None);
        assert!(calls.start(2, 3));
    }
}
