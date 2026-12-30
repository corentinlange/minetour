//! The French towns' own: the cathedral and the covered halles on the
//! square, the cours lined with plane trees, a grande ville's ramparts and
//! their gates. The rest of a town is the French village's (`french`).
use crate::build::{Canvas, Cell, joined, street_column};
use crate::french::{self, GLASS, SLATES, Site, TILES, church_wall, slope, spire};
use crate::palette::{AIR, Block, palette};
use crate::plan::{COURS_END, Facing, Plan, RAMPART, RAMPART_THICK, Street};
use crate::rng;

/// The highest blocks of the cathedral (its spires' roosters) and of the
/// halles (their ridge), over their floor.
pub const CATHEDRAL_TOP: i32 = 35;
pub const HALLES_TOP: i32 = 13;

/// The blocks named here, for the world generator to know them at start.
pub const NAMES: &[&str] = &[
    "minecraft:barrel",
    "minecraft:chiseled_stone_bricks",
    "minecraft:coarse_dirt",
    "minecraft:cracked_stone_bricks",
    "minecraft:hay_block",
    "minecraft:mossy_stone_bricks",
    "minecraft:stone_brick_stairs",
];

/// The cathedral: the top of the nave's walls, of the towers, of the
/// choir's walls; the nave's pillars, from the street.
const NAVE_WALL: i32 = 11;
const BELFRY: i32 = 20;
const CHOIR_WALL: i32 = 8;
const PILLARS: [i32; 4] = [7, 10, 13, 16];
/// The halles' posts, under their beams.
const POSTS: i32 = 5;
/// How far the cours' fountain is from the middle of the square.
const FOUNTAIN: i32 = 35;
/// The ramparts' walls and towers, over the ground.
const WALL: i32 = 7;
const TOWER: i32 = 10;

/// The cathedral: two towers on the street with a spire each, the door
/// between them under a rose window, the nave and its pillars, the choir.
pub fn cathedral(s: &mut Site) {
    let (w, d) = (s.w, s.d);
    for lx in 0..w {
        for lz in 0..d {
            let inside = lz < 20 || (3..=11).contains(&lx);
            let floor = if inside {
                "minecraft:polished_andesite"
            } else {
                "minecraft:grass_block"
            };
            s.set(lx, 0, lz, floor);
        }
    }
    for (lx, lz) in [(0, 21), (1, 23), (13, 21), (14, 23)] {
        let bush = Block::new("minecraft:rose_bush");
        s.put(lx, 1, lz, bush.with("half", "lower"));
        s.put(lx, 2, lz, bush.with("half", "upper"));
    }
    for x0 in [0, 10] {
        cathedral_tower(s, x0);
        spire(s, [x0 + 2, 2], BELFRY + 1);
    }
    s.front(2, 12, -1, "villages:clock");
    facade(s);
    cathedral_nave(s);
    cathedral_choir(s);
    s.door("minecraft:dark_oak_door");
}

/// A tower, `x0` its left side: full up to the belfry, the bell in it.
fn cathedral_tower(s: &mut Site, x0: i32) {
    for up in 1..=BELFRY {
        for lx in x0..x0 + 5 {
            for lz in 0..5 {
                let (ox, oz) = (lx - x0, lz);
                let edge = ox == 0 || ox == 4 || oz == 0 || oz == 4;
                let corner = (ox == 0 || ox == 4) && (oz == 0 || oz == 4);
                let band = up == 1 || up == 8 || up == 15 || up == BELFRY;
                let opening = (16..=18).contains(&up) && edge && !corner && ox != 2 && oz != 2;
                if opening || (!edge && (16..BELFRY).contains(&up)) {
                    s.put(lx, up, lz, AIR);
                } else if !edge && up == 15 {
                    s.set(lx, up, lz, "minecraft:dark_oak_planks");
                } else if corner || band || !edge {
                    s.set(lx, up, lz, "minecraft:stone_bricks");
                } else {
                    s.set(lx, up, lz, church_wall(up));
                }
            }
        }
    }
    let bell = Block::new("minecraft:bell").with("attachment", "ceiling");
    s.put(
        x0 + 2,
        BELFRY - 1,
        2,
        bell.with("facing", s.b.facing.name()),
    );
    s.set(x0 + 1, 16, 1, "minecraft:lantern");
}

/// The front between the towers: the door in a frame of stone, the rose
/// window over it, up to the roof.
fn facade(s: &mut Site) {
    let w = s.w;
    for lx in 5..=9 {
        let roof = NAVE_WALL + (lx + 1).min(w - lx);
        for up in 1..roof {
            let frame = (lx == 6 || lx == 8) && up <= 3;
            let block = if lx == 7 && up == 3 {
                "minecraft:chiseled_stone_bricks"
            } else if frame {
                "minecraft:stone_bricks"
            } else {
                church_wall(up)
            };
            s.set(lx, up, 0, block);
        }
        s.stairs(lx, 4, -1, "minecraft:stone_brick_stairs", s.b.back());
    }
    for dx in -2i32..=2 {
        for dy in -2i32..=2 {
            if dx * dx + dy * dy <= 5 {
                let colour = GLASS[((dx.abs() + dy.abs()) % 3) as usize];
                s.pane(7 + dx, 13 + dy, 0, colour, true);
            }
        }
    }
    for lx in [5, 9] {
        s.set(lx, 1, 1, "minecraft:lantern");
    }
}

fn cathedral_nave(s: &mut Site) {
    let (w, d) = (s.w, s.d);
    let (right, left) = (s.b.right(), s.b.right().opposite());
    for lz in 5..=19 {
        for lx in 0..w {
            if lx == 0 || lx == w - 1 || lz == 19 {
                for up in 1..=NAVE_WALL {
                    s.set(lx, up, lz, church_wall(up));
                }
            }
        }
    }
    // The roof, from the front to past the back, but over the towers.
    for lx in -1..=w {
        let up = NAVE_WALL + (lx + 1).min(w - lx);
        for lz in 0..=20 {
            if !(5..=9).contains(&lx) && lz < 5 {
                continue;
            }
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
                s.set(lx, gable, 19, church_wall(gable));
            }
        }
    }
    // Tall windows between the pillars, buttresses outside them.
    for (side, out, inward) in [(0, -1, right), (w - 1, w, left)] {
        for bay in [8, 11, 14, 17] {
            for up in 4..=8 {
                for lz in [bay, bay + 1] {
                    s.pane(side, up, lz, GLASS[((up + lz) % 3) as usize], false);
                }
            }
        }
        for lz in PILLARS.into_iter().chain([19]) {
            for up in 1..=7 {
                s.set(out, up, lz, "minecraft:stone_bricks");
            }
            s.stairs(out, 8, lz, "minecraft:stone_brick_stairs", inward);
        }
    }
    for lz in PILLARS {
        for lx in [4, 10] {
            for up in 1..NAVE_WALL {
                s.set(lx, up, lz, "minecraft:stone_brick_wall");
            }
            s.set(lx, NAVE_WALL, lz, "minecraft:chiseled_stone_bricks");
        }
        for lx in 1..w - 1 {
            s.beam(lx, NAVE_WALL + 1, lz, "minecraft:dark_oak_log", true);
        }
    }
    let chain = Block::new("minecraft:iron_chain").with("axis", "y");
    for lz in [7, 13, 16] {
        s.put(7, NAVE_WALL, lz, chain);
    }
    for lz in [7, 16] {
        s.hanging_lantern(7, NAVE_WALL - 1, lz);
    }
    // The pews on each side of the aisle, looking to the altar; light
    // along the walls.
    for lz in [6, 8, 9, 11, 12, 14, 15, 17] {
        for lx in [5, 6, 8, 9] {
            s.stairs(lx, 1, lz, "minecraft:spruce_stairs", s.b.facing);
        }
    }
    for lz in 3..d - 6 {
        s.set(7, 1, lz, "minecraft:red_carpet");
    }
    for lz in [6, 12, 18] {
        for lx in [1, w - 2] {
            s.set(lx, 1, lz, "minecraft:lantern");
        }
    }
}

fn cathedral_choir(s: &mut Site) {
    let d = s.d;
    let (right, left) = (s.b.right(), s.b.right().opposite());
    for lz in 20..d {
        for lx in 3..=11 {
            if lx == 3 || lx == 11 || lz == d - 1 {
                for up in 1..=CHOIR_WALL {
                    s.set(lx, up, lz, church_wall(up));
                }
            }
        }
    }
    for lx in 2..=12 {
        let up = CHOIR_WALL + 1 + (lx - 3).min(11 - lx);
        for lz in 20..=d {
            slope(s, &SLATES, [lx, up, lz], lx.cmp(&7), [right, left]);
        }
        if (3..=11).contains(&lx) {
            for gable in CHOIR_WALL + 1..up {
                s.set(lx, gable, d - 1, church_wall(gable));
            }
        }
    }
    // The arch into it from the nave, its windows.
    for lx in 5..=9 {
        let high = if lx == 5 || lx == 9 { 6 } else { 7 };
        for up in 1..=high {
            s.put(lx, up, 19, AIR);
        }
    }
    for up in 3..=7 {
        for lx in [5, 7, 9] {
            s.pane(lx, up, d - 1, GLASS[((up + lx) % 3) as usize], true);
        }
        if up <= 6 {
            for lx in [3, 11] {
                s.pane(lx, up, 22, GLASS[(up % 3) as usize], false);
            }
        }
    }
    // The altar, its candles, the cross behind.
    for lx in 6..=8 {
        s.set(lx, 1, 21, "minecraft:smooth_quartz");
    }
    s.set(7, 2, 21, "minecraft:white_carpet");
    for lx in [6, 8] {
        let candles = Block::new("minecraft:candle").with("candles", "3");
        s.put(lx, 2, 21, candles.with("lit", "true"));
    }
    for up in 2..=6 {
        s.set(7, up, 23, "minecraft:dark_oak_fence");
    }
    s.put(7, 5, 23, joined("minecraft:dark_oak_fence", [right, left]));
    s.put(6, 5, 23, joined("minecraft:dark_oak_fence", [right, right]));
    s.put(8, 5, 23, joined("minecraft:dark_oak_fence", [left, left]));
    s.front(4, 1, 21, "minecraft:lectern");
    s.set(10, 1, 21, "minecraft:lantern");
}

/// The covered market: a tiled roof on stone and oak posts, open on every
/// side, two rows of stalls with an aisle between.
pub fn halles(s: &mut Site) {
    let (w, d) = (s.w, s.d);
    for lx in 0..w {
        for lz in 0..d {
            let edge = lx == 0 || lz == 0 || lx == w - 1 || lz == d - 1;
            let floor = if edge {
                "minecraft:stone_bricks"
            } else {
                "minecraft:polished_andesite"
            };
            s.set(lx, 0, lz, floor);
        }
    }
    let post = Block::new("minecraft:dark_oak_log").with("axis", "y");
    for (lx, lz) in [(0, 0), (w - 1, 0), (0, d - 1), (w - 1, d - 1)] {
        for up in 1..=POSTS {
            s.set(lx, up, lz, "minecraft:stone_bricks");
        }
    }
    for (lx, lz) in [(3, 0), (w - 4, 0), (3, d - 1), (w - 4, d - 1)] {
        for up in 1..=POSTS {
            s.put(lx, up, lz, post);
        }
    }
    for lx in [0, w - 1] {
        for up in 1..=POSTS {
            s.put(lx, up, d / 2, post);
        }
    }
    let beams = POSTS + 1;
    for lx in 0..w {
        for lz in [0, d / 2, d - 1] {
            s.beam(lx, beams, lz, "minecraft:dark_oak_log", true);
        }
    }
    for lz in 1..d - 1 {
        for lx in [0, w - 1] {
            s.beam(lx, beams, lz, "minecraft:dark_oak_log", false);
        }
    }
    let (front, back) = (s.b.facing, s.b.back());
    for lz in -1..=d {
        let up = beams + (lz + 1).min(d - lz);
        for lx in -1..=w {
            slope(
                s,
                &TILES,
                [lx, up, lz],
                (2 * lz).cmp(&(d - 1)),
                [back, front],
            );
        }
        if (0..d).contains(&lz) {
            for gable in beams + 1..up {
                s.set(0, gable, lz, "minecraft:dark_oak_planks");
                s.set(w - 1, gable, lz, "minecraft:dark_oak_planks");
            }
        }
    }
    for lx in [3, w - 4] {
        s.hanging_lantern(lx, POSTS, d / 2);
    }
    // The stalls, turned to the aisle, a lantern at each end.
    for (lz, way) in [(3, back), (7, front)] {
        for (lx, block) in [
            (1, "minecraft:barrel"),
            (2, "villages:fruit_crate"),
            (3, "villages:fruit_crate"),
            (4, "minecraft:hay_block"),
            (w - 5, "minecraft:hay_block"),
            (w - 4, "villages:shelf_food"),
            (w - 3, "villages:fruit_crate"),
            (w - 2, "minecraft:barrel"),
        ] {
            match block {
                "minecraft:barrel" => s.put(lx, 1, lz, Block::new(block).with("facing", "up")),
                "minecraft:hay_block" => s.put(lx, 1, lz, Block::new(block).with("axis", "y")),
                _ => s.facing(lx, 1, lz, block, way),
            }
        }
        for lx in [1, w - 2] {
            s.set(lx, 2, lz, "minecraft:lantern");
        }
    }
}

/// A town's cours: a road between two rows of plane trees, wide walks
/// with benches and lamps beyond them, and a fountain halfway. `gaps`
/// are where streets cross it (`Plan::crossings`).
pub fn cours(c: &mut dyn Canvas, plan: &Plan, street: &Street, gaps: &[[i32; 2]]) {
    let p = palette(plan.style);
    let [cx, y, cz] = plan.center;
    let along_x = street.along_x();
    let (a, b) = if along_x { (0, 1) } else { (1, 0) };
    let middle = (street.min[b] + street.max[b]) / 2;
    let half = street.half();
    let from_middle = if along_x { cx } else { cz };
    let column = |t: i32, off: i32| {
        if along_x {
            [t, middle + off]
        } else {
            [middle + off, t]
        }
    };
    for t in street.min[a]..=street.max[a] {
        for off in -half..=half {
            let [x, z] = column(t, off);
            if (x - cx).abs() <= plan.square && (z - cz).abs() <= plan.square {
                continue;
            }
            if off.abs() <= 1 {
                street_column(c, &p, x, z, y);
                continue;
            }
            let Some((top, water)) = c.surface(x, z, y) else {
                continue;
            };
            let block = if water {
                p.planks
            } else if off.abs() == 2 {
                "minecraft:polished_andesite"
            } else if off.abs() == 3 {
                "minecraft:coarse_dirt"
            } else {
                "minecraft:smooth_sandstone"
            };
            c.set([x, top, z], Block::new(block));
            for up in 1..=2 {
                if c.read([x, top + up, z]) == Cell::Plant {
                    c.set([x, top + up, z], AIR);
                }
            }
        }
    }
    let side_way = |off: i32| match (along_x, off > 0) {
        (true, true) => Facing::South,
        (true, false) => Facing::North,
        (false, true) => Facing::East,
        (false, false) => Facing::West,
    };
    for t in street.min[a]..=street.max[a] {
        let out = (t - from_middle).abs();
        if out == FOUNTAIN {
            let [x, z] = column(t, 0);
            if let Some((top, false)) = c.surface(x, z, y) {
                french::fountain(c, [x, top, z]);
            }
        }
        let k = out - plan.square - 3;
        let crossed = gaps.iter().any(|g| t >= g[0] - 2 && t <= g[1] + 2);
        if k < 0 || crossed || (out - FOUNTAIN).abs() <= 3 || out > COURS_END - 2 {
            continue;
        }
        for off in [-3, 3] {
            let [x, z] = column(t, off);
            let Some((top, false)) = c.surface(x, z, y) else {
                continue;
            };
            if k % 6 == 0 {
                french::plane_tree(c, [x, top, z]);
            } else if k % 12 == 3 {
                c.set([x, top + 1, z], Block::new("minecraft:stone_brick_wall"));
                c.set([x, top + 2, z], Block::new("minecraft:dark_oak_fence"));
                c.set([x, top + 3, z], Block::new("minecraft:dark_oak_fence"));
                c.set([x, top + 4, z], Block::new("minecraft:lantern"));
            } else if k % 12 == 9 {
                let [x, z] = column(t, off + off.signum());
                if let Some((top, false)) = c.surface(x, z, y) {
                    let seat = Block::new(p.bench).with("facing", side_way(off).name());
                    c.set([x, top + 1, z], seat.with("half", "bottom"));
                }
            }
        }
    }
}

/// What the ramparts have at a column, from the middle of the town.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Wall,
    Gate,
    Tower,
}

/// The wall all round, `RAMPART` from the middle every way and
/// `RAMPART_THICK` thick; towers at the corners and on each side of the
/// gates, where the four streets from the square go out.
fn part(dx: i32, dz: i32) -> Option<Part> {
    let far = dx.abs().max(dz.abs());
    let near = dx.abs().min(dz.abs());
    let wall = RAMPART..RAMPART + RAMPART_THICK;
    if (RAMPART..=RAMPART + 3).contains(&far) && ((2..=6).contains(&near) || near >= RAMPART - 1) {
        Some(Part::Tower)
    } else if wall.contains(&far) && near <= 1 {
        Some(Part::Gate)
    } else if wall.contains(&far) {
        Some(Part::Wall)
    } else {
        None
    }
}

/// The side of the ramparts a column belongs to: each is built by one side
/// only, the corners by the east and west ones.
fn side_of(dx: i32, dz: i32) -> Facing {
    if dx.abs() >= dz.abs() {
        if dx > 0 { Facing::East } else { Facing::West }
    } else if dz > 0 {
        Facing::South
    } else {
        Facing::North
    }
}

/// One side of a grande ville's ramparts, on the ground as it is; none
/// over water.
pub fn rampart(c: &mut dyn Canvas, center: [i32; 3], side: Facing) {
    let [cx, y, cz] = center;
    let [sx, sz] = side.step();
    let far = RAMPART + RAMPART_THICK + 2;
    for along in -far..=far {
        for out in RAMPART - 1..=far {
            let (dx, dz) = if sx != 0 {
                (sx * out, along)
            } else {
                (along, sz * out)
            };
            if side_of(dx, dz) != side {
                continue;
            }
            let Some(part) = part(dx, dz) else {
                continue;
            };
            let (x, z) = (cx + dx, cz + dz);
            let Some((top, false)) = c.surface(x, z, y) else {
                continue;
            };
            let stone = |up: i32| match rng::hash(&[x as u64, z as u64, up as u64]) % 10 {
                0 => "minecraft:mossy_stone_bricks",
                1 => "minecraft:cracked_stone_bricks",
                _ => "minecraft:stone_bricks",
            };
            let high = if part == Part::Tower { TOWER } else { WALL };
            for up in 1..=high {
                let open = part == Part::Gate && up <= 4;
                let block = if open { AIR } else { Block::new(stone(up)) };
                c.set([x, top + up, z], block);
            }
            let edge = Facing::ALL.iter().any(|f| {
                let [fx, fz] = f.step();
                self::part(dx + fx, dz + fz) != Some(part)
            });
            let merlon = match part {
                Part::Tower => edge,
                _ => dx.abs().max(dz.abs()) == RAMPART + RAMPART_THICK - 1,
            };
            if merlon && (dx + dz) % 2 == 0 {
                c.set([x, top + high + 1, z], Block::new(stone(high + 1)));
            }
            if part == Part::Gate {
                let near = if sx != 0 { dz } else { dx };
                if near == 0 {
                    if dx.abs().max(dz.abs()) == RAMPART {
                        let lantern = Block::new("minecraft:lantern").with("hanging", "true");
                        c.set([x, top + 4, z], lantern);
                    }
                } else {
                    let way = if sx != 0 {
                        if near > 0 {
                            Facing::South
                        } else {
                            Facing::North
                        }
                    } else if near > 0 {
                        Facing::East
                    } else {
                        Facing::West
                    };
                    let spring = Block::new("minecraft:stone_brick_stairs")
                        .with("facing", way.name())
                        .with("half", "top");
                    c.set([x, top + 4, z], spring);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ramparts_close_the_town_but_at_its_four_gates() {
        // Every way out from the middle meets the wall, a tower or a gate.
        for along in -(RAMPART - 1)..RAMPART {
            for side in Facing::ALL {
                let [sx, sz] = side.step();
                let crossed: Vec<Part> = (0..RAMPART + 8)
                    .filter_map(|out| {
                        let (dx, dz) = if sx != 0 {
                            (sx * out, along)
                        } else {
                            (along, sz * out)
                        };
                        part(dx, dz)
                    })
                    .collect();
                assert!(!crossed.is_empty(), "{side:?} {along}");
                let gate = crossed.contains(&Part::Gate);
                assert_eq!(gate, along.abs() <= 1, "{side:?} {along}");
            }
        }
        // Each column is built once, by the side it belongs to.
        assert_eq!(side_of(RAMPART, RAMPART), Facing::East);
        assert_eq!(side_of(-RAMPART, -RAMPART), Facing::West);
        assert_eq!(side_of(3, -RAMPART), Facing::North);
        assert_eq!(part(RAMPART + 1, RAMPART + 1), Some(Part::Tower));
        assert_eq!(part(0, RAMPART), Some(Part::Gate));
        assert_eq!(part(0, RAMPART + 2), None);
        assert_eq!(part(RAMPART - 1, 50), None);
    }
}
