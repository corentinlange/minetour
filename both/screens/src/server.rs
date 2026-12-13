//! The server's side: it joins screen blocks into screens as they are
//! placed and broken, works out what live screens show, opens the menu and
//! keeps the settings players choose. The server alone writes the blocks'
//! data; players' games draw what it sent them.

use crate::plane::{self, Dir, Facing};
use crate::proto;
use crate::screen::{Block, Row, Settings, Show, View, vote};
use mod_api::{
    BlockClick, BlockEntityTickEvent, BlockEntityTickReply, Hand, Host, LevelRef, PayloadBytes,
    PayloadId, PlayerRef, ServerHost, Text,
};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

pub const BLOCK: &str = "screens:screen";
/// The most blocks of one wall joined up at once.
const MAX_WALL: usize = 512;
/// Live screens work out what they show once a second.
const EVERY: u64 = 20;

/// Server ticks since it started.
pub static TICKS: AtomicU64 = AtomicU64::new(0);

/// Something to do to a level's screens at the end of its tick, where its
/// blocks can be written.
enum Job {
    /// A screen block was placed or broken there.
    Changed([i32; 3], Facing),
    /// New settings for the screen of the block there.
    Settings([i32; 3], Settings),
    /// A dye on the screen of the block there: its background, or its ink.
    Dye([i32; 3], u32, bool),
}

#[derive(Default)]
pub struct Server {
    jobs: Vec<(&'static str, Job)>,
    /// The screen each player last opened the menu of, the one they may change.
    opened: HashMap<u128, (&'static str, [i32; 3])>,
}

/// How the screen block at `pos` is turned; None when there is none.
pub fn facing_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Facing> {
    if level.block(host, pos)? != host.block_key(BLOCK)? {
        return None;
    }
    let dir = |key| {
        level
            .block_property(host, pos, key)
            .and_then(|d| Dir::parse(&d))
    };
    Some(Facing::new(
        dir("facing")?,
        dir("top").unwrap_or(Dir::North),
    ))
}

fn read(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Block {
    host.block_entity(level, pos)
        .and_then(|e| e.data(host))
        .map(|data| Block::read(&data))
        .unwrap_or_default()
}

fn write(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &Block) {
    if let Some(entity) = host.block_entity(level, pos)
        && let Err(e) = entity.replace_data(host, block.write())
    {
        log::warn!("screens: writing the screen at {pos:?}: {e:?}");
    }
}

impl Server {
    /// A screen block was placed or broken (`on_block_state_change`).
    pub fn changed(&mut self, dimension: &'static str, pos: [i32; 3], facing: Facing) {
        self.jobs.push((dimension, Job::Changed(pos, facing)));
    }

    /// The end of a level's tick: what was asked of its screens is done.
    pub fn level_ticked(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let mut jobs = Vec::new();
        self.jobs.retain_mut(|(dimension, job)| {
            if host.level(dimension) == Some(level) {
                jobs.push(std::mem::replace(job, Job::Dye([0; 3], 0, false)));
                false
            } else {
                // A level that's gone keeps nothing waiting.
                host.level(dimension).is_some()
            }
        });
        let mut done = HashSet::new();
        for job in jobs {
            match job {
                Job::Changed(pos, facing) => {
                    // The block itself if it is there, else what was beside it.
                    let mut seeds = vec![pos];
                    seeds.extend(facing.beside(pos));
                    for seed in seeds {
                        if !done.contains(&seed) {
                            join(host, level, seed, facing, &mut done);
                        }
                    }
                }
                Job::Settings(pos, settings) => {
                    change(host, level, pos, |s| *s = settings.clone());
                }
                Job::Dye(pos, rgb, ink) => change(host, level, pos, |s| {
                    if ink {
                        s.ink = rgb;
                    } else {
                        s.background = rgb;
                    }
                }),
            }
        }
    }

    /// A player right clicked a screen block (`right_click_block`): the
    /// menu, or a dye's colour. True when the click was the screen's.
    pub fn clicked(&mut self, host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
        let dimension = click.dimension.key().id();
        let Some(level) = host.level(dimension) else {
            return false;
        };
        let Some(player) = host.player(click.player) else {
            return false;
        };
        match what_it_does(&*host, level, click) {
            Some(Use::Menu) => {
                self.open(host, player, dimension, level, click.pos);
                true
            }
            Some(Use::Dye(rgb, ink)) => {
                self.jobs.push((dimension, Job::Dye(click.pos, rgb, ink)));
                true
            }
            None => false,
        }
    }

    fn open(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        dimension: &'static str,
        level: LevelRef,
        pos: [i32; 3],
    ) {
        let block = read(&*host, level, pos);
        let open = proto::Open {
            pos,
            width: block.width as u8,
            height: block.height as u8,
            settings: block.settings,
            boards: crate::boards::list(),
        };
        let id = PayloadId(proto::OPEN.into());
        match player.send_payload(host, &id, PayloadBytes(open.write())) {
            Ok(_) => {
                self.opened.insert(player.uuid(), (dimension, pos));
            }
            Err(e) => log::warn!("screens: opening the menu: {e:?}"),
        }
    }

    /// A player's new settings, for the screen whose menu they opened last.
    pub fn save(&mut self, host: &dyn ServerHost, player: PlayerRef, save: proto::Save) {
        let Some(&(dimension, pos)) = self.opened.get(&player.uuid()) else {
            return;
        };
        if pos != save.pos || player.level(host) != host.level(dimension) {
            return;
        }
        let job = Job::Settings(pos, save.settings.tidy());
        self.jobs.push((dimension, job));
    }

    pub fn left(&mut self, player: u128) {
        self.opened.remove(&player);
    }
}

/// What a right click on a block does to a screen.
pub enum Use {
    Menu,
    /// A dye's colour: on the background, or with sneak on the text.
    Dye(u32, bool),
}

/// What `click` does, on either side: a click with a screen in hand places
/// it, one sneaking with anything but a dye does what it would anywhere.
pub fn what_it_does(host: &dyn Host, level: LevelRef, click: &BlockClick<'_>) -> Option<Use> {
    if click.hand != Hand::Main {
        return None;
    }
    facing_at(host, level, click.pos)?;
    let sneaking = host
        .player(click.player)
        .and_then(|p| p.is_secondary_use_active(host))
        .unwrap_or(false);
    let item = click.stack.map(|s| s.item());
    let key = |id: &str| {
        mod_api::Identifier::parse(id)
            .ok()
            .and_then(|id| host.item_key(&id))
    };
    if item.is_some() && item == key(BLOCK) {
        return None;
    }
    if let Some(item) = item {
        for (i, dye) in crate::screen::DYES.iter().enumerate() {
            if key(&format!("minecraft:{dye}_dye")) == Some(item) {
                return Some(Use::Dye(crate::screen::COLOURS[i + 1].1, sneaking));
            }
        }
    }
    (!sneaking).then_some(Use::Menu)
}

/// Joins the blocks of the wall `seed` is on, as screens, and writes each
/// block where it is in which.
fn join(
    host: &mut dyn ServerHost,
    level: LevelRef,
    seed: [i32; 3],
    facing: Facing,
    done: &mut HashSet<[i32; 3]>,
) {
    let mut cells = HashMap::new();
    let mut queue = vec![seed];
    while let Some(pos) = queue.pop() {
        if cells.len() >= MAX_WALL || done.contains(&pos) {
            continue;
        }
        if facing_at(&*host, level, pos) != Some(facing) {
            continue;
        }
        done.insert(pos);
        let (u, v, _) = facing.place(pos);
        cells.insert((u, v), pos);
        queue.extend(facing.beside(pos));
    }
    for (rect, members) in plane::screens(&cells) {
        let old: Vec<Block> = members
            .iter()
            .map(|(pos, _, _)| read(&*host, level, *pos))
            .collect();
        let settings = vote(old.iter().map(|b| &b.settings));
        for ((pos, col, row), old) in members.into_iter().zip(old) {
            let new = Block {
                width: rect.width,
                height: rect.height,
                col,
                row,
                settings: settings.clone(),
                view: None,
            };
            let same = Block {
                view: None,
                ..old.clone()
            } == new;
            if !same {
                write(host, level, pos, &new);
            }
        }
    }
}

/// Changes the settings of every block of the screen the block at `pos` is in.
fn change(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    change: impl Fn(&mut Settings),
) {
    let Some(facing) = facing_at(&*host, level, pos) else {
        return;
    };
    let block = read(&*host, level, pos);
    let origin = facing.cell(pos, -block.col, -block.row);
    for row in 0..block.height {
        for col in 0..block.width {
            let at = facing.cell(origin, col, row);
            if facing_at(&*host, level, at) != Some(facing) {
                continue;
            }
            let mut b = read(&*host, level, at);
            let place = (b.width, b.height, b.col, b.row);
            if place != (block.width, block.height, col, row) {
                continue;
            }
            change(&mut b.settings);
            b.view = None;
            write(host, level, at, &b);
        }
    }
}

/// A tick of a screen block: the top-left block of a live screen works out
/// what it shows, once a second or at once when it has nothing yet, and
/// sends it when it changed.
pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let mut block = Block::read(&event.entity.nbt);
    let [x, y, z] = event.pos;
    // Not all on the same tick.
    let turn = (i64::from(x) * 31 + i64::from(y) * 17 + i64::from(z) * 7).rem_euclid(EVERY as i64);
    let due =
        block.view.is_none() || (TICKS.load(Ordering::Relaxed) + turn as u64).is_multiple_of(EVERY);
    if !block.is_origin() || !block.settings.show.live() || !due {
        *event.reply = BlockEntityTickReply::Unchanged;
        return;
    }
    let view = work_out(&*host, &block.settings);
    if block.view.as_ref() == Some(&view) {
        *event.reply = BlockEntityTickReply::Unchanged;
        return;
    }
    block.view = Some(view);
    event.entity.nbt = block.write();
    host.block_entity_sync(event.pos);
}

/// What a live screen shows now.
fn work_out(host: &dyn ServerHost, settings: &Settings) -> View {
    match settings.show {
        Show::Board => match crate::boards::top(host, &settings.board) {
            Some((title, rows)) => View { title, rows },
            None => View::default(),
        },
        _ => {
            let mut names: Vec<String> = host
                .players()
                .server_players()
                .into_iter()
                .filter(|p| p.is_fake(host) != Some(true))
                .filter_map(|p| p.name(host))
                .collect();
            names.sort_by_key(|n| n.to_lowercase());
            names.truncate(100);
            View {
                title: String::new(),
                rows: names
                    .into_iter()
                    .map(|name| Row {
                        name,
                        text: String::new(),
                        value: 0,
                    })
                    .collect(),
            }
        }
    }
}

/// `/screens essai`: the trial leaderboards on or off.
pub fn trial(host: &mut dyn ServerHost, player: Option<PlayerRef>) {
    let answer = if crate::boards::toggle_trial() {
        "Classements d'essai ajoutés : choisis-les dans le menu d'un écran."
    } else {
        "Classements d'essai retirés."
    };
    match player {
        Some(p) => {
            let _ = p.tell(host, Text::literal(answer));
        }
        None => log::info!("screens: {answer}"),
    }
}
