//! Villages in new chunks: a structure type of the mod (`villages:bourg`),
//! which the data pack's structures name (`data/villages/worldgen/`), set
//! apart from each other and from vanilla's villages by its structure set.
//! The start works the plan out from the chunk's seed and the ground; its
//! pieces (the square, each street, each building) place their blocks
//! chunk by chunk. The square also leaves a marker entity holding the
//! plan, which tells the server a village is there when its chunk loads.
use crate::build::{self, Canvas, Cell};
use crate::palette::Block;
use crate::plan::{Building, Facing, Kind, Plan, Street, Style};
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
/// Village sizes by weight: small, middle, big.
pub const SIZES: [u32; 3] = [4, 4, 3];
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
        let total: u32 = SIZES.iter().sum();
        let mut roll = random.next_int_bound(total as i32) as u32;
        let mut size = 1;
        for (n, weight) in SIZES.iter().enumerate() {
            if roll < *weight {
                size = n as u8 + 1;
                break;
            }
            roll -= weight;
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
        let plan = Arc::new(plan);
        let mut pieces: Vec<Arc<dyn StructurePiece>> = vec![Arc::new(Piece::Square(plan.clone()))];
        for street in &plan.streets {
            pieces.push(Arc::new(Piece::Street {
                style,
                street: *street,
                center: plan.center,
                square: plan.square,
            }));
        }
        for b in &plan.buildings {
            pieces.push(Arc::new(Piece::Building {
                style,
                seed: plan.seed,
                building: *b,
            }));
        }
        Some(FoundStructure {
            position: plan.center,
            pieces,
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
            Some(1) if v.len() == 10 => Piece::Street {
                style,
                street: Street {
                    min: [v[2], v[3]],
                    max: [v[4], v[5]],
                },
                center: [v[6], v[7], v[8]],
                square: v[9],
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
            _ => return Err(bad()),
        };
        Ok(Arc::new(piece))
    }
}

#[derive(Debug)]
enum Piece {
    Square(Arc<Plan>),
    Street {
        style: Style,
        street: Street,
        center: [i32; 3],
        square: i32,
    },
    Building {
        style: Style,
        seed: u64,
        building: Building,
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
            Piece::Street { .. } => Some(PieceBeardifier::new(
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
            Piece::Street { .. } => build::streets(&mut canvas, &plan),
            Piece::Building { building, .. } => build::building(&mut canvas, &plan, building),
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
            } => vec![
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
            ],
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
        let pieces = [
            Piece::Square(plan.clone()),
            Piece::Street {
                style: Style::Snowy,
                street: plan.streets[2],
                center: plan.center,
                square: plan.square,
            },
            Piece::Building {
                style: Style::Snowy,
                seed: plan.seed,
                building: plan.buildings[3],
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

    #[test]
    fn plants_and_trees_are_cleared_not_built_on() {
        assert_eq!(cell_of("minecraft:short_grass"), Cell::Plant);
        assert_eq!(cell_of("minecraft:oak_leaves"), Cell::Plant);
        assert_eq!(cell_of("minecraft:grass_block"), Cell::Solid);
        assert_eq!(cell_of("minecraft:water"), Cell::Water);
        assert_eq!(cell_of("minecraft:cave_air"), Cell::Air);
    }
}
