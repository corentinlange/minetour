//! A player's 36 inventory slots, to try a trade on before anything is
//! written: a trade that doesn't fit whole changes nothing. `T` is what a
//! slot holds, whatever its count.

#[derive(Clone, Debug, PartialEq)]
pub struct Slots<T>(pub Vec<Option<(T, u32)>>);

/// What a trade takes out of an inventory and puts in.
#[derive(Clone, Debug, PartialEq)]
pub struct Change<T> {
    pub caps: u32,
    pub out: Option<(T, u32)>,
    /// What comes in, how many, and how many a slot takes.
    pub into: Option<(T, u32, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lack {
    Caps,
    Item,
    Room,
}

impl<T: Clone + PartialEq> Slots<T> {
    pub fn count(&self, is: impl Fn(&T) -> bool) -> u32 {
        let held = self.0.iter().flatten();
        held.filter(|(what, _)| is(what)).map(|(_, n)| n).sum()
    }

    /// Takes up to `n`, wherever they are. How many it took.
    pub fn take(&mut self, is: impl Fn(&T) -> bool, n: u32) -> u32 {
        let mut left = n;
        for slot in &mut self.0 {
            if let Some((what, count)) = slot
                && is(what)
            {
                let taken = left.min(*count);
                *count -= taken;
                left -= taken;
                if *count == 0 {
                    *slot = None;
                }
            }
        }
        n - left
    }

    pub fn take_at(&mut self, slot: usize, n: u32) -> bool {
        let Some(Some((_, count))) = self.0.get_mut(slot) else {
            return false;
        };
        if n == 0 || *count < n {
            return false;
        }
        *count -= n;
        if *count == 0 {
            self.0[slot] = None;
        }
        true
    }

    /// How many more of `what` fit, `most` in a slot.
    pub fn room(&self, what: &T, most: u32) -> u32 {
        let room = |slot: &Option<(T, u32)>| match slot {
            None => most,
            Some((held, count)) if held == what => most.saturating_sub(*count),
            Some(_) => 0,
        };
        self.0.iter().map(room).sum()
    }

    /// Puts all `n` in, first with the same ones; or nothing.
    pub fn put(&mut self, what: &T, n: u32, most: u32) -> bool {
        if self.room(what, most) < n {
            return false;
        }
        let mut left = n;
        for slot in &mut self.0 {
            if let Some((held, count)) = slot
                && held == what
            {
                let put = left.min(most.saturating_sub(*count));
                *count += put;
                left -= put;
            }
        }
        for slot in &mut self.0 {
            if left > 0 && slot.is_none() {
                let put = left.min(most);
                *slot = Some((what.clone(), put));
                left -= put;
            }
        }
        true
    }

    /// The inventory after `change`, and whether all it takes was there.
    pub fn after(&self, change: &Change<T>, is_cap: impl Fn(&T) -> bool) -> Result<After<T>, Lack> {
        let mut slots = self.clone();
        let mut lack = None;
        if slots.take(is_cap, change.caps) < change.caps {
            lack = Some(Lack::Caps);
        }
        if let Some((what, n)) = &change.out
            && slots.take(|held| held == what, *n) < *n
        {
            lack = Some(Lack::Item);
        }
        if let Some((what, n, most)) = &change.into
            && !slots.put(what, *n, *most)
        {
            return Err(Lack::Room);
        }
        Ok(After { slots, lack })
    }

    /// The inventory after the whole trade.
    pub fn trade(&self, change: &Change<T>, is_cap: impl Fn(&T) -> bool) -> Result<Self, Lack> {
        if self.count(&is_cap) < change.caps {
            return Err(Lack::Caps);
        }
        let after = self.after(change, is_cap)?;
        after.lack.map_or(Ok(after.slots), Err)
    }
}

pub struct After<T> {
    pub slots: Slots<T>,
    pub lack: Option<Lack>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(held: &[Option<(&'static str, u32)>]) -> Slots<&'static str> {
        Slots(held.to_vec())
    }

    fn is_cap(what: &&str) -> bool {
        *what == "cap"
    }

    fn buying(caps: u32, n: u32) -> Change<&'static str> {
        Change {
            caps,
            out: None,
            into: Some(("iron", n, 64)),
        }
    }

    #[test]
    fn a_trade_is_whole_or_nothing() {
        let held = slots(&[Some(("cap", 10)), Some(("iron", 60)), None]);
        let after = held.trade(&buying(4, 16), is_cap).unwrap();
        assert_eq!(
            after,
            slots(&[Some(("cap", 6)), Some(("iron", 64)), Some(("iron", 12))])
        );
        assert_eq!(held.trade(&buying(11, 1), is_cap), Err(Lack::Caps));
        assert_eq!(held.trade(&buying(1, 69), is_cap), Err(Lack::Room));
    }

    #[test]
    fn the_last_caps_leave_room_for_what_they_buy() {
        let held = slots(&[Some(("cap", 5)), Some(("dirt", 64))]);
        assert_eq!(held.trade(&buying(4, 1), is_cap), Err(Lack::Room));
        assert_eq!(
            held.trade(&buying(5, 1), is_cap).unwrap(),
            slots(&[Some(("iron", 1)), Some(("dirt", 64))])
        );
    }

    #[test]
    fn caps_are_taken_from_several_slots() {
        let mut held = slots(&[Some(("cap", 5)), Some(("dirt", 1)), Some(("cap", 5))]);
        assert_eq!(held.count(is_cap), 10);
        assert_eq!(held.take(is_cap, 7), 7);
        assert_eq!(held, slots(&[None, Some(("dirt", 1)), Some(("cap", 3))]));
        assert_eq!(held.take(is_cap, 7), 3);
    }

    #[test]
    fn a_slot_gives_what_it_has() {
        let mut held = slots(&[Some(("dirt", 3)), None]);
        assert!(!held.take_at(0, 4) && !held.take_at(1, 1) && !held.take_at(9, 1));
        assert!(!held.take_at(0, 0));
        assert!(held.take_at(0, 2) && held.take_at(0, 1));
        assert_eq!(held, slots(&[None, None]));
    }

    #[test]
    fn a_trade_done_again_takes_what_is_left() {
        let held = slots(&[Some(("cap", 2)), None]);
        let after = held.after(&buying(4, 1), is_cap).ok().unwrap();
        assert_eq!(after.lack, Some(Lack::Caps));
        assert_eq!(after.slots, slots(&[Some(("iron", 1)), None]));
    }
}
