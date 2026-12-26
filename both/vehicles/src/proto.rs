//! What a client tells the server: the driver's pedals and wheel, the
//! keys that do something (horn, engine, boost, change of seat) and the
//! right clicks on a vehicle (a door, a place), and that one ran into them.
use crate::client::DOORS;
use crate::physics::Controls;

/// The keys the driver holds, each time they change (and once a second).
pub const INPUT: &str = "vehicles:input";
/// A key pressed (horn, engine, boost, a seat), a right click, or a hit.
pub const ACT: &str = "vehicles:act";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Horn,
    Engine,
    /// A boost, if it is charged: the server decides.
    Boost,
    /// Move to a place, 0 the driver's.
    Seat(u8),
    /// Seated: open or shut one's own door.
    OwnDoor,
    /// From outside, a right click on `vehicle` (its entity id): open or
    /// shut its door `door` (the boot: open its chest).
    Door {
        vehicle: u32,
        door: u8,
    },
    /// From outside, through its open door: sit in `vehicle`'s place `place`.
    SitIn {
        vehicle: u32,
        place: u8,
    },
    /// On foot: `vehicle` ran into me, at `speed` hundredths of a block a tick.
    Hit {
        vehicle: u32,
        speed: u8,
    },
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
        Act::OwnDoor => vec![5],
        Act::Door { vehicle, door } => with_vehicle(6, vehicle, door),
        Act::SitIn { vehicle, place } => with_vehicle(7, vehicle, place),
        Act::Hit { vehicle, speed } => with_vehicle(8, vehicle, speed),
    }
}

fn with_vehicle(tag: u8, vehicle: u32, n: u8) -> Vec<u8> {
    let mut out = vec![tag];
    out.extend(vehicle.to_be_bytes());
    out.push(n);
    out
}

pub fn read_act(bytes: &[u8]) -> Option<Act> {
    match bytes {
        [1] => Some(Act::Horn),
        [2] => Some(Act::Engine),
        [3, n] if *n < 9 => Some(Act::Seat(*n)),
        [4] => Some(Act::Boost),
        [5] => Some(Act::OwnDoor),
        [6, a, b, c, d, n] if usize::from(*n) < DOORS => Some(Act::Door {
            vehicle: u32::from_be_bytes([*a, *b, *c, *d]),
            door: *n,
        }),
        [7, a, b, c, d, n] if *n < 9 => Some(Act::SitIn {
            vehicle: u32::from_be_bytes([*a, *b, *c, *d]),
            place: *n,
        }),
        [8, a, b, c, d, n] => Some(Act::Hit {
            vehicle: u32::from_be_bytes([*a, *b, *c, *d]),
            speed: *n,
        }),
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
            Act::OwnDoor,
            Act::Door {
                vehicle: 70_000,
                door: 4,
            },
            Act::SitIn {
                vehicle: u32::MAX,
                place: 8,
            },
            Act::Hit {
                vehicle: 70_000,
                speed: 105,
            },
        ] {
            assert_eq!(read_act(&write_act(act)), Some(act));
        }
        assert_eq!(read_act(&[3, 9]), None);
        assert_eq!(read_act(&[3]), None);
        assert_eq!(read_act(&[7]), None);
        assert_eq!(read_act(&[4, 0]), None);
        assert_eq!(read_act(&[]), None);
        assert_eq!(read_act(&[5, 0]), None);
        assert_eq!(read_act(&[6, 0, 0, 1, 0, 8]), None);
        assert_eq!(read_act(&[7, 0, 0, 1, 0, 9]), None);
        assert_eq!(read_act(&[7, 0, 0, 1, 0]), None);
    }
}
