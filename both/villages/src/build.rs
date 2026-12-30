//! The blocks of a village: its buildings, square and streets, written on
//! a `Canvas`, the world generator's chunk or the world itself. Pure, so a
//! test can draw a village on a map.
use crate::palette::{AIR, Block, Palette, palette};
use crate::plan::{Building, Facing, Kind, Plan, Street, Style};
use crate::{french, loot, rng, town};

/// What a canvas holds at a place, as building cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Air,
    /// Grass, flowers, snow, leaves: cleared away.
    Plant,
    Water,
    Solid,
    /// Out of reach (another chunk, not loaded).
    Unknown,
}

pub trait Canvas {
    fn read(&mut self, pos: [i32; 3]) -> Cell;
    fn set(&mut self, pos: [i32; 3], block: Block);
    /// The top block of a column (not a plant) and whether water covers it,
    /// looking around height `near`.
    fn surface(&mut self, x: i32, z: i32, near: i32) -> Option<(i32, bool)>;
    /// Gives the chest just set at `pos` a loot table, rolled with `seed`
    /// when it is first opened.
    fn loot(&mut self, pos: [i32; 3], table: &'static str, seed: u64);
}

/// How deep a foundation goes down to the ground at most.
const FOUNDATION: i32 = 12;
/// Wall height above the floor.
const WALL: i32 = 3;

/// Everything of `plan`: what `/village ici` builds at once.
pub fn village(c: &mut dyn Canvas, plan: &Plan) {
    square(c, plan);
    streets(c, plan);
    for b in &plan.buildings {
        building(c, plan, b);
    }
    if plan.ramparts() {
        for side in Facing::ALL {
            town::rampart(c, plan.center, side);
        }
    }
}

/// The highest block a building reaches above its floor.
pub fn top(style: Style, b: &Building) -> i32 {
    if !b.has_roof() {
        return 2;
    }
    if style == Style::French {
        return french::top(b);
    }
    let (w, _) = b.kind.size();
    WALL + 1 + (w + 1) / 2 + 1
}

/// The highest block of the square.
pub fn square_top(style: Style) -> i32 {
    if style == Style::French { 9 } else { 6 }
}

/// One building, its foundation and the air above it.
pub fn building(c: &mut dyn Canvas, plan: &Plan, b: &Building) {
    let p = palette(plan.style);
    let (w, d) = b.kind.size();
    let height = top(plan.style, b);
    // The air it stands in and its doorstep's.
    for lx in -1..=w {
        for lz in -1..=d {
            for up in 1..=height {
                c.set(b.at3(lx, up, lz), AIR);
            }
        }
    }
    for lx in 0..w {
        for lz in 0..d {
            foundation(c, b.at3(lx, -1, lz), p.foundation);
        }
    }
    let step = b.doorstep();
    let step = [step[0], b.y, step[2]];
    foundation(c, [step[0], b.y - 1, step[2]], p.foundation);
    c.set(step, Block::new(p.path[0]));
    if b.kind == Kind::Field {
        field(c, b, &p, plan.seed);
        return;
    }
    let seed = rng::hash(&[plan.seed, b.x as u64, b.z as u64]);
    if plan.style == Style::French {
        french::building(c, plan.seed, b, &p, seed);
        lamp(c, b, false);
        return;
    }
    shell(c, b, &p);
    match b.kind {
        Kind::House | Kind::BigHouse => home(c, b, &p, seed),
        Kind::Bar => bar(c, b, &p),
        Kind::Shop => shop(c, b, &p),
        Kind::Police => police(c, b, &p, seed),
        // The fields are done above, the rest is the French villages'.
        _ => {}
    }
    lamp(c, b, false);
}

/// The light of a building, on or off.
pub fn lamp(c: &mut dyn Canvas, b: &Building, on: bool) {
    c.set(b.lamp(), bulb(on));
}

pub fn bulb(on: bool) -> Block {
    Block::new("minecraft:waxed_copper_bulb").with("lit", if on { "true" } else { "false" })
}

/// Fills down from `pos` until the ground.
pub fn foundation(c: &mut dyn Canvas, pos: [i32; 3], block: &'static str) {
    let [x, y, z] = pos;
    for down in 0..FOUNDATION {
        match c.read([x, y - down, z]) {
            Cell::Solid | Cell::Unknown if down > 0 => break,
            _ => c.set([x, y - down, z], Block::new(block)),
        }
    }
}

/// Floor, walls, windows, door and roof.
fn shell(c: &mut dyn Canvas, b: &Building, p: &Palette) {
    let (w, d) = b.kind.size();
    let edge = |lx: i32, lz: i32| lx == 0 || lz == 0 || lx == w - 1 || lz == d - 1;
    let corner = |lx: i32, lz: i32| (lx == 0 || lx == w - 1) && (lz == 0 || lz == d - 1);
    for lx in 0..w {
        for lz in 0..d {
            let floor = if edge(lx, lz) { p.foundation } else { p.floor };
            c.set(b.at3(lx, 0, lz), Block::new(floor));
            if !edge(lx, lz) {
                continue;
            }
            for up in 1..=WALL {
                let block = if corner(lx, lz) {
                    Block::new(p.corner).with("axis", "y")
                } else if b.kind == Kind::Police && up == WALL {
                    Block::new("minecraft:blue_concrete")
                } else {
                    Block::new(p.wall)
                };
                c.set(b.at3(lx, up, lz), block);
            }
        }
    }
    // Windows: along the sides, the back and beside the door.
    let along_front = [b.right(), b.right().opposite()];
    let along_side = [b.facing, b.back()];
    let mut windows = vec![
        (0, d / 2, along_side),
        (w - 1, d / 2, along_side),
        (2, d - 1, along_front),
        (w - 3, d - 1, along_front),
        (1, 0, along_front),
        (w - 2, 0, along_front),
    ];
    if d >= 9 {
        windows.push((0, 2, along_side));
        windows.push((w - 1, 2, along_side));
    }
    for (lx, lz, sides) in windows {
        c.set(b.at3(lx, 2, lz), pane(sides));
    }
    // The door, closed.
    let door = Block::new(p.door)
        .with("facing", b.back().name())
        .with("hinge", "left")
        .with("open", "false");
    c.set(b.at3(b.door_x(), 1, 0), door.with("half", "lower"));
    c.set(b.at3(b.door_x(), 2, 0), door.with("half", "upper"));
    roof(c, b, p);
}

fn pane(sides: [Facing; 2]) -> Block {
    joined("minecraft:glass_pane", sides)
}

/// A pane, bars or a fence, joined on these sides.
pub fn joined(name: &'static str, sides: [Facing; 2]) -> Block {
    let on = |f: Facing| if sides.contains(&f) { "true" } else { "false" };
    Block::new(name)
        .with("north", on(Facing::North))
        .with("east", on(Facing::East))
        .with("south", on(Facing::South))
        .with("west", on(Facing::West))
}

/// A gable roof, its ridge from front to back, over the eaves.
fn roof(c: &mut dyn Canvas, b: &Building, p: &Palette) {
    let (w, d) = b.kind.size();
    let mid = (w - 1) / 2;
    for lx in -1..=w {
        let k = (lx + 1).min(w - lx);
        let up = WALL + 1 + k;
        for lz in -1..=d {
            let block = if lx == mid {
                Block::new(p.planks)
            } else {
                let facing = if lx < mid {
                    b.right()
                } else {
                    b.right().opposite()
                };
                Block::new(p.roof_stairs)
                    .with("facing", facing.name())
                    .with("half", "bottom")
            };
            c.set(b.at3(lx, up, lz), block);
            if lx == mid {
                c.set(
                    b.at3(lx, up + 1, lz),
                    Block::new(p.roof_slab).with("type", "bottom"),
                );
            }
            if p.snow && lx != mid {
                c.set(b.at3(lx, up + 1, lz), Block::new("minecraft:snow"));
            }
        }
        // The gables, front and back, under the roof.
        if (0..w).contains(&lx) {
            for gable in WALL + 1..up {
                for lz in [0, d - 1] {
                    c.set(b.at3(lx, gable, lz), Block::new(p.wall));
                }
            }
        }
    }
}

fn bed(c: &mut dyn Canvas, head: [i32; 3], facing: Facing, colour: &'static str) {
    let [dx, dz] = facing.step();
    let foot = [head[0] - dx, head[1], head[2] - dz];
    let bed = Block::new(colour)
        .with("facing", facing.name())
        .with("occupied", "false");
    c.set(head, bed.with("part", "head"));
    c.set(foot, bed.with("part", "foot"));
}

pub fn home(c: &mut dyn Canvas, b: &Building, p: &Palette, seed: u64) {
    let (w, d) = b.kind.size();
    for (n, (head, facing)) in b.beds().into_iter().enumerate() {
        let colour = p.bed[(seed as usize + n) % p.bed.len()];
        bed(c, head, facing, colour);
    }
    c.set(b.at3(1, 1, 1), Block::new("minecraft:crafting_table"));
    c.set(
        b.at3(w - 2, 1, 1),
        Block::new("minecraft:barrel").with("facing", "up"),
    );
    let flower = if seed.is_multiple_of(2) {
        "minecraft:potted_red_tulip"
    } else {
        "minecraft:potted_dandelion"
    };
    c.set(b.at3(w - 2, 2, 1), Block::new(flower));
    if matches!(b.kind, Kind::BigHouse | Kind::Townhouse) {
        c.set(b.at3(w / 2, 1, 3), Block::new("minecraft:brown_carpet"));
        c.set(b.at3(1, 1, 2), Block::new("minecraft:bookshelf"));
    }
    // At the back, between the beds.
    let chest = b.at3(w / 2, 1, d - 2);
    c.set(
        chest,
        Block::new("minecraft:chest").with("facing", b.facing.name()),
    );
    c.loot(chest, loot::HOUSE, seed);
}

fn bar(c: &mut dyn Canvas, b: &Building, p: &Palette) {
    let (w, d) = b.kind.size();
    // The counter, open at its right end, the barrels behind it.
    for lx in 1..w - 2 {
        c.set(b.at3(lx, 1, d - 3), Block::new(p.planks));
        if lx % 3 == 1 {
            c.set(b.at3(lx, 2, d - 3), Block::new("minecraft:lantern"));
        }
    }
    for lx in [1, w - 2] {
        c.set(
            b.at3(lx, 1, d - 2),
            Block::new("minecraft:barrel").with("facing", b.facing.name()),
        );
    }
    // Two tables by the windows, a carpet between them.
    for lx in [2, w - 3] {
        c.set(
            b.at3(lx, 1, 2),
            Block::new("minecraft:barrel").with("facing", "up"),
        );
    }
    for lx in 4..w - 4 {
        c.set(b.at3(lx, 1, 3), Block::new("minecraft:red_carpet"));
    }
}

fn shop(c: &mut dyn Canvas, b: &Building, p: &Palette) {
    let (w, d) = b.kind.size();
    for lx in 1..w - 2 {
        c.set(b.at3(lx, 1, 2), Block::new(p.planks));
    }
    c.set(b.at3(2, 2, 2), Block::new("minecraft:potted_dandelion"));
    for lx in 1..w - 1 {
        let block = if lx % 2 == 0 {
            Block::new("minecraft:hay_block").with("axis", "y")
        } else {
            Block::new("minecraft:barrel").with("facing", b.facing.name())
        };
        c.set(b.at3(lx, 1, d - 2), block);
    }
    c.set(b.at3(w - 2, 1, 3), Block::new("minecraft:composter"));
}

pub fn police(c: &mut dyn Canvas, b: &Building, p: &Palette, seed: u64) {
    let (_, d) = b.kind.size();
    for (n, (head, facing)) in b.beds().into_iter().enumerate() {
        bed(c, head, facing, p.bed[(seed as usize + n) % p.bed.len()]);
    }
    c.set(
        b.at3(1, 1, 3),
        Block::new("minecraft:lectern").with("facing", b.right().name()),
    );
    c.set(b.at3(1, 1, 1), Block::new("minecraft:bookshelf"));
    // A cell in the back corner, behind bars.
    for lz in [d - 4] {
        for lx in 1..4 {
            c.set(b.at3(lx, 1, lz), Block::new("minecraft:iron_bars"));
            c.set(b.at3(lx, 2, lz), Block::new("minecraft:iron_bars"));
        }
    }
}

fn field(c: &mut dyn Canvas, b: &Building, p: &Palette, seed: u64) {
    let (w, d) = b.kind.size();
    let crops = ["minecraft:wheat", "minecraft:carrots", "minecraft:potatoes"];
    let crop = crops[(rng::hash(&[seed, b.x as u64, b.z as u64]) % 3) as usize];
    for lx in 0..w {
        for lz in 0..d {
            let pos = b.at3(lx, 0, lz);
            if lx == 0 || lz == 0 || lx == w - 1 || lz == d - 1 {
                let along = if lz == 0 || lz == d - 1 {
                    b.right()
                } else {
                    b.back()
                };
                let axis = match along {
                    Facing::East | Facing::West => "x",
                    _ => "z",
                };
                c.set(pos, Block::new(p.corner).with("axis", axis));
            } else if lz == d / 2 {
                c.set(pos, Block::new("minecraft:water"));
            } else {
                c.set(pos, Block::new("minecraft:farmland").with("moisture", "7"));
                let age = ["3", "4", "5", "6", "7"]
                    [(rng::hash(&[seed, lx as u64, lz as u64]) % 5) as usize];
                c.set(b.at3(lx, 1, lz), Block::new(crop).with("age", age));
            }
        }
    }
}

/// The square: paving, a fountain, benches and lamp posts.
pub fn square(c: &mut dyn Canvas, plan: &Plan) {
    if plan.style == Style::French {
        return french::square(c, plan);
    }
    let p = palette(plan.style);
    let [cx, y, cz] = plan.center;
    let s = plan.square;
    for dx in -s..=s {
        for dz in -s..=s {
            let (x, z) = (cx + dx, cz + dz);
            foundation(c, [x, y - 1, z], p.foundation);
            let ring = dx.abs().max(dz.abs());
            c.set([x, y, z], Block::new(p.paving[(ring % 3) as usize]));
            for up in 1..=6 {
                c.set([x, y + up, z], AIR);
            }
        }
    }
    // The fountain: a basin around the water, a lantern on a post.
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            let pos = [cx + dx, y, cz + dz];
            if dx.abs() == 2 || dz.abs() == 2 {
                c.set([pos[0], y + 1, pos[2]], Block::new(p.paving[0]));
            } else if dx == 0 && dz == 0 {
                c.set(pos, Block::new(p.paving[0]));
                for up in 1..=2 {
                    c.set([pos[0], y + up, pos[2]], wall_post());
                }
                c.set([pos[0], y + 3, pos[2]], Block::new("minecraft:lantern"));
            } else {
                c.set(pos, Block::new("minecraft:water"));
            }
        }
    }
    for (bench, facing) in benches(plan) {
        c.set(
            bench,
            Block::new(p.bench)
                .with("facing", facing.name())
                .with("half", "bottom"),
        );
    }
    for dx in [-(s - 1), s - 1] {
        for dz in [-(s - 1), s - 1] {
            for up in 1..=2 {
                c.set([cx + dx, y + up, cz + dz], Block::new(p.fence));
            }
            c.set([cx + dx, y + 3, cz + dz], Block::new("minecraft:lantern"));
        }
    }
}

fn wall_post() -> Block {
    Block::new("minecraft:stone_brick_wall").with("up", "true")
}

/// The benches of the square, where people sit: each block and the way
/// its back is.
pub fn benches(plan: &Plan) -> Vec<([i32; 3], Facing)> {
    if plan.style == Style::French {
        return french::benches(plan);
    }
    let [cx, y, cz] = plan.center;
    let r = plan.square - 3;
    let mut out = Vec::new();
    for facing in Facing::ALL {
        let [dx, dz] = facing.step();
        let side = facing.cw().step();
        for along in [-1, 1] {
            out.push((
                [
                    cx + dx * r + side[0] * along,
                    y + 1,
                    cz + dz * r + side[1] * along,
                ],
                facing,
            ));
        }
    }
    out
}

/// Where groups stand and chat on the square: the middles of their circles.
pub fn chat_spots(plan: &Plan) -> Vec<[i32; 3]> {
    if plan.style == Style::French {
        return french::chat_spots(plan);
    }
    let [cx, y, cz] = plan.center;
    let r = (plan.square - 3).max(3);
    [(1, 1), (-1, 1), (1, -1), (-1, -1)]
        .map(|(sx, sz)| [cx + sx * r, y + 1, cz + sz * r])
        .to_vec()
}

/// The streets, on the ground as it is, over water as a boardwalk.
pub fn streets(c: &mut dyn Canvas, plan: &Plan) {
    for (n, s) in plan.streets.iter().enumerate() {
        street(c, plan, s, &plan.crossings(n));
    }
}

/// One street of `plan`; a town's cours with its trees, which stop where
/// the streets cross it (`gaps`).
pub fn street(c: &mut dyn Canvas, plan: &Plan, street: &Street, gaps: &[[i32; 2]]) {
    if street.is_cours() {
        return town::cours(c, plan, street, gaps);
    }
    let p = palette(plan.style);
    let [cx, y, cz] = plan.center;
    for x in street.min[0]..=street.max[0] {
        for z in street.min[1]..=street.max[1] {
            if (x - cx).abs() <= plan.square && (z - cz).abs() <= plan.square {
                continue;
            }
            street_column(c, &p, x, z, y);
        }
    }
}

/// One column of a street.
pub fn street_column(c: &mut dyn Canvas, p: &Palette, x: i32, z: i32, near: i32) {
    let Some((top, water)) = c.surface(x, z, near) else {
        return;
    };
    let worn = rng::hash(&[x as u64, z as u64]).is_multiple_of(4);
    let block = if water {
        p.planks
    } else {
        p.path[usize::from(worn)]
    };
    c.set([x, top, z], Block::new(block));
    for up in 1..=2 {
        if c.read([x, top + up, z]) == Cell::Plant {
            c.set([x, top + up, z], AIR);
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::plan::Style;
    use std::collections::HashMap;

    /// A flat world: stone up to `ground`, air above.
    #[derive(Default)]
    pub struct Map {
        pub ground: i32,
        pub blocks: HashMap<[i32; 3], Block>,
        pub loot: HashMap<[i32; 3], (&'static str, u64)>,
    }

    impl Canvas for Map {
        fn read(&mut self, pos: [i32; 3]) -> Cell {
            match self.blocks.get(&pos) {
                Some(b) if b.name == AIR.name => Cell::Air,
                Some(b) if b.name.ends_with("water") => Cell::Water,
                Some(_) => Cell::Solid,
                None if pos[1] <= self.ground => Cell::Solid,
                None => Cell::Air,
            }
        }

        fn set(&mut self, pos: [i32; 3], block: Block) {
            self.blocks.insert(pos, block);
        }

        fn surface(&mut self, x: i32, z: i32, near: i32) -> Option<(i32, bool)> {
            (near - 8..near + 8)
                .rev()
                .find_map(|y| match self.read([x, y, z]) {
                    Cell::Solid => Some((y, false)),
                    Cell::Water => Some((y, true)),
                    _ => None,
                })
        }

        fn loot(&mut self, pos: [i32; 3], table: &'static str, seed: u64) {
            self.loot.insert(pos, (table, seed));
        }
    }

    fn built(seed: u64) -> (Plan, Map) {
        built_as(Style::Plains, 2, seed)
    }

    fn built_as(style: Style, size: u8, seed: u64) -> (Plan, Map) {
        let mut flat = |_: i32, _: i32| Some(64);
        let plan = Plan::generate(seed, size, style, [0, 0], &mut flat).unwrap();
        let mut map = Map {
            ground: 64,
            ..Map::default()
        };
        village(&mut map, &plan);
        (plan, map)
    }

    /// A village of each kind the tests below look into, the towns too.
    fn several() -> Vec<(Plan, Map)> {
        let mut all = vec![built(5), built(9)];
        for (size, seed) in [(1, 1), (2, 2), (3, 3), (3, 4), (2, 5), (4, 6), (5, 7)] {
            all.push(built_as(Style::French, size, seed));
        }
        all
    }

    #[test]
    fn every_bed_has_its_head_and_foot() {
        for (plan, map) in several() {
            beds_are_whole(&plan, &map);
        }
    }

    fn beds_are_whole(plan: &Plan, map: &Map) {
        assert!(!plan.beds().is_empty());
        for (_, head, facing) in plan.beds() {
            let h = map.blocks[&head];
            assert!(h.name.ends_with("_bed"), "{head:?}: {h:?}");
            assert_eq!(h.prop("part"), Some("head"));
            assert_eq!(h.prop("facing"), Some(facing.name()));
            let [dx, dz] = facing.step();
            let foot = map.blocks[&[head[0] - dx, head[1], head[2] - dz]];
            assert_eq!(foot.prop("part"), Some("foot"));
        }
    }

    #[test]
    fn doors_open_on_a_free_doorstep_and_a_free_room() {
        for (plan, map) in several() {
            rooms_are_free(&plan, &map);
        }
    }

    fn rooms_are_free(plan: &Plan, map: &Map) {
        for b in plan.buildings.iter().filter(|b| b.has_roof()) {
            // The halles are open on every side.
            let door = map.blocks.get(&b.door()).copied().unwrap_or(AIR);
            if b.kind == Kind::Halles {
                assert_eq!(door, AIR, "{b:?}");
            } else {
                assert!(door.name.ends_with("_door"), "{b:?}");
                assert_eq!(door.prop("half"), Some("lower"));
            }
            for pos in [b.inside(), b.doorstep()] {
                let at = map.blocks.get(&pos).copied().unwrap_or(AIR);
                assert_eq!(at, AIR, "{b:?} {pos:?}");
            }
            // Where people stand inside is free, floor under it.
            for spot in b.work_spots().into_iter().chain(b.guest_spots()) {
                let at = map.blocks.get(&spot).copied().unwrap_or(AIR);
                assert!(
                    at == AIR || at.name.ends_with("carpet"),
                    "{b:?} {spot:?}: {at:?}"
                );
                let floor = map.blocks[&[spot[0], spot[1] - 1, spot[2]]];
                assert_ne!(floor, AIR);
            }
            let lamp = map.blocks[&b.lamp()];
            assert_eq!(lamp.prop("lit"), Some("false"));
        }
    }

    #[test]
    fn every_house_has_a_chest_of_its_own() {
        for (plan, map) in several() {
            let houses: Vec<_> = plan.buildings.iter().filter(|b| b.kind.is_home()).collect();
            assert!(!houses.is_empty());
            let mut seeds = Vec::new();
            for b in houses {
                let (w, d) = b.kind.size();
                let at = b.at3(w / 2, 1, d - 2);
                let chest = map.blocks[&at];
                assert_eq!(chest.name, "minecraft:chest", "{b:?}");
                assert_eq!(chest.prop("facing"), Some(b.facing.name()));
                let (table, seed) = map.loot[&at];
                assert_eq!(table, loot::HOUSE);
                seeds.push(seed);
            }
            // Each house rolls its own.
            let all = seeds.len();
            seeds.sort();
            seeds.dedup();
            assert_eq!(seeds.len(), all);
            // Only the houses have one.
            assert_eq!(map.loot.len(), all);
        }
    }

    #[test]
    fn the_square_has_its_fountain_and_benches() {
        for (plan, map) in several() {
            square_is_whole(&plan, &map);
        }
        let (plan, map) = built(2);
        // The streets are paths.
        let street = plan.streets[0];
        let (a, _) = street.ends();
        let path = map.blocks[&[a[0], 64, a[1]]];
        assert_eq!(path.name, "minecraft:dirt_path");
    }

    fn square_is_whole(plan: &Plan, map: &Map) {
        let [cx, y, cz] = plan.center;
        assert_eq!(map.blocks[&[cx + 1, y, cz]].name, "minecraft:water");
        for (bench, _) in benches(plan) {
            assert!(map.blocks[&bench].name.ends_with("_stairs"));
        }
        for spot in chat_spots(plan) {
            assert_eq!(map.blocks.get(&spot).copied().unwrap_or(AIR), AIR);
        }
    }

    /// Whether someone can stand at `pos`: nothing at their feet but a
    /// carpet, nothing at their head.
    fn free(map: &Map, pos: [i32; 3]) -> bool {
        let clear = |b: Block| {
            b.name == AIR.name || b.name.ends_with("carpet") || b.name.ends_with("_door")
        };
        let at = |up: i32| map.blocks.get(&[pos[0], pos[1] + up, pos[2]]).copied();
        clear(at(0).unwrap_or(AIR)) && clear(at(1).unwrap_or(AIR))
    }

    /// From the doorstep, on foot: every place where people work, visit or
    /// get up from their bed.
    #[test]
    fn every_place_in_a_building_can_be_walked_to() {
        let french = |(plan, _): &(Plan, Map)| plan.style == Style::French;
        for (plan, map) in several().into_iter().filter(french) {
            for b in plan.buildings.iter().filter(|b| b.has_roof()) {
                let mut seen = vec![b.door()];
                let mut next = 0;
                while next < seen.len() {
                    let [x, y, z] = seen[next];
                    next += 1;
                    for f in Facing::ALL {
                        let [dx, dz] = f.step();
                        let to = [x + dx, y, z + dz];
                        if b.covers(to[0], to[2]) && free(&map, to) && !seen.contains(&to) {
                            seen.push(to);
                        }
                    }
                }
                let beside = b.beds().into_iter().map(|(head, facing)| {
                    let [dx, dz] = facing.step();
                    [head[0] - 2 * dx, head[1], head[2] - 2 * dz]
                });
                let places = b.work_spots().into_iter().chain(b.guest_spots());
                for place in places.chain(beside) {
                    assert!(seen.contains(&place), "{b:?}: {place:?}");
                }
            }
        }
    }

    #[test]
    fn a_french_village_stays_under_its_tops() {
        for (size, seed, tall) in [(3, 8, Kind::Church), (5, 8, Kind::Cathedral)] {
            let (plan, map) = built_as(Style::French, size, seed);
            let mut lots = HashMap::new();
            for b in &plan.buildings {
                let (w, d) = b.extent();
                for x in b.x..b.x + w {
                    for z in b.z..b.z + d {
                        lots.insert([x, z], b);
                    }
                }
            }
            for ([x, y, z], block) in &map.blocks {
                if let Some(b) = lots.get(&[*x, *z]) {
                    let high = b.y + top(plan.style, b);
                    assert!(*y <= high, "{b:?}: {block:?} at {y}");
                }
            }
            let tall = plan.buildings[plan.first(tall).unwrap()];
            let roosters = map
                .blocks
                .iter()
                .filter(|(p, b)| b.name == "villages:rooster" && tall.covers(p[0], p[2]));
            assert!(roosters.count() >= 1);
        }
    }

    #[test]
    fn a_town_has_its_cours_and_a_grande_ville_its_walls() {
        let (plan, map) = built_as(Style::French, 5, 3);
        let n = plan.streets.iter().position(Street::is_cours).unwrap();
        let cours = plan.streets[n];
        let trunks = map
            .blocks
            .iter()
            .filter(|(p, b)| b.name == "minecraft:mushroom_stem" && cours.covers(p[0], p[2]));
        // Rows of plane trees on both sides, five blocks up each.
        assert!(trunks.count() >= 5 * 6);
        let [cx, y, cz] = plan.center;
        // Through a gate, under its lantern; the wall beside it.
        for [dx, dz] in [[0, 1], [0, -1], [1, 0], [-1, 0]] {
            let far = crate::plan::RAMPART;
            let gate = [cx + dx * far, y + 1, cz + dz * far];
            assert_eq!(map.blocks.get(&gate).copied().unwrap_or(AIR), AIR);
            let lantern = map.blocks[&[gate[0], y + 4, gate[2]]];
            assert_eq!(lantern.name, "minecraft:lantern");
            let wall = [gate[0] + dz * 10, y + 3, gate[2] + dx * 10];
            assert!(map.blocks[&wall].name.ends_with("stone_bricks"), "{wall:?}");
        }
    }
}
