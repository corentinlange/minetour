//! Villages in new chunks: a structure type of the mod (`villages:bourg`),
//! which the data pack's structures name (`data/villages/worldgen/`), set
//! apart from each other and from vanilla's villages by its structure set.
//! The start works the plan out from the chunk's seed and the ground; its
//! pieces (the square, each street, each building) place their blocks
//! chunk by chunk. The square also leaves a marker entity holding the
//! plan, which tells the server a village is there when its chunk loads.
use crate::build::{self, Canvas, Cell};
use crate::palette::Block;
use crate::plan::{Building, Facing, Kind, Plan, RAMPART, RAMPART_THICK, Street, Style};
use crate::{spread, town};
use mod_api::{
    BlockKey, BlockMetadata, BlockState, BoundingBox, Compound, FoundStructure, GenerationContext,
    HeightmapType, PieceBeardifier, PieceContext, StructureError, StructurePiece, StructureType,
    Tag, TerrainAdjustment,
};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// The blocks villages are built of, named once at start.
static KEYS: OnceLock<HashMap<&'static str, BlockKey>> = OnceLock::new();

pub fn set_keys(keys: HashMap<&'static str, BlockKey>) {
    let _ = KEYS.set(keys);
}

pub fn key(name: &str) -> Option<BlockKey> {
    KEYS.get()?.get(name).copied()
}

/// The tag of the marker a village leaves on its square.
pub const MARKER_TAG: &str = "villages.bourg";
/// A start has this chance to be a village, of the places its set gives.
pub const CHANCE: f64 = 0.8;
/// Village sizes by weight: small, middle, big, and the French style's
/// towns, a ville and a grande ville. A grande ville with a neighbour too
/// close (`spread::roomy`) is a big bourg.
pub const SIZES: [u32; 5] = [4, 4, 3, 2, 2];
/// Fewer buildings than this fit (rough or wet land): no village.
pub const FEWEST: usize = 8;

pub struct Bourg;

fn config_style(config: &Tag) -> Style {
    if let Tag::Compound(c) = config
        && let Some(Tag::String(s)) = c.get(&"style".into())
    {
        return Style::from_name(&s.to_string_lossy()).unwrap_or(Style::Plains);
    }
    Style::Plains
}

impl StructureType for Bourg {
    fn find_generation_point(&self, ctx: &mut dyn GenerationContext) -> Option<FoundStructure> {
        let style = config_style(&ctx.config());
        let chunk = ctx.chunk();
        let (cx, cz) = (chunk.x * 16 + 8, chunk.z * 16 + 8);
        let random = ctx.random();
        if f64::from(random.next_float()) >= CHANCE {
            return None;
        }
        let seed = random.next_long() as u64;
        let sizes = if style == Style::French {
            &SIZES[..]
        } else {
            &SIZES[..3]
        };
        let mut size = size_of(
            sizes,
            random.next_int_bound(sizes.iter().sum::<u32>() as i32),
        );
        if size == 5 && !spread::roomy(ctx.seed(), [chunk.x, chunk.z]) {
            size = 3;
        }
        // The game checks the biome after: no plan worked out for nothing.
        let y = ctx.base_height(cx, cz, HeightmapType::OceanFloorWg) - 1;
        if !ctx.column_has_valid_biome(cx, cz, y, y) {
            return None;
        }
        let sea = ctx.sea_level();
        let mut ground = |x: i32, z: i32| {
            let floor = ctx.base_height(x, z, HeightmapType::OceanFloorWg);
            let surface = ctx.base_height(x, z, HeightmapType::WorldSurfaceWg);
            (surface <= floor && floor > sea).then_some(floor - 1)
        };
        let plan = Plan::generate(seed, size, style, [cx, cz], &mut ground)?;
        if plan.buildings.len() < FEWEST {
            return None;
        }
        Some(FoundStructure {
            position: plan.center,
            pieces: pieces(Arc::new(plan)),
        })
    }

    fn load_piece(
        &self,
        _: &dyn BlockMetadata,
        tag: &Compound,
    ) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let ints = |key: &str| match tag.get(&key.into()) {
            Some(Tag::IntArray(v)) => Ok(v.clone()),
            _ => Err(StructureError(format!("villages: no {key}"))),
        };
        let v = ints("v")?;
        let bad = || StructureError("villages: bad piece".into());
        let style = *Style::ALL
            .get(*v.get(1).ok_or_else(bad)? as usize)
            .ok_or_else(bad)?;
        let piece = match v.first() {
            Some(0) => Piece::Square(Arc::new(Plan::decode(&ints("plan")?).ok_or_else(bad)?)),
            // A cours' crossings after: none in the streets of old.
            Some(1) if v.len() >= 10 && v.len() % 2 == 0 => Piece::Street {
                style,
                street: Street {
                    min: [v[2], v[3]],
                    max: [v[4], v[5]],
                },
                center: [v[6], v[7], v[8]],
                square: v[9],
                gaps: v[10..].chunks(2).map(|g| [g[0], g[1]]).collect(),
            },
            Some(2) if v.len() == 9 => Piece::Building {
                style,
                seed: u64::from(v[2] as u32) | (u64::from(v[3] as u32) << 32),
                building: Building {
                    kind: *Kind::ALL.get(v[4] as usize).ok_or_else(bad)?,
                    x: v[5],
                    y: v[6],
                    z: v[7],
                    facing: *Facing::ALL.get(v[8] as usize).ok_or_else(bad)?,
                },
            },
            Some(3) if v.len() == 6 => Piece::Rampart {
                style,
                side: *Facing::ALL.get(v[2] as usize).ok_or_else(bad)?,
                center: [v[3], v[4], v[5]],
            },
            _ => return Err(bad()),
        };
        Ok(Arc::new(piece))
    }
}

/// The size a `roll` below the sum of the `sizes`' weights gives.
fn size_of(sizes: &[u32], roll: i32) -> u8 {
    let mut roll = roll as u32;
    for (n, weight) in sizes.iter().enumerate() {
        if roll < *weight {
            return n as u8 + 1;
        }
        roll -= weight;
    }
    1
}

/// A village's pieces: its square, each street, each building, and a
/// grande ville's four sides of ramparts.
fn pieces(plan: Arc<Plan>) -> Vec<Arc<dyn StructurePiece>> {
    let style = plan.style;
    let mut pieces: Vec<Arc<dyn StructurePiece>> = vec![Arc::new(Piece::Square(plan.clone()))];
    for (n, street) in plan.streets.iter().enumerate() {
        pieces.push(Arc::new(Piece::Street {
            style,
            street: *street,
            center: plan.center,
            square: plan.square,
            gaps: if street.is_cours() {
                plan.crossings(n)
            } else {
                Vec::new()
            },
        }));
    }
    for b in &plan.buildings {
        pieces.push(Arc::new(Piece::Building {
            style,
            seed: plan.seed,
            building: *b,
        }));
    }
    if plan.ramparts() {
        for side in Facing::ALL {
            pieces.push(Arc::new(Piece::Rampart {
                style,
                side,
                center: plan.center,
            }));
        }
    }
    pieces
}

#[derive(Debug)]
enum Piece {
    Square(Arc<Plan>),
    Street {
        style: Style,
        street: Street,
        center: [i32; 3],
        square: i32,
        /// Where streets cross a cours, along it.
        gaps: Vec<[i32; 2]>,
    },
    Building {
        style: Style,
        seed: u64,
        building: Building,
    },
    /// One side of a grande ville's ramparts.
    Rampart {
        style: Style,
        side: Facing,
        center: [i32; 3],
    },
}

impl Piece {
    /// A plan holding just what this piece needs to build itself.
    fn plan(&self) -> Plan {
        match self {
            Piece::Square(plan) => (**plan).clone(),
            Piece::Street {
                style,
                street,
                center,
                square,
                ..
            } => Plan {
                seed: 0,
                size: 1,
                style: *style,
                center: *center,
                square: *square,
                streets: vec![*street],
                buildings: Vec::new(),
            },
            Piece::Building {
                style,
                seed,
                building,
            } => Plan {
                seed: *seed,
                size: 1,
                style: *style,
                center: [building.x, building.y, building.z],
                square: 0,
                streets: Vec::new(),
                buildings: vec![*building],
            },
            Piece::Rampart { style, center, .. } => Plan {
                seed: 0,
                size: 5,
                style: *style,
                center: *center,
                square: 0,
                streets: Vec::new(),
                buildings: Vec::new(),
            },
        }
    }
}

impl StructurePiece for Piece {
    fn bounding_box(&self) -> BoundingBox {
        match self {
            Piece::Square(plan) => {
                let [x, y, z] = plan.center;
                let s = plan.square;
                let up = build::square_top(plan.style);
                BoundingBox::new([x - s, y - 12, z - s], [x + s, y + up, z + s])
            }
            Piece::Street { street, center, .. } => BoundingBox::new(
                [street.min[0], center[1] - 24, street.min[1]],
                [street.max[0], center[1] + 24, street.max[1]],
            ),
            Piece::Building {
                style, building: b, ..
            } => {
                let (w, d) = b.extent();
                BoundingBox::new(
                    [b.x - 2, b.y - 12, b.z - 2],
                    [b.x + w + 1, b.y + build::top(*style, b) + 1, b.z + d + 1],
                )
            }
            Piece::Rampart { side, center, .. } => {
                let [x, y, z] = *center;
                let far = RAMPART + RAMPART_THICK + 2;
                let [sx, sz] = side.step();
                let (a, b) = (RAMPART - 1, far);
                let (min, max) = match (sx, sz) {
                    (1, _) => ([x + a, z - far], [x + b, z + far]),
                    (-1, _) => ([x - b, z - far], [x - a, z + far]),
                    (_, 1) => ([x - far, z + a], [x + far, z + b]),
                    _ => ([x - far, z - b], [x + far, z - a]),
                };
                BoundingBox::new([min[0], y - 24, min[1]], [max[0], y + 36, max[1]])
            }
        }
    }

    fn beardifier(&self) -> Option<PieceBeardifier> {
        match self {
            Piece::Square(plan) => {
                let [x, y, z] = plan.center;
                let s = plan.square;
                let bounds = BoundingBox::new([x - s, y, z - s], [x + s, y + 6, z + s]);
                Some(PieceBeardifier::new(
                    bounds,
                    TerrainAdjustment::BeardThin,
                    1,
                ))
            }
            Piece::Street { .. } | Piece::Rampart { .. } => Some(PieceBeardifier::new(
                self.bounding_box(),
                TerrainAdjustment::None,
                0,
            )),
            Piece::Building {
                style, building: b, ..
            } => {
                let (w, d) = b.extent();
                let bounds = BoundingBox::new(
                    [b.x, b.y, b.z],
                    [b.x + w - 1, b.y + build::top(*style, b), b.z + d - 1],
                );
                Some(PieceBeardifier::new(
                    bounds,
                    TerrainAdjustment::BeardThin,
                    1,
                ))
            }
        }
    }

    fn post_process(&self, ctx: &mut dyn PieceContext) -> Result<(), StructureError> {
        let area = ctx.chunk_box();
        let plan = self.plan();
        let mut canvas = PieceCanvas {
            ctx,
            area,
            states: HashMap::new(),
        };
        match self {
            Piece::Square(plan) => {
                build::square(&mut canvas, plan);
                let [x, y, z] = plan.center;
                if inside(&area, [x, y + 1, z]) {
                    canvas.ctx.entity(marker(plan));
                }
            }
            Piece::Street { street, gaps, .. } => build::street(&mut canvas, &plan, street, gaps),
            Piece::Building { building, .. } => build::building(&mut canvas, &plan, building),
            Piece::Rampart { side, center, .. } => town::rampart(&mut canvas, *center, *side),
        }
        Ok(())
    }

    fn add_additional_save_data(&self, tag: &mut Compound) {
        let v = match self {
            Piece::Square(plan) => {
                tag.insert("plan".into(), Tag::IntArray(plan.encode()));
                vec![0, plan.style as i32]
            }
            Piece::Street {
                style,
                street,
                center,
                square,
                gaps,
            } => {
                let mut v = vec![
                    1,
                    *style as i32,
                    street.min[0],
                    street.min[1],
                    street.max[0],
                    street.max[1],
                    center[0],
                    center[1],
                    center[2],
                    *square,
                ];
                v.extend(gaps.iter().flatten());
                v
            }
            Piece::Building {
                style,
                seed,
                building: b,
            } => vec![
                2,
                *style as i32,
                *seed as i32,
                (*seed >> 32) as i32,
                b.kind as i32,
                b.x,
                b.y,
                b.z,
                b.facing as i32,
            ],
            Piece::Rampart {
                style,
                side,
                center,
            } => vec![
                3,
                *style as i32,
                *side as i32,
                center[0],
                center[1],
                center[2],
            ],
        };
        tag.insert("v".into(), Tag::IntArray(v));
    }
}

/// The marker a village leaves on its square, with its plan.
pub fn marker(plan: &Plan) -> Compound {
    let [x, y, z] = plan.center;
    let pos = [f64::from(x) + 0.5, f64::from(y + 1), f64::from(z) + 0.5];
    Compound::from([
        ("id".into(), Tag::String("minecraft:marker".into())),
        (
            "Pos".into(),
            Tag::List(pos.map(|v| Tag::Double(v.to_bits())).to_vec()),
        ),
        (
            "Tags".into(),
            Tag::List(vec![Tag::String(MARKER_TAG.into())]),
        ),
        (
            "data".into(),
            Tag::Compound(Compound::from([(
                "plan".into(),
                Tag::IntArray(plan.encode()),
            )])),
        ),
    ])
}

/// The plan a marker's saved data holds, if it is a village's.
pub fn plan_of_marker(nbt: &Compound) -> Option<Plan> {
    let Some(Tag::List(tags)) = nbt.get(&"Tags".into()) else {
        return None;
    };
    let ours = tags
        .iter()
        .any(|t| matches!(t, Tag::String(s) if s.to_string_lossy() == MARKER_TAG));
    if !ours {
        return None;
    }
    let Some(Tag::Compound(data)) = nbt.get(&"data".into()) else {
        return None;
    };
    match data.get(&"plan".into()) {
        Some(Tag::IntArray(v)) => Plan::decode(v),
        _ => None,
    }
}

fn inside(area: &BoundingBox, [x, y, z]: [i32; 3]) -> bool {
    (area.min[0]..=area.max[0]).contains(&x)
        && (area.min[1]..=area.max[1]).contains(&y)
        && (area.min[2]..=area.max[2]).contains(&z)
}

/// What a block's name says it is, for building.
pub fn cell_of(name: &str) -> Cell {
    let n = name.trim_start_matches("minecraft:");
    if n == "air" || n == "cave_air" || n == "void_air" {
        Cell::Air
    } else if n == "water" || n == "bubble_column" || n == "seagrass" || n == "kelp" {
        Cell::Water
    } else if n.ends_with("leaves")
        || n.ends_with("grass")
        || n.ends_with("fern")
        || n.ends_with("flower")
        || n.ends_with("sapling")
        || n.ends_with("bush")
        || n.contains("tulip")
        || n == "snow"
        || n == "vine"
        || n == "poppy"
        || n == "dandelion"
        || n == "short_dry_grass"
        || n == "tall_dry_grass"
        || n == "azure_bluet"
        || n == "oxeye_daisy"
        || n == "cornflower"
        || n == "allium"
        || n == "blue_orchid"
        || n == "lily_of_the_valley"
        || n == "sugar_cane"
        || n == "pumpkin"
        || n == "melon"
        || n.ends_with("_log")
        || n.ends_with("mushroom")
        || n == "leaf_litter"
        || n == "wildflowers"
        || n == "firefly_bush"
        || n == "cactus"
    {
        Cell::Plant
    } else {
        Cell::Solid
    }
}

struct PieceCanvas<'a> {
    ctx: &'a mut dyn PieceContext,
    area: BoundingBox,
    states: HashMap<Block, Option<BlockState>>,
}

impl PieceCanvas<'_> {
    fn state(&mut self, block: Block) -> Option<BlockState> {
        if let Some(s) = self.states.get(&block) {
            return *s;
        }
        let state = key(block.name).map(|k| self.ctx.state_with(k, block.props()));
        self.states.insert(block, state);
        state
    }
}

impl Canvas for PieceCanvas<'_> {
    fn read(&mut self, pos: [i32; 3]) -> Cell {
        if !inside(&self.area, pos) {
            return Cell::Unknown;
        }
        let Some(state) = self.ctx.block(pos) else {
            return Cell::Unknown;
        };
        if self.ctx.is_air(state) {
            return Cell::Air;
        }
        match self.ctx.metadata().name(state.block()) {
            Ok(name) => cell_of(name),
            Err(_) => Cell::Solid,
        }
    }

    fn set(&mut self, pos: [i32; 3], block: Block) {
        if !inside(&self.area, pos) {
            return;
        }
        if let Some(state) = self.state(block) {
            self.ctx.set_block(pos, state);
        }
    }

    fn surface(&mut self, x: i32, z: i32, _: i32) -> Option<(i32, bool)> {
        if !inside(&self.area, [x, self.area.min[1], z]) {
            return None;
        }
        let floor = self.ctx.height(HeightmapType::OceanFloorWg, x, z)?;
        let top = self.ctx.height(HeightmapType::WorldSurfaceWg, x, z)?;
        Some(if top > floor {
            (top - 1, true)
        } else {
            (floor - 1, false)
        })
    }

    fn loot(&mut self, pos: [i32; 3], table: &'static str, seed: u64) {
        if inside(&self.area, pos) {
            self.ctx
                .block_entity(pos, crate::loot::chest(pos, table, seed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_carries_its_plan() {
        let mut flat = |_: i32, _: i32| Some(70);
        let plan = Plan::generate(5, 2, Style::Desert, [40, 40], &mut flat).unwrap();
        let nbt = marker(&plan);
        assert_eq!(plan_of_marker(&nbt), Some(plan));
        let mut other = nbt.clone();
        other.insert("Tags".into(), Tag::List(Vec::new()));
        assert_eq!(plan_of_marker(&other), None);
    }

    #[test]
    fn pieces_come_back_from_their_save() {
        let mut flat = |_: i32, _: i32| Some(70);
        let plan = Arc::new(Plan::generate(9, 3, Style::Snowy, [0, 0], &mut flat).unwrap());
        let town = Plan::generate(9, 5, Style::French, [0, 0], &mut flat).unwrap();
        let cours = town.streets.iter().position(Street::is_cours).unwrap();
        let pieces = [
            Piece::Square(plan.clone()),
            Piece::Street {
                style: Style::Snowy,
                street: plan.streets[2],
                center: plan.center,
                square: plan.square,
                gaps: Vec::new(),
            },
            Piece::Street {
                style: Style::French,
                street: town.streets[cours],
                center: town.center,
                square: town.square,
                gaps: town.crossings(cours),
            },
            Piece::Building {
                style: Style::Snowy,
                seed: plan.seed,
                building: plan.buildings[3],
            },
            Piece::Rampart {
                style: Style::French,
                side: Facing::West,
                center: town.center,
            },
        ];
        struct NoBlocks;
        impl BlockMetadata for NoBlocks {
            fn name(&self, _: BlockKey) -> Result<&str, mod_api::BlockStateError> {
                Err(mod_api::BlockStateError::Unavailable)
            }
            fn property(
                &self,
                _: mod_api::BlockStateRecord,
                _: &str,
            ) -> Result<Option<&str>, mod_api::BlockStateError> {
                Err(mod_api::BlockStateError::Unavailable)
            }
            fn visit_properties(
                &self,
                _: mod_api::BlockStateRecord,
                _: &mut dyn FnMut(&str, &str),
            ) -> Result<(), mod_api::BlockStateError> {
                Err(mod_api::BlockStateError::Unavailable)
            }
            fn with(
                &self,
                _: mod_api::BlockStateRecord,
                _: &str,
                _: &str,
            ) -> Result<mod_api::BlockStateRecord, mod_api::BlockStateError> {
                Err(mod_api::BlockStateError::Unavailable)
            }
            fn of(
                &self,
                _: BlockKey,
                _: &[mod_api::StateConstraint],
            ) -> Result<mod_api::BlockStateRecord, mod_api::BlockStateError> {
                Err(mod_api::BlockStateError::Unavailable)
            }
        }
        for piece in pieces {
            let mut tag = Compound::new();
            piece.add_additional_save_data(&mut tag);
            let back = Bourg.load_piece(&NoBlocks, &tag).unwrap();
            assert_eq!(format!("{piece:?}"), format!("{back:?}"));
            assert_eq!(piece.bounding_box(), back.bounding_box());
        }
    }

    /// The game builds a structure's pieces only within 8 chunks of its
    /// start's chunk, whose middle is the square's.
    #[test]
    fn a_grande_ville_fits_in_the_chunks_the_game_builds() {
        let mut flat = |_: i32, _: i32| Some(70);
        for seed in 0..12 {
            let center = [16 * 7 + 8, 16 * -3 + 8];
            let plan = Plan::generate(seed, 5, Style::French, center, &mut flat).unwrap();
            let chunk = [center[0].div_euclid(16), center[1].div_euclid(16)];
            for piece in pieces(Arc::new(plan)) {
                let b = piece.bounding_box();
                for (i, k) in [(0, 0), (2, 1)] {
                    let (lo, hi) = (b.min[i].div_euclid(16), b.max[i].div_euclid(16));
                    assert!(lo >= chunk[k] - 8 && hi <= chunk[k] + 8, "{piece:?}");
                }
            }
        }
    }

    #[test]
    fn sizes_come_by_their_weights() {
        let rolls = |sizes: &[u32]| {
            let total: u32 = sizes.iter().sum();
            let mut n = [0; 5];
            for roll in 0..total {
                n[usize::from(size_of(sizes, roll as i32)) - 1] += 1;
            }
            n
        };
        assert_eq!(rolls(&SIZES[..3]), [4, 4, 3, 0, 0]);
        assert_eq!(rolls(&SIZES), [4, 4, 3, 2, 2]);
    }

    #[test]
    fn plants_and_trees_are_cleared_not_built_on() {
        assert_eq!(cell_of("minecraft:short_grass"), Cell::Plant);
        assert_eq!(cell_of("minecraft:oak_leaves"), Cell::Plant);
        assert_eq!(cell_of("minecraft:grass_block"), Cell::Solid);
        assert_eq!(cell_of("minecraft:water"), Cell::Water);
        assert_eq!(cell_of("minecraft:cave_air"), Cell::Air);
    }
}
