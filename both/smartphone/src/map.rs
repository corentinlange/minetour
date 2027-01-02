//! The map, without a game: the land the player saw, kept in tiles of map
//! colours as the game's own maps draw it, where the phone looks on it,
//! and the sheet drawn from both.
use crate::ui::Rect;
use miniz_oxide::deflate::compress_to_vec;
use miniz_oxide::inflate::decompress_to_vec_with_limit;

/// A tile's side, in blocks and in chunks.
pub const TILE: i32 = 256;
pub const TILE_CHUNKS: i32 = TILE / 16;
const BLOCKS: usize = (TILE * TILE) as usize;
/// The first byte of a tile's file.
const VERSION: u8 = 1;

/// A block never seen, and one seen with nothing in it (the End's void).
pub const UNSEEN: u8 = 0;
pub const VOID: u8 = 1;
/// The map colour of water (`MapColor.WATER`).
pub const WATER: u8 = 12;

/// The land seen in a square of [`TILE`] blocks: for each block, row by
/// row, its map colour and its shade, packed as the game's maps do
/// (`colour * 4 + shade`).
#[derive(Clone, Debug, PartialEq)]
pub struct Tile(Vec<u8>);

impl Default for Tile {
    fn default() -> Tile {
        Tile(vec![UNSEEN; BLOCKS])
    }
}

impl Tile {
    /// Block `x`, `z`, anywhere in the world.
    fn at(&self, x: i32, z: i32) -> u8 {
        self.0[(z.rem_euclid(TILE) * TILE + x.rem_euclid(TILE)) as usize]
    }

    /// Draws a chunk on it. False when it was already so.
    pub fn draw(&mut self, chunk: [i32; 2], blocks: &[u8; 256]) -> bool {
        let [x, z] = chunk.map(|c| c.rem_euclid(TILE_CHUNKS) * 16);
        let mut changed = false;
        for (row, line) in blocks.as_chunks::<16>().0.iter().enumerate() {
            let start = ((z + row as i32) * TILE + x) as usize;
            let drawn = &mut self.0[start..start + 16];
            changed |= drawn != line;
            drawn.copy_from_slice(line);
        }
        changed
    }

    pub fn write(&self) -> Vec<u8> {
        let mut file = vec![VERSION];
        file.extend(compress_to_vec(&self.0, 6));
        file
    }

    pub fn read(file: &[u8]) -> Option<Tile> {
        let (&version, packed) = file.split_first()?;
        if version != VERSION {
            return None;
        }
        let blocks = decompress_to_vec_with_limit(packed, BLOCKS).ok()?;
        (blocks.len() == BLOCKS).then_some(Tile(blocks))
    }
}

/// The tile a chunk is on.
pub fn tile_of([x, z]: [i32; 2]) -> [i32; 2] {
    [x.div_euclid(TILE_CHUNKS), z.div_euclid(TILE_CHUNKS)]
}

/// What the map shows of a column of blocks: its highest block with a map
/// colour, how high it is, and for water how deep.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Column {
    pub colour: u8,
    pub height: i32,
    pub depth: i32,
}

/// A column as the game's maps draw it (`MapItem.update`): lighter than
/// the one to its `north` when it stands higher, darker when lower; water
/// the darker the deeper.
pub fn shade([x, z]: [i32; 2], column: Column, north: i32) -> u8 {
    if column.colour == 0 {
        return VOID;
    }
    let odd = f64::from((x + z) & 1);
    let shade = if column.colour == WATER {
        match f64::from(column.depth) * 0.1 + odd * 0.2 {
            d if d < 0.5 => 2,
            d if d > 0.9 => 0,
            _ => 1,
        }
    } else {
        match f64::from(column.height - north) * 0.8 + (odd - 0.5) * 0.4 {
            d if d > 0.6 => 2,
            d if d < -0.6 => 0,
            _ => 1,
        }
    };
    column.colour * 4 + shade
}

/// A chunk's blocks on the map, from its columns, row by row, after the
/// row just north of it.
pub fn chunk_blocks(chunk: [i32; 2], columns: &[Column]) -> [u8; 256] {
    let [x, z] = chunk.map(|c| c * 16);
    std::array::from_fn(|i| {
        let at = [x + (i % 16) as i32, z + (i / 16) as i32];
        shade(at, columns[i + 16], columns[i].height)
    })
}

/// How large a block is on the phone, in its pixels.
const ZOOMS: [f64; 6] = [0.125, 0.25, 0.5, 1.0, 2.0, 4.0];

/// Where the phone looks on the map: the block in the middle, how close,
/// and whether it goes along with the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub centre: [f64; 2],
    zoom: usize,
    pub follow: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look {
            centre: [0.0; 2],
            zoom: 3,
            follow: true,
        }
    }
}

impl Look {
    /// Where block `spot` shows, on a map drawn in `area`.
    pub fn on_screen(&self, area: Rect, spot: [f64; 2]) -> [f32; 2] {
        let scale = ZOOMS[self.zoom];
        let at = |i: usize| {
            let middle = f64::from(area[i]) + f64::from(area[i + 2]) / 2.0;
            (middle + (spot[i] - self.centre[i]) * scale) as f32
        };
        [at(0), at(1)]
    }

    /// The block that shows at `at`.
    pub fn spot(&self, area: Rect, at: [f32; 2]) -> [f64; 2] {
        let scale = ZOOMS[self.zoom];
        let spot = |i: usize| {
            let middle = f64::from(area[i]) + f64::from(area[i + 2]) / 2.0;
            self.centre[i] + (f64::from(at[i]) - middle) / scale
        };
        [spot(0), spot(1)]
    }

    /// Moves the map so that `spot` shows at `at`.
    pub fn hold(&mut self, area: Rect, at: [f32; 2], spot: [f64; 2]) {
        let under = self.spot(area, at);
        for i in 0..2 {
            self.centre[i] += spot[i] - under[i];
        }
    }

    /// Closer, or farther: what shows at `at` stays there, but for a map
    /// that goes along with the player.
    pub fn zoom(&mut self, area: Rect, at: [f32; 2], closer: bool) {
        let spot = self.spot(area, at);
        self.zoom = if closer {
            (self.zoom + 1).min(ZOOMS.len() - 1)
        } else {
            self.zoom.saturating_sub(1)
        };
        if !self.follow {
            self.hold(area, at, spot);
        }
    }
}

/// The sheet's size, in cells: more than the phone ever shows, so that the
/// map moves a while before it is drawn again.
pub const SHEET: [u32; 2] = [256, 384];

/// A part of the map drawn in a texture: its first block, and how many
/// blocks wide each cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheet {
    origin: [i32; 2],
    step: i32,
}

impl Sheet {
    /// The sheet with what `look` shows in its middle.
    pub fn around(look: &Look) -> Sheet {
        let step = (1.0 / ZOOMS[look.zoom]).max(1.0) as i32;
        let origin = [0, 1].map(|i| {
            let middle = (look.centre[i] / f64::from(step)).floor() as i32;
            (middle - SHEET[i] as i32 / 2) * step
        });
        Sheet { origin, step }
    }

    /// Where it is drawn, for `look` on the map in `area`.
    pub fn rect(&self, look: &Look, area: Rect) -> Rect {
        let corner = |cells: [u32; 2]| {
            let spot =
                [0, 1].map(|i| f64::from(self.origin[i]) + cells[i] as f64 * self.step as f64);
            look.on_screen(area, spot)
        };
        let ([x0, y0], [x1, y1]) = (corner([0, 0]), corner(SHEET));
        [x0, y0, x1 - x0, y1 - y0]
    }

    /// Whether it shows all of what `look` does in `area`, each cell as
    /// large as it should be.
    pub fn covers(&self, look: &Look, area: Rect) -> bool {
        let [x, y, w, h] = self.rect(look, area);
        Sheet::around(look).step == self.step
            && x <= area[0]
            && y <= area[1]
            && x + w >= area[0] + area[2]
            && y + h >= area[1] + area[3]
    }

    /// The tiles it shows.
    pub fn tiles(&self) -> Vec<[i32; 2]> {
        let side = |i: usize| {
            let end = self.origin[i] + SHEET[i] as i32 * self.step - 1;
            self.origin[i].div_euclid(TILE)..=end.div_euclid(TILE)
        };
        side(1).flat_map(|z| side(0).map(move |x| [x, z])).collect()
    }

    /// Its pixels, each map colour as `colours` has it.
    pub fn paint<'a>(
        &self,
        tile: impl Fn([i32; 2]) -> Option<&'a Tile>,
        colours: &[[u8; 4]; 256],
    ) -> Vec<u8> {
        let [w, h] = SHEET;
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        let mut held: ([i32; 2], Option<&Tile>) = ([0, 0], tile([0, 0]));
        let mut block = |x: i32, z: i32| {
            let key = [x.div_euclid(TILE), z.div_euclid(TILE)];
            if held.0 != key {
                held = (key, tile(key));
            }
            held.1.map_or(UNSEEN, |t| t.at(x, z))
        };
        // Farther away, a cell is the mean of a few of its blocks.
        let samples: &[i32] = if self.step == 1 {
            &[0]
        } else {
            &[0, self.step / 2]
        };
        for row in 0..h as i32 {
            for column in 0..w as i32 {
                let x = self.origin[0] + column * self.step;
                let z = self.origin[1] + row * self.step;
                let (mut sum, mut seen) = ([0u32; 3], 0);
                for dz in samples {
                    for dx in samples {
                        let packed = block(x + dx, z + dz);
                        if packed != UNSEEN {
                            let colour = colours[usize::from(packed)];
                            (0..3).for_each(|i| sum[i] += u32::from(colour[i]));
                            seen += 1;
                        }
                    }
                }
                let [r, g, b] = if seen == 0 {
                    let cell = [x, z].map(|v| v.div_euclid(self.step).rem_euclid(16));
                    if cell == [8, 8] { DOT } else { PAPER }
                } else {
                    sum.map(|s| (s / seen) as u8)
                };
                pixels.extend([r, g, b, 255]);
            }
        }
        pixels
    }
}

/// Where the player never went: dark, with a dot now and then.
pub const PAPER: [u8; 3] = [0x1a, 0x1d, 0x26];
const DOT: [u8; 3] = [0x3a, 0x40, 0x50];

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = [10.0, 20.0, 160.0, 260.0];

    fn flat(colour: u8, height: i32) -> Column {
        Column {
            colour,
            height,
            depth: 0,
        }
    }

    #[test]
    fn slopes_and_depths_shade_the_map() {
        assert_eq!(shade([0, 0], flat(1, 70), 70), 5);
        assert_eq!(shade([0, 0], flat(1, 72), 70), 6);
        assert_eq!(shade([0, 0], flat(1, 68), 70), 4);
        // A step of one block already shows.
        assert_eq!(shade([0, 1], flat(1, 71), 70), 6);
        assert_eq!(shade([0, 0], flat(1, 69), 70), 4);
        let water = |depth| Column {
            colour: WATER,
            height: 63,
            depth,
        };
        assert_eq!(shade([0, 0], water(1), 0), WATER * 4 + 2);
        assert_eq!(shade([0, 0], water(7), 0), WATER * 4 + 1);
        assert_eq!(shade([0, 0], water(30), 0), WATER * 4);
        assert_eq!(shade([0, 0], flat(0, 0), 0), VOID);
    }

    #[test]
    fn a_chunk_goes_where_it_is_on_its_tile() {
        let mut columns = [flat(1, 64); 272];
        // A step up in the chunk's second row, and its first against the
        // row north of it.
        columns[..16].fill(flat(1, 70));
        columns[32..].fill(flat(1, 90));
        let blocks = chunk_blocks([-1, 17], &columns);
        assert_eq!([blocks[0], blocks[16], blocks[32]], [4, 6, 5]);

        assert_eq!(tile_of([-1, 17]), [-1, 1]);
        let mut tile = Tile::default();
        assert!(tile.draw([-1, 17], &blocks));
        assert!(!tile.draw([-1, 17], &blocks));
        assert_eq!(tile.at(-16, 272), 4);
        assert_eq!(tile.at(-1, 287), 5);
        assert_eq!(tile.at(-17, 272), UNSEEN);
        assert_eq!(tile.at(-1, 288), UNSEEN);
    }

    #[test]
    fn tiles_are_read_back_and_bad_files_refused() {
        let mut tile = Tile::default();
        tile.draw([3, 3], &[49; 256]);
        let file = tile.write();
        assert!(file.len() < 500, "{} bytes", file.len());
        assert_eq!(Tile::read(&file), Some(tile));
        assert_eq!(Tile::read(&file[..file.len() / 2]), None);
        assert_eq!(Tile::read(&[]), None);
        assert_eq!(Tile::read(&[VERSION + 1, 0]), None);
        let mut longer = vec![VERSION];
        longer.extend(compress_to_vec(&vec![1; BLOCKS + 1], 6));
        assert_eq!(Tile::read(&longer), None);
    }

    #[test]
    fn the_map_follows_the_mouse() {
        let mut look = Look {
            centre: [100.0, -50.0],
            ..Look::default()
        };
        assert_eq!(look.on_screen(AREA, [100.0, -50.0]), [90.0, 150.0]);
        let at = [30.0, 200.0];
        let spot = look.spot(AREA, at);
        assert_eq!(spot, [40.0, 0.0]);
        look.hold(AREA, [50.0, 190.0], spot);
        assert_eq!(look.on_screen(AREA, spot), [50.0, 190.0]);

        // The wheel keeps what is under the mouse...
        look.follow = false;
        for closer in [true, true, true, false, false, false, false, false, false] {
            let spot = look.spot(AREA, at);
            look.zoom(AREA, at, closer);
            let [x, y] = look.on_screen(AREA, spot);
            assert!((x - at[0]).abs() < 0.01 && (y - at[1]).abs() < 0.01);
        }
        // ...but the player stays in the middle while followed.
        look.follow = true;
        let centre = look.centre;
        look.zoom(AREA, at, true);
        assert_eq!(look.centre, centre);
    }

    #[test]
    fn a_sheet_covers_the_phone_at_every_zoom() {
        let mut look = Look {
            centre: [-1234.5, 987.6],
            ..Look::default()
        };
        (0..9).for_each(|_| look.zoom(AREA, [0.0; 2], false));
        for _ in 0..ZOOMS.len() {
            let sheet = Sheet::around(&look);
            assert!(sheet.covers(&look, AREA));
            let [x, _, w, _] = sheet.rect(&look, AREA);
            assert!((w - 256.0 * ZOOMS[look.zoom].max(1.0) as f32).abs() < 0.01);
            assert!(x <= AREA[0]);
            let mut away = look;
            away.centre[0] += 200.0 / ZOOMS[look.zoom].min(1.0);
            assert!(!sheet.covers(&away, AREA));
            look.zoom(AREA, [0.0; 2], true);
            assert!(sheet.step == 1 || !sheet.covers(&look, AREA));
        }
    }

    #[test]
    fn only_what_was_seen_is_painted() {
        let mut colours = [[0; 4]; 256];
        colours[5] = [10, 200, 30, 255];
        let mut tile = Tile::default();
        tile.draw([0, 0], &[5; 256]);
        let mut look = Look::default();
        let pixel = |look: &Look, x: i32, z: i32| {
            let sheet = Sheet::around(look);
            assert!(sheet.tiles().contains(&[0, 0]));
            let pixels = sheet.paint(|key| (key == [0, 0]).then_some(&tile), &colours);
            assert_eq!(pixels.len(), (SHEET[0] * SHEET[1] * 4) as usize);
            let [cx, cz] = [x - sheet.origin[0], z - sheet.origin[1]].map(|v| v / sheet.step);
            let i = ((cz * SHEET[0] as i32 + cx) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        assert_eq!(pixel(&look, 15, 15), [10, 200, 30]);
        assert_eq!(pixel(&look, 16, 15), PAPER);
        assert_eq!(pixel(&look, -1, 0), PAPER);
        (0..3).for_each(|_| look.zoom(AREA, [0.0; 2], false));
        assert_eq!(pixel(&look, 15, 15), [10, 200, 30]);
        assert_eq!(pixel(&look, 16, 15), PAPER);
    }
}
