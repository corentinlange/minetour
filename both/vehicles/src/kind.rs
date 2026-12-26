//! The two vehicles and what sets them apart.
use crate::physics::{Aabb, Body, Handling};
use crate::shapes::{self, Shape};

/// The invisible seats the passengers sit on, one per place, riding the
/// vehicle in order.
pub const SEAT: &str = "vehicles:seat";

/// A seat, in blocks from the vehicle's feet: x to its left, y up, z forward.
pub type Seat = [f64; 3];

/// A seated player's eyes above their seat: the game puts a rider's feet
/// 0.6 below the point it rides at, and the eyes 1.62 above the feet.
#[cfg(test)]
pub const EYE: f64 = 1.02;

/// How far away players are sent a vehicle, in blocks: as far as a boat,
/// farther than the cat it is made from (128).
pub const TRACKING: f64 = 160.0;

/// A door, in the vehicle's frame (blocks, x to its left, y up, z forward).
pub struct Door {
    pub name: &'static str,
    /// Where a click on it shut opens it, and its outline (open, its panel
    /// is clicked where it moved to: `doors.rs`).
    pub area: Aabb,
    /// Where someone getting out by it stands (x, z); None for the back.
    pub outside: Option<[f64; 2]>,
}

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
    /// What people walk into and stand on, in its frame: the lower body with
    /// the bonnet, and the cabin.
    pub solids: &'static [Aabb],
    pub handling: Handling,
    /// The places, the driver's first. Its entity type has the same points
    /// as `passenger_attachments`.
    pub seats: &'static [Seat],
    /// What each place is called.
    pub seat_names: &'static [&'static str],
    /// The door of each place.
    pub seat_doors: &'static [usize],
    /// The doors, the boot's (or tailgate's) last: the shape draws them in
    /// the same order.
    pub doors: &'static [Door],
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
    solids: &[
        [-0.95, 0.0, -2.0, 0.95, 1.125, 2.0],
        [-0.875, 1.125, -1.625, 0.875, 1.875, 0.5],
    ],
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
        [0.46875, 0.5625, 0.0],
        [-0.46875, 0.5625, 0.0],
        [0.5, 0.5625, -1.0625],
        [0.0, 0.5625, -1.0625],
        [-0.5, 0.5625, -1.0625],
    ],
    seat_names: &[
        "Volant",
        "Passager avant",
        "Arrière gauche",
        "Arrière milieu",
        "Arrière droite",
    ],
    seat_doors: &[0, 1, 2, 3, 3],
    doors: &[
        Door {
            name: "Porte avant gauche",
            area: [0.65, 0.375, -0.5625, 1.05, 1.875, 0.375],
            outside: Some([1.45, -0.1]),
        },
        Door {
            name: "Porte avant droite",
            area: [-1.05, 0.375, -0.5625, -0.65, 1.875, 0.375],
            outside: Some([-1.45, -0.1]),
        },
        Door {
            name: "Porte arrière gauche",
            area: [0.65, 0.375, -1.5, 1.05, 1.875, -0.5625],
            outside: Some([1.45, -1.05]),
        },
        Door {
            name: "Porte arrière droite",
            area: [-1.05, 0.375, -1.5, -0.65, 1.875, -0.5625],
            outside: Some([-1.45, -1.05]),
        },
        Door {
            name: "Coffre",
            area: [-0.95, 0.375, -2.0, 0.95, 1.875, -1.55],
            outside: None,
        },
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
    solids: &[
        [-1.125, 0.0, -3.0, 1.125, 1.375, 3.0],
        [-1.125, 1.375, -2.875, 1.125, 2.5, 2.0],
    ],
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
    seat_names: &[
        "Volant",
        "Avant milieu",
        "Avant droite",
        "Rang 2 gauche",
        "Rang 2 milieu",
        "Rang 2 droite",
        "Rang 3 gauche",
        "Rang 3 milieu",
        "Rang 3 droite",
    ],
    seat_doors: &[0, 1, 1, 2, 2, 2, 2, 2, 2],
    doors: &[
        Door {
            name: "Porte avant gauche",
            area: [0.85, 0.375, 1.0, 1.2, 2.5, 2.0],
            outside: Some([1.65, 1.5]),
        },
        Door {
            name: "Porte avant droite",
            area: [-1.2, 0.375, 1.0, -0.85, 2.5, 2.0],
            outside: Some([-1.65, 1.5]),
        },
        Door {
            name: "Porte coulissante",
            area: [-1.2, 0.375, -0.125, -0.85, 2.5, 1.0],
            outside: Some([-1.65, 0.45]),
        },
        Door {
            name: "Hayon",
            area: [-1.125, 0.375, -2.95, 1.125, 2.5, -2.7],
            outside: None,
        },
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
    /// with, in blocks: the game's cat (the template) has no `minecraft:scale`,
    /// so its passengers ride at these very points.
    #[test]
    fn entity_types_match_the_specs() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            let path = format!("data/vehicles/horizon/entity_type/{}.json", kind.path());
            let text = std::fs::read_to_string(&path).expect("entity type file");
            assert!(!text.contains("minecraft:scale"), "{path}: scale");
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
                    assert!((seat[i] - point[i]).abs() < 1e-9, "{path}: {seat:?}");
                }
            }
        }
    }

    /// The box each vehicle will get (`width`, `height` in its entity type)
    /// once the official launcher knows them; 0.2.109 refuses them.
    const BOXES: [(Kind, f64, f64); 2] = [(Kind::Car, 1.9, 1.5), (Kind::Minibus, 2.25, 1.75)];

    /// That box (what is clicked, hit, and drawn or left out) is as wide as
    /// the vehicle, and stops below the eyes of those seated: from inside
    /// it the game would aim at the vehicle whatever they look at. Not in
    /// the entity types yet.
    #[test]
    fn boxes_are_as_wide_as_the_vehicles() {
        for (kind, width, height) in BOXES {
            let spec = kind.spec();
            assert_eq!(width, spec.body.width, "{kind:?}");
            assert!(height <= spec.body.height, "{kind:?}");
            for seat in spec.seats {
                assert!(seat[1] + EYE > height + 0.01, "{kind:?}: {seat:?}");
            }
            let path = format!("data/vehicles/horizon/entity_type/{}.json", kind.path());
            let text = std::fs::read_to_string(&path).expect("entity type file");
            assert!(
                !text.contains("\"width\""),
                "{path}: the launcher refuses it"
            );
        }
    }

    /// Every place has a name and a door at its side; the doors are where
    /// the drawing has them.
    #[test]
    fn places_and_doors_agree() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            assert_eq!(spec.seat_names.len(), spec.seats.len());
            assert_eq!(spec.seat_doors.len(), spec.seats.len());
            assert_eq!(spec.doors.len(), spec.shape.doors.len());
            for (seat, door) in spec.seats.iter().zip(spec.seat_doors) {
                let door = &spec.doors[*door];
                let [x, z] = door.outside.expect("a side door");
                // Out of the body, beside the place or a row or two away.
                assert!(x.abs() > spec.body.width / 2.0 + 0.3, "{}", door.name);
                assert!((z - seat[2]).abs() < 2.0, "{}", door.name);
                // On the place's side, or the right for the middle.
                assert!(x * seat[0] >= 0.0 || seat[0].abs() < 0.8 * spec.body.width / 2.0);
            }
            for (door, shape) in spec.doors.iter().zip(spec.shape.doors) {
                // The drawn door's length (along z) lies within its area.
                let z0 = shape
                    .parts
                    .iter()
                    .map(|c| -(c.origin[2] + c.size[2]))
                    .fold(f32::MAX, f32::min);
                let z1 = shape
                    .parts
                    .iter()
                    .map(|c| -c.origin[2])
                    .fold(f32::MIN, f32::max);
                let (z0, z1) = (
                    f64::from(z0 + shape.hinge[2]) / 16.0,
                    f64::from(z1 + shape.hinge[2]) / 16.0,
                );
                assert!(
                    z0 >= door.area[2] - 0.3 && z1 <= door.area[5] + 0.3,
                    "{}: {z0} {z1}",
                    door.name
                );
            }
            assert!(spec.doors.last().unwrap().outside.is_none());
        }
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

    /// What people stand on is where it is drawn: the tops of the painted
    /// boxes, whose front and back are the solids'.
    #[test]
    fn solids_match_the_drawings() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            let [low, cabin] = spec.solids else {
                panic!("two boxes");
            };
            let drawn = |top: f64| {
                spec.shape
                    .paint
                    .iter()
                    .filter(|c| (f64::from(-c.origin[1]) / 16.0 - top).abs() < 1e-6)
                    .map(|c| {
                        let back = f64::from(-(c.origin[2] + c.size[2])) / 16.0;
                        (back, f64::from(-c.origin[2]) / 16.0)
                    })
                    .fold((f64::MAX, f64::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)))
            };
            let (back, front) = drawn(cabin[4]);
            assert_eq!((back, front), (cabin[2], cabin[5]), "{kind:?} roof");
            let (_, bonnet) = drawn(low[4]);
            assert!(bonnet > cabin[5] && bonnet <= low[5], "{kind:?} bonnet");
            assert_eq!(low[4], cabin[1]);
            assert_eq!(low[5] - low[2], spec.body.length);
            assert_eq!(low[3] - low[0], spec.body.width);
        }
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
