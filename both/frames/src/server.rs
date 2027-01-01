//! The server's side. It keeps each display's settings and what its link
//! gave in the block (so they last and reach every player), loads links,
//! plays videos for the players who see them, and opens menus and
//! remotes. It alone writes the blocks; players' games draw what it sent.
//!
//! A display's block entity ticks; the server notes it, and at the end of
//! its level's tick, where blocks may be written, does what it needs: a
//! link to load, a video to start or stop, a menu's settings to keep.

use crate::cache::Cache;
use crate::card;
use crate::config::Config;
use crate::decode::{Frame, NoStart, Player};
use crate::display::{Display, Kind, Media, MediaKind, Settings, clock};
use crate::facing::{Dir, Facing};
use crate::geometry::{self, Mount};
use crate::media::{self, Content, Loader, Request, Start, Video, media_id};
use crate::proto::{self, Action};
use crate::resume::{self, Retries};
use crate::{slots, voice};
use mod_api::{
    BlockClick, BlockEntityTickEvent, BlockEntityTickReply, BlockUpdateFlags, ClipBlock, ClipFluid,
    Compound, Hand, Host, Identifier, ItemStack, LevelRef, PayloadBytes, PayloadId, PlayerRef,
    ServerHost, Tag, Text,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

pub const REMOTE: &str = "frames:remote";
/// Players this close see a display's video: it plays while one is there.
const NEAR: f64 = 64.0;
/// A search's answer, and for whom.
type Answer = (u128, proto::Found);

/// Searches on YouTube at once, for every player.
const SEARCHES_AT_ONCE: usize = 4;
/// How far a remote reaches its display.
const REMOTE_REACH: f64 = 48.0;
/// How far a display can be looked at for `/cadres test`.
const TEST_REACH: f64 = 32.0;
/// What a still picture's bytes in the server's memory may weigh.
const PICTURES_BYTES: usize = 64 << 20;
/// What the server sends of still pictures each tick, at most.
const PIECES_PER_TICK: usize = 1 << 20;
/// The last frames of stopped videos kept, at most.
const STILLS: usize = 32;
const LOADING: &str = "Chargement…";

/// Server ticks since it started.
pub static TICKS: AtomicU64 = AtomicU64::new(0);

fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

/// A display: its level and where it is.
type Key = (String, [i32; 3]);

/// A video started, or why not.
type Started = (Start, Result<Player, NoStart>);

enum Job {
    Save(Settings),
    Control(Action),
}

/// A video playing on a display.
struct Session {
    id: u64,
    player: Player,
    sound: Option<voice::Sound>,
    /// When its position was last written in the block.
    written: Instant,
    /// The last frame sent.
    last: Option<Frame>,
}

/// The last frame of a video that stopped, for who comes before it.
struct Still {
    id: u64,
    frame: Frame,
    at: Instant,
}

impl Session {
    /// Whether its sound stopped before its end.
    fn cut(&self) -> bool {
        self.sound.as_ref().is_some_and(|s| voice::cut(s.channel))
    }
}

/// A player's menu or remote, open on a display: what they may change.
struct Opened {
    key: Key,
    at: Instant,
}

/// The videos a player shows, as they said last.
struct Watching {
    dimension: String,
    displays: Vec<([i32; 3], u8)>,
    at: Instant,
}

/// What the server runs once started.
struct Running {
    config: Config,
    cache: Arc<Cache>,
    loader: Loader,
}

pub struct Server {
    running: Option<Running>,
    /// The level ticking now: its block entities' ticks are its.
    level: Option<&'static str>,
    ticked: Vec<(&'static str, [i32; 3], Display)>,
    /// When each display last ticked.
    seen: HashMap<Key, u64>,
    jobs: Vec<(Key, Job)>,
    loading: HashSet<(Key, u64)>,
    /// Links loaded for displays of other levels, kept for their tick.
    loaded: Vec<(Request, media::Loaded)>,
    contents: HashMap<u64, (Content, Instant)>,
    sessions: HashMap<Key, Session>,
    stills: HashMap<Key, Still>,
    starting: HashSet<Key>,
    /// The displays whose link or video failed.
    retries: Retries,
    started: (Sender<Started>, Receiver<Started>),
    /// Videos started for displays of other levels, kept for their tick.
    begun: Vec<Started>,
    opened: HashMap<u128, Opened>,
    watching: HashMap<u128, Watching>,
    /// When each player last changed a link.
    changed: HashMap<u128, Instant>,
    /// Pieces of pictures, and stills, on their way: to whom, the channel
    /// and the message.
    outbox: VecDeque<(u128, &'static str, Vec<u8>)>,
    /// What each player was sent, and when: not again too soon.
    sent: HashMap<(u128, u64), Instant>,
    /// The players whose search runs, and what they get back.
    searching: HashSet<u128>,
    found: (Sender<Answer>, Receiver<Answer>),
}

impl Default for Server {
    fn default() -> Server {
        Server {
            running: None,
            level: None,
            ticked: Vec::new(),
            seen: HashMap::new(),
            jobs: Vec::new(),
            loading: HashSet::new(),
            loaded: Vec::new(),
            contents: HashMap::new(),
            sessions: HashMap::new(),
            stills: HashMap::new(),
            starting: HashSet::new(),
            retries: Retries::default(),
            started: mpsc::channel(),
            begun: Vec::new(),
            opened: HashMap::new(),
            watching: HashMap::new(),
            changed: HashMap::new(),
            outbox: VecDeque::new(),
            sent: HashMap::new(),
            searching: HashSet::new(),
            found: mpsc::channel(),
        }
    }
}

/// The kind of display the block at `pos` is; None for any other block.
pub fn kind_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Kind> {
    let block = level.block(host, pos)?;
    Kind::ALL.into_iter().find(|kind| {
        Identifier::parse(kind.block())
            .ok()
            .and_then(|id| host.block_key(id.to_string().as_str()))
            == Some(block)
    })
}

/// How the display at `pos` is turned, and a television's stand.
pub fn facing_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> (Facing, Mount) {
    let property = |key| level.block_property(host, pos, key);
    let dir = |key| property(key).and_then(|d| Dir::parse(&d));
    let facing = Facing::new(
        dir("facing").unwrap_or(Dir::North),
        dir("top").unwrap_or(Dir::North),
    );
    let mount = Mount::parse(&property("mount").unwrap_or_default());
    (facing, mount)
}

fn read(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Display> {
    let kind = kind_at(host, level, pos)?;
    let data = host.block_entity(level, pos)?.data(host)?;
    Some(Display::read(&data, kind))
}

fn write(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], display: &Display) {
    if let Some(entity) = host.block_entity(level, pos)
        && let Err(e) = entity.replace_data(host, display.write())
    {
        log::warn!("frames: writing the display at {pos:?}: {e:?}");
    }
}

fn send(host: &mut dyn ServerHost, player: PlayerRef, id: &str, bytes: Vec<u8>) {
    if let Err(e) = player.send_payload(host, &PayloadId(id.into()), PayloadBytes(bytes)) {
        log::debug!("frames: sending {id}: {e:?}");
    }
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.action_bar(host, Text::literal(line));
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Where the picture of the display at `pos` is, in the world.
fn picture_at(display: &Display, pos: [i32; 3], facing: Facing, mount: Mount) -> [f64; 3] {
    let centre = facing.apply(geometry::place(display, mount).centre);
    [0, 1, 2].map(|i| f64::from(pos[i]) + f64::from(centre[i]))
}

/// Where the sound of the display at `pos` comes from: a projector's from
/// the projector, the others' from their picture.
fn sound_at(display: &Display, pos: [i32; 3], facing: Facing, mount: Mount) -> [f64; 3] {
    if display.kind == Kind::Projector {
        pos.map(|n| f64::from(n) + 0.5)
    } else {
        picture_at(display, pos, facing, mount)
    }
}

/// A projector's lamp: on while it shows something, its lens lit and its
/// light given off.
fn light(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], on: bool) {
    let value = if on { "true" } else { "false" };
    if level
        .block_property(&*host, pos, "lit")
        .is_none_or(|lit| lit == value)
    {
        return;
    }
    let (facing, _) = facing_at(&*host, level, pos);
    let name = format!(
        "{}[facing={},lit={value},top={}]",
        Kind::Projector.block(),
        facing.front.name(),
        facing.top.name()
    );
    let Some(state) = host.block_state_id(&name) else {
        return;
    };
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if let Err(e) = level.set_block(host, pos, state, flags) {
        log::warn!("frames: lighting the projector at {pos:?}: {e:?}");
    }
}

/// The display's link is loaded as it says: what clients see is what it
/// points at now.
fn loaded(display: &Display) -> bool {
    display.media.id == media_id(&display.settings.url, display.reload)
}

/// A YouTube live: it has no length, and plays from now.
fn live(video: &Video, display: &Display) -> bool {
    matches!(video, Video::YouTube(_)) && display.media.duration == 0
}

impl Server {
    pub fn start(&mut self, dir: &Path) {
        let config = Config::load(&dir.join("config.toml"));
        let cache = Arc::new(Cache::new(dir.join("cache"), config.cache_mb * 1_000_000));
        cache.trim(None);
        let loader = Loader::start(config.clone(), cache.clone());
        self.running = Some(Running {
            config,
            cache,
            loader,
        });
    }

    /// Everything stops: the videos, their sound.
    pub fn stop(&mut self) {
        for (_, session) in self.sessions.drain() {
            if let Some(sound) = session.sound {
                voice::stop(sound.channel);
            }
        }
        *self = Server::default();
    }

    pub fn level_started(&mut self, level: LevelRef) {
        self.level = Some(level.dimension_id());
    }

    /// A display's block entity ticked: noted, for the end of its level's tick.
    pub fn ticked(&mut self, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let display = Display::read(&event.entity.nbt, Kind::Frame);
        if let Some(level) = self.level {
            self.ticked.push((level, event.pos, display));
        }
    }

    /// The end of a level's tick: what its displays need is done.
    pub fn level_ticked(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        self.level = None;
        let dimension = level.dimension_id();
        if self.running.is_none() {
            return;
        }
        let now = ticks();
        let near = players_in(&*host, level);
        let mut ticked = Vec::new();
        self.ticked.retain(|(d, pos, display)| {
            if *d == dimension {
                ticked.push((*pos, display.clone()));
            }
            *d != dimension
        });
        for (pos, display) in ticked {
            let key = (dimension.to_owned(), pos);
            self.seen.insert(key.clone(), now);
            self.check(host, level, key, display, &near);
        }
        let jobs: Vec<(Key, Job)> = {
            let (mine, others) = std::mem::take(&mut self.jobs)
                .into_iter()
                .partition(|((d, _), _)| d == dimension);
            self.jobs = others;
            mine
        };
        for ((_, pos), job) in jobs {
            self.run(host, level, pos, job);
        }
        self.take_loaded(host, level);
        self.take_started(host, level);
        self.play(host, level);
        if now.is_multiple_of(20) {
            self.tell_states(host, level);
        }
    }

    /// What one display needs, on each of its ticks.
    fn check(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        key: Key,
        mut display: Display,
        near: &[[f64; 3]],
    ) {
        let pos = key.1;
        let url = display.settings.url.clone();
        let id = media_id(&url, display.reload);
        if resume::stuck(&display) {
            display.paused = false;
            resume::playing(&mut display);
            write(host, level, pos, &display);
        }
        let (facing, mount) = facing_at(&*host, level, pos);
        let at = picture_at(&display, pos, facing, mount);
        let someone = near.iter().any(|p| distance(*p, at) <= NEAR);
        if turn(pos, 20) && self.retries.wants_file(&key, id) && voice::cached(&url).is_some() {
            self.retries.forget(&key);
        }
        // What failed is tried again for somebody only.
        let resuming = self.retries.resuming(&key, id);
        let due = self.retries.due(&key, id) && (someone || !resuming);
        if url.is_empty() {
            if display.media != Media::default() {
                display.media = Media::default();
                write(host, level, pos, &display);
            }
        } else if !loaded(&display) {
            if !self.loading.contains(&(key.clone(), id)) {
                self.load(key.clone(), id, &url);
                display.media = Media {
                    status: LOADING.into(),
                    ..Media::default()
                };
                write(host, level, pos, &display);
            }
        } else if due
            && (!self.contents.contains_key(&id) || self.retries.reloads(&key, id))
            && !self.loading.contains(&(key.clone(), id))
        {
            // Loaded before a restart, or forgotten: loaded again, quietly
            // (from the cache on disk). Or it failed: once more.
            self.load(key.clone(), id, &url);
        }
        if display.kind == Kind::Projector {
            let showing = loaded(&display)
                && (display.media.kind != MediaKind::None
                    || resuming && self.contents.contains_key(&id));
            light(host, level, pos, showing);
            if turn(pos, 40) {
                let (facing, _) = facing_at(&*host, level, pos);
                let reach = reach(&*host, level, pos, facing.front);
                if reach != display.reach {
                    display.reach = reach;
                    write(host, level, pos, &display);
                }
            }
        }
        let video = match self.contents.get_mut(&display.media.id) {
            Some((Content::Video(video), used)) if loaded(&display) => {
                *used = Instant::now();
                Some(video.clone())
            }
            _ => None,
        };
        let wanted = video.filter(|_| !display.paused && someone);
        let playing = self.sessions.get(&key).map(|s| s.id);
        match (wanted, playing) {
            (Some(_), Some(id)) if id == display.media.id => {}
            (Some(video), _) => {
                self.end(host, level, &key, false);
                let ready = due && !self.retries.reloads(&key, id);
                if ready && !self.starting.contains(&key) {
                    let from = sound_at(&display, pos, facing, mount);
                    self.begin(&*host, key, &display, video, from);
                }
            }
            (None, Some(_)) => self.end(host, level, &key, true),
            (None, None) => {}
        }
    }

    fn load(&mut self, key: Key, id: u64, url: &str) {
        let Some(running) = &self.running else {
            return;
        };
        self.loading.insert((key.clone(), id));
        running.loader.ask(Request {
            key,
            id,
            url: url.to_owned(),
        });
    }

    /// What the loaders found: kept, and written in the blocks that wait for it.
    fn take_loaded(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let Some(running) = &self.running else {
            return;
        };
        let dimension = level.dimension_id();
        self.loaded.extend(running.loader.done());
        let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut self.loaded)
            .into_iter()
            .partition(|(request, _)| request.key.0 == dimension);
        self.loaded = others
            .into_iter()
            .filter(|(r, _)| host.level(&r.key.0).is_some())
            .collect();
        for (request, loaded) in mine {
            self.loading.remove(&(request.key.clone(), request.id));
            let failure = match loaded.content {
                Ok(content) => {
                    self.keep(request.id, content);
                    self.retries.loaded(&request.key);
                    None
                }
                Err(why) => Some(why),
            };
            let pos = request.key.1;
            let Some(mut display) = read(&*host, level, pos) else {
                continue;
            };
            if media_id(&display.settings.url, display.reload) != request.id {
                continue;
            }
            let mut media = loaded.media;
            if let Some(why) = failure {
                // Where its video was, and its shape, stay.
                display.media.id = request.id;
                self.retries
                    .failed(&request.key, &mut display, &why, true, false);
                media = Media {
                    status: why.message(),
                    ..display.media.clone()
                };
            }
            if display.media != media {
                display.media = media;
                display.dimension = dimension.to_owned();
                write(host, level, pos, &display);
            }
        }
    }

    /// Keeps what a link gave, forgetting the pictures used longest ago.
    fn keep(&mut self, id: u64, content: Content) {
        self.contents.insert(id, (content, Instant::now()));
        let weight = |c: &Content| match c {
            Content::Picture(bytes) => bytes.len(),
            Content::Video(_) => 0,
        };
        loop {
            let total: usize = self.contents.values().map(|(c, _)| weight(c)).sum();
            if total <= PICTURES_BYTES {
                break;
            }
            let oldest = self
                .contents
                .iter()
                .filter(|(_, (c, _))| weight(c) > 0)
                .min_by_key(|(_, (_, used))| *used)
                .map(|(id, _)| *id);
            match oldest {
                Some(id) => self.contents.remove(&id),
                None => break,
            };
        }
    }

    /// Starts the video of `display`, on a thread.
    fn begin(
        &mut self,
        host: &dyn ServerHost,
        key: Key,
        display: &Display,
        video: Video,
        at: [f64; 3],
    ) {
        let Some(running) = &self.running else {
            return;
        };
        let s = &display.settings;
        let size = slots::video_box(display.shape());
        let sound = (display.media.sound && voice::installed(host)).then(|| voice::Sound {
            channel: voice::channel(&key.0, key.1),
            dimension: key.0.clone(),
            at,
            volume: s.volume,
            range: s.range,
        });
        self.starting.insert(key.clone());
        let start = Start {
            key,
            id: display.media.id,
            position_ms: if live(&video, display) {
                0
            } else {
                display.position
            },
            video,
            size,
            levels: slots::video_sizes(size),
            sound,
        };
        media::start(&running.config, start, self.started.0.clone());
    }

    /// Videos that started: they play if they are still wanted.
    fn take_started(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let dimension = level.dimension_id();
        self.begun.extend(self.started.1.try_iter());
        let (mine, mut others): (Vec<_>, Vec<_>) = std::mem::take(&mut self.begun)
            .into_iter()
            .partition(|(s, _)| s.key.0 == dimension);
        // A level gone: what started for it stops.
        others.retain(|(s, _)| {
            let kept = host.level(&s.key.0).is_some();
            if !kept && let Some(sound) = &s.sound {
                voice::stop(sound.channel);
            }
            kept
        });
        self.begun = others;
        for (start, result) in mine {
            self.starting.remove(&start.key);
            let pos = start.key.1;
            let still = read(&*host, level, pos)
                .filter(|d| d.media.id == start.id && !d.paused && loaded(d));
            match (result, still) {
                (Ok(player), Some(mut display)) => {
                    if display.media.kind != MediaKind::Video || !display.media.status.is_empty() {
                        resume::playing(&mut display);
                        write(host, level, pos, &display);
                    }
                    let session = Session {
                        id: start.id,
                        player,
                        sound: start.sound,
                        written: Instant::now(),
                        last: None,
                    };
                    self.sessions.insert(start.key, session);
                }
                (Ok(_), None) => {
                    if let Some(sound) = start.sound {
                        voice::stop(sound.channel);
                    }
                }
                (Err(why), Some(mut display)) => {
                    let (position, duration) = (start.position_ms, display.media.duration);
                    match why {
                        NoStart::Failed(why) if !self.at_end(position, duration) => {
                            log::info!(
                                "frames: video at {pos:?} not started at {}: {}",
                                clock(position),
                                why.message()
                            );
                            let (reload, file) = match &start.video {
                                Video::File { .. } => (true, true),
                                Video::YouTube(url) => (false, voice::cached(url).is_some()),
                            };
                            self.retries
                                .failed(&start.key, &mut display, &why, reload, file);
                        }
                        _ => self.retries.over(&start.key, &mut display),
                    }
                    write(host, level, pos, &display);
                }
                (Err(_), None) => {}
            }
        }
    }

    fn at_end(&self, position: u64, duration: u64) -> bool {
        let minutes = self.running.as_ref().map_or(0, |r| r.config.video_minutes);
        resume::at_end(position, duration, u64::from(minutes) * 60_000)
    }

    /// The link of the YouTube video `id`, if it is one.
    fn youtube(&self, id: u64) -> Option<&str> {
        match self.contents.get(&id) {
            Some((Content::Video(Video::YouTube(url)), _)) => Some(url),
            _ => None,
        }
    }

    /// Stops the video of `key`; `keep` writes where it was in the block.
    fn end(&mut self, host: &mut dyn ServerHost, level: LevelRef, key: &Key, keep: bool) {
        let Some(session) = self.sessions.remove(key) else {
            return;
        };
        if let Some(sound) = &session.sound {
            voice::stop(sound.channel);
        }
        if keep && let Some(mut display) = read(&*host, level, key.1) {
            display.position = session.player.position();
            write(host, level, key.1, &display);
        }
        if let Some(frame) = session.last {
            let still = Still {
                id: session.id,
                frame,
                at: Instant::now(),
            };
            self.stills.insert(key.clone(), still);
        }
        if self.stills.len() > STILLS {
            let oldest = self.stills.iter().min_by_key(|(_, s)| s.at);
            if let Some(key) = oldest.map(|(key, _)| key.clone()) {
                self.stills.remove(&key);
            }
        }
    }

    /// The videos of this level: their frames to the players who show
    /// them, their position kept, their end.
    fn play(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let dimension = level.dimension_id();
        let now = ticks();
        let keys: Vec<Key> = self
            .sessions
            .keys()
            .filter(|k| k.0 == dimension)
            .cloned()
            .collect();
        for key in keys {
            // Broken, or its chunk unloaded: it ticks no more.
            let gone = self.seen.get(&key).is_none_or(|t| now - t > 40);
            if gone {
                self.end(host, level, &key, false);
                continue;
            }
            let session = &self.sessions[&key];
            let position = session.player.position();
            let ended = session.player.ended();
            let mut display = None;
            // A video whose sound never comes goes on without it.
            if ended.is_some() || session.cut() && !self.retries.insists(&key, session.id) {
                display = read(&*host, level, key.1);
            }
            if let Some(mut display) = display {
                let youtube = self.youtube(session.id).is_some();
                let over = self.at_end(position, display.media.duration)
                    || ended == Some(None) && session.player.reads_file();
                // Its sound may end a little before it.
                if !over || ended.is_some() {
                    if over {
                        self.retries.over(&key, &mut display);
                    } else {
                        let why = match ended {
                            Some(why) => why.unwrap_or("its stream closed"),
                            None => "its sound stopped",
                        };
                        log::warn!(
                            "frames: video at {:?} cut at {} of {}: {why}",
                            key.1,
                            clock(position),
                            clock(display.media.duration)
                        );
                        let live = youtube && display.media.duration == 0;
                        let played = session.player.played();
                        let file = session.player.reads_file();
                        self.retries
                            .cut(&key, &mut display, position, played, live, file);
                    }
                    self.end(host, level, &key, false);
                    write(host, level, key.1, &display);
                    continue;
                }
            } else if ended.is_some() {
                self.end(host, level, &key, false);
                continue;
            }
            if let Some(frame) = session.player.latest() {
                for (uuid, watching) in &self.watching {
                    if watching.dimension != dimension {
                        continue;
                    }
                    let Some(&(_, level_index)) =
                        watching.displays.iter().find(|(p, _)| *p == key.1)
                    else {
                        continue;
                    };
                    let Some(bytes) = frame
                        .get(usize::from(level_index))
                        .filter(|b| !b.is_empty())
                    else {
                        continue;
                    };
                    let Some(player) = host.player(*uuid) else {
                        continue;
                    };
                    let message = proto::Frame {
                        pos: key.1,
                        level: level_index,
                        bytes: bytes.clone(),
                    };
                    send(host, player, proto::FRAME, message.write());
                }
                if let Some(session) = self.sessions.get_mut(&key) {
                    session.last = Some(frame);
                }
            }
            let session = &self.sessions[&key];
            if session.written.elapsed() >= Duration::from_secs(5) {
                // In the cache since: it goes on from there, whole.
                if !session.player.reads_file()
                    && let Some(url) = self.youtube(session.id)
                    && voice::cached(url).is_some()
                {
                    log::info!(
                        "frames: {url} goes on from the cache at {}",
                        clock(position)
                    );
                    self.retries.forget(&key);
                    self.end(host, level, &key, true);
                    continue;
                }
                let session = self.sessions.get_mut(&key).expect("checked above");
                session.written = Instant::now();
                if let Some(mut display) = read(&*host, level, key.1) {
                    display.position = position;
                    write(host, level, key.1, &display);
                }
            }
        }
    }

    /// Where the video of the menus and remotes open in this level is.
    fn tell_states(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let dimension = level.dimension_id();
        self.opened
            .retain(|_, o| o.at.elapsed() < Duration::from_secs(300));
        let open: Vec<(u128, [i32; 3])> = self
            .opened
            .iter()
            .filter(|(_, o)| o.key.0 == dimension)
            .map(|(uuid, o)| (*uuid, o.key.1))
            .collect();
        for (uuid, pos) in open {
            let Some(player) = host.player(uuid) else {
                continue;
            };
            let Some(display) = read(&*host, level, pos) else {
                continue;
            };
            if display.settings.url.is_empty() || display.media.kind == MediaKind::Picture {
                continue;
            }
            let state = self.state(&display, &(dimension.to_owned(), pos));
            send(host, player, proto::STATE, state.write());
        }
    }

    fn state(&self, display: &Display, key: &Key) -> proto::State {
        let position = match self.sessions.get(key) {
            Some(session) => session.player.position(),
            None => display.position,
        };
        proto::State {
            pos: key.1,
            paused: display.paused,
            position,
            duration: display.media.duration,
            status: display.media.status.clone(),
        }
    }

    /// A player's settings or button, now that the block may be written.
    fn run(&mut self, host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], job: Job) {
        let Some(mut display) = read(&*host, level, pos) else {
            return;
        };
        let key = (level.dimension_id().to_owned(), pos);
        let live = self.sessions.get(&key).map(|s| s.player.position());
        match job {
            Job::Save(settings) => {
                let old = std::mem::replace(&mut display.settings, settings);
                let s = &display.settings;
                if old.url != s.url {
                    display.media = Media::default();
                    display.position = 0;
                    display.paused = false;
                    self.retries.forget(&key);
                    self.end(host, level, &key, false);
                } else {
                    self.place_sound(&*host, level, &key, &display);
                }
            }
            Job::Control(action) => {
                let position = live.unwrap_or(display.position);
                let failed = !display.media.status.is_empty();
                if !matches!(action, Action::Volume(_)) {
                    // What failed is tried again at once.
                    let given_up = self.retries.forget(&key);
                    let id = display.media.id;
                    if let Some((Content::Video(_), _)) = self.contents.get(&id) {
                        resume::playing(&mut display);
                    }
                    if given_up && action == Action::Toggle {
                        display.paused = true;
                    }
                }
                match action {
                    Action::Toggle => {
                        display.paused = !display.paused;
                        display.position = position;
                    }
                    Action::Restart => display.position = 0,
                    Action::Seek(seconds) => {
                        display.position = seek(position, seconds, display.media.duration);
                    }
                    Action::Volume(step) => {
                        let volume = i16::from(display.settings.volume) + i16::from(step);
                        display.settings.volume = volume.clamp(0, 100) as u8;
                        self.place_sound(&*host, level, &key, &display);
                    }
                    Action::Reload => {
                        display.reload = display.reload.wrapping_add(1);
                        display.position = 0;
                        if let Some(running) = &self.running {
                            running.cache.forget(&display.settings.url);
                        }
                        // Its file may be what fails.
                        if failed {
                            voice::forget(&display.settings.url);
                        }
                    }
                }
                if !matches!(action, Action::Volume(_)) {
                    self.end(host, level, &key, false);
                }
            }
        }
        display.dimension = key.0.clone();
        write(host, level, pos, &display);
    }

    /// A playing video's sound follows its display's settings.
    fn place_sound(
        &mut self,
        host: &dyn ServerHost,
        level: LevelRef,
        key: &Key,
        display: &Display,
    ) {
        let (facing, mount) = facing_at(host, level, key.1);
        if let Some(sound) = self.sessions.get_mut(key).and_then(|s| s.sound.as_mut()) {
            sound.volume = display.settings.volume;
            sound.range = display.settings.range;
            sound.at = sound_at(display, key.1, facing, mount);
            voice::update(sound);
        }
    }

    // ---- What players do ----

    /// A right click on a display: its menu, or a remote linked to it.
    /// True when the click was the display's.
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
                self.open(host, player, level, click.pos, false);
                true
            }
            Some(Use::Link(kind)) => {
                link(host, player, click.hand, dimension, click.pos, kind);
                true
            }
            None => false,
        }
    }

    fn open(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        level: LevelRef,
        pos: [i32; 3],
        remote: bool,
    ) {
        let Some(display) = read(&*host, level, pos) else {
            return;
        };
        let key = (level.dimension_id().to_owned(), pos);
        let open = proto::Open {
            kind: display.kind,
            remote,
            settings: display.settings.clone(),
            state: self.state(&display, &key),
        };
        send(host, player, proto::OPEN, open.write());
        let opened = Opened {
            key,
            at: Instant::now(),
        };
        self.opened.insert(player.uuid(), opened);
    }

    /// The display a player's menu or remote is open on, if it is `pos`
    /// and they are still in its level.
    fn allowed(&mut self, host: &dyn ServerHost, player: PlayerRef, pos: [i32; 3]) -> Option<Key> {
        let opened = self.opened.get_mut(&player.uuid())?;
        if opened.key.1 != pos || player.level(host) != host.level(&opened.key.0) {
            return None;
        }
        opened.at = Instant::now();
        Some(opened.key.clone())
    }

    pub fn save(&mut self, host: &mut dyn ServerHost, player: PlayerRef, save: proto::Save) {
        let Some(key) = self.allowed(&*host, player, save.pos) else {
            return;
        };
        let Some(level) = host.level(&key.0) else {
            return;
        };
        let Some(display) = read(&*host, level, key.1) else {
            return;
        };
        let mut settings = save.settings.tidy(display.kind);
        // A test card only comes from its command, for an operator.
        if settings.url.starts_with(card::SCHEME) && settings.url != display.settings.url {
            settings.url = display.settings.url.clone();
        }
        if settings.url != display.settings.url {
            let last = self.changed.get(&player.uuid());
            if last.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
                settings.url = display.settings.url.clone();
                tell(
                    host,
                    player,
                    "Attends un peu avant de changer encore de lien",
                );
            } else {
                self.changed.insert(player.uuid(), Instant::now());
            }
        }
        self.jobs.push((key, Job::Save(settings)));
    }

    /// Words typed in a menu: the videos YouTube finds, through the voice
    /// server, sent back once found. One search at a time for each player.
    pub fn search(&mut self, host: &mut dyn ServerHost, player: PlayerRef, search: proto::Search) {
        let uuid = player.uuid();
        let words = search.words.trim().to_owned();
        if !self.opened.contains_key(&uuid) || words.is_empty() || self.searching.contains(&uuid) {
            return;
        }
        let refused = if !voice::installed(&*host) {
            Some("Ce serveur ne peut pas chercher sur YouTube.")
        } else if self.searching.len() >= SEARCHES_AT_ONCE {
            Some("Trop de recherches en cours, réessaie dans un instant.")
        } else {
            None
        };
        if let Some(error) = refused {
            let found = proto::Found {
                words,
                error: error.into(),
                ..proto::Found::default()
            };
            send(host, player, proto::FOUND, found.write());
            return;
        }
        self.searching.insert(uuid);
        let answer = self.found.0.clone();
        std::thread::spawn(move || {
            let found = match voice::search(&words) {
                Ok(tracks) => proto::Found {
                    words,
                    tracks,
                    error: String::new(),
                },
                Err(e) => proto::Found {
                    words,
                    error: format!("La recherche n'a pas abouti : {e}"),
                    ..proto::Found::default()
                },
            };
            let _ = answer.send((uuid, found));
        });
    }

    pub fn control(&mut self, host: &dyn ServerHost, player: PlayerRef, control: proto::Control) {
        if let Some(key) = self.allowed(host, player, control.pos) {
            self.jobs.push((key, Job::Control(control.action)));
        }
    }

    /// A player asks for a still picture: its pieces go, a few each tick.
    pub fn want(&mut self, player: PlayerRef, want: proto::Want) {
        let Some((Content::Picture(bytes), used)) = self.contents.get_mut(&want.media) else {
            return;
        };
        *used = Instant::now();
        let sent = self.sent.get(&(player.uuid(), want.media));
        if sent.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            return;
        }
        self.sent
            .insert((player.uuid(), want.media), Instant::now());
        let pieces: Vec<&[u8]> = bytes.chunks(crate::picture::PIECE).collect();
        let count = pieces.len() as u16;
        for (index, piece) in pieces.into_iter().enumerate() {
            let message = proto::Piece {
                media: want.media,
                index: index as u16,
                count,
                bytes: piece.to_vec(),
            };
            self.outbox
                .push_back((player.uuid(), proto::PIECE, message.write()));
        }
    }

    pub fn watch(&mut self, host: &dyn ServerHost, player: PlayerRef, watch: proto::Watch) {
        let Some(level) = player.level(host) else {
            return;
        };
        let uuid = player.uuid();
        let watching = Watching {
            dimension: level.dimension_id().to_owned(),
            displays: watch.displays,
            at: Instant::now(),
        };
        let before = self.watching.insert(uuid, watching);
        let watching = &self.watching[&uuid];
        // A video that doesn't play shows where it stopped.
        for shown in &watching.displays {
            let known = before
                .as_ref()
                .is_some_and(|w| w.dimension == watching.dimension && w.displays.contains(shown));
            let &(pos, size) = shown;
            let key = (watching.dimension.clone(), pos);
            if known || self.sessions.contains_key(&key) {
                continue;
            }
            let still = self
                .stills
                .get(&key)
                .filter(|still| read(host, level, pos).is_some_and(|d| d.media.id == still.id));
            if let Some(bytes) = still.and_then(|s| s.frame.get(usize::from(size)))
                && !bytes.is_empty()
            {
                let message = proto::Frame {
                    pos,
                    level: size,
                    bytes: bytes.clone(),
                };
                self.outbox.push_back((uuid, proto::FRAME, message.write()));
            }
        }
    }

    /// `/cadres test <card>`: the display `player` looks at shows the test
    /// card `name`. What to tell them.
    pub fn test_card(&mut self, host: &dyn ServerHost, player: PlayerRef, name: &str) -> String {
        if card::card(name).is_none() {
            return format!("Mires : {}", card::CARDS.join(", "));
        }
        let Some(level) = player.level(host) else {
            return "Aucun monde".into();
        };
        let entity = player.entity();
        let (Some(eye), Some([yaw, pitch])) = (entity.eye_position(host), entity.rotation(host))
        else {
            return "Aucun regard".into();
        };
        let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
        let look = [
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        ];
        let to = [0, 1, 2].map(|i| eye[i] + look[i] * TEST_REACH);
        let hit = level.clip(host, eye, to, ClipBlock::Outline, ClipFluid::None);
        let Some(pos) = hit.filter(|h| !h.miss).map(|h| h.block) else {
            return "Regarde un cadre, une télé ou un projecteur".into();
        };
        let Some(display) = read(host, level, pos) else {
            return "Regarde un cadre, une télé ou un projecteur".into();
        };
        let mut settings = display.settings.clone();
        settings.url = format!("{}{name}", card::SCHEME);
        let key = (level.dimension_id().to_owned(), pos);
        self.jobs.push((key, Job::Save(settings)));
        format!("{} : mire « {name} »", display.kind.label())
    }

    /// The remote in a player's hand, used: its display's remote panel.
    pub fn use_remote(&mut self, host: &mut dyn ServerHost, uuid: u128, stack: &ItemStack) {
        let Some(player) = host.player(uuid) else {
            return;
        };
        let Some((dimension, pos)) = linked(stack) else {
            tell(
                host,
                player,
                "Clic droit sur un cadre, une télé ou un projecteur pour relier la télécommande",
            );
            return;
        };
        let Some(level) = host
            .level(&dimension)
            .filter(|l| player.level(&*host) == Some(*l))
        else {
            tell(host, player, "La télécommande est reliée à un autre monde");
            return;
        };
        let Some(display) = read(&*host, level, pos) else {
            tell(
                host,
                player,
                "Il n'y a plus rien au bout de cette télécommande",
            );
            return;
        };
        let (facing, mount) = facing_at(&*host, level, pos);
        let here = player.entity().position(&*host).unwrap_or([f64::MAX; 3]);
        if distance(here, picture_at(&display, pos, facing, mount)) > REMOTE_REACH {
            let line = format!("{} trop loin pour la télécommande", display.kind.label());
            tell(host, player, &line);
            return;
        }
        self.open(host, player, level, pos, true);
    }

    pub fn left(&mut self, player: u128) {
        self.opened.remove(&player);
        self.watching.remove(&player);
        self.changed.remove(&player);
        self.sent.retain(|(p, _), _| *p != player);
        self.outbox.retain(|(p, _, _)| *p != player);
    }

    /// The end of each server tick: pieces of pictures on their way, and
    /// what is old forgotten.
    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        while let Ok((uuid, found)) = self.found.1.try_recv() {
            self.searching.remove(&uuid);
            if let Some(player) = host.player(uuid) {
                send(host, player, proto::FOUND, found.write());
            }
        }
        let mut budget = PIECES_PER_TICK;
        while let Some((uuid, channel, bytes)) = self.outbox.pop_front() {
            budget = budget.saturating_sub(bytes.len());
            if let Some(player) = host.player(uuid) {
                send(host, player, channel, bytes);
            }
            if budget == 0 {
                break;
            }
        }
        if ticks().is_multiple_of(100) {
            let now = ticks();
            self.seen.retain(|_, t| now - *t < 200);
            let seen = &self.seen;
            self.retries.prune(|key| seen.contains_key(key));
            self.watching
                .retain(|_, w| w.at.elapsed() < Duration::from_secs(8));
            self.sent
                .retain(|_, t| t.elapsed() < Duration::from_secs(60));
            self.changed
                .retain(|_, t| t.elapsed() < Duration::from_secs(60));
        }
    }
}

/// True once every `every` ticks for the block at `pos`: not all of them
/// on the same tick.
fn turn(pos: [i32; 3], every: u64) -> bool {
    let [x, y, z] = pos.map(i64::from);
    let offset = (x * 31 + y * 17 + z * 7).rem_euclid(every as i64) as u64;
    (ticks() + offset).is_multiple_of(every)
}

/// Where the players of `level` are.
fn players_in(host: &dyn ServerHost, level: LevelRef) -> Vec<[f64; 3]> {
    host.players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(host) == Some(level))
        .filter_map(|p| p.entity().position(host))
        .collect()
}

/// How many blocks ahead of a projector the first block it meets is; 0
/// for none within reach.
fn reach(host: &dyn Host, level: LevelRef, pos: [i32; 3], front: Dir) -> u8 {
    let v = front.vec().map(f64::from);
    let centre = pos.map(|n| f64::from(n) + 0.5);
    let from = [0, 1, 2].map(|i| centre[i] + v[i] * 0.51);
    let far = f64::from(crate::display::MAX_DISTANCE);
    let to = [0, 1, 2].map(|i| centre[i] + v[i] * far);
    let Some(hit) = level.clip(host, from, to, ClipBlock::Collider, ClipFluid::None) else {
        return 0;
    };
    if hit.miss {
        return 0;
    }
    let ahead: i32 = (0..3)
        .map(|i| (hit.block[i] - pos[i]) * front.vec()[i])
        .sum();
    ahead.clamp(0, i32::from(crate::display::MAX_DISTANCE)) as u8
}

/// What a right click on a block does to a display.
pub enum Use {
    Menu,
    /// A remote in hand: linked to this display.
    Link(Kind),
}

/// What `click` does, on either side: a click with a display in hand
/// places it, one sneaking does what it would anywhere, but a remote
/// always links.
pub fn what_it_does(host: &dyn Host, level: LevelRef, click: &BlockClick<'_>) -> Option<Use> {
    if click.hand != Hand::Main {
        return None;
    }
    let kind = kind_at(host, level, click.pos)?;
    let item = click.stack.map(|s| s.item());
    let key = |id: &str| Identifier::parse(id).ok().and_then(|id| host.item_key(&id));
    if item.is_some() && item == key(REMOTE) {
        return Some(Use::Link(kind));
    }
    if item.is_some() && Kind::ALL.iter().any(|k| item == key(k.block())) {
        return None;
    }
    let sneaking = host
        .player(click.player)
        .and_then(|p| p.is_secondary_use_active(host))
        .unwrap_or(false);
    (!sneaking).then_some(Use::Menu)
}

/// The display a remote is linked to: its level and where it is.
pub fn linked(stack: &ItemStack) -> Option<(String, [i32; 3])> {
    let patch = stack.components()?.as_nbt();
    let Some(Tag::Compound(data)) = patch.get(&"minecraft:custom_data".into()) else {
        return None;
    };
    let int = |key: &str| match data.get(&key.into()) {
        Some(Tag::Int(n)) => Some(*n),
        _ => None,
    };
    let dimension = match data.get(&"dimension".into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => return None,
    };
    Some((dimension, [int("x")?, int("y")?, int("z")?]))
}

/// Links the remote in `player`'s hand to the display at `pos`.
fn link(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    dimension: &str,
    pos: [i32; 3],
    kind: Kind,
) {
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let Some(stack) = living.hand_item(&*host, hand) else {
        return;
    };
    let data = Compound::from([
        ("dimension".into(), Tag::String(dimension.into())),
        ("x".into(), Tag::Int(pos[0])),
        ("y".into(), Tag::Int(pos[1])),
        ("z".into(), Tag::Int(pos[2])),
    ]);
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Compound(data))]);
    let mut stack = stack;
    if stack.apply_components(&patch).is_err() {
        return;
    }
    let _ = living.set_hand_item(host, hand, Some(stack));
    let line = format!(
        "Télécommande reliée : {} en {} {} {}",
        kind.label(),
        pos[0],
        pos[1],
        pos[2]
    );
    tell(host, player, &line);
}

/// Where a video `duration` long goes from `position` (milliseconds),
/// `seconds` on or back: never before its start, nor past its last second.
fn seek(position: u64, seconds: i16, duration: u64) -> u64 {
    let to = position as i64 + i64::from(seconds) * 1000;
    let end = match duration {
        0 => u64::MAX,
        d => d.saturating_sub(1000),
    };
    (to.max(0) as u64).min(end)
}

/// `« 1:02 / 3:15 »`, or what a display says instead.
pub fn progress(state: &proto::State) -> String {
    if !state.status.is_empty() {
        return state.status.clone();
    }
    match state.duration {
        0 => clock(state.position),
        d => format!("{} / {}", clock(state.position.min(d)), clock(d)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_shows_its_link_once_loaded() {
        let mut d = Display::new(Kind::Tv);
        d.settings.url = "https://example.com/a.png".into();
        assert!(!loaded(&d));
        d.media.id = media_id(&d.settings.url, 0);
        assert!(loaded(&d));
        d.reload = 1;
        assert!(!loaded(&d), "loaded again");
    }

    #[test]
    fn a_video_seeks_within_its_length() {
        assert_eq!(seek(30_000, 10, 120_000), 40_000);
        assert_eq!(seek(5_000, -10, 120_000), 0);
        assert_eq!(seek(115_000, 10, 120_000), 119_000, "its last second");
        assert_eq!(seek(115_000, 10, 0), 125_000, "a length unknown");
    }

    #[test]
    fn progress_reads_as_a_clock() {
        let mut state = proto::State {
            position: 62_000,
            duration: 195_000,
            ..Default::default()
        };
        assert_eq!(progress(&state), "1:02 / 3:15");
        state.duration = 0;
        assert_eq!(progress(&state), "1:02");
        state.status = "Chargement…".into();
        assert_eq!(progress(&state), "Chargement…");
    }

    #[test]
    fn displays_take_turns() {
        let count = (0..40u64)
            .filter(|t| {
                TICKS.store(*t, Ordering::Relaxed);
                turn([3, 64, -7], 40)
            })
            .count();
        assert_eq!(count, 1);
    }
}
