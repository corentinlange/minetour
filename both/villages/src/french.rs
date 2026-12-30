//! The French village: rendered fronts with shutters and geraniums under
//! tiles or slates, a church with its bell tower and spire, the PMU, the
//! supérette, the bakery, the town hall, and a square with plane trees, a
//! pétanque ground and a war memorial. The plan is the other styles' own
//! (`plan`); only the blocks are here, some of them the mod's. The towns'
//! own buildings and streets are in `town`.
use crate::build::{self, Canvas, foundation, joined};
use crate::palette::{AIR, Block, Palette, palette};
use crate::plan::{Building, Facing, Kind, Plan};
use crate::{rng, town};

/// The ground floor's ceiling, and the top of the walls with one floor
/// above, over the building's floor; a townhouse has a floor more.
const CEILING: i32 = 4;
const EAVES: i32 = 7;
const FLOOR: i32 = 3;
/// The church: the nave's walls and rows, the choir's, the tower's top.
const NAVE_WALL: i32 = 7;
const NAVE: [i32; 2] = [3, 14];
const CHOIR_WALL: i32 = 5;
const TOWER: i32 = 16;
/// Where the church's windows are along the nave, two blocks wide each.
const BAYS: [i32; 3] = [5, 8, 11];

/// The blocks named here, for the world generator to know them at start.
pub const NAMES: &[&str] = &[
    "minecraft:andesite",
    "minecraft:bell",
    "minecraft:black_concrete",
    "minecraft:blue_stained_glass_pane",
    "minecraft:bookshelf",
    "minecraft:brick_slab",
    "minecraft:brick_stairs",
    "minecraft:bricks",
    "minecraft:calcite",
    "minecraft:candle",
    "minecraft:cobblestone",
    "minecraft:cut_sandstone",
    "minecraft:dark_oak_door",
    "minecraft:dark_oak_fence",
    "minecraft:dark_oak_log",
    "minecraft:dark_oak_planks",
    "minecraft:deepslate_tile_slab",
    "minecraft:deepslate_tile_stairs",
    "minecraft:deepslate_tile_wall",
    "minecraft:deepslate_tiles",
    "minecraft:flower_pot",
    "minecraft:grass_block",
    "minecraft:iron_chain",
    "minecraft:jukebox",
    "minecraft:ladder",
    "minecraft:lantern",
    "minecraft:lectern",
    "minecraft:light_gray_carpet",
    "minecraft:mushroom_stem",
    "minecraft:oak_door",
    "minecraft:oak_leaves",
    "minecraft:oak_planks",
    "minecraft:oak_stairs",
    "minecraft:orange_terracotta",
    "minecraft:packed_mud",
    "minecraft:polished_andesite",
    "minecraft:polished_andesite_slab",
    "minecraft:potted_cornflower",
    "minecraft:potted_red_tulip",
    "minecraft:red_carpet",
    "minecraft:red_stained_glass_pane",
    "minecraft:rose_bush",
    "minecraft:smoker",
    "minecraft:smooth_quartz",
    "minecraft:smooth_sandstone",
    "minecraft:smooth_stone",
    "minecraft:smooth_stone_slab",
    "minecraft:spruce_door",
    "minecraft:spruce_slab",
    "minecraft:spruce_stairs",
    "minecraft:stone_brick_stairs",
    "minecraft:stone_brick_wall",
    "minecraft:stone_bricks",
    "minecraft:water",
    "minecraft:white_carpet",
    "minecraft:white_concrete",
    "minecraft:white_terracotta",
    "minecraft:yellow_stained_glass_pane",
    "minecraft:yellow_terracotta",
    "villages:awning_blue",
    "villages:awning_green",
    "villages:awning_red",
    "villages:beer_tap",
    "villages:bistro_chair",
    "villages:bistro_table",
    "villages:cash_register",
    "villages:clock",
    "villages:flag",
    "villages:fridge",
    "villages:fruit_crate",
    "villages:geraniums",
    "villages:petanque_balls",
    "villages:rooster",
    "villages:shelf_bread",
    "villages:shelf_drinks",
    "villages:shelf_food",
    "villages:shutter_blue",
    "villages:shutter_green",
    "villages:shutter_grey",
    "villages:shutter_red",
    "villages:sign_boulangerie",
    "villages:sign_epicerie",
    "villages:sign_mairie",
    "villages:sign_pmu",
    "villages:sign_police",
    "villages:sign_superette",
    "villages:sign_tabac",
    "villages:stool",
    "villages:street_lamp",
    "villages:zinc_counter",
];

/// The highest block a building reaches above its floor.
pub fn top(b: &Building) -> i32 {
    match b.kind {
        Kind::Church => 31,
        Kind::Cathedral => town::CATHEDRAL_TOP,
        Kind::Halles => town::HALLES_TOP,
        Kind::Townhouse => 15 + FLOOR,
        _ => 15,
    }
}

/// A roof's blocks.
#[derive(Clone, Copy)]
pub struct Roof {
    pub stairs: &'static str,
    pub slab: &'static str,
    pub block: &'static str,
}

pub const TILES: Roof = Roof {
    stairs: "minecraft:brick_stairs",
    slab: "minecraft:brick_slab",
    block: "minecraft:bricks",
};
pub const SLATES: Roof = Roof {
    stairs: "minecraft:deepslate_tile_stairs",
    slab: "minecraft:deepslate_tile_slab",
    block: "minecraft:deepslate_tiles",
};

/// What sets a building apart from its neighbours.
struct Look {
    wall: &'static str,
    /// The corners, the band between the floors, the foot of the walls.
    stone: &'static str,
    shutter: &'static str,
    door: &'static str,
    roof: Roof,
    /// The gable on the street, rather than the roof's slope.
    gable: bool,
}

const WALLS: [&str; 7] = [
    "minecraft:smooth_sandstone",
    "minecraft:mushroom_stem",
    "minecraft:smooth_sandstone",
    "minecraft:white_terracotta",
    "minecraft:calcite",
    "minecraft:orange_terracotta",
    "minecraft:yellow_terracotta",
];
const SHUTTERS: [&str; 4] = [
    "villages:shutter_blue",
    "villages:shutter_green",
    "villages:shutter_red",
    "villages:shutter_grey",
];

fn look(village: u64, b: &Building, seed: u64) -> Look {
    let pick = |salt: u64, n: usize| (rng::hash(&[seed, salt]) % n as u64) as usize;
    let mut wall = WALLS[pick(1, WALLS.len())];
    // A village has its roofing, with a few exceptions.
    let slates = rng::hash(&[village, 7]).is_multiple_of(3) != (pick(2, 5) == 0);
    let mut roof = if slates { SLATES } else { TILES };
    match b.kind {
        Kind::Townhall => (wall, roof) = ("minecraft:smooth_sandstone", SLATES),
        Kind::Police => wall = "minecraft:white_concrete",
        Kind::Bar => wall = "minecraft:mushroom_stem",
        _ => {}
    }
    Look {
        wall,
        stone: ["minecraft:stone_bricks", "minecraft:cut_sandstone"][pick(3, 2)],
        shutter: SHUTTERS[pick(4, SHUTTERS.len())],
        door: [
            "minecraft:spruce_door",
            "minecraft:oak_door",
            "minecraft:dark_oak_door",
        ][pick(5, 3)],
        roof,
        gable: matches!(b.kind, Kind::House | Kind::Bakery) && pick(6, 3) == 0,
    }
}

/// A building being built, in its own frame (`Building::at`).
pub struct Site<'a> {
    pub c: &'a mut dyn Canvas,
    pub b: &'a Building,
    pub w: i32,
    pub d: i32,
}

impl Site<'_> {
    pub fn put(&mut self, lx: i32, up: i32, lz: i32, block: Block) {
        self.c.set(self.b.at3(lx, up, lz), block);
    }

    pub fn set(&mut self, lx: i32, up: i32, lz: i32, name: &'static str) {
        self.put(lx, up, lz, Block::new(name));
    }

    /// A block with a front, looking `way`.
    pub fn facing(&mut self, lx: i32, up: i32, lz: i32, name: &'static str, way: Facing) {
        self.put(lx, up, lz, Block::new(name).with("facing", way.name()));
    }

    pub fn front(&mut self, lx: i32, up: i32, lz: i32, name: &'static str) {
        self.facing(lx, up, lz, name, self.b.facing);
    }

    /// Stairs whose high side is `way`.
    pub fn stairs(&mut self, lx: i32, up: i32, lz: i32, name: &'static str, way: Facing) {
        let block = Block::new(name).with("facing", way.name());
        self.put(lx, up, lz, block.with("half", "bottom"));
    }

    pub fn slab(&mut self, lx: i32, up: i32, lz: i32, name: &'static str) {
        self.put(lx, up, lz, Block::new(name).with("type", "bottom"));
    }

    /// A log lying across the front (`across`) or from front to back.
    pub fn beam(&mut self, lx: i32, up: i32, lz: i32, name: &'static str, across: bool) {
        let way = if across {
            self.b.right()
        } else {
            self.b.facing
        };
        let axis = match way {
            Facing::East | Facing::West => "x",
            Facing::North | Facing::South => "z",
        };
        self.put(lx, up, lz, Block::new(name).with("axis", axis));
    }

    /// A pane in a wall that runs across the front, or from front to back.
    pub fn pane(&mut self, lx: i32, up: i32, lz: i32, name: &'static str, across: bool) {
        let sides = if across {
            [self.b.right(), self.b.right().opposite()]
        } else {
            [self.b.facing, self.b.back()]
        };
        self.put(lx, up, lz, joined(name, sides));
    }

    pub fn hanging_lantern(&mut self, lx: i32, up: i32, lz: i32) {
        self.put(
            lx,
            up,
            lz,
            Block::new("minecraft:lantern").with("hanging", "true"),
        );
    }

    pub fn door(&mut self, name: &'static str) {
        let lx = self.b.door_x();
        let door = Block::new(name)
            .with("facing", self.b.back().name())
            .with("hinge", "left")
            .with("open", "false");
        self.put(lx, 1, 0, door.with("half", "lower"));
        self.put(lx, 2, 0, door.with("half", "upper"));
    }

    /// Three blocks of a sign over the door.
    fn sign(&mut self, up: i32, name: &'static str) {
        let middle = self.b.door_x();
        for (n, part) in ["left", "middle", "right"].into_iter().enumerate() {
            let board = Block::new(name).with("facing", self.b.facing.name());
            self.put(middle - 1 + n as i32, up, -1, board.with("part", part));
        }
    }

    /// A tall window on the front, its shutters open on each side of it.
    fn window(&mut self, lx: i32, up: i32, shutter: Option<&'static str>) {
        for up in [up, up + 1] {
            self.pane(lx, up, 0, "minecraft:glass_pane", true);
            if let Some(shutter) = shutter {
                self.front(lx - 1, up, -1, shutter);
                self.front(lx + 1, up, -1, shutter);
            }
        }
    }

    /// A shop's window, from the knee up.
    fn shopfront(&mut self, from: i32, to: i32) {
        for lx in from..=to {
            for up in [2, 3] {
                self.pane(lx, up, 0, "minecraft:glass_pane", true);
            }
        }
    }

    fn awning(&mut self, from: i32, to: i32, name: &'static str) {
        for lx in from..=to {
            self.front(lx, CEILING, -1, name);
        }
    }
}

/// One building of the village seeded `village`, on its lot already
/// cleared, with its foundation.
pub fn building(c: &mut dyn Canvas, village: u64, b: &Building, p: &Palette, seed: u64) {
    if b.kind.is_home() {
        build::home(c, b, p, seed);
    } else if b.kind == Kind::Police {
        build::police(c, b, p, seed);
    }
    let (w, d) = b.kind.size();
    let l = look(village, b, seed);
    let s = &mut Site { c, b, w, d };
    match b.kind {
        Kind::Church => return church(s),
        Kind::Cathedral => return town::cathedral(s),
        Kind::Halles => return town::halles(s),
        _ => {}
    }
    shell(s, &l, p);
    upstairs(s, seed);
    match b.kind {
        Kind::House | Kind::BigHouse => house_front(s, &l, seed),
        Kind::Townhouse => townhouse_front(s, &l, seed),
        Kind::Bar => pmu(s, &l),
        Kind::Superette => superette(s, &l),
        Kind::Bakery => bakery(s, &l),
        Kind::Shop => grocer(s, &l),
        Kind::Townhall => townhall(s, &l),
        Kind::Police => station(s),
        Kind::Church | Kind::Cathedral | Kind::Halles | Kind::Field => {}
    }
}

/// The ceilings of its floors, over the building's floor.
fn floors(b: &Building) -> Vec<i32> {
    if b.kind == Kind::Townhouse {
        vec![CEILING, CEILING + FLOOR]
    } else {
        vec![CEILING]
    }
}

/// The top of its walls.
fn eaves(b: &Building) -> i32 {
    floors(b).last().copied().unwrap_or(CEILING) + EAVES - CEILING
}

/// Floors, walls, the windows on the sides and the back, the roof.
fn shell(s: &mut Site, l: &Look, p: &Palette) {
    let (w, d) = (s.w, s.d);
    let ceilings = floors(s.b);
    let eaves = eaves(s.b);
    for lx in 0..w {
        for lz in 0..d {
            let edge = lx == 0 || lz == 0 || lx == w - 1 || lz == d - 1;
            let corner = (lx == 0 || lx == w - 1) && (lz == 0 || lz == d - 1);
            s.set(lx, 0, lz, if edge { p.foundation } else { p.floor });
            if !edge {
                for &up in &ceilings {
                    s.set(lx, up, lz, p.planks);
                }
                continue;
            }
            for up in 1..=eaves {
                let stone = up == 1 || ceilings.contains(&up) || (corner && up % 2 == 1);
                s.set(lx, up, lz, if stone { l.stone } else { l.wall });
            }
        }
    }
    let mut rows = vec![2, 3];
    for &up in &ceilings {
        rows.extend([up + 1, up + 2]);
    }
    for up in rows {
        for lx in [0, w - 1] {
            s.pane(lx, up, d / 2 + 1, "minecraft:glass_pane", false);
        }
        for lx in [2, w - 3] {
            s.pane(lx, up, d - 1, "minecraft:glass_pane", true);
        }
    }
    s.door(l.door);
    if l.gable {
        roof_across(s, l, eaves);
    } else {
        roof_along(s, l, eaves);
    }
}

/// Slopes to the street and the back, the ridge along the street.
fn roof_along(s: &mut Site, l: &Look, eaves: i32) {
    let (w, d) = (s.w, s.d);
    let (front, back) = (s.b.facing, s.b.back());
    for lz in -1..=d {
        let up = eaves + (lz + 1).min(d - lz);
        for lx in -1..=w {
            slope(
                s,
                &l.roof,
                [lx, up, lz],
                (2 * lz).cmp(&(d - 1)),
                [back, front],
            );
        }
        if (0..d).contains(&lz) {
            for gable in eaves + 1..up {
                s.set(0, gable, lz, l.wall);
                s.set(w - 1, gable, lz, l.wall);
            }
        }
    }
    let peak = eaves + (d + 1) / 2;
    chimney(s, 0, d / 2 + 1, peak);
    if w > 7 {
        chimney(s, w - 1, d / 2 + 1, peak);
    }
}

/// The gable on the street, the ridge from front to back.
fn roof_across(s: &mut Site, l: &Look, eaves: i32) {
    let (w, d) = (s.w, s.d);
    let (right, left) = (s.b.right(), s.b.right().opposite());
    for lx in -1..=w {
        let up = eaves + (lx + 1).min(w - lx);
        for lz in -1..=d {
            slope(
                s,
                &l.roof,
                [lx, up, lz],
                (2 * lx).cmp(&(w - 1)),
                [right, left],
            );
        }
        if (0..w).contains(&lx) {
            for gable in eaves + 1..up {
                s.set(lx, gable, 0, l.wall);
                s.set(lx, gable, d - 1, l.wall);
            }
        }
    }
    s.pane(w / 2, eaves + 1, 0, "minecraft:glass_pane", true);
    chimney(s, w / 2, d - 1, eaves + (w + 1) / 2);
}

/// One block of a gable roof: stairs up to the ridge (`side`: before it,
/// on it or past it), and the ridge itself.
pub fn slope(
    s: &mut Site,
    roof: &Roof,
    [lx, up, lz]: [i32; 3],
    side: std::cmp::Ordering,
    ways: [Facing; 2],
) {
    match side {
        std::cmp::Ordering::Less => s.stairs(lx, up, lz, roof.stairs, ways[0]),
        std::cmp::Ordering::Greater => s.stairs(lx, up, lz, roof.stairs, ways[1]),
        std::cmp::Ordering::Equal => {
            s.set(lx, up - 1, lz, roof.block);
            s.slab(lx, up, lz, roof.slab);
        }
    }
}

fn chimney(s: &mut Site, lx: i32, lz: i32, peak: i32) {
    for up in peak - 2..=peak + 1 {
        s.set(lx, up, lz, "minecraft:bricks");
    }
    s.set(lx, peak + 2, lz, "minecraft:flower_pot");
}

/// The floors above, up a ladder: a study on each, always lit so that
/// nothing spawns there.
fn upstairs(s: &mut Site, seed: u64) {
    let (w, d) = (s.w, s.d);
    let left = s.b.right().opposite();
    let foot = match s.b.kind {
        Kind::Bar => 1,
        Kind::Superette => 3,
        // Out of the way behind the counter.
        Kind::Shop | Kind::Bakery => 4,
        _ => 2,
    };
    let ceilings = floors(s.b);
    for up in 1..=ceilings.last().copied().unwrap_or(CEILING) {
        s.facing(w - 2, up, foot, "minecraft:ladder", left);
    }
    for ceiling in ceilings {
        let up = ceiling + 1;
        for lx in 1..=2 {
            s.set(lx, up, d - 2, "minecraft:bookshelf");
        }
        s.set(1, up + 1, d - 2, "minecraft:lantern");
        let flower = ["minecraft:potted_red_tulip", "minecraft:potted_cornflower"];
        s.set(2, up + 1, d - 2, flower[(seed % 2) as usize]);
        s.stairs(1, up, 2, "minecraft:oak_stairs", left);
        for lx in 3..w - 3 {
            s.set(lx, up, d / 2, "minecraft:light_gray_carpet");
        }
    }
}

/// The windows over a shop or a house: `at` along the front, with flowers.
fn front_windows(s: &mut Site, l: &Look, at: &[i32], flowers: bool) {
    for &lx in at {
        s.window(lx, CEILING + 1, Some(l.shutter));
        if flowers {
            s.front(lx, CEILING, -1, "villages:geraniums");
        }
    }
}

fn house_front(s: &mut Site, l: &Look, seed: u64) {
    let w = s.w;
    for lx in [1, w - 2] {
        s.window(lx, 2, Some(l.shutter));
    }
    let flowers = !seed.is_multiple_of(4);
    if s.b.kind == Kind::BigHouse {
        front_windows(s, l, &[1, 4, 7], flowers);
    } else {
        front_windows(s, l, &[1, 5], flowers);
        if !flowers {
            s.pane(3, CEILING + 2, 0, "minecraft:glass_pane", true);
        }
    }
    if seed.is_multiple_of(3) {
        s.front(s.b.door_x(), 3, -1, "villages:street_lamp");
    }
}

/// A town's house: two floors over the street, a balcony on the top one.
fn townhouse_front(s: &mut Site, l: &Look, seed: u64) {
    let w = s.w;
    for lx in [1, w - 2] {
        s.window(lx, 2, Some(l.shutter));
    }
    front_windows(s, l, &[1, 4, 7], !seed.is_multiple_of(4));
    let top = CEILING + FLOOR;
    for lx in [1, w - 2] {
        s.window(lx, top + 1, Some(l.shutter));
    }
    // The balcony, before the middle window, a railing round it.
    s.window(4, top + 1, None);
    let (right, left) = (s.b.right(), s.b.right().opposite());
    for lx in 3..=5 {
        let slab = Block::new("minecraft:smooth_stone_slab").with("type", "top");
        s.put(lx, top, -1, slab);
        let sides = match lx {
            3 => [right, right],
            5 => [left, left],
            _ => [right, left],
        };
        s.put(lx, top + 1, -1, joined("minecraft:iron_bars", sides));
    }
    if seed.is_multiple_of(3) {
        s.front(s.b.door_x(), 3, -1, "villages:street_lamp");
    }
}

/// The bar-tabac: the zinc and its stools, the tables, the terrace.
fn pmu(s: &mut Site, l: &Look) {
    let (w, d) = (s.w, s.d);
    for lx in 1..w - 1 {
        for lz in 1..d - 1 {
            let tile = if (lx + lz) % 2 == 0 {
                "minecraft:smooth_quartz"
            } else {
                "minecraft:black_concrete"
            };
            s.set(lx, 0, lz, tile);
        }
    }
    s.shopfront(1, 3);
    s.shopfront(w - 4, w - 2);
    s.sign(CEILING, "villages:sign_pmu");
    s.awning(0, 3, "villages:awning_red");
    s.awning(w - 4, w - 1, "villages:awning_red");
    s.front(w - 1, CEILING + 1, -1, "villages:sign_tabac");
    front_windows(s, l, &[2, 5, 8], false);
    // The counter, open at its right end, the bottles over it.
    for lx in 1..w - 2 {
        s.front(lx, 1, d - 3, "villages:zinc_counter");
        s.front(lx, 3, d - 2, "villages:shelf_drinks");
    }
    for lx in [2, 4, 6, 8] {
        s.set(lx, 1, d - 4, "villages:stool");
    }
    // Clear of the barmen: a click on them must not land on it.
    s.facing(1, 2, d - 3, "villages:beer_tap", s.b.back());
    s.facing(7, 2, d - 3, "villages:cash_register", s.b.back());
    s.set(8, 2, d - 3, "minecraft:lantern");
    s.set(1, 1, 1, "minecraft:jukebox");
    for lx in [2, w - 3] {
        table(s, lx, 2);
    }
    // The terrace, on each side of the doorstep.
    for lx in [1, w - 2] {
        s.set(lx, 1, -1, "villages:bistro_table");
    }
    for (lx, way) in [(0, s.b.right()), (2, s.b.right().opposite())] {
        s.facing(lx, 1, -1, "villages:bistro_chair", way);
        s.facing(w - 1 - lx, 1, -1, "villages:bistro_chair", way.opposite());
    }
}

/// A table and a chair on each side of it, front and back.
fn table(s: &mut Site, lx: i32, lz: i32) {
    s.set(lx, 1, lz, "villages:bistro_table");
    s.front(lx, 1, lz + 1, "villages:bistro_chair");
    s.facing(lx, 1, lz - 1, "villages:bistro_chair", s.b.back());
}

/// The little supermarket: the till by the door, two rows of shelves, the
/// fridges at the back.
fn superette(s: &mut Site, l: &Look) {
    let (w, d) = (s.w, s.d);
    for lx in 1..w - 1 {
        for lz in 1..d - 1 {
            s.set(lx, 0, lz, "minecraft:smooth_stone");
        }
    }
    s.shopfront(1, 3);
    s.shopfront(w - 4, w - 2);
    s.sign(CEILING, "villages:sign_superette");
    s.awning(0, 3, "villages:awning_green");
    s.awning(w - 4, w - 1, "villages:awning_green");
    front_windows(s, l, &[2, 5, 8], false);
    for lz in [1, 2] {
        s.facing(3, 1, lz, "villages:zinc_counter", s.b.right());
    }
    s.facing(3, 2, 1, "villages:cash_register", s.b.right().opposite());
    for up in [1, 2] {
        for lx in 1..5 {
            s.front(lx, up, d - 2, "villages:fridge");
        }
        for lx in 5..w - 1 {
            s.front(lx, up, d - 2, "villages:shelf_drinks");
        }
    }
    for lx in [2, 3, 4, 6, 7, 8] {
        s.front(lx, 1, 4, "villages:shelf_food");
        s.facing(lx, 1, 5, "villages:shelf_food", s.b.back());
    }
    for (lx, lz) in [(w - 2, 1), (w - 3, 1), (w - 4, 1)] {
        s.front(lx, 1, lz, "villages:fruit_crate");
    }
    for lx in [1, w - 2] {
        s.front(lx, 1, -1, "villages:fruit_crate");
    }
}

/// The baker's and the grocer's: a counter, shelves behind it.
fn small_shop(s: &mut Site, shelf: &'static str) {
    let (w, d) = (s.w, s.d);
    for lx in 1..w - 2 {
        s.front(lx, 1, 2, "villages:zinc_counter");
    }
    s.facing(4, 2, 2, "villages:cash_register", s.b.back());
    for lx in 1..w - 1 {
        s.front(lx, 1, d - 2, shelf);
        s.front(lx, 2, d - 2, shelf);
    }
    s.shopfront(1, 1);
    s.shopfront(w - 2, w - 2);
}

fn bakery(s: &mut Site, l: &Look) {
    small_shop(s, "villages:shelf_bread");
    s.facing(1, 1, s.d - 3, "minecraft:smoker", s.b.right());
    s.sign(CEILING, "villages:sign_boulangerie");
    s.awning(0, 1, "villages:awning_blue");
    s.awning(5, 6, "villages:awning_blue");
    front_windows(s, l, &[1, 5], false);
}

fn grocer(s: &mut Site, l: &Look) {
    small_shop(s, "villages:shelf_food");
    s.sign(CEILING, "villages:sign_epicerie");
    s.awning(0, 1, "villages:awning_red");
    s.awning(5, 6, "villages:awning_red");
    for lx in [1, 5] {
        s.front(lx, 1, -1, "villages:fruit_crate");
    }
    front_windows(s, l, &[1, 5], false);
}

/// The town hall and its classroom: flags over the door, a clock in a
/// small gable on the roof.
fn townhall(s: &mut Site, l: &Look) {
    let (w, d) = (s.w, s.d);
    let middle = w / 2;
    for lx in [1, w - 2] {
        s.window(lx, 2, None);
    }
    for lx in [1, w - 2] {
        s.window(lx, CEILING + 1, Some(l.shutter));
        s.front(lx, CEILING, -1, "villages:geraniums");
    }
    s.window(middle, CEILING + 1, None);
    s.sign(CEILING, "villages:sign_mairie");
    for lx in [middle - 1, middle + 1] {
        s.front(lx, CEILING + 1, -1, "villages:flag");
    }
    // The clock's gable.
    for lx in middle - 1..=middle + 1 {
        for lz in 0..3 {
            for up in EAVES + 1..=EAVES + 3 {
                s.set(lx, up, lz, l.stone);
            }
        }
    }
    let (right, left) = (s.b.right(), s.b.right().opposite());
    for lz in -1..4 {
        s.stairs(middle - 2, EAVES + 3, lz, l.roof.stairs, right);
        s.stairs(middle - 1, EAVES + 4, lz, l.roof.stairs, right);
        s.stairs(middle + 1, EAVES + 4, lz, l.roof.stairs, left);
        s.stairs(middle + 2, EAVES + 3, lz, l.roof.stairs, left);
        s.set(middle, EAVES + 4, lz, l.roof.block);
        s.slab(middle, EAVES + 5, lz, l.roof.slab);
    }
    s.front(middle, EAVES + 2, -1, "villages:clock");
    // The mayor's desk, and the school's.
    for lx in middle - 1..=middle + 1 {
        s.front(lx, 1, d - 3, "villages:zinc_counter");
        s.set(lx, 0, 3, "minecraft:dark_oak_planks");
    }
    s.set(middle + 1, 2, d - 3, "minecraft:potted_red_tulip");
    for lx in [1, 2, w - 3, w - 2] {
        s.set(lx, 1, d - 2, "minecraft:bookshelf");
        s.set(lx, 2, d - 2, "minecraft:bookshelf");
    }
    s.front(1, 1, 1, "minecraft:lectern");
    for lz in [3, 5] {
        s.stairs(1, 1, lz, "minecraft:oak_stairs", left);
        s.set(2, 1, lz, "villages:bistro_table");
    }
}

fn station(s: &mut Site) {
    let w = s.w;
    for lx in [1, w - 2] {
        s.window(lx, 2, Some("villages:shutter_blue"));
        s.window(lx, CEILING + 1, Some("villages:shutter_blue"));
    }
    s.window(w / 2, CEILING + 1, None);
    s.sign(CEILING, "villages:sign_police");
    s.front(w / 2 + 2, CEILING + 1, -1, "villages:flag");
}

/// The church: its tower on the street with the door in it, the nave, the
/// choir and its altar at the back.
fn church(s: &mut Site) {
    let (w, d) = (s.w, s.d);
    for lx in 0..w {
        for lz in 0..d {
            let tower = (3..=7).contains(&lx) && lz <= 4;
            let nave = (NAVE[0]..=NAVE[1]).contains(&lz);
            let choir = (2..=8).contains(&lx) && lz > NAVE[1];
            let floor = if tower || nave || choir {
                "minecraft:polished_andesite"
            } else {
                "minecraft:grass_block"
            };
            s.set(lx, 0, lz, floor);
        }
    }
    for (lx, lz) in [(0, 1), (1, 1), (9, 1), (10, 1)] {
        let bush = Block::new("minecraft:rose_bush");
        s.put(lx, 1, lz, bush.with("half", "lower"));
        s.put(lx, 2, lz, bush.with("half", "upper"));
    }
    nave(s);
    choir(s);
    tower(s);
    spire(s, [5, 2], TOWER + 1);
    s.door("minecraft:dark_oak_door");
}

/// The church's walls: rendered, on a foot of stone.
pub fn church_wall(up: i32) -> &'static str {
    if up == 1 {
        "minecraft:stone_bricks"
    } else {
        "minecraft:smooth_sandstone"
    }
}

pub const GLASS: [&str; 3] = [
    "minecraft:blue_stained_glass_pane",
    "minecraft:red_stained_glass_pane",
    "minecraft:yellow_stained_glass_pane",
];

fn nave(s: &mut Site) {
    let w = s.w;
    let [first, last] = NAVE;
    for lz in first..=last {
        for lx in 0..w {
            let edge = lx == 0 || lx == w - 1 || lz == first || lz == last;
            for up in 1..=NAVE_WALL {
                if edge {
                    s.set(lx, up, lz, church_wall(up));
                }
            }
        }
    }
    let (right, left) = (s.b.right(), s.b.right().opposite());
    for lx in -1..=w {
        let up = NAVE_WALL + (lx + 1).min(w - lx);
        for lz in first - 1..=last + 1 {
            slope(
                s,
                &SLATES,
                [lx, up, lz],
                (2 * lx).cmp(&(w - 1)),
                [right, left],
            );
        }
        if (0..w).contains(&lx) {
            for gable in NAVE_WALL + 1..up {
                s.set(lx, gable, first, church_wall(gable));
                s.set(lx, gable, last, church_wall(gable));
            }
        }
    }
    for (side, inward) in [(0, right), (w - 1, left)] {
        for bay in BAYS {
            for up in 3..=5 {
                for lz in [bay, bay + 1] {
                    let colour = GLASS[((up + lz + bay) % 3) as usize];
                    s.pane(side, up, lz, colour, false);
                }
            }
        }
        // The buttresses, between the windows.
        let out = if side == 0 { -1 } else { w };
        for lz in [4, 7, 10, 13] {
            for up in 1..=4 {
                s.set(out, up, lz, "minecraft:stone_bricks");
            }
            s.stairs(out, 5, lz, "minecraft:stone_brick_stairs", inward);
        }
    }
    // The pews on each side of the aisle, looking to the altar.
    for lz in [6, 8, 10, 12] {
        for lx in [2, 3, 4, 6, 7, 8] {
            s.stairs(lx, 1, lz, "minecraft:spruce_stairs", s.b.facing);
        }
    }
    for lz in 4..15 {
        s.set(5, 1, lz, "minecraft:red_carpet");
    }
    let along = match right {
        Facing::East | Facing::West => "x",
        _ => "z",
    };
    for lz in [5, 8, 11] {
        for lx in 1..w - 1 {
            let beam = Block::new("minecraft:dark_oak_log").with("axis", along);
            s.put(lx, NAVE_WALL + 1, lz, beam);
        }
        if lz != 11 {
            s.put(
                5,
                NAVE_WALL,
                lz,
                Block::new("minecraft:iron_chain").with("axis", "y"),
            );
            s.hanging_lantern(5, NAVE_WALL - 1, lz);
        }
    }
}

fn choir(s: &mut Site) {
    let d = s.d;
    let first = NAVE[1] + 1;
    for lz in first..d {
        for lx in 2..=8 {
            if lx == 2 || lx == 8 || lz == d - 1 {
                for up in 1..=CHOIR_WALL {
                    s.set(lx, up, lz, church_wall(up));
                }
            }
        }
    }
    let (right, left) = (s.b.right(), s.b.right().opposite());
    for lx in 1..=9 {
        let up = CHOIR_WALL + lx.min(10 - lx);
        for lz in first..=d {
            slope(s, &SLATES, [lx, up, lz], lx.cmp(&5), [right, left]);
        }
        if (2..=8).contains(&lx) {
            for gable in CHOIR_WALL + 1..up {
                s.set(lx, gable, d - 1, church_wall(gable));
            }
        }
    }
    // The arch into it, and its windows.
    for lx in 3..=7 {
        for up in 1..=if lx == 3 || lx == 7 { 4 } else { 5 } {
            s.put(lx, up, NAVE[1], AIR);
        }
    }
    for up in 3..=6 {
        for lx in [4, 6] {
            s.pane(lx, up, d - 1, GLASS[(up % 3) as usize], true);
        }
    }
    for lx in [2, 8] {
        for up in 2..=4 {
            s.pane(lx, up, 16, GLASS[(up % 3) as usize], false);
        }
    }
    // The altar, its candles, the cross behind.
    for lx in 4..=6 {
        s.set(lx, 1, 16, "minecraft:smooth_quartz");
        s.set(lx, 2, 16, "minecraft:white_carpet");
    }
    for lx in [4, 6] {
        let candles = Block::new("minecraft:candle").with("candles", "3");
        s.put(lx, 2, 16, candles.with("lit", "true"));
    }
    let arms = [right, left];
    for up in 2..=5 {
        s.set(5, up, d - 2, "minecraft:dark_oak_fence");
    }
    s.put(5, 4, d - 2, joined("minecraft:dark_oak_fence", arms));
    s.put(
        4,
        4,
        d - 2,
        joined("minecraft:dark_oak_fence", [right, right]),
    );
    s.put(
        6,
        4,
        d - 2,
        joined("minecraft:dark_oak_fence", [left, left]),
    );
    s.front(3, 1, 15, "minecraft:lectern");
    s.set(7, 1, 15, "minecraft:lantern");
}

fn tower(s: &mut Site) {
    for up in 1..=TOWER {
        for lx in 3..=7 {
            for lz in 0..=4 {
                let corner = (lx == 3 || lx == 7) && (lz == 0 || lz == 4);
                let edge = lx == 3 || lx == 7 || lz == 0 || lz == 4;
                let band = up == 1 || up == 11 || up == TOWER;
                if edge && (corner || band) {
                    s.set(lx, up, lz, "minecraft:stone_bricks");
                } else if edge {
                    s.set(lx, up, lz, "minecraft:smooth_sandstone");
                } else if up == 5 || up == 11 {
                    s.set(lx, up, lz, "minecraft:dark_oak_planks");
                } else {
                    s.put(lx, up, lz, AIR);
                }
            }
        }
    }
    // Into the nave, and the bells' openings on the four sides.
    for lx in 4..=6 {
        for up in 1..=if lx == 5 { 4 } else { 3 } {
            s.put(lx, up, 4, AIR);
        }
    }
    for up in 12..=14 {
        for n in [4, 6] {
            for (lx, lz) in [(n, 0), (n, 4), (3, n - 3), (7, n - 3)] {
                s.put(lx, up, lz, AIR);
            }
        }
    }
    s.set(5, TOWER, 2, "minecraft:stone_bricks");
    let bell = Block::new("minecraft:bell").with("attachment", "ceiling");
    s.put(5, TOWER - 1, 2, bell.with("facing", s.b.facing.name()));
    for up in 5..=7 {
        s.pane(5, up, 0, GLASS[(up % 3) as usize], true);
    }
    s.front(5, 9, -1, "villages:clock");
    s.hanging_lantern(5, 4, 2);
}

/// The slates over a tower whose middle is `mid`, from `from` up,
/// narrower and narrower up to the weathercock: 14 blocks high.
pub fn spire(s: &mut Site, mid: [i32; 2], from: i32) {
    let [mx, mz] = mid;
    ring(s, mid, 3, from);
    let mut up = from;
    // Each step: how far from the middle, its corners cut or not, how high.
    for (half, cut, high) in [
        (2, false, 2),
        (2, true, 2),
        (1, false, 3),
        (1, true, 3),
        (0, false, 1),
    ] {
        for up in up..up + high {
            for lx in -half..=half {
                for lz in -half..=half {
                    if !(cut && i32::abs(lx) == half && i32::abs(lz) == half) {
                        s.set(mx + lx, up, mz + lz, SLATES.block);
                    }
                }
            }
        }
        up += high;
    }
    for up in up..up + 2 {
        s.set(mx, up, mz, "minecraft:deepslate_tile_wall");
    }
    s.facing(mx, up + 2, mz, "villages:rooster", s.b.right());
}

/// Stairs all around the spire's middle, their high side in.
fn ring(s: &mut Site, [mx, mz]: [i32; 2], half: i32, up: i32) {
    let (right, left) = (s.b.right(), s.b.right().opposite());
    let (front, back) = (s.b.facing, s.b.back());
    for n in -half..=half {
        for (lx, lz, way) in [
            (n, -half, back),
            (n, half, front),
            (-half, n, right),
            (half, n, left),
        ] {
            if n.abs() < half {
                s.stairs(mx + lx, up, mz + lz, SLATES.stairs, way);
            }
        }
    }
    // The outer corners: `outer_left` is high on the left of its way in.
    for (lx, lz, way) in [
        (-half, -half, right),
        (half, -half, back),
        (half, half, left),
        (-half, half, front),
    ] {
        let block = Block::new(SLATES.stairs)
            .with("facing", way.name())
            .with("half", "bottom")
            .with("shape", "outer_left");
        s.put(mx + lx, up, mz + lz, block);
    }
}

/// The places of the square's plane trees, from its middle.
const TREES: [[i32; 2]; 5] = [[-8, 4], [-4, 8], [4, -8], [8, -4], [-7, 8]];

/// The square: a fountain, plane trees, benches, the war memorial and the
/// pétanque ground.
pub fn square(c: &mut dyn Canvas, plan: &Plan) {
    let p = palette(plan.style);
    let [cx, y, cz] = plan.center;
    let half = plan.square;
    for dx in -half..=half {
        for dz in -half..=half {
            let (x, z) = (cx + dx, cz + dz);
            foundation(c, [x, y - 1, z], p.foundation);
            c.set([x, y, z], Block::new(paving(dx, dz, half)));
            for up in 1..=build::square_top(plan.style) {
                c.set([x, y + up, z], AIR);
            }
        }
    }
    fountain(c, [cx, y, cz]);
    memorial(c, [cx - 6, y, cz - 6]);
    petanque(c, [cx + 6, y, cz + 6]);
    for [dx, dz] in TREES {
        plane_tree(c, [cx + dx, y, cz + dz]);
    }
    // A town's square is bigger: a plane tree in each corner too.
    if plan.is_town() {
        for [dx, dz] in [[-1, -1], [1, -1], [1, 1], [-1, 1]] {
            plane_tree(c, [cx + dx * (half - 3), y, cz + dz * (half - 3)]);
        }
    }
    for (bench, facing) in benches(plan) {
        let seat = Block::new(p.bench).with("facing", facing.name());
        c.set(bench, seat.with("half", "bottom"));
    }
    for (dx, dz) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
        let at = |up| [cx + dx * (half - 1), y + up, cz + dz * (half - 1)];
        c.set(at(1), Block::new("minecraft:stone_brick_wall"));
        c.set(at(2), Block::new("minecraft:dark_oak_fence"));
        c.set(at(3), Block::new("minecraft:dark_oak_fence"));
        c.set(at(4), Block::new("minecraft:lantern"));
    }
}

/// Cobbles around, slabs of stone across from street to street.
fn paving(dx: i32, dz: i32, half: i32) -> &'static str {
    let ring = dx.abs().max(dz.abs());
    if ring == half || dx.abs() == 2 || dz.abs() == 2 {
        "minecraft:stone_bricks"
    } else if dx.abs() < 2 || dz.abs() < 2 {
        "minecraft:polished_andesite"
    } else {
        "minecraft:smooth_sandstone"
    }
}

pub fn fountain(c: &mut dyn Canvas, [cx, y, cz]: [i32; 3]) {
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            let at = |up| [cx + dx, y + up, cz + dz];
            if dx.abs() == 2 || dz.abs() == 2 {
                c.set(at(1), Block::new("minecraft:cut_sandstone"));
            } else if dx == 0 && dz == 0 {
                c.set(at(0), Block::new("minecraft:cut_sandstone"));
                c.set(at(1), Block::new("minecraft:cut_sandstone"));
                c.set(at(2), Block::new("minecraft:stone_brick_wall"));
                c.set(at(3), Block::new("minecraft:cut_sandstone"));
                c.set(at(4), Block::new("minecraft:lantern"));
            } else {
                c.set(at(0), Block::new("minecraft:water"));
                c.set(at(1), Block::new("minecraft:water"));
            }
        }
    }
    // Flowers on the four corners of the basin.
    for (dx, dz) in [(-2, -2), (-2, 2), (2, -2), (2, 2)] {
        c.set(
            [cx + dx, y + 2, cz + dz],
            Block::new("minecraft:potted_red_tulip"),
        );
    }
}

/// An obelisk on two steps, for the village's dead.
fn memorial(c: &mut dyn Canvas, [cx, y, cz]: [i32; 3]) {
    for dx in -1..=1 {
        for dz in -1..=1 {
            let step = Block::new("minecraft:polished_andesite_slab").with("type", "bottom");
            c.set([cx + dx, y + 1, cz + dz], step);
        }
    }
    c.set([cx, y + 1, cz], Block::new("minecraft:polished_andesite"));
    for up in 2..=4 {
        c.set([cx, y + up, cz], Block::new("minecraft:smooth_stone"));
    }
    c.set([cx, y + 5, cz], Block::new("minecraft:stone_brick_wall"));
    c.set(
        [cx + 1, y + 2, cz],
        Block::new("villages:flag").with("facing", "east"),
    );
}

fn petanque(c: &mut dyn Canvas, [cx, y, cz]: [i32; 3]) {
    for dx in -3i32..=3 {
        for dz in -2i32..=2 {
            let edge = dx.abs() == 3 || dz.abs() == 2;
            let ground = if edge {
                "minecraft:dark_oak_planks"
            } else {
                "minecraft:packed_mud"
            };
            c.set([cx + dx, y, cz + dz], Block::new(ground));
        }
    }
    c.set([cx + 1, y + 1, cz], Block::new("villages:petanque_balls"));
}

/// A plane tree, cut flat as in every village square.
pub fn plane_tree(c: &mut dyn Canvas, [x, y, z]: [i32; 3]) {
    c.set([x, y, z], Block::new("minecraft:grass_block"));
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            for up in 5..=7 {
                let out = dx.abs().max(dz.abs());
                let corner = dx.abs() == 2 && dz.abs() == 2;
                if corner || (up == 7 && out == 2) {
                    continue;
                }
                let leaves = Block::new("minecraft:oak_leaves").with("persistent", "true");
                c.set([x + dx, y + up, z + dz], leaves);
            }
        }
    }
    for up in 1..=5 {
        c.set([x, y + up, z], Block::new("minecraft:mushroom_stem"));
    }
}

/// The benches, two on each side of the fountain, their backs to the
/// square's edge.
pub fn benches(plan: &Plan) -> Vec<([i32; 3], Facing)> {
    let [cx, y, cz] = plan.center;
    let mut out = Vec::new();
    for facing in Facing::ALL {
        let [dx, dz] = facing.step();
        let side = facing.cw().step();
        for along in [-3, 3] {
            out.push((
                [
                    cx + dx * 5 + side[0] * along,
                    y + 1,
                    cz + dz * 5 + side[1] * along,
                ],
                facing,
            ));
        }
    }
    out
}

/// Where groups stand: before the memorial, by the pétanque ground, and in
/// the two other corners.
pub fn chat_spots(plan: &Plan) -> Vec<[i32; 3]> {
    let [cx, y, cz] = plan.center;
    [(-6, 6), (6, -6), (6, 2), (-2, -6)]
        .map(|(dx, dz)| [cx + dx, y + 1, cz + dz])
        .to_vec()
}
