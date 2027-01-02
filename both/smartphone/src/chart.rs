//! The land the player sees, put on their map (`map`) as they go: a few
//! chunks a tick around them, nearest first. Its tiles are kept on the
//! player's disk, in `horizon-mod-data/smartphone/maps/<world>/<player>/`,
//! read and written on a thread of their own.
use crate::map::{self, Column, Sheet, Tile};
use mod_api::{ChunkDeltaCursor, ClientHost, Heightmap, HostBlockStates, LevelRef};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How far the player sees land for their map, in chunks: what a map of
/// the game shows around them.
const SIGHT: i32 = 8;
/// Chunks drawn in a tick, at most.
const CHUNKS: usize = 2;
/// The chunks that changed are asked for every this many ticks.
const NEWS_EVERY: u32 = 4;
/// A chunk that keeps changing is drawn again at most this often.
const AGAIN: Duration = Duration::from_secs(3);
/// What was drawn goes to the disk this often.
const SAVE_EVERY: Duration = Duration::from_secs(30);
/// Tiles kept in memory, 64 KB each: twice what the phone shows at once.
const KEPT: usize = 128;
/// Under glass and the like, the map shows what is at most this far below.
const THROUGH: i32 = 48;

/// Whether the map works where the player is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Signal {
    /// Nothing known of the world yet.
    #[default]
    Searching,
    On,
    /// Under a roof of bedrock: the Nether.
    Lost,
}

/// A tile in memory; None while the disk has none.
struct Kept {
    tile: Option<Tile>,
    unsaved: bool,
    used: u32,
}

/// Whose map it is, and of where.
#[derive(Clone, Debug, PartialEq)]
struct Home {
    world: u128,
    player: u128,
    dimension: String,
}

#[derive(Default)]
pub struct Chart {
    pub signal: Signal,
    /// The map changed since this was last taken.
    pub changed: bool,
    home: Option<Home>,
    folder: PathBuf,
    level: Option<LevelRef>,
    cursor: Option<ChunkDeltaCursor>,
    /// The chunks to draw, and those that wait for the one north of them.
    due: HashSet<[i32; 2]>,
    waiting: HashSet<[i32; 2]>,
    drawn: HashMap<[i32; 2], Instant>,
    tiles: HashMap<[i32; 2], Kept>,
    asked: HashSet<[i32; 2]>,
    disk: Option<Disk>,
    saved: Option<Instant>,
    ticks: u32,
}

impl Chart {
    /// Every tick: draws what came into sight, in the `world` the server
    /// named.
    pub fn tick(&mut self, host: &dyn ClientHost, world: Option<u128>) {
        self.ticks = self.ticks.wrapping_add(1);
        self.take_read();
        let place = || {
            let player = host.local_player()?;
            let home = Home {
                world: world?,
                player: player.uuid(),
                dimension: player.dimension(host)?.to_string(),
            };
            let level = host.client_session().client_level()?;
            Some((home, level, player.entity().position(host)?))
        };
        let Some((home, level, at)) = place() else {
            return;
        };
        if self.home.as_ref() != Some(&home) {
            self.move_to(home, &host.instance_dir());
        }
        if self.level != Some(level) {
            self.level = Some(level);
            self.cursor = None;
            let roofed = level.dimension_type(host).is_none_or(|d| d.has_ceiling);
            self.signal = if roofed { Signal::Lost } else { Signal::On };
        }
        if self.signal != Signal::On {
            return;
        }
        if self.ticks.is_multiple_of(NEWS_EVERY) {
            self.news(host, level);
        }
        let centre = [at[0], at[2]].map(|v| (v.floor() as i32) >> 4);
        for _ in 0..CHUNKS {
            let Some(chunk) = self.next(centre) else {
                break;
            };
            self.draw(host, level, chunk);
        }
        if self.saved.is_none_or(|t| t.elapsed() >= SAVE_EVERY) {
            self.save();
        }
    }

    /// The chunks that came, changed or went since last time.
    fn news(&mut self, host: &dyn ClientHost, level: LevelRef) {
        let Some(news) = host.level_chunk_deltas(level, self.cursor) else {
            return;
        };
        if news.full {
            self.due.clear();
            self.waiting.clear();
            self.drawn.clear();
        }
        self.cursor = Some(news.cursor);
        for chunk in news.changes {
            let [x, z] = chunk.pos;
            if chunk.loaded {
                self.due.insert([x, z]);
                if self.waiting.remove(&[x, z + 1]) {
                    self.due.insert([x, z + 1]);
                }
            } else {
                self.due.remove(&[x, z]);
                self.waiting.remove(&[x, z]);
                self.drawn.remove(&[x, z]);
            }
        }
    }

    /// The nearest chunk to draw, its tile at hand.
    fn next(&mut self, centre: [i32; 2]) -> Option<[i32; 2]> {
        let away = |c: &[i32; 2]| (c[0] - centre[0]).pow(2) + (c[1] - centre[1]).pow(2);
        let drawn = &self.drawn;
        let ready = |c: &&[i32; 2]| drawn.get(*c).is_none_or(|t| t.elapsed() >= AGAIN);
        let near = self.due.iter().filter(|c| away(c) <= SIGHT * SIGHT);
        let chunk = *near.filter(ready).min_by_key(|c| away(c))?;
        self.want(map::tile_of(chunk)).then_some(chunk)
    }

    fn draw(&mut self, host: &dyn ClientHost, level: LevelRef, chunk: [i32; 2]) {
        self.due.remove(&chunk);
        let Some(columns) = columns(host, level, chunk) else {
            self.waiting.insert(chunk);
            return;
        };
        self.drawn.insert(chunk, Instant::now());
        let Some(kept) = self.tiles.get_mut(&map::tile_of(chunk)) else {
            return;
        };
        let tile = kept.tile.get_or_insert_default();
        if tile.draw(chunk, &map::chunk_blocks(chunk, &columns)) {
            kept.unsaved = true;
            self.changed = true;
        }
    }

    /// `sheet`'s pixels. Its tiles not at hand are asked for: the map
    /// changes once they are.
    pub fn paint(&mut self, sheet: &Sheet, colours: &[[u8; 4]; 256]) -> Vec<u8> {
        for tile in sheet.tiles() {
            self.want(tile);
        }
        sheet.paint(|key| self.tiles.get(&key)?.tile.as_ref(), colours)
    }

    /// Whether tile `key` is at hand; asks the disk for it otherwise.
    fn want(&mut self, key: [i32; 2]) -> bool {
        if let Some(kept) = self.tiles.get_mut(&key) {
            kept.used = self.ticks;
            return true;
        }
        if self.home.is_some() && self.asked.insert(key) {
            let file = self.file(key);
            self.disk().send(Job::Read(key, file));
        }
        false
    }

    /// The tiles the disk read since last time.
    fn take_read(&mut self) {
        let Some(disk) = &self.disk else {
            return;
        };
        let read: Vec<_> = disk.read.try_iter().collect();
        for (key, file, tile) in read {
            // Of another dimension, left since.
            if !self.asked.contains(&key) || file != self.file(key) {
                continue;
            }
            self.asked.remove(&key);
            self.changed |= tile.is_some();
            let kept = Kept {
                tile,
                unsaved: false,
                used: self.ticks,
            };
            self.tiles.insert(key, kept);
        }
        while self.tiles.len() > KEPT {
            let idle = self.tiles.iter().filter(|(_, k)| !k.unsaved);
            let Some(&oldest) = idle.min_by_key(|(_, k)| k.used).map(|(key, _)| key) else {
                break;
            };
            self.tiles.remove(&oldest);
        }
    }

    fn file(&self, [x, z]: [i32; 2]) -> PathBuf {
        self.folder.join(format!("{x}.{z}.map"))
    }

    fn disk(&mut self) -> &Disk {
        self.disk.get_or_insert_with(Disk::start)
    }

    /// What was drawn goes to the disk.
    fn save(&mut self) {
        self.saved = Some(Instant::now());
        let unsaved = self.tiles.iter_mut().filter(|(_, k)| k.unsaved);
        let tiles: Vec<_> = unsaved
            .filter_map(|(&key, kept)| {
                kept.unsaved = false;
                Some((key, kept.tile.clone()?))
            })
            .collect();
        for (key, tile) in tiles {
            let file = self.file(key);
            self.disk().send(Job::Write(file, tile));
        }
    }

    fn move_to(&mut self, home: Home, game: &Path) {
        self.save();
        let dimension: String = home
            .dimension
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        *self = Chart {
            folder: game
                .join("horizon-mod-data/smartphone/maps")
                .join(format!("{:032x}", home.world))
                .join(format!("{:032x}", home.player))
                .join(dimension),
            home: Some(home),
            disk: self.disk.take(),
            saved: self.saved,
            changed: true,
            ..Chart::default()
        };
    }

    /// Left the server: everything is on the disk once this returns.
    pub fn close(&mut self) {
        self.save();
        if let Some(disk) = self.disk.take() {
            disk.finish();
        }
        *self = Chart::default();
    }
}

/// The columns of `chunk` after those just north of it, as
/// `map::chunk_blocks` takes them; None while one of the two isn't there.
fn columns(host: &dyn ClientHost, level: LevelRef, [x, z]: [i32; 2]) -> Option<Vec<Column>> {
    let places: Vec<(i32, i32)> = (-1..16)
        .flat_map(|row| (0..16).map(move |column| (x * 16 + column, z * 16 + row)))
        .collect();
    let tops = host
        .client_surface_columns(&places, Heightmap::WorldSurface)
        .ok()?;
    let states = host.block_states();
    let mut columns = Vec::with_capacity(places.len());
    for (top, &(x, z)) in tops.iter().zip(&places) {
        let top = top.as_ref()?;
        let colour = |state| states.map_color(state).unwrap_or(0);
        let mut column = Column {
            colour: colour(top.block),
            height: top.height - 1,
            depth: 0,
        };
        // Nothing to draw (glass, a torch): what is under it.
        for y in (top.height - THROUGH..top.height - 1).rev() {
            if column.colour != 0 {
                break;
            }
            let Some(state) = level.block_state(host, [x, y, z]) else {
                break;
            };
            column.colour = colour(state);
            column.height = y;
        }
        columns.push(column);
    }
    let water: Vec<usize> = (0..columns.len())
        .filter(|&i| columns[i].colour == map::WATER)
        .collect();
    if !water.is_empty() {
        let places: Vec<_> = water.iter().map(|&i| places[i]).collect();
        let floors = host
            .client_surface_heights(&places, Heightmap::OceanFloor)
            .ok()?;
        for (i, floor) in water.into_iter().zip(floors) {
            columns[i].depth = columns[i].height + 1 - floor?;
        }
    }
    Some(columns)
}

enum Job {
    Read([i32; 2], PathBuf),
    Write(PathBuf, Tile),
}

/// The thread that reads and writes the tiles, in order.
struct Disk {
    jobs: Sender<Job>,
    read: Receiver<([i32; 2], PathBuf, Option<Tile>)>,
    thread: Option<JoinHandle<()>>,
}

impl Disk {
    fn start() -> Disk {
        let (jobs, todo) = mpsc::channel();
        let (done, read) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("smartphone map".into())
            .spawn(move || {
                for job in todo {
                    match job {
                        Job::Read(key, file) => {
                            let tile = std::fs::read(&file).ok().and_then(|f| Tile::read(&f));
                            let _ = done.send((key, file, tile));
                        }
                        Job::Write(file, tile) => {
                            if let Err(e) = write(&file, &tile.write()) {
                                log::warn!("smartphone: writing {}: {e}", file.display());
                            }
                        }
                    }
                }
            });
        if let Err(e) = &thread {
            log::warn!("smartphone: no map: {e}");
        }
        Disk {
            jobs,
            read,
            thread: thread.ok(),
        }
    }

    fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    fn finish(self) {
        drop(self.jobs);
        if let Some(thread) = self.thread {
            let _ = thread.join();
        }
    }
}

/// Writes `file` through a temporary one: never half of it.
fn write(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let temporary = file.with_extension("tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(temporary, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(game: &Path, dimension: &str) -> Chart {
        let mut chart = Chart::default();
        let home = Home {
            world: 1,
            player: 2,
            dimension: dimension.into(),
        };
        chart.move_to(home, game);
        chart
    }

    /// Waits for the disk to have read `key`.
    fn read(chart: &mut Chart, key: [i32; 2]) {
        for _ in 0..500 {
            if chart.want(key) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
            chart.take_read();
        }
        panic!("{key:?} never came");
    }

    #[test]
    fn the_map_outlives_the_game() {
        let game = std::env::temp_dir().join(format!("smartphone-map-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&game);
        let mut first = chart(&game, "minecraft:overworld");
        read(&mut first, [0, -1]);
        let kept = first.tiles.get_mut(&[0, -1]).unwrap();
        assert_eq!(kept.tile, None, "nothing seen yet");
        kept.tile.get_or_insert_default().draw([0, -1], &[9; 256]);
        kept.unsaved = true;
        let drawn = kept.tile.clone();
        first.close();
        assert!(first.home.is_none());

        let mut again = chart(&game, "minecraft:overworld");
        read(&mut again, [0, -1]);
        assert_eq!(again.tiles[&[0, -1]].tile, drawn);
        assert!(again.changed);
        let mut end = chart(&game, "../the end");
        read(&mut end, [0, -1]);
        assert_eq!(end.tiles[&[0, -1]].tile, None);
        assert!(end.folder.ends_with("___the_end"));
        again.close();
        end.close();
        let _ = std::fs::remove_dir_all(game);
    }

    #[test]
    fn the_nearest_chunk_in_sight_is_drawn_first() {
        let game = std::env::temp_dir().join("smartphone-map-none");
        let mut chart = chart(&game, "minecraft:overworld");
        chart.due.extend([[5, 5], [1, 2], [40, 0], [-2, 3]]);
        read(&mut chart, [0, 0]);
        read(&mut chart, [-1, 0]);
        assert_eq!(chart.next([0, 0]), Some([1, 2]));
        chart.drawn.insert([1, 2], Instant::now());
        assert_eq!(chart.next([0, 0]), Some([-2, 3]));
        chart.due.remove(&[-2, 3]);
        assert_eq!(chart.next([0, 0]), Some([5, 5]));
        chart.due.remove(&[5, 5]);
        assert_eq!(chart.next([0, 0]), None);
        chart.close();
    }
}
