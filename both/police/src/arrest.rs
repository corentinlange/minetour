//! Who the officers have hit enough to be taken to the station: the blows
//! each player took in a row, whichever officer gave them.
use std::collections::HashMap;

#[derive(Default)]
pub struct Blows {
    /// By player: how many in a row, and the tick of the last one.
    taken: HashMap<u128, (u32, u64)>,
}

impl Blows {
    /// `player` takes a blow at tick `now`, in a row with the last one when
    /// it is within `within` ticks. True when it is the `enough`-th: their
    /// count starts over.
    pub fn take(&mut self, player: u128, now: u64, enough: u32, within: u64) -> bool {
        if enough == 0 {
            return false;
        }
        self.taken.retain(|_, (_, last)| now - *last <= within);
        let (count, last) = self.taken.entry(player).or_insert((0, now));
        *count += 1;
        *last = now;
        if *count < enough {
            return false;
        }
        self.taken.remove(&player);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enough_blows_in_a_row_and_no_fewer() {
        let mut blows = Blows::default();
        assert!(!blows.take(1, 0, 3, 100));
        assert!(!blows.take(1, 20, 3, 100));
        assert!(!blows.take(2, 25, 3, 100), "each their own");
        assert!(blows.take(1, 40, 3, 100));
        assert!(!blows.take(1, 60, 3, 100), "it starts over");
    }

    #[test]
    fn a_rest_starts_the_count_over() {
        let mut blows = Blows::default();
        assert!(!blows.take(1, 0, 2, 100));
        assert!(!blows.take(1, 101, 2, 100));
        assert!(blows.take(1, 201, 2, 100));
        assert!(!blows.take(1, 202, 0, 100), "nobody is arrested");
    }
}
