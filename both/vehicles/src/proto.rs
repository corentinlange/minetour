//! What a client tells the server: the driver's pedals and wheel, and the
//! keys that do something (horn, engine, boost, change of seat).
use crate::physics::Controls;

/// The keys the driver holds, each time they change (and once a second).
pub const INPUT: &str = "vehicles:input";
/// A key pressed: horn, engine, boost, a seat.
pub const ACT: &str = "vehicles:act";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Horn,
    Engine,
    /// A boost, if it is charged: the server decides.
    Boost,
    /// Move to a place, 0 the driver's.
    Seat(u8),
}

const BITS: [u8; 5] = [1, 2, 4, 8, 16];

pub fn write_input(c: Controls) -> Vec<u8> {
    let held = [c.forward, c.back, c.left, c.right, c.brake];
    let flags = held
        .iter()
        .zip(BITS)
        .filter(|(on, _)| **on)
        .fold(0, |acc, (_, bit)| acc | bit);
    vec![flags]
}

pub fn read_input(bytes: &[u8]) -> Option<Controls> {
    let [flags] = bytes else {
        return None;
    };
    if flags & !31 != 0 {
        return None;
    }
    let on = |bit: u8| flags & bit != 0;
    Some(Controls {
        forward: on(1),
        back: on(2),
        left: on(4),
        right: on(8),
        brake: on(16),
    })
}

pub fn write_act(act: Act) -> Vec<u8> {
    match act {
        Act::Horn => vec![1],
        Act::Engine => vec![2],
        Act::Seat(n) => vec![3, n],
        Act::Boost => vec![4],
    }
}

pub fn read_act(bytes: &[u8]) -> Option<Act> {
    match bytes {
        [1] => Some(Act::Horn),
        [2] => Some(Act::Engine),
        [3, n] if *n < 9 => Some(Act::Seat(*n)),
        [4] => Some(Act::Boost),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_go_through() {
        for flags in 0..32u8 {
            let c = read_input(&[flags]).unwrap();
            assert_eq!(write_input(c), vec![flags]);
        }
        let c = Controls {
            forward: true,
            right: true,
            ..Controls::default()
        };
        assert_eq!(read_input(&write_input(c)), Some(c));
    }

    #[test]
    fn malformed_inputs_are_refused() {
        assert_eq!(read_input(&[]), None);
        assert_eq!(read_input(&[1, 2]), None);
        assert_eq!(read_input(&[64]), None);
    }

    #[test]
    fn acts_go_through() {
        for act in [
            Act::Horn,
            Act::Engine,
            Act::Boost,
            Act::Seat(0),
            Act::Seat(8),
        ] {
            assert_eq!(read_act(&write_act(act)), Some(act));
        }
        assert_eq!(read_act(&[3, 9]), None);
        assert_eq!(read_act(&[3]), None);
        assert_eq!(read_act(&[7]), None);
        assert_eq!(read_act(&[4, 0]), None);
        assert_eq!(read_act(&[]), None);
    }
}
