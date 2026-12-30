//! A village's plan, worked out from a seed and the ground: a square in
//! the middle, four streets out from it and cross streets, and lots along
//! them for the houses, the bar, the shops, the police station and the
//! fields. Pure: the world generator and `/village ici` both use it, and
//! the plan travels with the village (`encode`), so its people know where
//! everything is.
use crate::rng::Rng;
use std::collections::{HashMap, HashSet};

/// How big villages are, by size (1 to 3, and 4 and 5 for the French
/// towns): houses, shops, fields.
pub const HOUSES: [usize; 5] = [9, 15, 22, 44, 70];
pub const SHOPS: [usize; 3] = [1, 2, 3];
pub const FIELDS: [usize; 5] = [1, 2, 3, 0, 0];
/// The streets' length from the middle, by size.
pub const STREET_LENGTH: [i32; 3] = [36, 48, 60];
/// Where cross streets cut each street, from the middle, by size.
pub const CROSS_AT: [&[i32]; 3] = [&[20], &[20, 36], &[20, 36, 52]];
/// The square's half width, by size.
pub const SQUARE: [i32; 3] = [7, 8, 9];
/// The French villages' own: room for the church and the town hall on a
/// bigger square, so the streets run longer and are crossed farther out.
/// Sizes 4 and 5 are the towns, a ville and a grande ville: their square
/// has room for the cathedral and the halles beside the others, their
/// first cross streets for the cathedral's depth.
const FRENCH_LENGTH: [i32; 5] = [46, 54, 62, 90, RAMPART + 8];
const FRENCH_CROSS_AT: [&[i32]; 5] = [
    &[36],
    &[36, 50],
    &[36, 50],
    &[49, 65, 81],
    &[49, 65, 81, 97],
];
const FRENCH_SQUARE: [i32; 5] = [10, 10, 11, 16, 17];
/// What a town has along its streets, beyond its square's: bakeries, bars,
/// supérettes and grocers.
const TOWN_SHOPS: [[usize; 4]; 2] = [[2, 1, 0, 2], [3, 2, 1, 3]];
/// A street's half width: three blocks wide.
pub const HALF_STREET: i32 = 1;
/// A town's cours, eleven blocks wide between its plane trees, from the
/// square to this far from the middle; a street goes on from there.
pub const COURS_HALF: i32 = 5;
pub const COURS_END: i32 = 57;
/// A grande ville's ramparts: their inner face, this far from the middle
/// every way, and their thickness. The gates are where the four streets
/// from the square go through.
pub const RAMPART: i32 = 104;
pub const RAMPART_THICK: i32 = 2;
/// A lot this uneven (highest less lowest ground) is left empty.
pub const STEEPEST: i32 = 4;
/// The farthest a plan reaches from its middle, in blocks.
#[cfg(test)]
pub const REACH: i32 = 80;
/// A town's: the game places the pieces of a structure only within 8
/// chunks of its start's.
#[cfg(test)]
pub const TOWN_REACH: i32 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    pub const ALL: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];

    pub fn step(self) -> [i32; 2] {
        match self {
            Facing::North => [0, -1],
            Facing::East => [1, 0],
            Facing::South => [0, 1],
            Facing::West => [-1, 0],
        }
    }

    pub fn cw(self) -> Facing {
        Facing::ALL[(self as usize + 1) % 4]
    }

    pub fn opposite(self) -> Facing {
        Facing::ALL[(self as usize + 2) % 4]
    }

    pub fn ccw(self) -> Facing {
        Facing::ALL[(self as usize + 3) % 4]
    }

    pub fn name(self) -> &'static str {
        match self {
            Facing::North => "north",
            Facing::East => "east",
            Facing::South => "south",
            Facing::West => "west",
        }
    }

    fn from_index(i: i32) -> Option<Facing> {
        Facing::ALL.get(usize::try_from(i).ok()?).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    House,
    BigHouse,
    Bar,
    Shop,
    Police,
    Field,
    // Of the French villages. New ones go last: worlds keep the numbers.
    Church,
    Townhall,
    Superette,
    Bakery,
    // Of the French towns.
    Cathedral,
    Halles,
    /// Three floors on the street, four beds on the ground floor.
    Townhouse,
}

impl Kind {
    pub const ALL: [Kind; 13] = [
        Kind::House,
        Kind::BigHouse,
        Kind::Bar,
        Kind::Shop,
        Kind::Police,
        Kind::Field,
        Kind::Church,
        Kind::Townhall,
        Kind::Superette,
        Kind::Bakery,
        Kind::Cathedral,
        Kind::Halles,
        Kind::Townhouse,
    ];

    /// Width along the street and depth back from it, walls included.
    pub fn size(self) -> (i32, i32) {
        match self {
            Kind::House => (7, 7),
            Kind::BigHouse | Kind::Townhouse => (9, 8),
            Kind::Bar => (11, 9),
            Kind::Shop => (7, 7),
            Kind::Police => (9, 9),
            Kind::Field => (9, 9),
            Kind::Church => (11, 19),
            Kind::Townhall => (9, 9),
            Kind::Superette => (11, 9),
            Kind::Bakery => (7, 7),
            Kind::Cathedral => (15, 25),
            Kind::Halles => (13, 11),
        }
    }

    /// Where people live.
    pub fn is_home(self) -> bool {
        matches!(self, Kind::House | Kind::BigHouse | Kind::Townhouse)
    }
}

/// A building on its lot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Building {
    pub kind: Kind,
    /// The north-west corner, in world blocks.
    pub x: i32,
    pub z: i32,
    /// The floor's height: people stand on `y + 1`.
    pub y: i32,
    /// The side the door is on, toward the street.
    pub facing: Facing,
}

impl Building {
    /// Its size along x and z.
    pub fn extent(&self) -> (i32, i32) {
        let (w, d) = self.kind.size();
        match self.facing {
            Facing::North | Facing::South => (w, d),
            Facing::East | Facing::West => (d, w),
        }
    }

    /// The world column of a point of its own frame: `lx` across the front,
    /// left to right seen from the street, `lz` from the front wall (0) to
    /// the back.
    pub fn at(&self, lx: i32, lz: i32) -> [i32; 2] {
        let (w, d) = self.kind.size();
        let (x, z) = (self.x, self.z);
        match self.facing {
            Facing::North => [x + w - 1 - lx, z + lz],
            Facing::South => [x + lx, z + d - 1 - lz],
            Facing::West => [x + lz, z + lx],
            Facing::East => [x + d - 1 - lz, z + w - 1 - lx],
        }
    }

    /// `at` with a height above the floor.
    pub fn at3(&self, lx: i32, up: i32, lz: i32) -> [i32; 3] {
        let [x, z] = self.at(lx, lz);
        [x, self.y + up, z]
    }

    /// Its own `+lx` and `+lz` directions in the world.
    pub fn right(&self) -> Facing {
        self.facing.ccw()
    }

    pub fn back(&self) -> Facing {
        self.facing.opposite()
    }

    /// The door's column in its own frame.
    pub fn door_x(&self) -> i32 {
        self.kind.size().0 / 2
    }

    /// Where to stand outside the door, and just inside.
    pub fn doorstep(&self) -> [i32; 3] {
        self.at3(self.door_x(), 1, -1)
    }

    pub fn door(&self) -> [i32; 3] {
        self.at3(self.door_x(), 1, 0)
    }

    pub fn inside(&self) -> [i32; 3] {
        self.at3(self.door_x(), 1, 1)
    }

    /// Each bed's head and the way it points (foot to head).
    pub fn beds(&self) -> Vec<([i32; 3], Facing)> {
        let (w, d) = self.kind.size();
        let head = |lx| (self.at3(lx, 1, d - 2), self.back());
        match self.kind {
            Kind::House => vec![head(1), head(w - 2)],
            Kind::BigHouse | Kind::Townhouse => vec![head(1), head(3), head(w - 4), head(w - 2)],
            Kind::Police => vec![head(w - 2), head(w - 3)],
            _ => Vec::new(),
        }
    }

    /// The light in the ceiling.
    pub fn lamp(&self) -> [i32; 3] {
        let (w, d) = self.kind.size();
        match self.kind {
            Kind::Church => self.at3(w / 2, 7, 11),
            Kind::Cathedral => self.at3(w / 2, 10, 13),
            Kind::Halles => self.at3(w / 2, 6, d / 2),
            _ => self.at3(w / 2, 3, d / 2),
        }
    }

    /// Where someone working there stands (behind the counter, at the
    /// desk, in the field).
    pub fn work_spots(&self) -> Vec<[i32; 3]> {
        let (w, d) = self.kind.size();
        match self.kind {
            Kind::Bar => vec![self.at3(w / 2, 1, d - 2), self.at3(w / 2 - 2, 1, d - 2)],
            Kind::Shop | Kind::Bakery => vec![self.at3(w / 2, 1, 3)],
            Kind::Superette => vec![self.at3(2, 1, 2)],
            Kind::Police => vec![self.at3(2, 1, 2), self.at3(2, 1, 4)],
            Kind::Field => vec![
                self.at3(1, 1, 2),
                self.at3(w - 2, 1, 6),
                self.at3(2, 1, d - 2),
            ],
            // Beside their stalls, in the middle aisle.
            Kind::Halles => vec![self.at3(2, 1, 4), self.at3(w - 3, 1, 6)],
            Kind::House
            | Kind::BigHouse
            | Kind::Townhouse
            | Kind::Church
            | Kind::Cathedral
            | Kind::Townhall => vec![self.inside()],
        }
    }

    /// Where visitors stand or sit inside: the bar's stools and tables,
    /// a house's room.
    pub fn guest_spots(&self) -> Vec<[i32; 3]> {
        let (w, d) = self.kind.size();
        match self.kind {
            Kind::Bar => {
                let mut spots: Vec<[i32; 3]> = (1..w - 1)
                    .step_by(2)
                    .map(|lx| self.at3(lx, 1, d - 4))
                    .collect();
                spots.extend([1, 3, w - 4, w - 2].map(|lx| self.at3(lx, 1, 2)));
                spots
            }
            Kind::House | Kind::BigHouse | Kind::Townhouse => {
                vec![self.at3(w / 2, 1, 2), self.at3(2, 1, 3)]
            }
            Kind::Shop | Kind::Bakery => vec![self.at3(2, 1, 1), self.at3(w - 3, 1, 1)],
            Kind::Superette => vec![self.at3(4, 1, 2), self.at3(5, 1, 5)],
            Kind::Church => vec![self.at3(w / 2, 1, 13)],
            Kind::Cathedral => vec![self.at3(w / 2, 1, 18)],
            Kind::Halles => vec![self.at3(w / 2, 1, 3), self.at3(w / 2, 1, 7)],
            Kind::Townhall => vec![self.at3(w / 2, 1, 2)],
            Kind::Police => vec![self.at3(w / 2, 1, 2)],
            Kind::Field => Vec::new(),
        }
    }

    /// Whether the world column is on its lot (walls included).
    pub fn covers(&self, x: i32, z: i32) -> bool {
        let (w, d) = self.extent();
        x >= self.x && x < self.x + w && z >= self.z && z < self.z + d
    }

    pub fn middle(&self) -> [f64; 3] {
        let (w, d) = self.extent();
        [
            f64::from(self.x) + f64::from(w) / 2.0,
            f64::from(self.y + 1),
            f64::from(self.z) + f64::from(d) / 2.0,
        ]
    }

    pub fn has_roof(&self) -> bool {
        self.kind != Kind::Field
    }
}

/// A street, a rectangle of columns along x or z.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Street {
    pub min: [i32; 2],
    pub max: [i32; 2],
}

impl Street {
    #[cfg(test)]
    pub fn covers(&self, x: i32, z: i32) -> bool {
        x >= self.min[0] && x <= self.max[0] && z >= self.min[1] && z <= self.max[1]
    }

    /// Whether it runs along x, rather than z.
    pub fn along_x(&self) -> bool {
        self.max[0] - self.min[0] >= self.max[1] - self.min[1]
    }

    /// Half its width: `HALF_STREET`, or `COURS_HALF` for a cours.
    pub fn half(&self) -> i32 {
        (self.max[0] - self.min[0]).min(self.max[1] - self.min[1]) / 2
    }

    pub fn is_cours(&self) -> bool {
        self.half() >= COURS_HALF
    }

    fn crosses(&self, o: &Street) -> bool {
        self.min[0] <= o.max[0]
            && o.min[0] <= self.max[0]
            && self.min[1] <= o.max[1]
            && o.min[1] <= self.max[1]
    }

    /// Its middle line's ends.
    pub fn ends(&self) -> ([i32; 2], [i32; 2]) {
        let mid = |a: i32, b: i32| (a + b) / 2;
        if self.along_x() {
            let z = mid(self.min[1], self.max[1]);
            ([self.min[0], z], [self.max[0], z])
        } else {
            let x = mid(self.min[0], self.max[0]);
            ([x, self.min[1]], [x, self.max[1]])
        }
    }
}

/// The style of the houses: wood and stone of the land around.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    Plains,
    Desert,
    Savanna,
    Taiga,
    Snowy,
    French,
}

impl Style {
    pub const ALL: [Style; 6] = [
        Style::Plains,
        Style::Desert,
        Style::Savanna,
        Style::Taiga,
        Style::Snowy,
        Style::French,
    ];

    pub fn from_name(name: &str) -> Option<Style> {
        Style::ALL.into_iter().find(|s| s.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Style::Plains => "plains",
            Style::Desert => "desert",
            Style::Savanna => "savanna",
            Style::Taiga => "taiga",
            Style::Snowy => "snowy",
            Style::French => "french",
        }
    }

    /// From a biome's name: the closest look. The French style is never the
    /// land's: its own structure or the command asks for it.
    pub fn of_biome(biome: &str) -> Style {
        let b = biome.trim_start_matches("minecraft:");
        if b.contains("desert") || b.contains("badlands") || b.contains("beach") {
            Style::Desert
        } else if b.contains("savanna") {
            Style::Savanna
        } else if b.contains("snow") || b.contains("frozen") || b.contains("ice") {
            Style::Snowy
        } else if b.contains("taiga") || b.contains("grove") || b.contains("old_growth") {
            Style::Taiga
        } else {
            Style::Plains
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub seed: u64,
    /// 1 to 3, a bourg; 4 and 5, a French town.
    pub size: u8,
    pub style: Style,
    /// The square's middle, on its floor.
    pub center: [i32; 3],
    pub square: i32,
    pub streets: Vec<Street>,
    pub buildings: Vec<Building>,
}

/// How far from `from`, going `step`, the land lasts (checked every two
/// blocks from `start` up to `most`): where a street can go.
fn dry(ground: &mut dyn Ground, from: [i32; 2], step: [i32; 2], start: i32, most: i32) -> i32 {
    let mut last = start;
    let mut t = start;
    while t <= most {
        if ground
            .height(from[0] + step[0] * t, from[1] + step[1] * t)
            .is_none()
        {
            break;
        }
        last = t;
        t += 2;
    }
    last
}

/// The ground as a plan sees it: the height of the top solid block of a
/// column, None over water or where nothing can be built.
pub trait Ground {
    fn height(&mut self, x: i32, z: i32) -> Option<i32>;
}

impl<F: FnMut(i32, i32) -> Option<i32>> Ground for F {
    fn height(&mut self, x: i32, z: i32) -> Option<i32> {
        self(x, z)
    }
}

/// A rectangle of columns, both corners included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    min: [i32; 2],
    max: [i32; 2],
}

impl Area {
    fn overlaps(&self, o: &Area) -> bool {
        self.min[0] <= o.max[0]
            && o.min[0] <= self.max[0]
            && self.min[1] <= o.max[1]
            && o.min[1] <= self.max[1]
    }

    fn grown(&self, by: i32) -> Area {
        Area {
            min: [self.min[0] - by, self.min[1] - by],
            max: [self.max[0] + by, self.max[1] + by],
        }
    }
}

fn area_of(b: &Building) -> Area {
    let (w, d) = b.extent();
    Area {
        min: [b.x, b.z],
        max: [b.x + w - 1, b.z + d - 1],
    }
}

impl Plan {
    /// The plan of a village of `size` (1 to 3, or a French town of 4 or 5)
    /// whose square is at `center` (x, z), from `seed`, on `ground`. None
    /// when the middle is under water.
    pub fn generate(
        seed: u64,
        size: u8,
        style: Style,
        center: [i32; 2],
        ground: &mut dyn Ground,
    ) -> Option<Plan> {
        let french = style == Style::French;
        let size = size.clamp(1, if french { 5 } else { 3 });
        let s = usize::from(size - 1);
        let town = size >= 4;
        let walled = size >= 5;
        let mut rng = Rng::new(seed);
        // Each column asked once: the world generator's ground is dear.
        let mut heights: HashMap<[i32; 2], Option<i32>> = HashMap::new();
        let mut ground =
            |x: i32, z: i32| *heights.entry([x, z]).or_insert_with(|| ground.height(x, z));
        let [cx, cz] = center;
        let cy = ground(cx, cz)?;
        let (square, length, cross_at) = if french {
            (FRENCH_SQUARE[s], FRENCH_LENGTH[s], FRENCH_CROSS_AT[s])
        } else {
            (SQUARE[s], STREET_LENGTH[s], CROSS_AT[s])
        };
        // A town's streets are known first, then which one is its cours.
        let mut reaches = [0; 4];
        let mut cours = None;
        if town {
            for facing in Facing::ALL {
                let wanted = if walled {
                    length
                } else {
                    length + rng.range(-6, 6)
                };
                reaches[facing as usize] = dry(&mut ground, center, facing.step(), square, wanted);
            }
            let long: Vec<Facing> = Facing::ALL
                .into_iter()
                .filter(|f| reaches[*f as usize] >= COURS_END + 6)
                .collect();
            if !long.is_empty() {
                cours = Some(*rng.pick(&long));
            }
        }
        let mut streets = Vec::new();
        // The four streets, each a little longer or shorter.
        for facing in Facing::ALL {
            let [dx, dz] = facing.step();
            // As long as the land lasts: no street out over a lake.
            let reach = if town {
                reaches[facing as usize]
            } else {
                let wanted = length + rng.range(-6, 6);
                dry(&mut ground, center, [dx, dz], square, wanted)
            };
            if reach < square + 6 {
                continue;
            }
            let from = [cx + dx * square, cz + dz * square];
            let to = [cx + dx * reach, cz + dz * reach];
            if cours == Some(facing) {
                let end = [cx + dx * COURS_END, cz + dz * COURS_END];
                streets.push(rect(from, end, COURS_HALF));
                streets.push(rect(end, to, HALF_STREET));
            } else {
                streets.push(rect(from, to, HALF_STREET));
            }
            // The cross streets, on both sides of it.
            for &at in cross_at {
                if at + 6 > reach {
                    continue;
                }
                let at = at + rng.range(-2, 2);
                let half = (reach * 11 / 20 + rng.range(-4, 4)).min(at + 2);
                let mid = [cx + dx * at, cz + dz * at];
                let [sx, sz] = facing.cw().step();
                let left = dry(&mut ground, mid, [-sx, -sz], 0, half);
                let right = dry(&mut ground, mid, [sx, sz], 0, half);
                if left + right < 8 {
                    continue;
                }
                let a = [mid[0] - sx * left, mid[1] - sz * left];
                let b = [mid[0] + sx * right, mid[1] + sz * right];
                streets.push(rect(a, b, HALF_STREET));
            }
        }
        let mut taken: Vec<Area> = streets
            .iter()
            .map(|s| Area {
                min: s.min,
                max: s.max,
            })
            .collect();
        taken.push(Area {
            min: [cx - square, cz - square],
            max: [cx + square, cz + square],
        });
        let mut lots = Lots {
            ground: &mut ground,
            taken,
            center: [cx, cy, cz],
            // Inside the ramparts, two blocks from them.
            bound: if walled { RAMPART - 3 } else { i32::MAX },
        };
        // Every place a lot may front a street: both sides, every two blocks.
        let mut fronts = Vec::new();
        for street in &streets {
            let (a, b) = street.ends();
            let along = if a[0] != b[0] {
                Facing::East
            } else {
                Facing::South
            };
            let n = (b[0] - a[0]).max(b[1] - a[1]);
            for t in (0..=n).step_by(2) {
                let [sx, sz] = along.step();
                let p = [a[0] + sx * t, a[1] + sz * t];
                for side in [along.cw(), along.ccw()] {
                    fronts.push((p, side, street.half()));
                }
            }
        }
        // The closest to the square first, ties in the seed's order.
        let mut order: Vec<(i64, u64, usize)> = fronts
            .iter()
            .enumerate()
            .map(|(i, (p, _, _))| {
                let (dx, dz) = (i64::from(p[0] - cx), i64::from(p[1] - cz));
                (dx * dx + dz * dz, rng.next(), i)
            })
            .collect();
        order.sort();
        let mut buildings: Vec<Building> = Vec::new();
        let mut wanted = Vec::new();
        if french {
            // Around the square first; what has no room there goes along
            // the streets like the rest.
            let mut corners = square_corners(&mut rng);
            let mut around = vec![Kind::Church, Kind::Bar, Kind::Townhall, Kind::Superette];
            if town {
                around[0] = Kind::Cathedral;
                around.push(Kind::Halles);
            }
            for kind in around {
                let lot = corners.iter().position(|&(side, along)| {
                    let half = if cours == Some(side) {
                        COURS_HALF
                    } else {
                        HALF_STREET
                    };
                    let p = square_front(kind, center, square, side, along, half);
                    match lots.lot(kind, p, side, HALF_STREET) {
                        Some(b) => {
                            lots.take(&b);
                            buildings.push(b);
                            true
                        }
                        None => false,
                    }
                });
                match lot {
                    Some(n) => drop(corners.remove(n)),
                    None => wanted.push(kind),
                }
            }
            if !town {
                wanted.push(Kind::Bakery);
            }
        } else {
            wanted.push(Kind::Bar);
        }
        if size >= 2 {
            wanted.push(Kind::Police);
        }
        if town {
            // One of each in turn, spread along the streets.
            let counts = TOWN_SHOPS[s - 3];
            let kinds = [Kind::Bakery, Kind::Bar, Kind::Superette, Kind::Shop];
            for n in 0..counts.iter().copied().max().unwrap_or(0) {
                for (kind, count) in kinds.iter().zip(counts) {
                    if n < count {
                        wanted.push(*kind);
                    }
                }
            }
        } else {
            let shops = if french { s } else { SHOPS[s] };
            wanted.extend(std::iter::repeat_n(Kind::Shop, shops));
        }
        for n in 0..HOUSES[s] {
            wanted.push(if n % 3 == 2 {
                Kind::BigHouse
            } else if town && n < HOUSES[s] / 2 {
                Kind::Townhouse
            } else {
                Kind::House
            });
        }
        // A front where a kind didn't fit never will: the lots only fill up.
        let mut failed: HashSet<(usize, Kind)> = HashSet::new();
        let mut first_fit = |kind: Kind, lots: &mut Lots, i: usize| {
            if failed.contains(&(i, kind)) {
                return None;
            }
            let (p, side, half) = fronts[i];
            let lot = lots.lot(kind, p, side, half);
            if lot.is_none() {
                failed.insert((i, kind));
            }
            lot
        };
        for kind in wanted {
            let lot = order
                .iter()
                .find_map(|&(_, _, i)| first_fit(kind, &mut lots, i));
            if let Some(b) = lot {
                lots.take(&b);
                buildings.push(b);
            }
        }
        // The fields at the edge: the farthest fronts first.
        for _ in 0..FIELDS[s] {
            let lot = order
                .iter()
                .rev()
                .find_map(|&(_, _, i)| first_fit(Kind::Field, &mut lots, i));
            if let Some(b) = lot {
                lots.take(&b);
                buildings.push(b);
            }
        }
        Some(Plan {
            seed,
            size,
            style,
            center: [cx, cy, cz],
            square,
            streets,
            buildings,
        })
    }

    /// Every bed, as (building, head, facing).
    pub fn beds(&self) -> Vec<(usize, [i32; 3], Facing)> {
        let mut beds = Vec::new();
        for (n, b) in self.buildings.iter().enumerate() {
            for (head, facing) in b.beds() {
                beds.push((n, head, facing));
            }
        }
        beds
    }

    /// How far the plan reaches from its middle, in blocks.
    pub fn radius(&self) -> i32 {
        let [cx, _, cz] = self.center;
        let mut r = self.square;
        for s in &self.streets {
            for x in [s.min[0], s.max[0]] {
                r = r.max((x - cx).abs());
            }
            for z in [s.min[1], s.max[1]] {
                r = r.max((z - cz).abs());
            }
        }
        for b in &self.buildings {
            let (w, d) = b.extent();
            r = r.max((b.x - cx).abs().max((b.x + w - cx).abs()));
            r = r.max((b.z - cz).abs().max((b.z + d - cz).abs()));
        }
        if self.ramparts() {
            r = r.max(RAMPART + RAMPART_THICK + 2);
        }
        r
    }

    /// A town: a ville (4) or a grande ville (5).
    pub fn is_town(&self) -> bool {
        self.size >= 4
    }

    /// A grande ville stands in its ramparts.
    pub fn ramparts(&self) -> bool {
        self.size >= 5
    }

    /// Along street `n`, where the streets across it cut it: each from and
    /// to, as the world's x (or z) along it.
    pub fn crossings(&self, n: usize) -> Vec<[i32; 2]> {
        let s = self.streets[n];
        let along = usize::from(!s.along_x());
        self.streets
            .iter()
            .filter(|t| t.along_x() != s.along_x() && t.crosses(&s))
            .map(|t| [t.min[along], t.max[along]])
            .collect()
    }

    /// Whether the column is on a street or the square.
    #[cfg(test)]
    pub fn on_street(&self, x: i32, z: i32) -> bool {
        let [cx, _, cz] = self.center;
        ((x - cx).abs() <= self.square && (z - cz).abs() <= self.square)
            || self.streets.iter().any(|s| s.covers(x, z))
    }

    pub fn first(&self, kind: Kind) -> Option<usize> {
        self.buildings.iter().position(|b| b.kind == kind)
    }

    /// The `kind` of building whose door is closest to `to`: a town has
    /// several bars.
    pub fn nearest(&self, kind: Kind, to: [i32; 3]) -> Option<usize> {
        let far = |b: &Building| {
            let [x, _, z] = b.doorstep();
            (i64::from(x - to[0])).pow(2) + (i64::from(z - to[2])).pow(2)
        };
        (0..self.buildings.len())
            .filter(|&n| self.buildings[n].kind == kind)
            .min_by_key(|&n| far(&self.buildings[n]))
    }

    /// The plan as numbers, to keep with the village.
    pub fn encode(&self) -> Vec<i32> {
        let mut out = vec![
            FORMAT,
            self.seed as i32,
            (self.seed >> 32) as i32,
            i32::from(self.size),
            self.style as i32,
            self.center[0],
            self.center[1],
            self.center[2],
            self.square,
            self.streets.len() as i32,
            self.buildings.len() as i32,
        ];
        for s in &self.streets {
            out.extend([s.min[0], s.min[1], s.max[0], s.max[1]]);
        }
        for b in &self.buildings {
            out.extend([b.kind as i32, b.x, b.y, b.z, b.facing as i32]);
        }
        out
    }

    pub fn decode(data: &[i32]) -> Option<Plan> {
        let mut it = data.iter().copied();
        let mut next = || it.next();
        if next()? != FORMAT {
            return None;
        }
        let seed = u64::from(next()? as u32) | (u64::from(next()? as u32) << 32);
        let size = u8::try_from(next()?).ok().filter(|s| (1..=5).contains(s))?;
        let style = *Style::ALL.get(usize::try_from(next()?).ok()?)?;
        let center = [next()?, next()?, next()?];
        let square = next()?;
        let streets_n = usize::try_from(next()?).ok().filter(|&n| n < 256)?;
        let buildings_n = usize::try_from(next()?).ok().filter(|&n| n < 256)?;
        let mut streets = Vec::with_capacity(streets_n);
        for _ in 0..streets_n {
            let (a, b, c, d) = (next()?, next()?, next()?, next()?);
            streets.push(Street {
                min: [a, b],
                max: [c, d],
            });
        }
        let mut buildings = Vec::with_capacity(buildings_n);
        for _ in 0..buildings_n {
            let kind = *Kind::ALL.get(usize::try_from(next()?).ok()?)?;
            let (x, y, z) = (next()?, next()?, next()?);
            let facing = Facing::from_index(next()?)?;
            buildings.push(Building {
                kind,
                x,
                z,
                y,
                facing,
            });
        }
        Some(Plan {
            seed,
            size,
            style,
            center,
            square,
            streets,
            buildings,
        })
    }
}

/// The first number of an encoded plan: its format.
const FORMAT: i32 = 1;

/// A street from `a` to `b` (one of x or z the same), `half` on each side.
fn rect(a: [i32; 2], b: [i32; 2], half: i32) -> Street {
    let along_x = a[1] == b[1];
    let (gx, gz) = if along_x { (0, half) } else { (half, 0) };
    Street {
        min: [a[0].min(b[0]) - gx, a[1].min(b[1]) - gz],
        max: [a[0].max(b[0]) + gx, a[1].max(b[1]) + gz],
    }
}

/// The places around the square, each a side of it and which way along that
/// side from its street, in the seed's order.
fn square_corners(rng: &mut Rng) -> Vec<(Facing, Facing)> {
    let mut out: Vec<(u64, Facing, Facing)> = Facing::ALL
        .into_iter()
        .flat_map(|side| [(side, side.cw()), (side, side.ccw())])
        .map(|(side, along)| (rng.next(), side, along))
        .collect();
    out.sort_by_key(|c| c.0);
    out.into_iter()
        .map(|(_, side, along)| (side, along))
        .collect()
}

/// The point `Lots::lot` takes for a `kind` of building to look on the
/// square from its `side`, right beside the street there, `half` wide.
fn square_front(
    kind: Kind,
    center: [i32; 2],
    square: i32,
    side: Facing,
    along: Facing,
    half: i32,
) -> [i32; 2] {
    let (out, off) = (side.step(), along.step());
    let far = square - HALF_STREET;
    let beside = half + 2 + kind.size().0 / 2;
    [
        center[0] + out[0] * far + off[0] * beside,
        center[1] + out[1] * far + off[1] * beside,
    ]
}

/// Where the lots go: the ground, what is taken already.
struct Lots<'a> {
    ground: &'a mut dyn Ground,
    taken: Vec<Area>,
    /// The square's middle, on its floor.
    center: [i32; 3],
    /// No lot reaches farther than this from the middle, along x or z.
    bound: i32,
}

impl Lots<'_> {
    /// A `kind` of building on the lot that fronts the street, `half` wide,
    /// at `p` on its `side`, its door toward the street; None when it
    /// doesn't fit there.
    fn lot(&mut self, kind: Kind, p: [i32; 2], side: Facing, half: i32) -> Option<Building> {
        let (w, d) = kind.size();
        let facing = side.opposite();
        // Its front wall two blocks from the street's middle line plus the
        // street's half width: one block of doorstep between.
        let gap = half + 2;
        let [sx, sz] = side.step();
        let front = [p[0] + sx * gap, p[1] + sz * gap];
        let (ew, ed) = match facing {
            Facing::North | Facing::South => (w, d),
            _ => (d, w),
        };
        let (x, z) = match side {
            Facing::North => (front[0] - w / 2, front[1] - d + 1),
            Facing::South => (front[0] - w / 2, front[1]),
            Facing::East => (front[0], front[1] - w / 2),
            Facing::West => (front[0] - d + 1, front[1] - w / 2),
        };
        let area = Area {
            min: [x, z],
            max: [x + ew - 1, z + ed - 1],
        };
        let [cx, cy, cz] = self.center;
        let out = [
            area.min[0] - cx,
            area.max[0] - cx,
            area.min[1] - cz,
            area.max[1] - cz,
        ];
        if out.iter().any(|o| o.abs() > self.bound) {
            return None;
        }
        if self.taken.iter().any(|t| t.overlaps(&area.grown(1))) {
            return None;
        }
        let mut heights = Vec::with_capacity(5);
        for [hx, hz] in [
            area.min,
            area.max,
            [area.min[0], area.max[1]],
            [area.max[0], area.min[1]],
            [
                (area.min[0] + area.max[0]) / 2,
                (area.min[1] + area.max[1]) / 2,
            ],
        ] {
            heights.push(self.ground.height(hx, hz)?);
        }
        heights.sort();
        let steepest = if kind == Kind::Field { 2 } else { STEEPEST };
        if heights[4] - heights[0] > steepest || (heights[2] - cy).abs() > 12 {
            return None;
        }
        Some(Building {
            kind,
            x,
            z,
            y: heights[2],
            facing,
        })
    }

    fn take(&mut self, b: &Building) {
        self.taken.push(area_of(b).grown(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(_: i32, _: i32) -> Option<i32> {
        Some(64)
    }

    #[test]
    fn a_seed_always_gives_the_same_village() {
        let a = Plan::generate(42, 2, Style::Plains, [0, 0], &mut flat).unwrap();
        let b = Plan::generate(42, 2, Style::Plains, [0, 0], &mut flat).unwrap();
        assert_eq!(a, b);
        let c = Plan::generate(43, 2, Style::Plains, [0, 0], &mut flat).unwrap();
        assert_ne!(a.buildings, c.buildings);
    }

    #[test]
    fn bigger_villages_have_more_and_the_police_from_size_two() {
        let counts: Vec<(usize, bool)> = (1..=3)
            .map(|size| {
                let p = Plan::generate(7, size, Style::Plains, [0, 0], &mut flat).unwrap();
                (p.buildings.len(), p.first(Kind::Police).is_some())
            })
            .collect();
        assert!(
            counts[0].0 < counts[1].0 && counts[1].0 < counts[2].0,
            "{counts:?}"
        );
        assert!(!counts[0].1 && counts[1].1 && counts[2].1);
        // Bigger than a vanilla village: more than twenty buildings.
        assert!(counts[2].0 > 20, "{counts:?}");
        for seed in 0..20 {
            let p = Plan::generate(seed, 3, Style::Plains, [0, 0], &mut flat).unwrap();
            assert!(p.first(Kind::Bar).is_some());
            let houses = p
                .buildings
                .iter()
                .filter(|b| matches!(b.kind, Kind::House | Kind::BigHouse))
                .count();
            assert!(houses >= HOUSES[2] - 2, "seed {seed}: {houses} houses");
            assert!(p.radius() <= REACH, "seed {seed}: {}", p.radius());
        }
    }

    #[test]
    fn lots_never_overlap_streets_or_each_other() {
        for seed in 0..60 {
            let (style, size) = [
                (Style::Plains, 3),
                (Style::French, 3),
                (Style::French, 4),
                (Style::French, 5),
            ][seed as usize % 4];
            let p = Plan::generate(seed, size, style, [100, -50], &mut flat).unwrap();
            for (i, a) in p.buildings.iter().enumerate() {
                let (w, d) = a.extent();
                for x in a.x..a.x + w {
                    for z in a.z..a.z + d {
                        assert!(!p.on_street(x, z), "seed {seed}: {a:?} on a street");
                        for b in &p.buildings[i + 1..] {
                            assert!(!b.covers(x, z), "seed {seed}: {a:?} and {b:?}");
                        }
                    }
                }
                // The doorstep is on or next to a street.
                let [x, _, z] = a.doorstep();
                let near = Facing::ALL.iter().any(|f| {
                    let [dx, dz] = f.step();
                    p.on_street(x + dx, z + dz) || p.on_street(x, z)
                });
                assert!(near, "seed {seed}: {a:?} far from the street");
            }
        }
    }

    #[test]
    fn a_french_village_has_its_church_town_hall_and_shops() {
        for size in 1..=3 {
            let s = usize::from(size - 1);
            for seed in 0..60 {
                let p = Plan::generate(seed, size, Style::French, [40, -90], &mut flat).unwrap();
                for kind in [
                    Kind::Church,
                    Kind::Townhall,
                    Kind::Bar,
                    Kind::Superette,
                    Kind::Bakery,
                ] {
                    let b = p.first(kind).map(|n| p.buildings[n]);
                    let b = b.unwrap_or_else(|| panic!("seed {seed}, size {size}: no {kind:?}"));
                    // The first four look on the square.
                    let [x, _, z] = b.doorstep();
                    let out = (x - 40).abs().max((z + 90).abs());
                    assert!(
                        kind == Kind::Bakery || out == p.square + 1,
                        "seed {seed}: {b:?}"
                    );
                }
                assert_eq!(p.first(Kind::Police).is_some(), size >= 2);
                let homes = |b: &&Building| matches!(b.kind, Kind::House | Kind::BigHouse);
                let houses = p.buildings.iter().filter(homes).count();
                assert!(houses >= HOUSES[s] - 2, "seed {seed}: {houses} houses");
                assert!(p.radius() <= REACH, "seed {seed}: {}", p.radius());
            }
        }
    }

    fn count(p: &Plan, kind: Kind) -> usize {
        p.buildings.iter().filter(|b| b.kind == kind).count()
    }

    #[test]
    fn a_town_has_its_cathedral_halles_cours_and_many_shops() {
        for size in 4..=5 {
            let s = usize::from(size - 1);
            for seed in 0..30 {
                let p = Plan::generate(seed, size, Style::French, [-200, 330], &mut flat).unwrap();
                assert_eq!(p.size, size);
                let fail = |what: &str| format!("seed {seed}, size {size}: {what}");
                for kind in [Kind::Cathedral, Kind::Halles, Kind::Townhall] {
                    let b = p.buildings[p.first(kind).unwrap_or_else(|| panic!("{kind:?}"))];
                    let [x, _, z] = b.doorstep();
                    let out = (x + 200).abs().max((z - 330).abs());
                    assert_eq!(out, p.square + 1, "{}", fail("not on the square"));
                }
                assert_eq!(count(&p, Kind::Church), 0);
                let [bakeries, bars, superettes, grocers] = TOWN_SHOPS[s - 3];
                assert_eq!(count(&p, Kind::Bakery), bakeries, "{}", fail("bakeries"));
                assert_eq!(count(&p, Kind::Bar), bars + 1, "{}", fail("bars"));
                assert_eq!(count(&p, Kind::Superette), superettes + 1);
                assert_eq!(count(&p, Kind::Shop), grocers);
                assert_eq!(count(&p, Kind::Police), 1);
                assert_eq!(count(&p, Kind::Field), 0);
                let homes = p.buildings.iter().filter(|b| b.kind.is_home()).count();
                assert!(
                    homes >= HOUSES[s] - 2,
                    "{}",
                    fail(&format!("{homes} homes"))
                );
                assert!(count(&p, Kind::Townhouse) > 10);
                // One cours, from the square, its trees' room on each side.
                let cours: Vec<&Street> = p.streets.iter().filter(|s| s.is_cours()).collect();
                assert_eq!(cours.len(), 1, "{}", fail("no cours"));
                assert_eq!(cours[0].half(), COURS_HALF);
                assert!(
                    p.radius() <= TOWN_REACH,
                    "{}",
                    fail(&p.radius().to_string())
                );
                assert_eq!(p.ramparts(), size == 5);
                if p.ramparts() {
                    for b in &p.buildings {
                        let (w, d) = b.extent();
                        let far = [b.x + 200, b.x + w - 1 + 200, b.z - 330, b.z + d - 1 - 330];
                        assert!(far.iter().all(|f| f.abs() < RAMPART), "{b:?}");
                    }
                    // The four streets go out through the gates.
                    let out = p.streets.iter().filter(|s| {
                        let far = [
                            s.min[0] + 200,
                            s.max[0] + 200,
                            s.min[1] - 330,
                            s.max[1] - 330,
                        ];
                        far.iter().any(|f| f.abs() > RAMPART + RAMPART_THICK)
                    });
                    assert_eq!(out.count(), 4, "{}", fail("gates"));
                }
            }
        }
        // Bigger and bigger.
        let homes = |size| {
            let p = Plan::generate(3, size, Style::French, [0, 0], &mut flat).unwrap();
            p.buildings.iter().filter(|b| b.kind.is_home()).count()
        };
        assert!(homes(3) < homes(4) && homes(4) < homes(5));
        // Not in the other styles.
        let p = Plan::generate(3, 5, Style::Desert, [0, 0], &mut flat).unwrap();
        assert_eq!(p.size, 3);
    }

    #[test]
    fn the_streets_across_the_cours_cut_its_rows_of_trees() {
        let p = Plan::generate(12, 4, Style::French, [0, 0], &mut flat).unwrap();
        let n = p.streets.iter().position(Street::is_cours).unwrap();
        let cours = p.streets[n];
        let gaps = p.crossings(n);
        // The cross streets at 49 from the middle, on both sides.
        assert!(!gaps.is_empty());
        let along = usize::from(!cours.along_x());
        for gap in gaps {
            assert_eq!(gap[1] - gap[0], 2 * HALF_STREET);
            assert!(gap[0] >= cours.min[along] - 1 && gap[1] <= cours.max[along] + 1);
        }
    }

    /// What worlds hold of the villages built before the French style.
    #[test]
    fn the_numbers_kept_in_worlds_stay_the_same() {
        assert_eq!(Kind::ALL[..6].iter().map(|k| *k as i32).max(), Some(5));
        assert_eq!(Kind::ALL[5], Kind::Field);
        assert_eq!(Kind::ALL[9], Kind::Bakery);
        assert_eq!(Style::ALL[4], Style::Snowy);
        for (n, kind) in Kind::ALL.into_iter().enumerate() {
            assert_eq!(kind as usize, n);
        }
        for (n, style) in Style::ALL.into_iter().enumerate() {
            assert_eq!(style as usize, n);
        }
    }

    #[test]
    fn steep_or_wet_ground_is_left_empty() {
        let mut hilly = |x: i32, _: i32| Some(64 + x.abs() / 2);
        let p = Plan::generate(3, 3, Style::Plains, [0, 0], &mut hilly).unwrap();
        for b in &p.buildings {
            let (w, _) = b.extent();
            assert!(w / 2 <= STEEPEST + 1);
        }
        let mut sea = |x: i32, _: i32| if x > 10 { None } else { Some(64) };
        let p = Plan::generate(3, 3, Style::Plains, [0, 0], &mut sea).unwrap();
        assert!(p.buildings.iter().all(|b| b.x + b.extent().0 <= 11));
        // No street out over the water either.
        assert!(p.streets.iter().all(|s| s.max[0] <= 11));
        let mut all_sea = |_: i32, _: i32| None;
        assert!(Plan::generate(3, 1, Style::Plains, [0, 0], &mut all_sea).is_none());
    }

    #[test]
    fn a_building_turns_with_its_door() {
        for facing in Facing::ALL {
            let b = Building {
                kind: Kind::House,
                x: 10,
                z: 20,
                y: 64,
                facing,
            };
            let [dx, dz] = facing.step();
            let door = b.door();
            let step = b.doorstep();
            assert_eq!(
                [step[0] - door[0], step[2] - door[2]],
                [dx, dz],
                "{facing:?}"
            );
            assert!(b.covers(door[0], door[2]));
            assert!(!b.covers(step[0], step[2]));
            // Every corner of its frame is on its lot.
            let (w, d) = b.kind.size();
            for (lx, lz) in [(0, 0), (w - 1, 0), (0, d - 1), (w - 1, d - 1)] {
                let [x, z] = b.at(lx, lz);
                assert!(b.covers(x, z), "{facing:?} {lx} {lz}");
            }
            for (head, f) in b.beds() {
                assert!(b.covers(head[0], head[2]));
                assert_eq!(f, facing.opposite());
            }
        }
    }

    #[test]
    fn a_plan_comes_back_from_its_numbers() {
        let p = Plan::generate(u64::MAX - 5, 3, Style::Taiga, [-300, 77], &mut flat).unwrap();
        assert_eq!(Plan::decode(&p.encode()), Some(p.clone()));
        assert_eq!(Plan::decode(&[]), None);
        let mut bad = p.encode();
        bad[0] = 9;
        assert_eq!(Plan::decode(&bad), None);
        assert_eq!(Plan::decode(&p.encode()[..20]), None);
    }

    #[test]
    fn biomes_give_their_style() {
        assert_eq!(Style::of_biome("minecraft:desert"), Style::Desert);
        assert_eq!(Style::of_biome("minecraft:snowy_plains"), Style::Snowy);
        assert_eq!(
            Style::of_biome("minecraft:old_growth_pine_taiga"),
            Style::Taiga
        );
        assert_eq!(Style::of_biome("minecraft:meadow"), Style::Plains);
        assert_eq!(Style::from_name("savanna"), Some(Style::Savanna));
    }
}
