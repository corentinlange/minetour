//! What a village is built of, by style: vanilla blocks only.
use crate::plan::Style;

/// A block and its properties, as the game names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Block {
    pub name: &'static str,
    props: [(&'static str, &'static str); 4],
    count: u8,
}

impl Block {
    pub const fn new(name: &'static str) -> Self {
        Block {
            name,
            props: [("", ""); 4],
            count: 0,
        }
    }

    pub const fn with(mut self, key: &'static str, value: &'static str) -> Self {
        if (self.count as usize) < self.props.len() {
            self.props[self.count as usize] = (key, value);
            self.count += 1;
        }
        self
    }

    pub fn props(&self) -> &[(&'static str, &'static str)] {
        &self.props[..usize::from(self.count)]
    }

    #[cfg(test)]
    pub fn prop(&self, key: &str) -> Option<&'static str> {
        self.props()
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
    }
}

pub const AIR: Block = Block::new("minecraft:air");

pub struct Palette {
    pub floor: &'static str,
    pub wall: &'static str,
    pub corner: &'static str,
    pub foundation: &'static str,
    pub roof_stairs: &'static str,
    pub roof_slab: &'static str,
    pub planks: &'static str,
    pub door: &'static str,
    pub fence: &'static str,
    /// The streets' block, and one of four that differs.
    pub path: [&'static str; 2],
    pub paving: [&'static str; 3],
    pub bench: &'static str,
    pub bed: [&'static str; 4],
    pub snow: bool,
}

pub fn palette(style: Style) -> Palette {
    match style {
        Style::Plains => Palette {
            floor: "minecraft:oak_planks",
            wall: "minecraft:white_terracotta",
            corner: "minecraft:oak_log",
            foundation: "minecraft:cobblestone",
            roof_stairs: "minecraft:dark_oak_stairs",
            roof_slab: "minecraft:dark_oak_slab",
            planks: "minecraft:oak_planks",
            door: "minecraft:oak_door",
            fence: "minecraft:oak_fence",
            path: ["minecraft:dirt_path", "minecraft:dirt_path"],
            paving: [
                "minecraft:stone_bricks",
                "minecraft:cobblestone",
                "minecraft:polished_andesite",
            ],
            bench: "minecraft:oak_stairs",
            bed: [
                "minecraft:red_bed",
                "minecraft:blue_bed",
                "minecraft:yellow_bed",
                "minecraft:green_bed",
            ],
            snow: false,
        },
        Style::Desert => Palette {
            floor: "minecraft:smooth_sandstone",
            wall: "minecraft:cut_sandstone",
            corner: "minecraft:chiseled_sandstone",
            foundation: "minecraft:sandstone",
            roof_stairs: "minecraft:smooth_sandstone_stairs",
            roof_slab: "minecraft:smooth_sandstone_slab",
            planks: "minecraft:jungle_planks",
            door: "minecraft:jungle_door",
            fence: "minecraft:jungle_fence",
            path: ["minecraft:smooth_sandstone", "minecraft:smooth_sandstone"],
            paving: [
                "minecraft:cut_sandstone",
                "minecraft:smooth_sandstone",
                "minecraft:orange_terracotta",
            ],
            bench: "minecraft:jungle_stairs",
            bed: [
                "minecraft:orange_bed",
                "minecraft:cyan_bed",
                "minecraft:yellow_bed",
                "minecraft:white_bed",
            ],
            snow: false,
        },
        Style::Savanna => Palette {
            floor: "minecraft:acacia_planks",
            wall: "minecraft:orange_terracotta",
            corner: "minecraft:acacia_log",
            foundation: "minecraft:cobblestone",
            roof_stairs: "minecraft:acacia_stairs",
            roof_slab: "minecraft:acacia_slab",
            planks: "minecraft:acacia_planks",
            door: "minecraft:acacia_door",
            fence: "minecraft:acacia_fence",
            path: ["minecraft:dirt_path", "minecraft:dirt_path"],
            paving: [
                "minecraft:terracotta",
                "minecraft:cobblestone",
                "minecraft:yellow_terracotta",
            ],
            bench: "minecraft:acacia_stairs",
            bed: [
                "minecraft:lime_bed",
                "minecraft:orange_bed",
                "minecraft:red_bed",
                "minecraft:brown_bed",
            ],
            snow: false,
        },
        Style::Taiga => Palette {
            floor: "minecraft:spruce_planks",
            wall: "minecraft:spruce_planks",
            corner: "minecraft:stripped_spruce_log",
            foundation: "minecraft:mossy_cobblestone",
            roof_stairs: "minecraft:spruce_stairs",
            roof_slab: "minecraft:spruce_slab",
            planks: "minecraft:spruce_planks",
            door: "minecraft:spruce_door",
            fence: "minecraft:spruce_fence",
            path: ["minecraft:coarse_dirt", "minecraft:coarse_dirt"],
            paving: [
                "minecraft:mossy_cobblestone",
                "minecraft:cobblestone",
                "minecraft:stone_bricks",
            ],
            bench: "minecraft:spruce_stairs",
            bed: [
                "minecraft:brown_bed",
                "minecraft:green_bed",
                "minecraft:red_bed",
                "minecraft:gray_bed",
            ],
            snow: false,
        },
        Style::Snowy => Palette {
            floor: "minecraft:spruce_planks",
            wall: "minecraft:white_concrete",
            corner: "minecraft:spruce_log",
            foundation: "minecraft:stone_bricks",
            roof_stairs: "minecraft:spruce_stairs",
            roof_slab: "minecraft:spruce_slab",
            planks: "minecraft:spruce_planks",
            door: "minecraft:spruce_door",
            fence: "minecraft:spruce_fence",
            path: ["minecraft:packed_ice", "minecraft:packed_ice"],
            paving: [
                "minecraft:stone_bricks",
                "minecraft:polished_diorite",
                "minecraft:cobblestone",
            ],
            bench: "minecraft:spruce_stairs",
            bed: [
                "minecraft:light_blue_bed",
                "minecraft:red_bed",
                "minecraft:white_bed",
                "minecraft:blue_bed",
            ],
            snow: true,
        },
        Style::French => Palette {
            floor: "minecraft:oak_planks",
            wall: "minecraft:smooth_sandstone",
            corner: "minecraft:stripped_oak_log",
            foundation: "minecraft:stone_bricks",
            roof_stairs: "minecraft:brick_stairs",
            roof_slab: "minecraft:brick_slab",
            planks: "minecraft:oak_planks",
            door: "minecraft:spruce_door",
            fence: "minecraft:spruce_fence",
            path: ["minecraft:cobblestone", "minecraft:andesite"],
            paving: [
                "minecraft:stone_bricks",
                "minecraft:polished_andesite",
                "minecraft:cobblestone",
            ],
            bench: "minecraft:spruce_stairs",
            bed: [
                "minecraft:blue_bed",
                "minecraft:white_bed",
                "minecraft:red_bed",
                "minecraft:light_gray_bed",
            ],
            snow: false,
        },
    }
}

/// Every block a village may be built with, so the world generator knows
/// them all at start.
pub fn all_names() -> Vec<&'static str> {
    let mut names = vec![
        AIR.name,
        "minecraft:glass_pane",
        "minecraft:waxed_copper_bulb",
        "minecraft:lantern",
        "minecraft:water",
        "minecraft:farmland",
        "minecraft:wheat",
        "minecraft:carrots",
        "minecraft:potatoes",
        "minecraft:dirt",
        "minecraft:barrel",
        "minecraft:chest",
        "minecraft:crafting_table",
        "minecraft:flower_pot",
        "minecraft:potted_red_tulip",
        "minecraft:potted_dandelion",
        "minecraft:smoker",
        "minecraft:composter",
        "minecraft:iron_bars",
        "minecraft:blue_concrete",
        "minecraft:white_concrete",
        "minecraft:lectern",
        "minecraft:bookshelf",
        "minecraft:red_carpet",
        "minecraft:brown_carpet",
        "minecraft:hay_block",
        "minecraft:bell",
        "minecraft:stone_brick_wall",
        "minecraft:snow",
        "minecraft:oak_wall_hanging_sign",
    ];
    names.extend(crate::french::NAMES);
    names.extend(crate::town::NAMES);
    for style in Style::ALL {
        let p = palette(style);
        names.extend([
            p.floor,
            p.wall,
            p.corner,
            p.foundation,
            p.roof_stairs,
            p.roof_slab,
            p.planks,
            p.door,
            p.fence,
            p.bench,
        ]);
        names.extend(p.path);
        names.extend(p.paving);
        names.extend(p.bed);
    }
    names.sort();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_block_built_is_named_at_start() {
        let names = all_names();
        for code in [
            include_str!("build.rs"),
            include_str!("french.rs"),
            include_str!("town.rs"),
        ] {
            let code = code.split("#[cfg(test)]").next().unwrap();
            for piece in code.split('"').skip(1).step_by(2) {
                if piece.starts_with("minecraft:") || piece.starts_with("villages:") {
                    assert!(names.contains(&piece), "{piece}");
                }
            }
        }
    }

    #[test]
    fn blocks_keep_their_properties() {
        let b = Block::new("minecraft:oak_stairs")
            .with("facing", "east")
            .with("half", "top");
        assert_eq!(b.props(), &[("facing", "east"), ("half", "top")]);
        assert_eq!(b.prop("half"), Some("top"));
        assert_eq!(b.prop("shape"), None);
        assert!(all_names().contains(&"minecraft:dark_oak_stairs"));
        assert!(all_names().contains(&"minecraft:jungle_door"));
    }
}
