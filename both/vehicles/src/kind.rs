//! The two vehicles and what sets them apart.
use crate::physics::{Body, Handling};
use crate::shapes::{self, Shape};

/// The invisible seats the passengers sit on, one per place, riding the
/// vehicle in order.
pub const SEAT: &str = "vehicles:seat";

/// A seat, in blocks from the vehicle's feet: x to its left, y up, z forward.
pub type Seat = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Car,
    Minibus,
}

pub struct Spec {
    /// The entity type and the item that places it.
    pub id: &'static str,
    /// Its name, in French.
    pub name: &'static str,
    pub feminine: bool,
    pub body: Body,
    pub handling: Handling,
    /// The places, the driver's first. Its entity type has the same points,
    /// divided by its `minecraft:scale`, as `passenger_attachments`.
    pub seats: &'static [Seat],
    pub horn: &'static str,
    /// The dye it comes in.
    pub color: u8,
    pub wheel_radius: f64,
    /// Water deeper than this, from its bottom, stalls the engine.
    pub flood_depth: f64,
    /// The engine's pitch at idle.
    pub engine_pitch: f32,
    pub shape: &'static Shape,
}

const CAR: Spec = Spec {
    id: "vehicles:car",
    name: "Voiture",
    feminine: true,
    body: Body {
        length: 4.0,
        width: 1.9,
        height: 1.9,
    },
    handling: Handling {
        max_speed: 0.75,
        reverse_speed: 0.22,
        accel: 0.028,
        brake: 0.07,
        coast: 0.01,
        turn: 5.0,
        step: 2.1,
        climb: 0.3,
    },
    seats: &[
        [0.46875, 0.5625, 0.1875],
        [-0.46875, 0.5625, 0.1875],
        [0.5, 0.5625, -1.0625],
        [0.0, 0.5625, -1.0625],
        [-0.5, 0.5625, -1.0625],
    ],
    horn: "vehicles:horn.car",
    color: 14,
    wheel_radius: 0.4375,
    flood_depth: 0.9,
    engine_pitch: 1.0,
    shape: &shapes::CAR,
};

const MINIBUS: Spec = Spec {
    id: "vehicles:minibus",
    name: "Minibus",
    feminine: false,
    body: Body {
        length: 6.0,
        width: 2.25,
        height: 2.5,
    },
    handling: Handling {
        max_speed: 0.6,
        reverse_speed: 0.18,
        accel: 0.02,
        brake: 0.06,
        coast: 0.01,
        turn: 3.8,
        step: 2.1,
        climb: 0.25,
    },
    seats: &[
        [0.6875, 0.75, 1.375],
        [0.0, 0.75, 1.375],
        [-0.6875, 0.75, 1.375],
        [0.6875, 0.75, 0.125],
        [0.0, 0.75, 0.125],
        [-0.6875, 0.75, 0.125],
        [0.6875, 0.75, -1.125],
        [0.0, 0.75, -1.125],
        [-0.6875, 0.75, -1.125],
    ],
    horn: "vehicles:horn.minibus",
    color: 0,
    wheel_radius: 0.4375,
    flood_depth: 1.1,
    engine_pitch: 0.8,
    shape: &shapes::MINIBUS,
};

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Car, Kind::Minibus];

    pub fn spec(self) -> &'static Spec {
        match self {
            Kind::Car => &CAR,
            Kind::Minibus => &MINIBUS,
        }
    }

    /// The vehicle of an entity type or an item id.
    pub fn from_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.spec().id == id)
    }

    /// What it is called in saves: `car`, `minibus`.
    pub fn path(self) -> &'static str {
        self.spec().id.trim_start_matches("vehicles:")
    }

    pub fn from_path(path: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.path() == path)
    }
}

impl Spec {
    /// "la voiture", "le minibus".
    pub fn the(&self) -> String {
        let article = if self.feminine { "la" } else { "le" };
        format!("{article} {}", self.name.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seats in the entity types' JSON are the ones the server reasons
    /// with, divided by the scale the type sets; that scale makes the cat's
    /// box (0.6 wide) as wide as the vehicle, to click and see it.
    #[test]
    fn entity_types_match_the_specs() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            let path = format!("data/vehicles/horizon/entity_type/{}.json", kind.path());
            let text = std::fs::read_to_string(&path).expect("entity type file");
            let scale = number_after(&text, "\"minecraft:scale\":");
            assert!((scale * 0.6 - spec.body.width).abs() < 0.1, "{path}: scale");
            let points = text
                .split("\"passenger_attachments\":")
                .nth(1)
                .expect("passenger_attachments");
            let numbers: Vec<f64> = points
                .split(']')
                .take(spec.seats.len())
                .map(|p| p.trim_start_matches([',', ' ', '\n', '[']))
                .flat_map(|p| {
                    p.split(',')
                        .map(|n| n.trim().parse::<f64>().expect("number"))
                })
                .collect();
            assert_eq!(numbers.len(), spec.seats.len() * 3, "{path}: seat count");
            for (seat, point) in spec.seats.iter().zip(numbers.chunks(3)) {
                for i in 0..3 {
                    assert!(
                        (seat[i] - point[i] * scale).abs() < 1e-6,
                        "{path}: {seat:?}"
                    );
                }
            }
        }
    }

    fn number_after(text: &str, key: &str) -> f64 {
        let rest = text.split(key).nth(1).expect(key);
        let end = rest.find([',', '}', '\n']).unwrap_or(rest.len());
        rest[..end].trim().parse().expect("number")
    }

    #[test]
    fn ids_and_paths_go_both_ways() {
        for kind in Kind::ALL {
            assert_eq!(Kind::from_id(kind.spec().id), Some(kind));
            assert_eq!(Kind::from_path(kind.path()), Some(kind));
        }
        assert_eq!(Kind::from_id(SEAT), None);
        assert_eq!(Kind::Car.spec().the(), "la voiture");
        assert_eq!(Kind::Minibus.spec().the(), "le minibus");
    }

    #[test]
    fn seats_fit_inside_the_body() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            assert_eq!(spec.seats.len(), if kind == Kind::Car { 5 } else { 9 });
            for s in spec.seats {
                assert!(s[0].abs() < spec.body.width / 2.0);
                assert!(s[2].abs() < spec.body.length / 2.0);
                assert!(s[1] > 0.0 && s[1] + 1.0 < spec.body.height);
            }
            // The driver sits on the left, in front.
            assert!(spec.seats[0][0] > 0.0);
            assert!(spec.seats.iter().all(|s| s[2] <= spec.seats[0][2]));
        }
    }
}
