//! A tent standing in the world: four blocks, the first of which keeps the
//! bag it folds back into. Whatever happens to them, the bag comes out once.
use crate::site::{CELLS, Facing, Part, Side, Site};

/// The blocks, as putting up and folding a tent need them.
pub trait Blocks {
    type Bag;
    /// The tent block at `pos`: which way it faces and which of the four it is.
    fn cell(&self, pos: [i32; 3]) -> Option<(Facing, Part, Side)>;
    /// Whether someone sleeps in the bed whose head is at `head`.
    fn occupied(&self, head: [i32; 3]) -> bool;
    fn bag(&self, first: [i32; 3]) -> Option<Self::Bag>;
    fn put(&mut self, site: Site, part: Part, side: Side) -> bool;
    fn keep(&mut self, first: [i32; 3], bag: &Self::Bag) -> bool;
    /// Takes the tent block at `pos` away; it must drop nothing.
    fn clear(&mut self, pos: [i32; 3]);
}

pub fn at(blocks: &impl Blocks, pos: [i32; 3]) -> Option<Site> {
    let (facing, part, side) = blocks.cell(pos)?;
    Some(Site::around(pos, facing, part, side))
}

fn clear_all(blocks: &mut impl Blocks, site: Site) {
    for (part, side) in CELLS {
        let pos = site.cell(part, side);
        if blocks.cell(pos) == Some((site.facing, part, side)) {
            blocks.clear(pos);
        }
    }
}

/// Puts `bag`'s tent up on `site`. False, with nothing left there and the
/// bag still the caller's, when the world refused a block.
pub fn put_up<B: Blocks>(blocks: &mut B, site: Site, bag: &B::Bag) -> bool {
    let up = CELLS
        .into_iter()
        .all(|(part, side)| blocks.put(site, part, side))
        && blocks.keep(site.origin, bag);
    if !up {
        clear_all(blocks, site);
    }
    up
}

pub enum Folded<Bag> {
    Bag(Bag),
    /// Someone sleeps in it.
    Occupied,
    /// No whole tent there: someone else was quicker.
    Gone,
}

/// Folds the tent that has a block at `pos`.
pub fn fold<B: Blocks>(blocks: &mut B, pos: [i32; 3]) -> Folded<B::Bag> {
    let Some(site) = at(blocks, pos) else {
        return Folded::Gone;
    };
    let heads = [Side::Left, Side::Right].map(|side| site.cell(Part::Head, side));
    if heads.into_iter().any(|head| blocks.occupied(head)) {
        return Folded::Occupied;
    }
    let Some(bag) = blocks.bag(site.origin) else {
        return Folded::Gone;
    };
    clear_all(blocks, site);
    Folded::Bag(bag)
}

/// Where the block beside this one, in the same tent, is from it. The game
/// itself sees to the two ends of each bed; this ties the two beds together.
pub fn neighbour(facing: Facing, side: Side) -> [i32; 3] {
    match side {
        Side::Left => facing.right(),
        Side::Right => facing.right().map(|c| -c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    type Cell = (Facing, Part, Side);

    /// A world that takes blocks away as the game does: a tent block whose
    /// other half or neighbour is gone goes too, and the first one gone lets
    /// its bag out.
    #[derive(Default)]
    struct World {
        cells: HashMap<[i32; 3], Cell>,
        bags: HashMap<[i32; 3], &'static str>,
        asleep: Vec<[i32; 3]>,
        dropped: Vec<&'static str>,
        /// Blocks it still accepts.
        room: usize,
    }

    impl Blocks for World {
        type Bag = &'static str;

        fn cell(&self, pos: [i32; 3]) -> Option<Cell> {
            self.cells.get(&pos).copied()
        }

        fn occupied(&self, head: [i32; 3]) -> bool {
            self.asleep.contains(&head)
        }

        fn bag(&self, first: [i32; 3]) -> Option<&'static str> {
            self.bags.get(&first).copied()
        }

        fn put(&mut self, site: Site, part: Part, side: Side) -> bool {
            if self.room == 0 {
                return false;
            }
            self.room -= 1;
            self.cells
                .insert(site.cell(part, side), (site.facing, part, side));
            true
        }

        fn keep(&mut self, first: [i32; 3], bag: &&'static str) -> bool {
            self.bags.insert(first, bag);
            true
        }

        fn clear(&mut self, pos: [i32; 3]) {
            self.cells.remove(&pos);
            self.bags.remove(&pos);
        }
    }

    impl World {
        fn new() -> World {
            World {
                room: 100,
                ..World::default()
            }
        }

        /// `/setblock`, or anything else that isn't a player folding it.
        fn destroy(&mut self, pos: [i32; 3]) {
            let mut gone = vec![pos];
            while let Some(pos) = gone.pop() {
                if self.cells.remove(&pos).is_none() {
                    continue;
                }
                self.dropped.extend(self.bags.remove(&pos));
                for (at, (facing, part, side)) in &self.cells {
                    let site = Site::around(*at, *facing, *part, *side);
                    let across = neighbour(*facing, *side);
                    let other = match part {
                        Part::Foot => site.cell(Part::Head, *side),
                        Part::Head => site.cell(Part::Foot, *side),
                    };
                    if pos == other || pos == [0, 1, 2].map(|i| at[i] + across[i]) {
                        gone.push(*at);
                    }
                }
            }
        }
    }

    fn site(facing: Facing) -> Site {
        Site {
            origin: [10, 64, -3],
            facing,
        }
    }

    #[test]
    fn folding_from_any_block_gives_the_bag_back_once() {
        for facing in Facing::ALL {
            for pos in site(facing).cells() {
                let mut world = World::new();
                assert!(put_up(&mut world, site(facing), &"red, Alex's"));
                assert!(matches!(fold(&mut world, pos), Folded::Bag("red, Alex's")));
                // A second player, on the same tick.
                assert!(matches!(fold(&mut world, pos), Folded::Gone));
                assert!(world.cells.is_empty() && world.dropped.is_empty());
            }
        }
    }

    #[test]
    fn destroyed_by_any_block_it_drops_the_bag_once() {
        for facing in Facing::ALL {
            for pos in site(facing).cells() {
                let mut world = World::new();
                assert!(put_up(&mut world, site(facing), &"bag"));
                world.destroy(pos);
                assert!(world.cells.is_empty());
                assert_eq!(world.dropped, ["bag"]);
                assert!(matches!(fold(&mut world, pos), Folded::Gone));
            }
        }
    }

    #[test]
    fn nobody_folds_it_over_a_sleeper() {
        let mut world = World::new();
        let site = site(Facing::East);
        assert!(put_up(&mut world, site, &"bag"));
        world.asleep = vec![site.cell(Part::Head, Side::Right)];
        for pos in site.cells() {
            assert!(matches!(fold(&mut world, pos), Folded::Occupied));
        }
        assert_eq!(world.cells.len(), 4);
        world.asleep.clear();
        assert!(matches!(fold(&mut world, site.origin), Folded::Bag("bag")));
    }

    #[test]
    fn a_tent_half_up_leaves_nothing() {
        for room in 0..4 {
            let mut world = World::new();
            world.room = room;
            assert!(!put_up(&mut world, site(Facing::West), &"bag"));
            assert!(world.cells.is_empty() && world.bags.is_empty());
            assert!(world.dropped.is_empty());
        }
    }

    #[test]
    fn two_tents_side_by_side_are_two() {
        let mut world = World::new();
        let one = site(Facing::South);
        let across = one.facing.right().map(|c| c * 2);
        let two = Site {
            origin: [0, 1, 2].map(|i| one.origin[i] + across[i]),
            ..one
        };
        assert!(put_up(&mut world, one, &"one") && put_up(&mut world, two, &"two"));
        world.destroy(one.cell(Part::Head, Side::Right));
        assert_eq!(world.dropped, ["one"]);
        assert!(matches!(fold(&mut world, two.origin), Folded::Bag("two")));
    }
}
