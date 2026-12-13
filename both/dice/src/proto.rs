//! What a client tells the server: the left click, held, let go.
use crate::physics::CHARGE_TICKS;

/// The throw: how many ticks the left click was held.
pub const THROW: &str = "dice:throw";

pub fn write_throw(held_ticks: u32) -> Vec<u8> {
    vec![held_ticks.min(CHARGE_TICKS) as u8]
}

pub fn read_throw(bytes: &[u8]) -> Option<u32> {
    match bytes {
        [n] if u32::from(*n) <= CHARGE_TICKS => Some(u32::from(*n)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_throw_goes_through_and_is_capped() {
        for held in 0..=CHARGE_TICKS {
            assert_eq!(read_throw(&write_throw(held)), Some(held));
        }
        assert_eq!(read_throw(&write_throw(9999)), Some(CHARGE_TICKS));
    }

    #[test]
    fn malformed_throws_are_refused() {
        assert_eq!(read_throw(&[]), None);
        assert_eq!(read_throw(&[1, 2]), None);
        assert_eq!(read_throw(&[CHARGE_TICKS as u8 + 1]), None);
    }
}
