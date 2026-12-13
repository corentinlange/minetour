//! Photos printed from the gallery and hung on a wall, as a painting is.
//!
//! Printing gives a « Photo encadrée » (`smartphone:framed_photo`), which
//! keeps the photo and its size in blocks. Used on a wall, it fills each
//! block of that size in front of it with a `smartphone:photo_frame`: a thin
//! block (a ladder underneath: it needs the wall behind it, and falls with
//! it) whose block entity says which photo, which part of it, and where the
//! picture's other blocks are. Each block draws its part of the photo, and
//! the wooden frame along the picture's edges. Breaking one takes the
//! picture down and gives back the item.
use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockFace, BlockPart,
    BlockUpdateFlags, ClientHost, Compound, CubeFace, HostBlockStates, InteractionResult, ItemKey,
    ItemPart, ItemStack, LevelRandomHost, OnItemUseFirstEvent, PreRemoveSideEffectsEvent,
    ServerHost, SupportType, Tag, Text,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const ITEM: &str = "smartphone:framed_photo";
pub const BLOCK: &str = "smartphone:photo_frame";
/// The block entity type of [`BLOCK`].
pub const BLOCK_ENTITY: &str = "photo_frame";
pub const PAPER: &str = "minecraft:paper";
/// The wood the frame is drawn with, a texture the client makes.
pub const WOOD: &str = "smartphone:frame/wood";
/// The longest side of a framed photo's texture, in pixels.
pub const TEXTURE_SIDE: u32 = 160;

/// The sizes, in blocks, a photo of `width` x `height` pixels prints at:
/// those of the shape nearest its own, 1:1, 4:3 or 3:4. A photo of another
/// shape (taken before) loses a little of its sides, or of its top and
/// bottom.
pub fn sizes(width: u32, height: u32) -> Vec<[u8; 2]> {
    let shapes: [([u8; 2], &[u8]); 3] = [
        ([1, 1], &[1, 2, 3, 4]),
        ([4, 3], &[1, 2]),
        ([3, 4], &[1, 2]),
    ];
    let ratio = (f64::from(width.max(1)) / f64::from(height.max(1))).ln();
    let distance = |[w, h]: [u8; 2]| (ratio - (f64::from(w) / f64::from(h)).ln()).abs();
    let (shape, times) = shapes
        .into_iter()
        .min_by(|a, b| distance(a.0).total_cmp(&distance(b.0)))
        .unwrap_or(shapes[0]);
    times.iter().map(|k| [shape[0] * k, shape[1] * k]).collect()
}

/// A picture's shape, from its size in blocks: `[4, 3]` for 8 x 6.
pub fn shape(size: [u8; 2]) -> [u8; 2] {
    let (mut a, mut b) = (size[0].max(1), size[1].max(1));
    while b != 0 {
        (a, b) = (b, a % b);
    }
    [size[0].max(1) / a, size[1].max(1) / a]
}

/// A photo as pictures show it: its id and the pictures' shape.
pub type Print = (u32, [u8; 2]);

/// Which way a picture faces: away from its wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    North,
    South,
    East,
    West,
}

impl Side {
    /// The side of a block face clicked; None for the top or the bottom.
    pub fn of_face(face: [i32; 3]) -> Option<Side> {
        match face {
            [0, 0, -1] => Some(Side::North),
            [0, 0, 1] => Some(Side::South),
            [1, 0, 0] => Some(Side::East),
            [-1, 0, 0] => Some(Side::West),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Side::North => "north",
            Side::South => "south",
            Side::East => "east",
            Side::West => "west",
        }
    }

    pub fn from_name(name: &str) -> Option<Side> {
        [Side::North, Side::South, Side::East, Side::West]
            .into_iter()
            .find(|s| s.name() == name)
    }

    /// From the wall to the picture.
    pub fn front(self) -> [i32; 3] {
        match self {
            Side::North => [0, 0, -1],
            Side::South => [0, 0, 1],
            Side::East => [1, 0, 0],
            Side::West => [-1, 0, 0],
        }
    }

    /// The right hand of someone looking at the picture.
    pub fn right(self) -> [i32; 3] {
        match self {
            Side::North => [-1, 0, 0],
            Side::South => [1, 0, 0],
            Side::East => [0, 0, -1],
            Side::West => [0, 0, 1],
        }
    }

    /// The face of the wall's block the picture hangs on.
    fn wall_face(self) -> BlockFace {
        match self {
            Side::North => BlockFace::North,
            Side::South => BlockFace::South,
            Side::East => BlockFace::East,
            Side::West => BlockFace::West,
        }
    }

    /// How far a picture facing south turns about the vertical to face
    /// this way.
    fn degrees(self) -> f32 {
        match self {
            Side::South => 0.0,
            Side::East => 90.0,
            Side::North => 180.0,
            Side::West => 270.0,
        }
    }
}

/// The blocks of a picture of `size` hung around `front` (the block in
/// front of the one clicked), with their column and row from the top left:
/// it grows right and up from there, centred.
pub fn cells(front: [i32; 3], side: Side, size: [u8; 2]) -> Vec<([i32; 3], [u8; 2])> {
    let [w, h] = size.map(i32::from);
    let right = side.right();
    let mut cells = Vec::new();
    for row in 0..h {
        for col in 0..w {
            let across = col - (w - 1) / 2;
            let up = h / 2 - row;
            let pos = [
                front[0] + right[0] * across,
                front[1] + up,
                front[2] + right[2] * across,
            ];
            cells.push((pos, [col as u8, row as u8]));
        }
    }
    cells
}

/// What a block of a picture keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub photo: u32,
    pub size: [u8; 2],
    /// Its column and row, from the top left.
    pub at: [u8; 2],
    pub side: Side,
    /// The picture's top left block, and its dimension.
    pub corner: [i32; 3],
    pub dimension: String,
}

impl Cell {
    pub fn to_nbt(&self) -> Compound {
        Compound::from([
            ("photo".into(), Tag::Int(self.photo as i32)),
            ("width".into(), Tag::Byte(self.size[0] as i8)),
            ("height".into(), Tag::Byte(self.size[1] as i8)),
            ("col".into(), Tag::Byte(self.at[0] as i8)),
            ("row".into(), Tag::Byte(self.at[1] as i8)),
            ("facing".into(), Tag::String(self.side.name().into())),
            ("corner".into(), Tag::IntArray(self.corner.to_vec())),
            (
                "dimension".into(),
                Tag::String(self.dimension.as_str().into()),
            ),
        ])
    }

    pub fn from_nbt(nbt: &Compound) -> Option<Cell> {
        let byte = |key: &str| match nbt.get(&key.into()) {
            Some(Tag::Byte(b)) => Some(*b as u8),
            _ => None,
        };
        let string = |key: &str| match nbt.get(&key.into()) {
            Some(Tag::String(s)) => s.to_string().ok(),
            _ => None,
        };
        let photo = match nbt.get(&"photo".into()) {
            Some(Tag::Int(n)) => *n as u32,
            _ => return None,
        };
        let corner = match nbt.get(&"corner".into()) {
            Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
            _ => return None,
        };
        let cell = Cell {
            photo,
            size: [byte("width")?, byte("height")?],
            at: [byte("col")?, byte("row")?],
            side: Side::from_name(&string("facing")?)?,
            corner,
            dimension: string("dimension")?,
        };
        let fits = cell.at[0] < cell.size[0] && cell.at[1] < cell.size[1];
        fits.then_some(cell)
    }

    /// Every block of its picture.
    pub fn picture(&self) -> Vec<[i32; 3]> {
        let right = self.side.right();
        let [w, h] = self.size.map(i32::from);
        let mut blocks = Vec::new();
        for row in 0..h {
            for col in 0..w {
                blocks.push([
                    self.corner[0] + right[0] * col,
                    self.corner[1] - row,
                    self.corner[2] + right[2] * col,
                ]);
            }
        }
        blocks
    }
}

/// A « Photo encadrée » of `photo`, `size` blocks.
pub fn stack(item: ItemKey, photo: u32, size: [u8; 2]) -> Option<ItemStack> {
    let mut stack = ItemStack::new(item, 1)?;
    let data = Compound::from([
        ("photo".into(), Tag::Int(photo as i32)),
        ("width".into(), Tag::Int(i32::from(size[0]))),
        ("height".into(), Tag::Int(i32::from(size[1]))),
    ]);
    let line = Compound::from([
        ("text".into(), Tag::String(size_text(size).as_str().into())),
        ("color".into(), Tag::String("gray".into())),
        ("italic".into(), Tag::Byte(0)),
    ]);
    let patch = Compound::from([
        ("minecraft:custom_data".into(), Tag::Compound(data)),
        (
            "minecraft:lore".into(),
            Tag::List(vec![Tag::Compound(line)]),
        ),
    ]);
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

/// `4 × 3 blocs`.
pub fn size_text(size: [u8; 2]) -> String {
    format!("{} × {} blocs", size[0], size[1])
}

/// The photo and the size a « Photo encadrée » keeps.
pub fn read_stack(stack: &ItemStack) -> Option<(u32, [u8; 2])> {
    let patch = stack.components()?.as_nbt();
    let Some(Tag::Compound(data)) = patch.get(&"minecraft:custom_data".into()) else {
        return None;
    };
    let int = |key: &str| match data.get(&key.into()) {
        Some(Tag::Int(n)) => Some(*n),
        _ => None,
    };
    let size = [
        u8::try_from(int("width")?).ok()?,
        u8::try_from(int("height")?).ok()?,
    ];
    let photo = u32::try_from(int("photo")?).ok()?;
    let fits = size.iter().all(|&n| (1..=16).contains(&n));
    fits.then_some((photo, size))
}

/// Pictures being taken down, on the server: one of their blocks went
/// (broken, or its wall did). The others go at the next tick, and the
/// item drops once.
#[derive(Default)]
pub struct Takedown {
    /// Each picture taken down, by its dimension and top left block.
    gone: HashSet<(String, [i32; 3])>,
    /// Its blocks left, to remove.
    left: Vec<(String, [i32; 3], [i32; 3])>,
}

impl Takedown {
    /// A block of `cell`'s picture is going: true the first time for the
    /// picture, when its item drops.
    pub fn block_gone(&mut self, cell: &Cell, pos: [i32; 3]) -> bool {
        let key = (cell.dimension.clone(), cell.corner);
        if !self.gone.insert(key) {
            return false;
        }
        for block in cell.picture() {
            if block != pos {
                self.left.push((cell.dimension.clone(), cell.corner, block));
            }
        }
        true
    }

    /// The blocks to remove now, by dimension, with their picture's corner.
    pub fn take(&mut self) -> Vec<(String, [i32; 3], [i32; 3])> {
        std::mem::take(&mut self.left)
    }

    /// They are removed: the pictures are forgotten.
    pub fn done(&mut self) {
        self.gone.clear();
    }
}

/// Removes the blocks left of the pictures taken down, and only theirs: a
/// block put in their place since stays. Their removal drops nothing more,
/// as their pictures are still known gone while it lasts.
pub fn take_down(host: &mut dyn ServerHost, takedown: &Mutex<Takedown>) {
    let left = takedown.lock().unwrap().take();
    for (dimension, corner, pos) in left {
        let Some(level) = host.level(&dimension) else {
            continue;
        };
        let ours = host
            .block_entity(level, pos)
            .and_then(|e| e.data(&*host))
            .and_then(|nbt| Cell::from_nbt(&nbt))
            .is_some_and(|cell| cell.corner == corner && cell.dimension == dimension);
        if ours && let Some(air) = host.block_state_id("minecraft:air") {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            if let Err(e) = level.set_block(host, pos, air, flags) {
                log::warn!("smartphone: taking down a picture at {pos:?}: {e:?}");
            }
        }
    }
    takedown.lock().unwrap().done();
}

/// Hangs the picture `stack` holds where `player` clicked. The reason, in
/// French, when it can't.
fn hang(
    host: &mut dyn ServerHost,
    event: &OnItemUseFirstEvent<'_>,
    stack: &ItemStack,
) -> Result<(), &'static str> {
    let click = event.click;
    let (photo, size) = read_stack(stack).ok_or("Cette photo n'est plus lisible.")?;
    let side = Side::of_face(click.hit.face).ok_or("Une photo se pose sur un mur.")?;
    let dimension = click.dimension.key().id().to_owned();
    let level = host.level(&dimension).ok_or("Pas ici.")?;
    let front = side.front();
    let first = [
        click.pos[0] + front[0],
        click.pos[1] + front[1],
        click.pos[2] + front[2],
    ];
    let cells = cells(first, side, size);
    let state = host
        .block_state_id(&format!(
            "{BLOCK}[facing={},waterlogged=false]",
            side.name()
        ))
        .ok_or("Le cadre n'existe pas dans ce jeu.")?;
    for &(pos, _) in &cells {
        let free = level
            .block_state(&*host, pos)
            .and_then(|s| host.block_states().replaceable(s))
            .unwrap_or(false);
        let wall = [pos[0] - front[0], pos[1], pos[2] - front[2]];
        let held = level
            .block_face_sturdy(&*host, wall, side.wall_face(), SupportType::Full)
            .unwrap_or(false);
        if !free || !held {
            return Err("Pas assez de place sur ce mur.");
        }
    }
    let corner = cells[0].0;
    for (pos, at) in cells {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        if level.set_block(host, pos, state, flags).is_err() {
            return Err("Le cadre n'a pas pu être posé.");
        }
        let cell = Cell {
            photo,
            size,
            at,
            side,
            corner,
            dimension: dimension.clone(),
        };
        if let Some(entity) = host.block_entity(level, pos) {
            let _ = entity.replace_data(host, cell.to_nbt());
        }
    }
    Ok(())
}

/// The « Photo encadrée »: used on a wall, it hangs there.
pub struct FramedItem;

#[mod_api::horizon_part]
impl ItemPart for FramedItem {
    fn on_item_use_first(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        let player = host.player(event.click.player)?;
        let stack = event.stack.clone();
        match hang(host, event, &stack) {
            Ok(()) => {
                if !player.is_creative(&*host).unwrap_or(false)
                    && let Some(living) = host.living(player.entity())
                {
                    let rest = stack.shrink(1);
                    let _ = living.set_hand_item(host, event.click.hand, rest);
                }
                Some(InteractionResult::Success)
            }
            Err(why) => {
                let _ = player.action_bar(host, Text::literal(why));
                Some(InteractionResult::Fail)
            }
        }
    }
}

/// The client's side of the pictures in view: which photos they show, and
/// which of those have a texture.
#[derive(Default)]
pub struct Walls {
    /// When each photo was last drawn on a wall, in the shape it has there.
    pub wanted: HashMap<Print, Instant>,
    pub ready: HashSet<Print>,
}

impl Walls {
    /// The photos drawn in the last few seconds, most recent first.
    pub fn in_view(&mut self) -> Vec<Print> {
        self.wanted
            .retain(|_, t| t.elapsed() < Duration::from_secs(5));
        let mut prints: Vec<(Print, Instant)> = self.wanted.iter().map(|(&p, &t)| (p, t)).collect();
        prints.sort_by_key(|&(print, t)| (std::cmp::Reverse(t), print));
        prints.into_iter().map(|(print, _)| print).collect()
    }
}

/// The texture of a framed photo: the middle of the photo in the shape of
/// its pictures.
pub fn texture((photo, shape): Print) -> String {
    format!("smartphone:frame/photo/{photo}/{}x{}", shape[0], shape[1])
}

/// The size of a framed photo's texture, for pictures of `shape`.
pub fn texture_size(shape: [u8; 2]) -> [u32; 2] {
    let [w, h] = shape.map(|n| u64::from(n.max(1)));
    let side = u64::from(TEXTURE_SIDE);
    if w >= h {
        [TEXTURE_SIDE, (side * h / w).max(1) as u32]
    } else {
        [(side * w / h).max(1) as u32, TEXTURE_SIDE]
    }
}

/// Light wood with its grain, 16 x 16.
pub fn wood() -> crate::png::Image {
    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16u32 {
        for x in 0..16u32 {
            // Grain along the strip, a darker line every few pixels.
            let grain = (y * 7 + x / 5 * 3) % 5 == 0;
            let [r, g, b] = if grain {
                [0x8a, 0x5c, 0x34]
            } else if (x + y * 3) % 7 == 0 {
                [0xb0, 0x7e, 0x4c]
            } else {
                [0xa2, 0x72, 0x43]
            };
            rgba.extend([r, g, b, 255]);
        }
    }
    crate::png::Image {
        width: 16,
        height: 16,
        rgba,
    }
}

/// A block of a picture: drawn on the client, taken down with the rest
/// on the server.
pub struct FramePart {
    pub item: ItemKey,
    pub takedown: Arc<Mutex<Takedown>>,
    pub walls: Arc<Mutex<Walls>>,
}

#[mod_api::horizon_part]
impl BlockPart for FramePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for FramePart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }

    fn pre_remove_side_effects(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        let Some(cell) = Cell::from_nbt(&event.entity.nbt) else {
            return;
        };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if self.takedown.lock().unwrap().block_gone(&cell, pos)
            && let Some(stack) = stack(self.item, cell.photo, cell.size)
        {
            event.drops.push(stack);
        }
    }

    fn block_entity_submit(&self, _: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some(cell) = Cell::from_nbt(&event.entity.nbt) else {
            return;
        };
        let print = (cell.photo, shape(cell.size));
        let ready = {
            let mut walls = self.walls.lock().unwrap();
            walls.wanted.insert(print, Instant::now());
            walls.ready.contains(&print)
        };
        draw_cell(&mut *event.draw, &cell, ready);
    }
}

/// How far the photo stands off the wall, and the frame past it, in
/// sixteenths of a block.
const DEPTH: f32 = 1.0;
const FRAME_DEPTH: f32 = 1.6;
const FRAME_WIDTH: f32 = 1.0;

/// A block of a picture: its part of the photo (or a dark board until the
/// photo comes), and the frame where it is on the picture's edge. Drawn
/// facing south, then turned.
fn draw_cell(draw: &mut dyn mod_api::BlockEntityDrawContext, cell: &Cell, ready: bool) {
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], cell.side.degrees(), [0.5, 0.5, 0.5]);
    let z = DEPTH / 16.0;
    let corners = [[0.0, 1.0, z], [0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z]];
    let [w, h] = cell.size.map(f32::from);
    let [col, row] = cell.at.map(f32::from);
    if ready {
        let uv = [
            col * 16.0 / w,
            row * 16.0 / h,
            (col + 1.0) * 16.0 / w,
            (row + 1.0) * 16.0 / h,
        ];
        draw.quad(
            &texture((cell.photo, shape(cell.size))),
            corners,
            uv,
            0xFF_FFFF,
        );
    } else {
        draw.quad(WOOD, corners, [0.0, 0.0, 16.0, 16.0], 0x40_3830);
    }
    let face = Some(CubeFace::new(WOOD));
    let mut strip = |from: [f32; 3], to: [f32; 3]| {
        draw.cube(from, to, [face; 6], 0xFF_FFFF);
    };
    let (d, f) = (FRAME_DEPTH, FRAME_WIDTH);
    if cell.at[0] == 0 {
        strip([0.0, 0.0, 0.0], [f, 16.0, d]);
    }
    if cell.at[0] + 1 == cell.size[0] {
        strip([16.0 - f, 0.0, 0.0], [16.0, 16.0, d]);
    }
    if cell.at[1] == 0 {
        strip([0.0, 16.0 - f, 0.0], [16.0, 16.0, d]);
    }
    if cell.at[1] + 1 == cell.size[1] {
        strip([0.0, 0.0, 0.0], [16.0, f, d]);
    }
    draw.pop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_prints_at_its_own_shape() {
        assert_eq!(sizes(480, 480), [[1, 1], [2, 2], [3, 3], [4, 4]]);
        assert_eq!(sizes(640, 480), [[4, 3], [8, 6]]);
        assert_eq!(sizes(480, 640), [[3, 4], [6, 8]]);
        // Photos of the shapes before: the nearest one.
        assert_eq!(sizes(640, 360), [[4, 3], [8, 6]]);
        assert_eq!(sizes(400, 600), [[3, 4], [6, 8]]);
        assert_eq!(sizes(360, 640), [[3, 4], [6, 8]]);
        assert_eq!(sizes(500, 480), sizes(1, 1));
        assert!(!sizes(0, 0).is_empty());
        assert_eq!(shape([8, 6]), [4, 3]);
        assert_eq!(shape([3, 3]), [1, 1]);
        assert_eq!(shape([16, 9]), [16, 9]);
    }

    #[test]
    fn a_picture_grows_right_and_up_from_the_block_clicked() {
        // On a wall facing south, its right is east (+x).
        let blocks = cells([10, 64, 5], Side::South, [2, 2]);
        let at = |col: u8, row: u8| blocks.iter().find(|(_, a)| *a == [col, row]).unwrap().0;
        assert_eq!(at(0, 1), [10, 64, 5]);
        assert_eq!(at(1, 1), [11, 64, 5]);
        assert_eq!(at(0, 0), [10, 65, 5]);
        // Three wide, it is centred; facing north, its right is west.
        let blocks = cells([0, 0, 0], Side::North, [3, 1]);
        let xs: Vec<i32> = blocks.iter().map(|(p, _)| p[0]).collect();
        assert_eq!(xs, [1, 0, -1]);
        assert_eq!(cells([0, 0, 0], Side::East, [16, 9]).len(), 144);
    }

    #[test]
    fn each_block_knows_its_whole_picture() {
        for side in [Side::North, Side::South, Side::East, Side::West] {
            let blocks = cells([3, 70, -8], side, [4, 3]);
            let corner = blocks[0].0;
            for &(pos, at) in &blocks {
                let cell = Cell {
                    photo: 9,
                    size: [4, 3],
                    at,
                    side,
                    corner,
                    dimension: "minecraft:overworld".into(),
                };
                assert_eq!(Cell::from_nbt(&cell.to_nbt()), Some(cell.clone()));
                let mut picture = cell.picture();
                let mut all: Vec<[i32; 3]> = blocks.iter().map(|(p, _)| *p).collect();
                picture.sort();
                all.sort();
                assert_eq!(picture, all);
                assert!(all.contains(&pos));
            }
        }
        assert_eq!(Cell::from_nbt(&Compound::new()), None);
    }

    #[test]
    fn a_picture_comes_down_once() {
        let blocks = cells([0, 0, 0], Side::South, [2, 1]);
        let cell = Cell {
            photo: 1,
            size: [2, 1],
            at: [0, 0],
            side: Side::South,
            corner: blocks[0].0,
            dimension: "minecraft:overworld".into(),
        };
        let mut takedown = Takedown::default();
        assert!(takedown.block_gone(&cell, blocks[0].0));
        // The other block, removed in turn, drops nothing.
        assert!(!takedown.block_gone(&cell, blocks[1].0));
        let left = takedown.take();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].2, blocks[1].0);
        assert!(takedown.take().is_empty());
        assert!(
            !takedown.block_gone(&cell, blocks[1].0),
            "still coming down"
        );
        takedown.done();
        assert!(takedown.block_gone(&cell, blocks[1].0), "hung again since");
    }

    #[test]
    fn textures_keep_the_photo_shape() {
        assert_eq!(texture_size([4, 3]), [160, 120]);
        assert_eq!(texture_size([3, 4]), [120, 160]);
        assert_eq!(texture_size([1, 1]), [160, 160]);
        assert_ne!(texture((7, [4, 3])), texture((7, [1, 1])));
        assert_eq!(wood().rgba.len(), 16 * 16 * 4);
    }
}
