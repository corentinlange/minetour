//! The server half: every player's gallery, number, contacts, messages,
//! calls, shared positions, music and videos, the photos and video frames
//! phones send in, and what goes back to each phone.
use crate::calls::{self, Calls, Refusal};
use crate::crack;
use crate::emergency::{self, Route};
use crate::frame;
use crate::instruments;
use crate::json::Json;
use crate::locate::{self, Sharing};
use crate::memo::Recorder;
use crate::movie::{self, Movie};
use crate::pose::{self, Hold};
use crate::proto::{
    self, Album, Ask, Call, Directory, GENERAL, Glance, Line, Locate, Lookup, MemoLevel, Music,
    Notice, NoticeKind, Peer, Person, Place, Points, Saved, Spot, Thread, Upload,
};
use crate::shop::{self, Dice, Market, Offer, Till};
use crate::store::{Message, Store, clean_point_name, format_uuid, parse_uuid};
use crate::tube::Tube;
use crate::ui::POINT_COLOURS;
use crate::voice::{self, Done, Job, Jukebox};
use crate::{clock, png, video};
use mod_api::{
    Hand, Host, Identifier, ItemEntityRef, ItemKey, ItemStack, LivingRef, PayloadBytes, PayloadId,
    PayloadSendError, PlayerRef, ServerHost, Text,
};
use std::collections::hash_map::RandomState;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub const ITEM: &str = "smartphone:smartphone";
/// The phone with its screen cracked (`crack`).
pub const CRACKED: &str = "smartphone:phone_cracked";
/// The least time between two photos of a player.
const PAUSE: Duration = Duration::from_millis(1500);
/// Messages of a conversation a phone gets.
const THREAD: usize = 100;
/// The least time between two messages of a player to everyone.
const GENERAL_PAUSE: Duration = Duration::from_secs(1);
/// Shared positions go out every this many ticks: twice a second.
const POSITIONS_EVERY: u32 = 10;
/// Who is on a call without a phone, what music ended, what was said to
/// everyone: checked every second.
const CHECK_EVERY: u32 = 20;
/// Where sounds play from follows a phone on the ground this often.
const SOURCES_EVERY: u32 = 5;
/// How often each player is told what the phones they look at show.
const GLANCES_EVERY: u32 = 10;
/// A phone's screen is seen this far, in blocks, by one who looks at it.
const GLANCE_DISTANCE: f64 = 16.0;
/// A YouTube video's frames waiting for a player, at most: 3 s.
const TUBE_WAITING: usize = 30;
/// The least time between two frames of a player's camera.
const FRAME_PAUSE: Duration = Duration::from_millis(60);
/// The least time between two changes of a player's points, and between two
/// they share.
const POINT_PAUSE: Duration = Duration::from_millis(200);
const SHARE_PAUSE: Duration = Duration::from_secs(1);
/// The edge of the world, in blocks: no point is past it.
const WORLD_EDGE: u32 = 30_000_000;
/// The least time between two haggles of a player.
const HAGGLE_PAUSE: Duration = Duration::from_secs(1);

/// leboncoin, once the server started: its numbers, its offers, and
/// where they are kept.
pub struct BonPlan {
    pub config: shop::Config,
    market: Market,
    dice: Dice,
    file: PathBuf,
}

impl BonPlan {
    fn open(dir: &Path) -> BonPlan {
        let config_file = dir.join("le-bon-plan.json");
        let config = match std::fs::read_to_string(&config_file) {
            Ok(text) => match Json::parse(&text) {
                Some(json) => {
                    let mut config = shop::Config::read(&json);
                    if config.renew()
                        && let Err(e) = std::fs::write(&config_file, config.write().write())
                    {
                        log::warn!("smartphone: writing {}: {e}", config_file.display());
                    }
                    config
                }
                None => {
                    log::warn!(
                        "smartphone: {} is not JSON: defaults",
                        config_file.display()
                    );
                    shop::Config::default()
                }
            },
            Err(_) => {
                let config = shop::Config::default();
                let written = std::fs::create_dir_all(dir)
                    .and_then(|()| std::fs::write(&config_file, config.write().write()));
                if let Err(e) = written {
                    log::warn!("smartphone: writing {}: {e}", config_file.display());
                }
                config
            }
        };
        let file = dir.join("le-bon-plan-annonces.json");
        let market = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| Json::parse(&text))
            .map(|json| Market::read(&json))
            .unwrap_or_default();
        BonPlan {
            config,
            market,
            dice: Dice::new(RandomState::new().hash_one(Instant::now())),
            file,
        }
    }

    fn save(&self) {
        if let Err(e) = std::fs::write(&self.file, self.market.write().write()) {
            log::error!("smartphone: writing {}: {e}", self.file.display());
        }
    }
}

/// A buyer's inventory, as leboncoin sees it.
struct Pocket<'a> {
    host: &'a mut dyn ServerHost,
    player: PlayerRef,
}

impl Till for Pocket<'_> {
    fn caps(&self) -> u32 {
        instruments::caps(&*self.host, self.player)
    }

    fn take(&mut self, n: u32) -> bool {
        instruments::take_caps(self.host, self.player, n)
    }

    fn give(&mut self, offer: &Offer) -> bool {
        let stack = instruments::stack(&*self.host, &offer.kind, offer.rarity, offer.wear);
        // What doesn't fit in the inventory falls at the player's feet.
        stack.is_some_and(|stack| self.player.give_stack(self.host, stack).is_ok())
    }

    fn refund(&mut self, n: u32) {
        for stack in instruments::cap_stacks(&*self.host, n) {
            let _ = self.player.give_stack(self.host, stack);
        }
    }
}

/// A video a player watches on their phone.
enum Screen {
    /// YouTube's, its sound the voice server's music.
    Tube(Tube),
    /// A video message, its voice the voice server's clip.
    Clip {
        movie: Movie,
        clock: Clock,
        shown: usize,
    },
}

/// How far something plays: paused, it stops counting.
#[derive(Clone, Copy)]
struct Clock {
    since: Instant,
    before: Duration,
    paused: bool,
}

impl Clock {
    fn new() -> Clock {
        Clock {
            since: Instant::now(),
            before: Duration::ZERO,
            paused: false,
        }
    }

    fn elapsed(&self) -> Duration {
        if self.paused {
            self.before
        } else {
            self.before + self.since.elapsed()
        }
    }

    fn pause(&mut self, paused: bool) {
        if paused && !self.paused {
            self.before = self.elapsed();
        } else if !paused && self.paused {
            self.since = Instant::now();
        }
        self.paused = paused;
    }
}

/// A video message being recorded: for whom, and its frames.
struct Recording {
    to: u128,
    since: Instant,
    /// Each with when it came, from `since`.
    frames: Vec<(Duration, Vec<u8>)>,
}

/// A video message whose sound is ready: from whom, to whom.
struct Filmed {
    from: u128,
    to: u128,
    movie: Movie,
}

/// A voice message being recorded: for whom, and its voice so far.
struct MemoRecording {
    to: u128,
    since: Instant,
    recorder: Recorder,
}

#[derive(Default)]
pub struct Server {
    /// None until the server starts, or when `index.json` can't be read.
    store: Option<Store>,
    /// The photo each player is sending, as far as it came.
    uploads: HashMap<u128, Upload>,
    last_photo: HashMap<u128, Instant>,
    /// When each player last wrote to everyone.
    last_general: HashMap<u128, Instant>,
    /// Something was said to everyone: the phones don't know yet.
    general_news: bool,
    /// What waits to be sent to each player, in order.
    outbox: HashMap<u128, VecDeque<(&'static str, Vec<u8>)>>,
    calls: Calls,
    sharing: Sharing,
    /// Who was sent positions last time: they get an empty list once done.
    locating: BTreeSet<u128>,
    jukebox: Jukebox,
    music: HashMap<u128, Music>,
    /// Checks in a row a player on a call had no phone.
    phoneless: HashMap<u128, u8>,
    ticks: u32,
    /// How far each player's music played.
    clocks: HashMap<u128, Clock>,
    /// The videos players watch.
    screens: HashMap<u128, Screen>,
    /// The phone each player threw on the ground, and its dimension.
    dropped: HashMap<u128, (ItemEntityRef, String)>,
    /// Where each player's sound plays from, as last told.
    sources: HashMap<u128, voice::From>,
    /// Who sends their camera to their call.
    filming: BTreeSet<u128>,
    /// When each player's camera sent its last frame.
    last_frame: HashMap<u128, Instant>,
    recordings: HashMap<u128, Recording>,
    /// The video messages whose sound is being made, each on a thread.
    filmed: Vec<Receiver<Filmed>>,
    memos: HashMap<u128, MemoRecording>,
    /// The frames waiting for each player, the latest of each sender:
    /// `(to, from)`, `from` 0 for the player's own video.
    frames: HashMap<(u128, u128), Vec<u8>>,
    /// The YouTube frames waiting for each player, all of them, in order:
    /// players show them evenly.
    tube_frames: HashMap<u128, VecDeque<Vec<u8>>>,
    pub bon_plan: Option<BonPlan>,
    /// When each player last haggled.
    last_haggle: HashMap<u128, Instant>,
    /// The caps' item, once the game knows it: chests are filled where the
    /// item can't be looked up.
    cap: Option<ItemKey>,
    /// Who is on, and how those with a phone out hold it, with their
    /// entity id.
    here: BTreeSet<u128>,
    holds: HashMap<u128, (u32, Hold)>,
    /// What the others were told of them, at most every `pose::GAP`.
    relay: pose::Relay,
    /// Who holds their main hand on the left, as their game says.
    left_handed: BTreeSet<u128>,
    /// What each phone held shows, as its player's game says; and what
    /// each player was told last of the phones they look at.
    glances: HashMap<u128, Glance>,
    /// When each player last changed or shared a point.
    last_point: HashMap<u128, Instant>,
    glanced: HashMap<u128, Vec<(u32, Glance)>>,
}

impl Server {
    pub fn start(&mut self, dir: &Path, world: Option<PathBuf>) {
        self.bon_plan = Some(BonPlan::open(dir));
        match Store::open(dir) {
            Ok(mut store) => {
                store.set_world(world.map_or(0, |w| world_id(&w)));
                self.store = Some(store);
            }
            // Starting empty would overwrite every gallery at the next save.
            Err(e) => log::error!("smartphone off: {}: {e}", dir.join("index.json").display()),
        }
    }

    pub fn joined(&mut self, host: &mut dyn ServerHost, uuid: u128, name: &str) {
        let Some(store) = &mut self.store else {
            return;
        };
        store.set_name(uuid, name);
        // Never a service's number: one a service took since is changed.
        let service = |n: u16| emergency::is_service_number(&*host, &format!("{n:04}"));
        let before = store.number(uuid);
        let number = store.number_for(uuid, random_number, service);
        if service(number) {
            log::warn!(
                "smartphone: {name} has {number:04}, a service's number: it calls the service"
            );
        }
        let changed = before.filter(|b| *b != number);
        if let Some(old) = changed {
            log::info!("smartphone: {name}'s number {old:04} is a service's, now {number:04}");
        }
        let first = store.give_phone(uuid);
        store.meet_general(uuid);
        save(store);
        if first && let Some(player) = host.player(uuid) {
            give_phone(host, player);
            tell(
                host,
                player,
                "Tu as reçu un smartphone ! Clic droit avec, ou P, pour le sortir.",
            );
        }
        if changed.is_some()
            && let Some(player) = host.player(uuid)
        {
            let line =
                format!("Ton numéro de téléphone a changé : c'est maintenant le {number:04}.");
            tell(host, player, &line);
        }
        self.presence(host, uuid, true);
        self.queue(uuid, proto::CALL, Call::Idle.write());
        self.points(uuid);
        let left = self.left_handed.contains(&uuid);
        self.queue(uuid, proto::HAND, vec![u8::from(left)]);
        // How the others hold their phones, now.
        self.here.insert(uuid);
        let holds: Vec<(u32, Hold)> = self.holds.values().copied().collect();
        if !holds.is_empty() {
            self.queue(uuid, proto::POSE, pose::write(&holds));
        }
    }

    /// `uuid`'s game says how they hold the phone: their own hold only,
    /// the others told at the next tick (`tell_holds`).
    fn hold(&mut self, host: &dyn ServerHost, uuid: u128, hold: Hold) {
        let Some(entity) = host.player(uuid).map(|p| p.entity().id()) else {
            return;
        };
        if hold == Hold::None {
            self.holds.remove(&uuid);
        } else {
            self.holds.insert(uuid, (entity, hold));
        }
    }

    /// The holds that changed, told to everyone but their player; a hold
    /// changed again and again is told at most every `pose::GAP`.
    fn tell_holds(&mut self) {
        let due = self.relay.due(&self.holds, Instant::now());
        if due.is_empty() {
            return;
        }
        let bytes = pose::write(&due);
        // Their own player too, whose game goes by its own hold.
        let here: Vec<u128> = self.here.iter().copied().collect();
        for uuid in here {
            self.queue(uuid, proto::POSE, bytes.clone());
        }
    }

    /// Each player is told what the phones they look at show, when it
    /// changed: phones held within [`GLANCE_DISTANCE`] in front of them.
    /// Nothing goes while nobody looks at a phone.
    fn send_glances(&mut self, host: &dyn ServerHost) {
        self.glances.retain(|uuid, _| host.player(*uuid).is_some());
        let place = |uuid: u128| {
            let player = host.player(uuid)?;
            let entity = player.entity();
            let dimension = player.dimension(host)?.to_string();
            let pos = entity.position(host)?;
            let [yaw, pitch] = entity.rotation(host)?;
            Some((
                entity.id(),
                dimension,
                pos,
                [f64::from(yaw), f64::from(pitch)],
            ))
        };
        let phones: Vec<_> = self
            .glances
            .iter()
            .filter_map(|(&uuid, glance)| Some((uuid, place(uuid)?, glance.clone())))
            .collect();
        let watchers: Vec<u128> = self.here.iter().copied().collect();
        for watcher in watchers {
            let mut seen = Vec::new();
            if let Some((_, dimension, pos, [yaw, pitch])) = place(watcher) {
                let eye = [pos[0], pos[1] + 1.62, pos[2]];
                for (uuid, (entity, there, at, _), glance) in &phones {
                    // Their phone, about at their chest.
                    let phone = [at[0], at[1] + 1.2, at[2]];
                    if *uuid != watcher
                        && *there == dimension
                        && looks_at(eye, yaw, pitch, phone, GLANCE_DISTANCE)
                    {
                        seen.push((*entity, glance.clone()));
                    }
                }
            }
            seen.sort_by_key(|(entity, _)| *entity);
            let before = self.glanced.get(&watcher).map_or(&[][..], Vec::as_slice);
            if before != seen.as_slice() {
                self.queue(watcher, proto::GLANCE, proto::write_glances(&seen));
                if seen.is_empty() {
                    self.glanced.remove(&watcher);
                } else {
                    self.glanced.insert(watcher, seen);
                }
            }
        }
        self.glanced.retain(|uuid, _| self.here.contains(uuid));
    }

    /// `uuid`'s game says which is their main hand: their phone learns it
    /// (it comes before they join, and again when they change it).
    pub fn main_hand(&mut self, uuid: u128, left: bool) {
        let known = self.left_handed.contains(&uuid);
        if left {
            self.left_handed.insert(uuid);
        } else {
            self.left_handed.remove(&uuid);
        }
        if self.here.contains(&uuid) && known != left {
            self.queue(uuid, proto::HAND, vec![u8::from(left)]);
        }
    }

    pub fn left(&mut self, host: &mut dyn ServerHost, uuid: u128) {
        self.left_handed.remove(&uuid);
        self.relay.forget(uuid);
        if let Some((entity, _)) = self.holds.remove(&uuid) {
            let bytes = pose::write(&[(entity, Hold::None)]);
            for other in self
                .here
                .iter()
                .copied()
                .filter(|o| *o != uuid)
                .collect::<Vec<_>>()
            {
                self.queue(other, proto::POSE, bytes.clone());
            }
        }
        self.here.remove(&uuid);
        let events = self.calls.hang_up(uuid);
        self.call_events(host, events);
        for other in self.sharing.forget(uuid) {
            self.locate(host, other);
        }
        self.locating.remove(&uuid);
        if self
            .music
            .remove(&uuid)
            .is_some_and(|m| m.playing.is_some())
        {
            voice::stop_music(host, uuid);
        }
        self.phoneless.remove(&uuid);
        self.uploads.remove(&uuid);
        self.outbox.remove(&uuid);
        self.screens.remove(&uuid);
        self.clocks.remove(&uuid);
        self.dropped.remove(&uuid);
        self.sources.remove(&uuid);
        self.filming.remove(&uuid);
        self.last_frame.remove(&uuid);
        self.recordings.remove(&uuid);
        if self.memos.remove(&uuid).is_some() {
            voice::recorded(host, uuid);
        }
        self.frames
            .retain(|(to, from), _| *to != uuid && *from != uuid);
        self.tube_frames.remove(&uuid);
        self.last_point.remove(&uuid);
        self.presence(host, uuid, false);
    }

    /// `/smartphone`: a phone for a player who has none.
    /// Players hit by something (`living_damage_post`): a phone in their
    /// hand may crack ([`crack::cracks`]), the main hand's first. It stays
    /// the same phone: what was on the stack (a name...) goes with it.
    pub fn blows(&mut self, host: &mut dyn ServerHost, hit: &[u32]) {
        let players: Vec<PlayerRef> = host.players().server_players();
        for player in players {
            if !hit.contains(&player.entity().id()) {
                continue;
            }
            let living = LivingRef::new(player.entity());
            let stacks = [Hand::Main, Hand::Off].map(|h| living.hand_item(&*host, h));
            let intact = stacks.each_ref().map(|s| {
                s.as_ref()
                    .is_some_and(|s| is_phone(&*host, s) && !is_cracked(&*host, s))
            });
            let Some(i) = crack::hand(intact) else {
                continue;
            };
            if !crack::cracks(crack::roll()) {
                continue;
            }
            let (Some(stack), Some(key)) = (&stacks[i], item(&*host, CRACKED)) else {
                continue;
            };
            let Some(mut cracked) = ItemStack::new(key, stack.count()) else {
                continue;
            };
            if let Some(components) = stack.components() {
                let _ = cracked.set_components(components.as_nbt().clone());
            }
            let hand = [Hand::Main, Hand::Off][i];
            if living.set_hand_item(host, hand, Some(cracked)) != Ok(true) {
                continue;
            }
            player
                .entity()
                .play_sound(host, crack::BREAK_SOUND, 1.0, 1.1);
            let _ = player.action_bar(host, Text::literal("Ton écran s'est fissuré !"));
        }
    }

    pub fn give_if_missing(&mut self, host: &mut dyn ServerHost, player: PlayerRef) {
        if carries_phone(&*host, player) {
            tell(host, player, "Tu as déjà un smartphone sur toi.");
        } else {
            give_phone(host, player);
        }
    }

    pub fn upload(&mut self, host: &mut dyn ServerHost, player: PlayerRef, part: Upload) {
        let uuid = player.uuid();
        let total = part.total as usize;
        if total == 0 || total > proto::MAX_UPLOAD {
            return;
        }
        let upload = self.uploads.entry(uuid).or_insert_with(|| Upload {
            bytes: Vec::new(),
            ..part.clone()
        });
        // A new photo, or a piece out of order: start again from this one.
        if upload.shot != part.shot || upload.total != part.total {
            *upload = Upload {
                bytes: Vec::new(),
                ..part.clone()
            };
        }
        if part.offset as usize != upload.bytes.len()
            || upload.bytes.len() + part.bytes.len() > total
        {
            self.uploads.remove(&uuid);
            self.queue(
                uuid,
                proto::SAVED,
                Saved {
                    shot: part.shot,
                    id: 0,
                }
                .write(),
            );
            return;
        }
        upload.bytes.extend_from_slice(&part.bytes);
        if upload.bytes.len() < total {
            return;
        }
        let Some(upload) = self.uploads.remove(&uuid) else {
            return;
        };
        let id = self.keep(uuid, &upload.bytes);
        if id == 0 {
            tell(host, player, "Ta photo n'a pas pu être enregistrée.");
        }
        self.queue(
            uuid,
            proto::SAVED,
            Saved {
                shot: upload.shot,
                id,
            }
            .write(),
        );
        self.album(uuid);
    }

    /// Keeps a photo a player sent; its id, 0 if refused.
    fn keep(&mut self, uuid: u128, file: &[u8]) -> u32 {
        let now = Instant::now();
        if self.last_photo.get(&uuid).is_some_and(|t| now - *t < PAUSE) {
            return 0;
        }
        // Only a picture we can read again is kept.
        if png::read(file).is_none() {
            return 0;
        }
        let Some(store) = &mut self.store else {
            return 0;
        };
        match store.add(uuid, clock::now_secs(), file) {
            Ok(id) => {
                save(store);
                self.last_photo.insert(uuid, now);
                id
            }
            Err(e) => {
                log::error!("smartphone: saving a photo: {e}");
                0
            }
        }
    }

    pub fn ask(&mut self, host: &mut dyn ServerHost, player: PlayerRef, ask: Ask) {
        let uuid = player.uuid();
        let Some(store) = &mut self.store else {
            tell(
                host,
                player,
                "Le smartphone est en panne : voir le journal du serveur.",
            );
            return;
        };
        let mine = |id| store.album(uuid).contains(&id);
        match ask {
            // The phone came out: everything it shows, fresh.
            Ask::Album => {
                self.directory(host, uuid);
                self.locate(host, uuid);
                self.send_music(host, uuid);
            }
            Ask::Photo(id) => {
                // Refused or missing, it is said: the phone stops waiting.
                let file = if !store.may_see(uuid, id) {
                    let name = store.name(uuid);
                    log::warn!("smartphone: photo {id} refused to {name}: not theirs to see");
                    Vec::new()
                } else if let Some(file) = store.png(id) {
                    file
                } else {
                    log::warn!("smartphone: photo {id}: its file is missing");
                    Vec::new()
                };
                self.queue(uuid, proto::PHOTO, proto::write_photo(id, &file));
                return;
            }
            Ask::Seen(id) => {
                store.see(uuid, id);
                save(store);
            }
            Ask::Delete(id) => {
                store.remove(uuid, id);
                save(store);
            }
            Ask::Send { photo, to } => {
                if mine(photo) {
                    self.send(host, uuid, photo, to);
                }
            }
            Ask::Lookup(number) => {
                let found = store
                    .owner(number)
                    .map(|who| (who, store.name(who).to_owned()));
                self.queue(uuid, proto::LOOKUP, Lookup { number, found }.write());
                return;
            }
            Ask::AddContact(number) => {
                let line = match store.owner(number) {
                    None => format!("Personne n'a le numéro {number:04}."),
                    Some(who) if who == uuid => "C'est ton propre numéro !".into(),
                    Some(who) => {
                        let name = store.name(who).to_owned();
                        if store.add_contact(uuid, who) {
                            save(store);
                            format!("{name} est dans tes contacts.")
                        } else {
                            format!("{name} est déjà dans tes contacts.")
                        }
                    }
                };
                self.notice(uuid, Notice::info(&line));
                self.directory(host, uuid);
                return;
            }
            Ask::RemoveContact(who) => {
                store.remove_contact(uuid, who);
                save(store);
                self.directory(host, uuid);
                return;
            }
            Ask::Text { to, text } => {
                self.text(host, uuid, to, &text);
                return;
            }
            Ask::AddPoint(place) => {
                let place = Place {
                    name: clean_point_name(&place.name),
                    ..place
                };
                let known = place.at.iter().all(|v| v.unsigned_abs() <= WORLD_EDGE)
                    && usize::from(place.colour) < POINT_COLOURS.len()
                    && host.level(&place.dimension).is_some();
                if !known || !self.point_in_time(uuid, POINT_PAUSE) {
                    return;
                }
                let Some(store) = &mut self.store else {
                    return;
                };
                let line = format!("Ajouté : {}", place.name);
                if store.add_point(uuid, place) {
                    save(store);
                    self.notice(uuid, Notice::info(&line));
                } else {
                    self.notice(uuid, Notice::info("Carte pleine : fais du tri"));
                }
                self.points(uuid);
                return;
            }
            Ask::EditPoint { id, name, colour } => {
                let known = usize::from(colour) < POINT_COLOURS.len();
                if known
                    && self.point_in_time(uuid, POINT_PAUSE)
                    && let Some(store) = &mut self.store
                    && store.edit_point(uuid, id, &clean_point_name(&name), colour)
                {
                    save(store);
                }
                self.points(uuid);
                return;
            }
            Ask::RemovePoint(id) => {
                if self.point_in_time(uuid, POINT_PAUSE)
                    && let Some(store) = &mut self.store
                {
                    store.remove_point(uuid, id);
                    save(store);
                }
                self.points(uuid);
                return;
            }
            Ask::SharePoint { id, to } => {
                self.share_point(host, uuid, id, to);
                return;
            }
            Ask::Thread(with) => {
                if store.mark_read(uuid, with) {
                    // Everyone reads what is said to everyone: that is
                    // saved with the next message, or when they leave.
                    if with != GENERAL {
                        save(store);
                    }
                    self.directory(host, uuid);
                }
                self.thread(uuid, with);
                return;
            }
            Ask::Call(who) => {
                let online = host.player(who).is_some();
                if online && host.player(who).is_some_and(|p| !carries_phone(&*host, p)) {
                    let name = store.name(who).to_owned();
                    self.notice(
                        uuid,
                        Notice::info(&format!("{name} n'a pas son téléphone.")),
                    );
                    return;
                }
                let events = self.calls.dial(uuid, who, online, Instant::now());
                self.call_events(host, events);
                return;
            }
            Ask::Answer(accept) => {
                let events = self.calls.answer(uuid, accept, Instant::now());
                self.call_events(host, events);
                return;
            }
            Ask::HangUp => {
                let events = self.calls.hang_up(uuid);
                self.call_events(host, events);
                return;
            }
            Ask::Locate(who) => {
                self.ask_position(host, uuid, who);
                return;
            }
            Ask::LocateAnswer { from, accept } => {
                if self.sharing.answer(uuid, from, accept) {
                    let name = store.name(uuid).to_owned();
                    let text = if accept {
                        format!("{name} partage sa position avec toi.")
                    } else {
                        format!("{name} ne partage pas sa position.")
                    };
                    self.notice(from, Notice::info(&text));
                    self.locate(host, from);
                }
                self.locate(host, uuid);
                return;
            }
            Ask::StopLocate { who, sharing } => {
                let (viewer, target) = if sharing { (who, uuid) } else { (uuid, who) };
                if self.sharing.stop(viewer, target) && sharing {
                    let name = store.name(uuid).to_owned();
                    let text = format!("{name} ne partage plus sa position.");
                    self.notice(viewer, Notice::info(&text));
                }
                self.locate(host, viewer);
                self.locate(host, target);
                return;
            }
            Ask::MusicSearch(query) => {
                self.music_job(host, uuid, Job::Search(query));
                return;
            }
            Ask::MusicPlay(query) => {
                self.music_job(host, uuid, Job::Play(query));
                return;
            }
            Ask::MusicStop => {
                self.stop_playing(host, uuid);
                self.music_of(uuid).error.clear();
                self.send_music(host, uuid);
                return;
            }
            Ask::MusicPlayVideo(query) => {
                self.music_job(host, uuid, Job::PlayVideo(query));
                return;
            }
            Ask::MusicPause(paused) => {
                self.pause(host, uuid, paused);
                return;
            }
            Ask::MusicVolume(volume) => {
                voice::music_volume(host, uuid, volume);
                self.music_of(uuid).volume = volume;
                self.send_music(host, uuid);
                return;
            }
            Ask::CallVideo(on) => {
                if on {
                    self.filming.insert(uuid);
                } else {
                    self.filming.remove(&uuid);
                }
                return;
            }
            Ask::RecordStart(to) => {
                if store.may_write(uuid, to) && !self.memos.contains_key(&uuid) {
                    voice::record_scene(host, uuid);
                    let recording = Recording {
                        to,
                        since: Instant::now(),
                        frames: Vec::new(),
                    };
                    self.recordings.insert(uuid, recording);
                }
                return;
            }
            Ask::RecordStop(send) => {
                self.end_recording(host, uuid, send);
                return;
            }
            Ask::MemoStart(to) => {
                let free = !self.recordings.contains_key(&uuid) && !self.memos.contains_key(&uuid);
                if !store.may_write(uuid, to) || !free {
                    self.queue(uuid, proto::MEMO_LEVEL, MemoLevel::STOPPED.write());
                } else if !voice::installed(host) {
                    self.queue(uuid, proto::MEMO_LEVEL, MemoLevel::STOPPED.write());
                    let line = "Les messages vocaux ont besoin du chat vocal sur le serveur.";
                    self.notice(uuid, Notice::info(line));
                } else {
                    voice::record(host, uuid);
                    let recording = MemoRecording {
                        to,
                        since: Instant::now(),
                        recorder: Recorder::default(),
                    };
                    self.memos.insert(uuid, recording);
                }
                return;
            }
            Ask::MemoStop(send) => {
                self.end_memo(host, uuid, send);
                return;
            }
            Ask::Memo(id) => {
                match store.memo_file(uuid, id) {
                    Some(file) => self.queue(uuid, proto::MEMO, proto::write_memo(id, &file)),
                    None => self.notice(uuid, Notice::info("Ce message vocal n'est plus là.")),
                }
                return;
            }
            Ask::Print {
                photo,
                width,
                height,
            } => {
                self.print(host, player, photo, [width, height]);
                return;
            }
            Ask::PlayClip(clip) => {
                self.play_clip(host, uuid, clip);
                return;
            }
            Ask::Shop => {
                self.shop(host, player);
                return;
            }
            Ask::Buy(id) => {
                self.buy(host, player, id);
                return;
            }
            Ask::Haggle(id) => {
                self.haggle(host, player, id);
                return;
            }
            Ask::Pose(hold) => {
                self.hold(&*host, uuid, hold);
                return;
            }
            Ask::Screen(glance) => {
                if glance.app == Glance::LOCKED {
                    self.glances.remove(&uuid);
                } else {
                    self.glances.insert(uuid, glance);
                }
                return;
            }
            Ask::Poster(clip) => {
                let file = store.clip_file(uuid, clip);
                let movie = file.as_deref().and_then(Movie::read);
                if let Some(frame) = movie.as_ref().and_then(Movie::poster) {
                    let poster = proto::write_poster(clip, frame);
                    self.queue(uuid, proto::POSTER, poster);
                }
                return;
            }
            Ask::Dial(number) => {
                let service = emergency::dial(host, uuid, &number);
                let (name, result) = match emergency::route(&number, service, |n| store.owner(n)) {
                    // A player's number calls them, as from the contacts;
                    // one who isn't on doesn't ring.
                    Route::Player(who) if host.player(who).is_some() => {
                        self.ask(host, player, Ask::Call(who));
                        return;
                    }
                    Route::Player(who) => {
                        (store.name(who).to_owned(), Err("Hors ligne".to_owned()))
                    }
                    Route::Service(name, said) => {
                        log::info!("smartphone: {uuid:032x} called {number} ({name})");
                        (name, said)
                    }
                    Route::Nobody => (String::new(), Err("Numéro non attribué".to_owned())),
                };
                let dialed = proto::Dialed {
                    number,
                    name,
                    ok: result.is_ok(),
                    text: result.unwrap_or_else(|e| e),
                };
                self.queue(uuid, proto::DIALED, dialed.write());
                return;
            }
        }
        self.album(uuid);
    }

    /// A frame of `player`'s camera: for their call, or the video message
    /// they record.
    pub fn frame(&mut self, player: PlayerRef, purpose: u8, frame: &[u8]) {
        let uuid = player.uuid();
        let now = Instant::now();
        if frame.len() > proto::MAX_FRAME
            || self
                .last_frame
                .get(&uuid)
                .is_some_and(|t| now - *t < FRAME_PAUSE)
        {
            return;
        }
        self.last_frame.insert(uuid, now);
        if purpose == proto::FOR_RECORDING {
            let most = (movie::MAX_SECONDS * video::CAMERA_FPS) as usize;
            if let Some(recording) = self.recordings.get_mut(&uuid)
                && recording.frames.len() < most
            {
                let at = now - recording.since;
                recording.frames.push((at, frame.to_vec()));
            }
            return;
        }
        if !self.filming.contains(&uuid) {
            return;
        }
        let Some(call) = self.calls.call_of(uuid) else {
            return;
        };
        let joined = |who: u128| {
            call.members
                .iter()
                .any(|m| m.who == who && m.state == calls::State::Joined)
        };
        if !joined(uuid) || call.live.is_none() {
            return;
        }
        for member in &call.members {
            if member.who != uuid && member.state == calls::State::Joined {
                self.frames.insert((member.who, uuid), frame.to_vec());
            }
        }
    }

    /// The video message `uuid` recorded goes to whom it's for, once its
    /// sound is made, or away.
    fn end_recording(&mut self, host: &mut dyn ServerHost, uuid: u128, send: bool) {
        let sound = voice::recorded_scene(host, uuid);
        let Some(recording) = self.recordings.remove(&uuid) else {
            return;
        };
        if !send || recording.frames.is_empty() || !self.in_time(uuid, recording.to) {
            return;
        }
        let length = recording.since.elapsed();
        let (done, filmed) = mpsc::channel();
        let make = move || {
            let movie = Movie {
                fps: video::CAMERA_FPS as u8,
                frames: movie::even(&recording.frames, video::CAMERA_FPS, length),
                voice: sound.map(|mix| mix()).unwrap_or_default(),
            };
            let _ = done.send(Filmed {
                from: uuid,
                to: recording.to,
                movie,
            });
        };
        let thread = std::thread::Builder::new().name("smartphone video".into());
        match thread.spawn(make) {
            Ok(_) => self.filmed.push(filmed),
            Err(e) => log::error!("smartphone: no thread for a video message: {e}"),
        }
    }

    /// Sends the video messages whose sound is ready.
    fn send_filmed(&mut self, host: &mut dyn ServerHost) {
        let mut ready = Vec::new();
        self.filmed.retain(|filmed| match filmed.try_recv() {
            Ok(filmed) => {
                ready.push(filmed);
                false
            }
            Err(e) => e == TryRecvError::Empty,
        });
        for filmed in ready {
            self.send_movie(host, filmed);
        }
    }

    fn send_movie(&mut self, host: &mut dyn ServerHost, filmed: Filmed) {
        let Filmed {
            from: uuid,
            to,
            movie,
        } = filmed;
        let Some(store) = &mut self.store else {
            return;
        };
        let seconds = movie.seconds();
        if let Err(e) = store.clip(uuid, to, clock::now_secs(), seconds, &movie.write()) {
            log::error!("smartphone: saving a video message: {e}");
            self.notice(uuid, Notice::info("La vidéo n'a pas pu être envoyée."));
            return;
        }
        save(store);
        self.sent(host, uuid, to, NoticeKind::Video, "t'a envoyé une vidéo", 0);
    }

    /// Whether `from` may write to `to` now: to everyone, not twice within
    /// [`GENERAL_PAUSE`].
    fn in_time(&mut self, from: u128, to: u128) -> bool {
        if to != GENERAL {
            return true;
        }
        let now = Instant::now();
        let last = self.last_general.get(&from);
        if last.is_some_and(|t| now - *t < GENERAL_PAUSE) {
            self.notice(from, Notice::info("Doucement ! Un message à la fois."));
            return false;
        }
        self.last_general.insert(from, now);
        true
    }

    /// A message of `from` to `to` is kept: both phones show it, and `to`
    /// is told. Everyone's learn of it within a second, without a word:
    /// only their unread count goes up.
    fn sent(
        &mut self,
        host: &dyn ServerHost,
        from: u128,
        to: u128,
        kind: NoticeKind,
        text: &str,
        photo: u32,
    ) {
        self.thread(from, to);
        self.directory(host, from);
        if to == GENERAL {
            self.general_news = true;
            return;
        }
        self.directory(host, to);
        let notice = Notice {
            kind,
            from,
            title: self.name(from),
            text: text.to_owned(),
            photo,
        };
        self.notice(to, notice);
    }

    /// Takes the voice that came for each voice message being recorded,
    /// tells each phone how loud it is, and sends those a minute long.
    fn listen(&mut self, host: &mut dyn ServerHost) {
        let tell = self.ticks.is_multiple_of(2);
        let mut full = Vec::new();
        let mut levels = Vec::new();
        for (&uuid, recording) in &mut self.memos {
            let new = voice::recorded(host, uuid);
            voice::record(host, uuid);
            recording.recorder.take(new, recording.since.elapsed());
            if recording.recorder.full() {
                full.push(uuid);
            } else if tell {
                levels.push((uuid, recording.recorder.loudest()));
            }
        }
        for (uuid, level) in levels {
            let level = MemoLevel {
                recording: true,
                level,
            };
            self.queue(uuid, proto::MEMO_LEVEL, level.write());
        }
        for uuid in full {
            self.end_memo(host, uuid, true);
        }
    }

    /// The voice message `uuid` recorded goes to whom it's for, or away.
    fn end_memo(&mut self, host: &mut dyn ServerHost, uuid: u128, send: bool) {
        let Some(mut recording) = self.memos.remove(&uuid) else {
            return;
        };
        let new = voice::recorded(host, uuid);
        recording.recorder.take(new, recording.since.elapsed());
        self.queue(uuid, proto::MEMO_LEVEL, MemoLevel::STOPPED.write());
        if !send {
            return;
        }
        let Some((memo, wave)) = recording.recorder.finish() else {
            let line = "Rien n'est venu du micro : il faut le mod Voice Chat, micro allumé.";
            self.notice(uuid, Notice::info(line));
            return;
        };
        let to = recording.to;
        if !self.in_time(uuid, to) {
            return;
        }
        let Some(store) = &mut self.store else {
            return;
        };
        let seconds = memo.seconds();
        if let Err(e) = store.memo(uuid, to, clock::now_secs(), seconds, wave, &memo.write()) {
            log::error!("smartphone: saving a voice message: {e}");
            self.notice(
                uuid,
                Notice::info("Le message vocal n'a pas pu être envoyé."),
            );
            return;
        }
        save(store);
        let length = crate::ui::duration(u32::from(seconds));
        let text = format!("t'a envoyé un message vocal ({length})");
        self.sent(host, uuid, to, NoticeKind::Text, &text, 0);
    }

    /// `uuid` plays a video message, its voice from their phone.
    fn play_clip(&mut self, host: &mut dyn ServerHost, uuid: u128, clip: u32) {
        let Some(store) = &self.store else {
            return;
        };
        let file = store.clip_file(uuid, clip);
        let Some(movie) = file.as_deref().and_then(Movie::read) else {
            self.notice(uuid, Notice::info("Cette vidéo n'est plus là."));
            return;
        };
        let author = store
            .clip_author(clip)
            .map_or_else(|| "?".to_owned(), |a| store.name(a).to_owned());
        self.stop_playing(host, uuid);
        let from = self
            .source_of(host, uuid)
            .unwrap_or(voice::From::Player(uuid));
        voice::play_clip(host, uuid, movie.voice.clone(), from);
        let track = proto::Track {
            title: format!("Vidéo de {author}"),
            url: String::new(),
            seconds: u32::from(movie.seconds()),
        };
        let screen = Screen::Clip {
            movie,
            clock: Clock::new(),
            shown: usize::MAX,
        };
        self.screens.insert(uuid, screen);
        self.clocks.insert(uuid, Clock::new());
        let music = self.music_of(uuid);
        music.playing = Some(track);
        music.video = true;
        music.paused = false;
        music.error.clear();
        self.send_music(host, uuid);
    }

    /// Stops what `uuid` plays: music, video or video message.
    fn stop_playing(&mut self, host: &dyn ServerHost, uuid: u128) {
        voice::stop_music(host, uuid);
        if matches!(self.screens.remove(&uuid), Some(Screen::Clip { .. })) {
            voice::stop_clip(host, uuid);
        }
        self.clocks.remove(&uuid);
        self.frames.remove(&(uuid, 0));
        self.tube_frames.remove(&uuid);
        let music = self.music_of(uuid);
        music.playing = None;
        music.video = false;
        music.paused = false;
    }

    fn pause(&mut self, host: &dyn ServerHost, uuid: u128, paused: bool) {
        if self.music.get(&uuid).is_none_or(|m| m.playing.is_none()) {
            return;
        }
        let from = self.source_of(host, uuid);
        match self.screens.get_mut(&uuid) {
            Some(Screen::Clip { movie, clock, .. }) => {
                clock.pause(paused);
                // A video message's voice can't pause: it stops, and plays
                // on from about where it was.
                if paused {
                    voice::stop_clip(host, uuid);
                } else {
                    let skip = (clock.elapsed().as_millis() / 20) as usize;
                    let rest = movie.voice.get(skip..).unwrap_or_default().to_vec();
                    voice::play_clip(host, uuid, rest, from.unwrap_or(voice::From::Player(uuid)));
                }
            }
            Some(Screen::Tube(tube)) => {
                tube.pause(paused);
                voice::pause_music(host, uuid, paused);
            }
            None => voice::pause_music(host, uuid, paused),
        }
        if let Some(clock) = self.clocks.get_mut(&uuid) {
            clock.pause(paused);
        }
        self.music_of(uuid).paused = paused;
        self.send_music(host, uuid);
    }

    /// Where `uuid`'s sound plays from: their phone, on them or where it
    /// lies. None when they have none any more.
    fn source_of(&self, host: &dyn ServerHost, uuid: u128) -> Option<voice::From> {
        if host.player(uuid).is_some_and(|p| carries_phone(host, p)) {
            return Some(voice::From::Player(uuid));
        }
        let (item, dimension) = self.dropped.get(&uuid)?;
        let pos = item.entity().position(host)?;
        Some(voice::From::At {
            dimension: dimension.clone(),
            pos,
        })
    }

    /// Sounds follow the phones: on the player, or where it lies. A phone
    /// picked up by someone else, or gone, stops them.
    fn follow_phones(&mut self, host: &dyn ServerHost) {
        let playing: Vec<u128> = self
            .music
            .iter()
            .filter(|(_, m)| m.playing.is_some())
            .map(|(&uuid, _)| uuid)
            .collect();
        for uuid in playing {
            let Some(from) = self.source_of(host, uuid) else {
                self.stop_playing(host, uuid);
                self.dropped.remove(&uuid);
                self.send_music(host, uuid);
                continue;
            };
            if from == voice::From::Player(uuid) {
                self.dropped.remove(&uuid);
            }
            if self.sources.get(&uuid) != Some(&from) {
                voice::play_from(host, uuid, from.clone());
                self.sources.insert(uuid, from);
            }
        }
    }

    /// Each video's next frame, when it's time.
    fn screens(&mut self, host: &dyn ServerHost) {
        let mut ended = Vec::new();
        for (&uuid, screen) in &mut self.screens {
            match screen {
                Screen::Tube(tube) => {
                    let waiting = self.tube_frames.entry(uuid).or_default();
                    for (number, frame) in tube.ready() {
                        let number = u128::from(number);
                        waiting.push_back(proto::write_video(proto::OF_TUBE, number, &frame));
                    }
                    // A connection that can't keep up loses the oldest.
                    while waiting.len() > TUBE_WAITING {
                        waiting.pop_front();
                    }
                }
                Screen::Clip {
                    movie,
                    clock,
                    shown,
                } => {
                    let fps = f64::from(movie.fps.max(1));
                    let due = (clock.elapsed().as_secs_f64() * fps) as usize;
                    if due >= movie.frames.len() {
                        ended.push(uuid);
                    } else if due != *shown {
                        *shown = due;
                        self.frames.insert((uuid, 0), movie.frames[due].clone());
                    }
                }
            }
        }
        for uuid in ended {
            self.screens.remove(&uuid);
            self.clocks.remove(&uuid);
            let music = self.music_of(uuid);
            music.playing = None;
            music.video = false;
            music.paused = false;
            self.send_music(host, uuid);
        }
    }

    fn music_of(&mut self, uuid: u128) -> &mut Music {
        self.music.entry(uuid).or_insert_with(|| Music {
            volume: 100,
            ..Music::default()
        })
    }

    /// `viewer` asks `target` to share their position.
    fn ask_position(&mut self, host: &mut dyn ServerHost, viewer: u128, target: u128) {
        let Some(store) = &self.store else {
            return;
        };
        let name = store.name(target).to_owned();
        let line = if host.player(target).is_none() {
            Some(format!("{name} n'est pas connecté."))
        } else {
            match self.sharing.ask(viewer, target, Instant::now()) {
                Ok(()) => None,
                Err(locate::Refusal::Yourself) => Some("Tu sais déjà où tu es !".into()),
                Err(locate::Refusal::Already) => Some(format!("Tu vois déjà {name}.")),
                Err(locate::Refusal::Waiting) => Some(format!("{name} n'a pas encore répondu.")),
            }
        };
        if let Some(line) = line {
            self.notice(viewer, Notice::info(&line));
            return;
        }
        let from_name = store.name(viewer).to_owned();
        self.notice(viewer, Notice::info(&format!("Demande envoyée à {name}.")));
        self.notice(
            target,
            Notice {
                kind: NoticeKind::Locate,
                from: viewer,
                title: from_name,
                text: "veut voir ta position".into(),
                photo: 0,
            },
        );
        self.locate(host, viewer);
        self.locate(host, target);
    }

    fn music_job(&mut self, host: &mut dyn ServerHost, uuid: u128, job: Job) {
        let available = voice::installed(host);
        let started = available && self.jukebox.start(uuid, job);
        let music = self.music_of(uuid);
        music.available = available;
        music.error = if !available {
            "Le serveur n'a pas le mod voice_server.".into()
        } else if started {
            String::new()
        } else {
            "Patiente, la recherche précédente n'est pas finie.".into()
        };
        self.send_music(host, uuid);
    }

    fn send_music(&mut self, host: &dyn ServerHost, uuid: u128) {
        let available = voice::installed(host);
        let busy = self.jukebox.is_busy(uuid);
        let elapsed = self.clocks.get(&uuid).map_or(0, |c| c.elapsed().as_secs());
        let music = self.music_of(uuid);
        music.available = available;
        music.busy = busy;
        music.elapsed = elapsed as u32;
        let bytes = music.write();
        self.queue(uuid, proto::MUSIC, bytes);
    }

    /// The phone was thrown away: a player left with no phone hangs up,
    /// and their music plays from where it lies.
    pub fn dropped(&mut self, host: &mut dyn ServerHost, uuid: u128, item: ItemEntityRef) {
        if let Some(dimension) = host.player(uuid).and_then(|p| p.dimension(&*host)) {
            self.dropped.insert(uuid, (item, dimension.to_string()));
        }
        if self.calls.member(uuid).is_none() {
            return;
        }
        if host.player(uuid).is_some_and(|p| carries_phone(&*host, p)) {
            return;
        }
        self.hang_up_phoneless(host, uuid);
    }

    fn hang_up_phoneless(&mut self, host: &mut dyn ServerHost, uuid: u128) {
        self.phoneless.remove(&uuid);
        let events = self.calls.hang_up(uuid);
        if !events.is_empty() {
            self.notice(
                uuid,
                Notice::info("Appel coupé : tu as lâché ton téléphone."),
            );
        }
        self.call_events(host, events);
    }

    /// Puts a photo in `to`'s gallery, even while they are away, or shows
    /// it to everyone.
    fn send(&mut self, host: &mut dyn ServerHost, from: u128, photo: u32, to: u128) {
        if !self.may_write(from, to) || !self.in_time(from, to) {
            return;
        }
        let Some(store) = &mut self.store else {
            return;
        };
        // A message in their conversation, the photo in their gallery.
        store.share(from, to, clock::now_secs(), photo);
        save(store);
        self.sent(
            host,
            from,
            to,
            NoticeKind::Photo,
            "t'a envoyé une photo",
            photo,
        );
        if to != GENERAL {
            self.album(to);
        }
    }

    fn text(&mut self, host: &mut dyn ServerHost, from: u128, to: u128, text: &str) {
        let text = crate::store::clean_text(text);
        if text.is_empty() || !self.may_write(from, to) || !self.in_time(from, to) {
            return;
        }
        let Some(store) = &mut self.store else {
            return;
        };
        store.text(from, to, clock::now_secs(), &text);
        save(store);
        self.sent(host, from, to, NoticeKind::Text, &text, 0);
    }

    /// Whether `who` may change or share a point now: not twice within
    /// `pause`.
    fn point_in_time(&mut self, who: u128, pause: Duration) -> bool {
        let now = Instant::now();
        if self.last_point.get(&who).is_some_and(|t| now - *t < pause) {
            self.notice(who, Notice::info("Doucement, un à la fois !"));
            return false;
        }
        self.last_point.insert(who, now);
        true
    }

    /// Sends one of `from`'s points to `to`, as a message.
    fn share_point(&mut self, host: &dyn ServerHost, from: u128, id: u32, to: u128) {
        let points = self.store.as_ref().map(|s| s.points(from));
        let point = points.and_then(|p| p.into_iter().find(|p| p.id == id));
        let Some(point) = point else {
            return;
        };
        if !self.may_write(from, to)
            || !self.point_in_time(from, SHARE_PAUSE)
            || !self.in_time(from, to)
        {
            return;
        }
        let Some(store) = &mut self.store else {
            return;
        };
        let line = format!("t'a envoyé un point : {}", point.place.name);
        store.share_point(from, to, clock::now_secs(), point.place);
        save(store);
        self.sent(host, from, to, NoticeKind::Text, &line, 0);
    }

    /// Sends `uuid` their points, and which world they are in.
    fn points(&mut self, uuid: u128) {
        let Some(store) = &self.store else {
            return;
        };
        let points = Points {
            world: store.world(),
            points: store.points(uuid),
        };
        self.queue(uuid, proto::POINTS, points.write());
    }

    fn may_write(&self, from: u128, to: u128) -> bool {
        self.store.as_ref().is_some_and(|s| s.may_write(from, to))
    }

    fn thread(&mut self, uuid: u128, with: u128) {
        let Some(store) = &self.store else {
            return;
        };
        let lines = store
            .thread(uuid, with, THREAD)
            .into_iter()
            .map(|m| Line {
                mine: m.from == uuid,
                author: if with == GENERAL {
                    store.name(m.from).to_owned()
                } else {
                    String::new()
                },
                sent: m.sent,
                text: match &m.point {
                    // Of a world that is no more: only its name is left.
                    Some((world, place)) if *world != store.world() => {
                        format!("Un point d'un autre monde : {}", place.name)
                    }
                    _ => m.text.clone(),
                },
                point: m
                    .point
                    .as_ref()
                    .filter(|(world, _)| *world == store.world())
                    .map(|(_, place)| place.clone()),
                photo: m.photo,
                clip: m.clip,
                seconds: m.seconds,
                memo: m.memo,
                wave: m.wave.clone(),
            })
            .collect();
        self.queue(uuid, proto::THREAD, Thread { with, lines }.write());
    }

    /// Tells the players and the voice what happened to their calls.
    fn call_events(&mut self, host: &dyn ServerHost, events: Vec<calls::Event>) {
        for event in events {
            match event {
                calls::Event::Changed(who) => {
                    self.met(host, who);
                    let call = self.call_state(who);
                    self.queue(who, proto::CALL, call.write());
                }
                calls::Event::Refused { to, why } => {
                    let line = match why {
                        Refusal::Ringing => "Réponds d'abord à l'appel qui sonne.",
                        Refusal::Busy => "La ligne est occupée.",
                        Refusal::AlreadyThere => "Ce joueur est déjà dans l'appel.",
                        Refusal::Full => "L'appel est complet.",
                        Refusal::Offline => "Ce joueur n'est pas connecté.",
                        Refusal::Yourself => "Tu ne peux pas t'appeler toi-même.",
                    };
                    self.notice(to, Notice::info(line));
                }
                calls::Event::Missed {
                    caller,
                    callee,
                    rang_out,
                } => {
                    let notice = Notice {
                        kind: NoticeKind::MissedCall,
                        from: caller,
                        title: self.name(caller),
                        text: "Appel manqué".into(),
                        photo: 0,
                    };
                    self.notice(callee, notice);
                    if rang_out {
                        let line = format!("{} ne répond pas.", self.name(callee));
                        self.notice(caller, Notice::info(&line));
                    }
                }
                calls::Event::Declined { caller, callee } => {
                    if caller != callee {
                        let line = format!("{} n'a pas décroché.", self.name(callee));
                        self.notice(caller, Notice::info(&line));
                    }
                }
                calls::Event::Started(a, b) => voice::started(host, a, b),
                calls::Event::Joined { member, new } => voice::joined(host, member, new),
                calls::Event::Left(who) => voice::left(host, who),
            }
        }
    }

    /// Keeps who `who` is on a call with, or called by, so that they can
    /// add them to their contacts.
    fn met(&mut self, host: &dyn ServerHost, who: u128) {
        let (Some(store), Some(call)) = (&mut self.store, self.calls.call_of(who)) else {
            return;
        };
        let mut new = false;
        for other in &call.members {
            if other.state == calls::State::Joined {
                new |= store.called(who, other.who, clock::now_secs());
            }
        }
        if new {
            save(store);
            self.directory(host, who);
        }
    }

    /// `who`'s call as their phone shows it.
    fn call_state(&self, who: u128) -> Call {
        let (Some(call), Some(me)) = (self.calls.call_of(who), self.calls.member(who)) else {
            return Call::Idle;
        };
        if me.state == calls::State::Ringing {
            let others = call
                .members
                .iter()
                .filter(|m| m.state == calls::State::Joined && m.who != me.by)
                .map(|m| self.name(m.who))
                .collect();
            return Call::Ringing {
                from: me.by,
                name: self.name(me.by),
                others,
            };
        }
        let people = call
            .members
            .iter()
            .filter(|m| m.who != who)
            .map(|m| Peer {
                uuid: m.who,
                name: self.name(m.who),
                ringing: m.state == calls::State::Ringing,
            })
            .collect();
        Call::On {
            people,
            secs: call.live.map(|t| t.elapsed().as_secs() as u32),
        }
    }

    fn name(&self, who: u128) -> String {
        self.store
            .as_ref()
            .map_or_else(|| "?".to_owned(), |s| s.name(who).to_owned())
    }

    /// `uuid`'s side of the map: where the players they see are.
    fn locate(&mut self, host: &dyn ServerHost, uuid: u128) {
        let named = |list: Vec<u128>| -> Vec<(u128, String)> {
            list.into_iter().map(|w| (w, self.name(w))).collect()
        };
        let seeing = self
            .sharing
            .seeing(uuid)
            .into_iter()
            .filter_map(|w| spot(host, w, self.name(w)))
            .collect();
        let locate = Locate {
            seeing,
            shown_to: named(self.sharing.shown_to(uuid)),
            asked_by: named(self.sharing.asked_by(uuid)),
            asking: named(self.sharing.asking(uuid)),
        };
        if locate.is_empty() {
            self.locating.remove(&uuid);
        } else {
            self.locating.insert(uuid);
        }
        self.queue(uuid, proto::LOCATE, locate.write());
    }

    /// `uuid`'s number, contacts and conversations.
    fn directory(&mut self, host: &dyn ServerHost, uuid: u128) {
        self.directory_without(host, uuid, None);
    }

    fn directory_without(&mut self, host: &dyn ServerHost, uuid: u128, leaving: Option<u128>) {
        let Some(store) = &self.store else {
            return;
        };
        let online = |who: u128| Some(who) != leaving && host.player(who).is_some();
        // Contacts first, those online first; then the others written to,
        // and those who called.
        let mut people: Vec<u128> = store.contacts(uuid).to_vec();
        people.sort_by_key(|&who| !online(who));
        for other in store.conversations(uuid) {
            if !people.contains(&other) {
                people.push(other);
            }
        }
        let strangers = store.strangers(uuid, clock::now_secs());
        for &other in strangers.keys() {
            if !people.contains(&other) {
                people.push(other);
            }
        }
        let last = store.thread(uuid, GENERAL, 1).pop();
        let general = Person {
            uuid: GENERAL,
            name: "Tout le monde".into(),
            unread: store.unread_from(uuid, GENERAL) as u16,
            last: last.map_or_else(String::new, |m| {
                format!("{} : {}", store.name(m.from), preview(m))
            }),
            last_sent: last.map_or(0, |m| m.sent),
            ..Person::default()
        };
        let people = people
            .into_iter()
            .map(|who| {
                let last = store.thread(uuid, who, 1).pop();
                // Whether someone is on, and since when not, only for
                // the player's contacts.
                let contact = store.contacts(uuid).contains(&who);
                Person {
                    uuid: who,
                    name: store.name(who).to_owned(),
                    number: store.number(who).unwrap_or(0),
                    online: contact && online(who),
                    contact,
                    last_seen: if contact {
                        store.last_seen(who).unwrap_or(0)
                    } else {
                        0
                    },
                    unread: store.unread_from(uuid, who).min(999) as u16,
                    last: last.map_or("", preview).to_owned(),
                    last_sent: last.map_or(0, |m| m.sent),
                    reached: strangers.get(&who).map_or(0, |s| s.0),
                    called: strangers.get(&who).is_some_and(|s| s.1),
                }
            })
            .chain([general])
            .collect();
        let directory = Directory {
            number: store.number(uuid).unwrap_or(0),
            people,
        };
        self.queue(uuid, proto::DIRECTORY, directory.write());
    }

    /// `uuid` came (`here`) or left: when, kept, and told to the players
    /// online who have them in their contacts. Nobody else learns of it.
    fn presence(&mut self, host: &dyn ServerHost, uuid: u128, here: bool) {
        let Some(store) = &mut self.store else {
            return;
        };
        store.seen(uuid, clock::now_secs());
        save(store);
        let leaving = (!here).then_some(uuid);
        let mut told = store.contact_of(uuid);
        if here {
            told.push(uuid);
        }
        for who in told {
            if Some(who) != leaving && host.player(who).is_some() {
                self.directory_without(host, who, leaving);
            }
        }
    }

    /// A banner on `uuid`'s screen, if they are on.
    /// A mob died: one cap more in its drops, now and then.
    pub fn mob_died(&mut self, table: &str, by_player: bool, drops: &mut Vec<ItemStack>) {
        let (Some(bon_plan), Some(cap)) = (&mut self.bon_plan, self.cap) else {
            return;
        };
        let roll = bon_plan.dice.roll();
        let caps = bon_plan.config.caps.mob_drop(table, by_player, roll);
        drops.extend(ItemStack::new(cap, caps));
    }

    /// A chest was filled: some caps in it, now and then.
    pub fn chest_filled(&mut self, table: &str, drops: &mut Vec<ItemStack>) {
        let (Some(bon_plan), Some(cap)) = (&mut self.bon_plan, self.cap) else {
            return;
        };
        let (roll, how_many) = (bon_plan.dice.roll(), bon_plan.dice.roll());
        let caps = bon_plan.config.caps.in_chest(table, roll, how_many);
        drops.extend(ItemStack::new(cap, caps));
    }

    /// leboncoin's offers, and the caps `player` has.
    fn shop(&mut self, host: &dyn ServerHost, player: PlayerRef) {
        let Some(bon_plan) = &mut self.bon_plan else {
            return;
        };
        let now = clock::now_secs();
        if bon_plan
            .market
            .tick(now, &bon_plan.config, &mut bon_plan.dice)
        {
            bon_plan.save();
        }
        let market = &bon_plan.market;
        let uuid = player.uuid();
        let offers = market.offers.iter().map(|o| proto::Listing {
            id: o.id,
            name: o.name.clone(),
            rarity: o.rarity,
            wear: o.wear,
            seller: o.seller.clone(),
            text: o.text.clone(),
            price: market.price_for(o, uuid),
            base: o.price,
            reply: market
                .deal(o.id, uuid)
                .map_or(String::new(), |d| d.reply.clone()),
            sold: o.buyer.is_some(),
            kind: o.kind.clone(),
        });
        let shop = proto::Shop {
            open: instruments::installed(host),
            caps: instruments::caps(host, player),
            left: (market.renew_at - now).max(0) as u32,
            offers: offers.collect(),
        };
        self.queue(player.uuid(), proto::SHOP, shop.write());
    }

    /// `player` haggles over offer `id`, once a second at most.
    fn haggle(&mut self, host: &dyn ServerHost, player: PlayerRef, id: u32) {
        let uuid = player.uuid();
        if self
            .last_haggle
            .get(&uuid)
            .is_some_and(|t| t.elapsed() < HAGGLE_PAUSE)
        {
            return;
        }
        self.last_haggle.insert(uuid, Instant::now());
        let Some(bon_plan) = &mut self.bon_plan else {
            return;
        };
        let (roll, pick) = (bon_plan.dice.roll(), bon_plan.dice.roll());
        let haggled = bon_plan
            .market
            .haggle(id, uuid, &bon_plan.config, roll, pick);
        match haggled {
            Ok(_) => bon_plan.save(),
            Err(shop::Refusal::Sold) => {
                self.notice(uuid, Notice::info("Trop tard, c'est déjà vendu !"));
            }
            Err(_) => self.notice(uuid, Notice::info("Cette annonce n'existe plus.")),
        }
        self.shop(host, player);
    }

    fn buy(&mut self, host: &mut dyn ServerHost, player: PlayerRef, id: u32) {
        let uuid = player.uuid();
        let Some(bon_plan) = &mut self.bon_plan else {
            return;
        };
        let line = if !instruments::installed(&*host) {
            "leboncoin ne vend rien : il manque le mod des instruments.".to_owned()
        } else {
            let mut pocket = Pocket {
                host: &mut *host,
                player,
            };
            match bon_plan.market.buy(id, uuid, &mut pocket) {
                Ok(offer) => {
                    bon_plan.save();
                    let price = caps_text(offer.price);
                    format!("Tu as acheté : {} pour {price}.", offer.name)
                }
                Err(shop::Refusal::Short(n)) => format!("Il te manque {}.", caps_text(n)),
                Err(shop::Refusal::Sold) => "Trop tard, c'est déjà vendu !".into(),
                Err(shop::Refusal::Gone) => "Cette annonce n'existe plus.".into(),
                Err(shop::Refusal::Failed) => "L'achat n'a pas pu se faire.".into(),
            }
        };
        self.notice(uuid, Notice::info(&line));
        self.shop(host, player);
    }

    /// `player` prints photo `id` at `size` blocks: a sheet of paper a
    /// block, from their inventory, for a « Photo encadrée ».
    fn print(&mut self, host: &mut dyn ServerHost, player: PlayerRef, id: u32, size: [u8; 2]) {
        let uuid = player.uuid();
        let Some(store) = &mut self.store else {
            return;
        };
        let Some(png) = store.png(id).filter(|_| store.may_see(uuid, id)) else {
            self.notice(uuid, Notice::info("Cette photo n'est plus là."));
            return;
        };
        let shape = png::read(&png).map(|image| (image.width, image.height));
        if !shape.is_some_and(|(w, h)| frame::sizes(w, h).contains(&size)) {
            self.notice(
                uuid,
                Notice::info("Cette photo ne s'imprime pas à cette taille."),
            );
            return;
        }
        let paper = u32::from(size[0]) * u32::from(size[1]);
        let (Some(framed), Some(sheet)) = (item(&*host, frame::ITEM), item(&*host, frame::PAPER))
        else {
            return;
        };
        let Some(stack) = frame::stack(framed, id, size) else {
            return;
        };
        let line = match take_items(host, player, sheet, paper) {
            Err(missing) => {
                let s = if missing > 1 { "s" } else { "" };
                format!("Il te manque {missing} feuille{s} de papier ({paper} pour imprimer).")
            }
            Ok(()) => {
                if store.print(id) {
                    save(store);
                }
                let _ = player.give_stack(host, stack);
                format!("Photo imprimée : {}.", frame::size_text(size))
            }
        };
        self.notice(uuid, Notice::info(&line));
    }

    fn notice(&mut self, uuid: u128, notice: Notice) {
        self.queue(uuid, proto::NOTICE, notice.write());
    }

    /// Sends `uuid` their gallery.
    fn album(&mut self, uuid: u128) {
        let Some(store) = &self.store else {
            return;
        };
        let album = Album {
            photos: store.entries(uuid),
        };
        self.queue(uuid, proto::ALBUM, album.write());
    }

    fn queue(&mut self, uuid: u128, id: &'static str, bytes: Vec<u8>) {
        let outbox = self.outbox.entry(uuid).or_default();
        // A newer gallery, directory, map or music replaces one not sent yet.
        if [
            proto::ALBUM,
            proto::DIRECTORY,
            proto::LOCATE,
            proto::MUSIC,
            proto::POINTS,
        ]
        .contains(&id)
        {
            outbox.retain(|(waiting, _)| *waiting != id);
        }
        outbox.push_back((id, bytes));
    }

    /// Every tick: phones that rang too long, positions, music, and what
    /// waits to be sent.
    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        self.ticks = self.ticks.wrapping_add(1);
        if self.cap.is_none() && self.ticks.is_multiple_of(CHECK_EVERY) {
            self.cap = item(&*host, instruments::CAP);
        }
        if self.ticks.is_multiple_of(CHECK_EVERY)
            && let Some(bon_plan) = &mut self.bon_plan
            && bon_plan
                .market
                .tick(clock::now_secs(), &bon_plan.config, &mut bon_plan.dice)
        {
            bon_plan.save();
        }
        let now = Instant::now();
        let events = self.calls.tick(now);
        self.call_events(host, events);
        self.tell_holds();

        for (viewer, target) in self.sharing.tick(now) {
            let line = format!("{} n'a pas répondu à ta demande.", self.name(target));
            self.notice(viewer, Notice::info(&line));
            self.locate(host, viewer);
            self.locate(host, target);
        }
        if self.ticks.is_multiple_of(POSITIONS_EVERY) {
            let everyone: BTreeSet<u128> = self
                .sharing
                .involved()
                .union(&self.locating)
                .copied()
                .collect();
            for uuid in everyone {
                self.locate(host, uuid);
            }
        }

        for (uuid, done) in self.jukebox.done() {
            if matches!(done, Done::Playing(_) | Done::PlayingVideo(..)) {
                // What played before stops: its sound, its picture.
                if let Some(Screen::Clip { .. }) = self.screens.remove(&uuid) {
                    voice::stop_clip(host, uuid);
                }
                self.frames.remove(&(uuid, 0));
                self.tube_frames.remove(&uuid);
                self.clocks.insert(uuid, Clock::new());
                self.sources.remove(&uuid);
                let volume = self.music_of(uuid).volume;
                voice::music_volume(host, uuid, volume);
            }
            let music = self.music_of(uuid);
            music.paused = false;
            match done {
                Done::Found(results) => {
                    music.error = if results.is_empty() {
                        "Rien trouvé.".into()
                    } else {
                        String::new()
                    };
                    music.results = results;
                }
                Done::Playing(track) => {
                    music.error.clear();
                    let notice = Notice {
                        kind: NoticeKind::Music,
                        from: 0,
                        title: "Musique".into(),
                        text: track.title.clone(),
                        photo: 0,
                    };
                    music.playing = Some(track);
                    music.video = false;
                    self.notice(uuid, notice);
                }
                Done::PlayingVideo(track, tube) => {
                    music.error.clear();
                    music.playing = Some(track);
                    music.video = true;
                    self.screens.insert(uuid, Screen::Tube(tube));
                }
                Done::Failed(error) => music.error = error,
            }
            self.send_music(host, uuid);
        }

        self.screens(host);
        if self.ticks.is_multiple_of(GLANCES_EVERY) {
            self.send_glances(host);
        }
        if self.ticks.is_multiple_of(SOURCES_EVERY) {
            self.follow_phones(host);
        }
        // A recording too long ends, and goes.
        let longest = Duration::from_secs(u64::from(movie::MAX_SECONDS) + 1);
        let finished: Vec<u128> = self
            .recordings
            .iter()
            .filter(|(_, r)| r.since.elapsed() > longest)
            .map(|(&uuid, _)| uuid)
            .collect();
        for uuid in finished {
            self.end_recording(host, uuid, true);
        }
        self.send_filmed(host);
        self.listen(host);
        if self.ticks.is_multiple_of(CHECK_EVERY) {
            if std::mem::take(&mut self.general_news) {
                let here: Vec<u128> = self.here.iter().copied().collect();
                for uuid in here {
                    self.directory(host, uuid);
                }
            }
            self.check_phones(host);
            let playing: Vec<u128> = self
                .music
                .iter()
                .filter(|(_, m)| m.playing.is_some())
                .map(|(&uuid, _)| uuid)
                .collect();
            for uuid in playing {
                // A video message's voice isn't music.
                if matches!(self.screens.get(&uuid), Some(Screen::Clip { .. })) {
                    continue;
                }
                let now_playing = voice::now_playing(host, uuid);
                if let Some(music) = self.music.get_mut(&uuid)
                    && music.playing != now_playing
                {
                    if now_playing.is_none() {
                        music.video = false;
                        music.paused = false;
                        self.screens.remove(&uuid);
                        self.clocks.remove(&uuid);
                    }
                    music.playing = now_playing;
                    self.send_music(host, uuid);
                }
            }
            // Players off a call send their camera no more.
            let calls = &self.calls;
            self.filming.retain(|uuid| calls.call_of(*uuid).is_some());
        }
        self.flush(host);
    }

    /// Hangs up players on a call who put their phone away for good: two
    /// checks in a row without it, so moving it in the inventory doesn't.
    fn check_phones(&mut self, host: &mut dyn ServerHost) {
        for uuid in self.calls.everyone() {
            let has_one = host.player(uuid).is_none_or(|p| carries_phone(&*host, p));
            if has_one {
                self.phoneless.remove(&uuid);
                continue;
            }
            let strikes = self.phoneless.entry(uuid).or_default();
            *strikes += 1;
            if *strikes >= 2 {
                self.hang_up_phoneless(host, uuid);
            }
        }
    }

    /// Sends what waits, as far as each connection takes it this tick.
    fn flush(&mut self, host: &mut dyn ServerHost) {
        for (&uuid, outbox) in &mut self.outbox {
            let Some(player) = host.player(uuid) else {
                outbox.clear();
                continue;
            };
            while let Some((id, bytes)) = outbox.pop_front() {
                let payload = PayloadBytes(bytes);
                match player.send_payload(host, &PayloadId(id.into()), payload.clone()) {
                    Ok(_) => {}
                    Err(PayloadSendError::Backpressure) => {
                        outbox.push_front((id, payload.0));
                        break;
                    }
                    Err(e) => log::warn!("smartphone: sending {id}: {e:?}"),
                }
            }
        }
        self.outbox.retain(|_, outbox| !outbox.is_empty());
        // Frames: the latest of each, as far as the connection takes them.
        let mut sent = Vec::new();
        for (&(to, from), frame) in &self.frames {
            let Some(player) = host.player(to) else {
                sent.push((to, from));
                continue;
            };
            let kind = if from == 0 {
                proto::OF_PLAYER
            } else {
                proto::OF_CALL
            };
            let payload = PayloadBytes(proto::write_video(kind, from, frame));
            match player.send_payload(host, &PayloadId(proto::VIDEO.into()), payload) {
                Err(PayloadSendError::Backpressure) => {}
                Ok(_) => sent.push((to, from)),
                Err(e) => {
                    log::warn!("smartphone: sending a frame: {e:?}");
                    sent.push((to, from));
                }
            }
        }
        for key in sent {
            self.frames.remove(&key);
        }
        for (&to, waiting) in &mut self.tube_frames {
            let Some(player) = host.player(to) else {
                waiting.clear();
                continue;
            };
            while let Some(frame) = waiting.pop_front() {
                let payload = PayloadBytes(frame);
                match player.send_payload(host, &PayloadId(proto::VIDEO.into()), payload.clone()) {
                    Ok(_) => {}
                    Err(PayloadSendError::Backpressure) => {
                        waiting.push_front(payload.0);
                        break;
                    }
                    Err(e) => log::warn!("smartphone: sending a frame: {e:?}"),
                }
            }
        }
        self.tube_frames.retain(|_, waiting| !waiting.is_empty());
    }
}

/// An item by its id, vanilla's or a mod's.
pub fn item(host: &dyn Host, id: &str) -> Option<ItemKey> {
    host.item_key(&Identifier::parse(id).ok()?)
}

/// Takes `count` of `item` from `player`'s main inventory: all of them,
/// or none and how many are missing.
fn take_items(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    item: ItemKey,
    count: u32,
) -> Result<(), u32> {
    let found: Vec<(u32, ItemStack)> = player
        .inventory_slots(&*host)
        .unwrap_or_default()
        .into_iter()
        .filter(|(slot, s)| *slot < 36 && s.item() == item)
        .collect();
    let have: u32 = found.iter().map(|(_, s)| s.count()).sum();
    if have < count {
        return Err(count - have);
    }
    let mut left = count;
    for (slot, stack) in found {
        if left == 0 {
            break;
        }
        let take = left.min(stack.count());
        left -= take;
        let rest = stack.shrink(take);
        if player.set_inventory_slot(host, slot, rest).is_err() {
            log::error!("smartphone: couldn't take items from slot {slot}");
            return Err(left + take);
        }
    }
    Ok(())
}

pub fn is_phone(host: &dyn Host, stack: &ItemStack) -> bool {
    let kind = Some(stack.item());
    item(host, ITEM) == kind || item(host, CRACKED) == kind
}

pub fn is_cracked(host: &dyn Host, stack: &ItemStack) -> bool {
    item(host, CRACKED) == Some(stack.item())
}

/// A phone in the player's inventory, or held by the mouse in a menu.
fn carries_phone(host: &dyn Host, player: PlayerRef) -> bool {
    let in_inventory = player
        .inventory(host)
        .is_some_and(|items| items.iter().any(|s| is_phone(host, s)));
    let carried = || {
        player
            .container_menu(host)
            .and_then(|menu| menu.carried(host))
            .flatten()
            .is_some_and(|s| is_phone(host, &s))
    };
    // The main inventory leaves the off hand out.
    let off_hand = || {
        LivingRef::new(player.entity())
            .hand_item(host, Hand::Off)
            .is_some_and(|s| is_phone(host, &s))
    };
    in_inventory || carried() || off_hand()
}

/// Whether one whose eyes are at `eye`, looking `yaw` and `pitch` (the
/// game's degrees), looks at `at`, within `distance`: less than 50
/// degrees from where they look.
fn looks_at(eye: [f64; 3], yaw: f64, pitch: f64, at: [f64; 3], distance: f64) -> bool {
    let to = [at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]];
    let far = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt();
    if far > distance {
        return false;
    }
    if far < 0.5 {
        return true;
    }
    let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
    let look = [
        -yaw.sin() * pitch.cos(),
        -pitch.sin(),
        yaw.cos() * pitch.cos(),
    ];
    let dot = (look[0] * to[0] + look[1] * to[1] + look[2] * to[2]) / far;
    dot >= 50f64.to_radians().cos()
}

/// Where `who` is, if they are on.
fn spot(host: &dyn ServerHost, who: u128, name: String) -> Option<Spot> {
    let player = host.player(who)?;
    Some(Spot {
        uuid: who,
        name,
        dimension: player.dimension(host)?.to_string(),
        pos: player.entity().position(host)?,
    })
}

fn give_phone(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(stack) = item(&*host, ITEM).and_then(|key| ItemStack::new(key, 1)) else {
        log::error!("smartphone: the game doesn't know {ITEM}");
        return;
    };
    if let Err(e) = player.give_stack(host, stack) {
        log::warn!("smartphone: giving a phone: {e:?}");
    }
}

/// A message on the line of its conversation, in the list.
fn preview(m: &Message) -> &str {
    if m.clip != 0 {
        "Vidéo"
    } else if m.memo != 0 {
        "Message vocal"
    } else if m.photo != 0 {
        "Photo"
    } else if m.point.is_some() {
        "Point"
    } else {
        &m.text
    }
}

/// The id of the world in `folder`, kept in it, drawn at random the first
/// time: the phones keep their map under it, and a new world, even of the
/// same seed, gets a blank one.
fn world_id(folder: &Path) -> u128 {
    let file = folder.join("smartphone.txt");
    let kept = std::fs::read_to_string(&file).ok();
    if let Some(id) = kept.and_then(|text| parse_uuid(text.trim())) {
        return id;
    }
    let draw = || u128::from(RandomState::new().hash_one(Instant::now()));
    let id = draw() << 64 | draw();
    match std::fs::write(&file, format_uuid(id)) {
        Ok(()) => id,
        // Another one at each start would lose the maps each time.
        Err(e) => {
            log::error!("smartphone: writing {}: {e}", file.display());
            0
        }
    }
}

/// A phone number, drawn at random.
fn random_number() -> u16 {
    (RandomState::new().hash_one(Instant::now()) % 10_000) as u16
}

/// `1 capsule`, `12 capsules`.
fn caps_text(n: u32) -> String {
    if n == 1 {
        "1 capsule".into()
    } else {
        format!("{n} capsules")
    }
}

fn save(store: &Store) {
    if let Err(e) = store.save() {
        log::error!("smartphone: saving index.json: {e}");
    }
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.tell(host, Text::literal(line));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_to_everyone_takes_a_pause() {
        let mut server = Server::default();
        assert!(server.in_time(7, GENERAL));
        assert!(!server.in_time(7, GENERAL));
        assert!(server.in_time(8, GENERAL), "each their own");
        assert!(server.in_time(7, 8) && server.in_time(7, 8));
        if let Some(last) = server.last_general.get_mut(&7) {
            *last -= GENERAL_PAUSE;
        }
        assert!(server.in_time(7, GENERAL));
    }

    #[test]
    fn a_world_keeps_its_id() {
        let dir = std::env::temp_dir().join(format!("smartphone-world-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let id = world_id(&dir);
        assert_ne!(id, 0);
        assert_eq!(world_id(&dir), id);
        std::fs::remove_file(dir.join("smartphone.txt")).unwrap();
        assert_ne!(world_id(&dir), id);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(world_id(&dir), 0);
    }

    #[test]
    fn points_take_a_pause() {
        let mut server = Server::default();
        assert!(server.point_in_time(7, SHARE_PAUSE));
        assert!(!server.point_in_time(7, SHARE_PAUSE));
        assert!(server.point_in_time(8, SHARE_PAUSE), "each their own");
    }

    #[test]
    fn a_phone_is_seen_by_who_looks_at_it_close_enough() {
        let eye = [0.0, 65.62, 0.0];
        // Yaw 0 looks south, +z.
        assert!(looks_at(eye, 0.0, 0.0, [0.0, 65.2, 5.0], 16.0));
        assert!(looks_at(eye, 0.0, 0.0, [3.0, 65.2, 5.0], 16.0));
        assert!(!looks_at(eye, 0.0, 0.0, [0.0, 65.2, -5.0], 16.0), "behind");
        assert!(!looks_at(eye, 0.0, 0.0, [8.0, 65.2, 2.0], 16.0), "aside");
        assert!(!looks_at(eye, 0.0, 0.0, [0.0, 65.2, 20.0], 16.0), "too far");
        // Yaw 90 looks west, -x; looking down at one's feet.
        assert!(looks_at(eye, 90.0, 0.0, [-6.0, 65.2, 0.0], 16.0));
        assert!(looks_at(eye, 0.0, 80.0, [0.0, 63.0, 0.5], 16.0));
    }
}
