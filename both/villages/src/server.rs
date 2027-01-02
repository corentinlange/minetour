//! The server half: the villages known (from their markers), their people
//! out in the world near the players and nowhere else, where each goes and
//! what they do there, the music they come to, the lights, the doors, and
//! the police at night.
//!
//! A village with no player within its reach costs nothing: its people
//! aren't in the world. Near a player, each person whose place is within
//! `SHOW` blocks is a mob of the mod, the others stay where their day puts
//! them, as numbers. Mobs act every half second near a player and every
//! two seconds farther; a few new paths at most each time.
use crate::build::{self, Canvas, Cell};
use crate::client::{CHATTING, DANCING, SITTING, SLEEPING, STANDING};
use crate::manche::{self, Busker, Manched, Place};
use crate::music::{self, Phase};
use crate::names;
use crate::night::{self, Complaint, Event, Ground, Stage};
use crate::palette::Block;
use crate::people::{self, Job, Resident};
use crate::plan::{Facing, Kind, Plan, Style};
use crate::rng;
use crate::schedule::{self, Activity};
use crate::structure;
use crate::trade;
use crate::walk::{self, flat, standing};
use mod_api::{
    BlockMetadata, BlockState, BlockUpdateFlags, BoolGameRuleKey, Compound, EntityRef,
    HostBlockStates, LeashHolder, LevelRef, LivingRef, MobRef, PayloadBytes, PayloadId, PlayerRef,
    ServerHost, SoundSource, Tag, Text,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const RESIDENT: &str = "villages:resident";
pub const OFFICER: &str = "villages:officer";
/// Who sits, chats or dances: see `client::people`.
pub const PEOPLE: &str = "villages:people";
/// Officers striking: entity ids (u32).
pub const SWING: &str = "villages:swing";

/// People act every this many ticks near a player...
const EVERY: i64 = 10;
/// ...and every this many farther than `NEAR`.
const FAR_EVERY: i64 = 40;
const NEAR: f64 = 24.0;
/// A village is awake with a player this much beyond its edge.
const ACTIVE_MARGIN: f64 = 48.0;
/// People out in the world: within this of a player, and asleep within this.
const SHOW: f64 = 48.0;
const SHOW_ASLEEP: f64 = 20.0;
/// Out of the world farther than this.
const HIDE: f64 = 60.0;
/// Sent to the players within this, not the template's 160 blocks: a
/// player far from the others isn't sent their village.
const TRACKED: f64 = 64.0;
/// The most people out in the world, in one village (a town is busier)
/// and in all.
const MOST_IN_VILLAGE: usize = 32;
const MOST_IN_TOWN: usize = 48;
const MOST: usize = 64;
/// New paths asked for, at most, each time a village acts.
const PATHS: usize = 8;
/// Walking speeds, multiples of their own: a stroll, a hurry.
const WALK: f64 = 0.4;
const HURRY: f64 = 0.5;
/// Someone this close to their place is there...
const THERE: f64 = 0.8;
/// ...or this close once they stopped walking, but to sit or sleep.
const CLOSE_BY: f64 = 2.0;
/// Stuck this long (ticks) out of sight: they are put where they go.
const STUCK: i64 = 300;
/// The goals they keep of their template's.
const KEPT_GOALS: [&str; 2] = ["float", "look_at_player"];
/// Players this close see the dances and blows.
const SEEN_FROM: f64 = 64.0;
/// An officer this close to the musician has come.
const POLICE_HERE: f64 = 3.5;
/// A baton's blow: half hearts.
const BLOW: f32 = 2.0;
/// The top of a bed, over its block.
const BED_TOP: f64 = 0.5625;
/// A player down to this (half hearts) is only shoved.
const SPARED: f32 = 6.0;
/// A door opened for someone closes this long after (ticks), once nobody is in it.
const DOOR_OPEN: i64 = 50;
/// The structures around the players are looked at every this many ticks...
const LOOK_EVERY: i64 = 60;
/// ...and a world's entities searched for a new village's marker at most
/// this often.
const SEARCH_EVERY: i64 = 200;
/// The villages' structures: `villages:bourg_plains`...
const STRUCTURE: &str = "villages:bourg";
/// The test music's beat (ticks): 120 a minute.
const TEST_BEAT: i64 = 10;
/// The tag of the people, for `/kill @e[tag=villages.person]`.
const PERSON_TAG: &str = "villages.person";
/// The teuf of the places manchées is written this often at most (ticks),
/// and at once when a place is manchée.
const SAVE_EVERY: i64 = 20 * 30;
/// The people greet a player who manched their place: not twice within
/// this (ticks), one second in this many, someone this close.
const GREET_EVERY: i64 = 20 * 180;
const GREET_ODDS: u64 = 12;
const GREET_NEAR: f64 = 8.0;
const GREETINGS: [&str; 7] = [
    "Salut l'artiste !",
    "Ah, c'est toi qui as fait danser tout le monde !",
    "On en parle encore au PMU, de ta teuf.",
    "Tu nous rejoues un morceau ce soir ?",
    "Respect, {}.",
    "{} ! Ça, c'est quelqu'un d'ici.",
    "Quand tu veux pour la fête du village, {} !",
];

/// The game rule that lets the police come at night (`villages:night_police`).
pub static NIGHT_POLICE: OnceLock<BoolGameRuleKey> = OnceLock::new();

/// Chunks that left the world, as the hook saw them: apart from the
/// villages, as the hook may run while the villages are busy.
static UNLOADED: Mutex<Vec<(String, [i32; 2])>> = Mutex::new(Vec::new());
/// The worlds where chunks came in since their entities were last searched.
static LOADED: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn chunk_loaded(dimension: &str) {
    let mut l = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if !l.iter().any(|d| d == dimension) {
        l.push(dimension.to_owned());
    }
}

pub fn chunk_unloaded(dimension: &str, chunk: [i32; 2]) {
    let mut u = UNLOADED.lock().unwrap_or_else(|e| e.into_inner());
    if u.len() < 4096 {
        u.push((dimension.to_owned(), chunk));
    }
}

/// What someone does where they are going.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pose {
    Stand,
    /// On a bench whose back is that way.
    Sit(Facing),
    /// In a circle around that point.
    Chat([f64; 3]),
    /// In bed: its head, and the way it points.
    Sleep([i32; 3], Facing),
    Dance,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Target {
    at: [f64; 3],
    pose: Pose,
    /// Where to look once there.
    look: Option<[f64; 3]>,
}

struct Body {
    entity: EntityRef,
    mob: MobRef,
    living: LivingRef,
    /// Where it last asked a path to, and when.
    going: Option<[f64; 3]>,
    asked: i64,
    /// The closest it came to where it goes, and when.
    best: (f64, i64),
    shown: u8,
    asleep: bool,
    name: String,
    /// The day their shop was last filled.
    stocked: Option<i64>,
}

#[derive(Clone, Copy, Debug)]
struct Listening {
    musician: u128,
    since: i64,
    phase: Phase,
    spot: [f64; 3],
    /// Where the musician is.
    center: [f64; 3],
    heard: i64,
    dance: u8,
    beat: (i64, i64),
}

#[derive(Default)]
struct Person {
    body: Option<Body>,
    activity: Option<Activity>,
    target: Option<Target>,
    listening: Option<Listening>,
    /// An officer sent to a musician.
    duty: Option<u128>,
    /// Where their mob was at the last second.
    at: Option<[f64; 3]>,
}

struct Village {
    dimension: String,
    plan: Plan,
    /// Its name, from its plan's seed.
    name: String,
    radius: f64,
    /// Its square left the world while a player was there: forgotten once
    /// nobody is.
    unloaded: bool,
    residents: Vec<Resident>,
    people: Vec<Person>,
    benches: Vec<([i32; 3], Facing)>,
    chats: Vec<[i32; 3]>,
    active: bool,
    lit: HashSet<usize>,
    /// Houses woken by music at night, until when.
    woken: HashMap<usize, i64>,
    doors: HashMap<usize, i64>,
}

impl Village {
    fn new(dimension: String, plan: Plan) -> Self {
        let residents = people::residents(&plan);
        let people = residents.iter().map(|_| Person::default()).collect();
        Village {
            dimension,
            name: names::of_place(&plan),
            radius: f64::from(plan.radius()),
            unloaded: false,
            benches: build::benches(&plan),
            chats: build::chat_spots(&plan),
            residents,
            people,
            plan,
            active: false,
            lit: HashSet::new(),
            woken: HashMap::new(),
            doors: HashMap::new(),
        }
    }

    fn center(&self) -> [f64; 3] {
        standing(self.plan.center)
    }

    fn place(&self) -> Place {
        (self.dimension.clone(), self.plan.center)
    }

    /// What it is, in words: a bourg, a ville, a grande ville.
    fn kind(&self) -> &'static str {
        match self.plan.size {
            5 => "grande ville",
            4 => "ville",
            _ if self.plan.style == Style::French => "bourg",
            _ => "village",
        }
    }

    fn bodies(&self) -> usize {
        self.people.iter().filter(|p| p.body.is_some()).count()
    }
}

/// A player as the villages see them.
struct Seer {
    player: PlayerRef,
    dimension: String,
    at: [f64; 3],
}

/// A player playing, from the instruments mod.
#[derive(Clone, Debug)]
struct Musician {
    player: u128,
    dimension: String,
    at: [f64; 3],
    teuf: u32,
    beat: (i64, i64),
    /// The band they play a tune in; None in free play and test music.
    band: Option<u32>,
}

#[derive(Default)]
struct Perf {
    ticks: u32,
    total: Duration,
    worst: Duration,
    /// The last minute's: mean and worst per tick, people out.
    report: Option<(Duration, Duration, usize)>,
}

#[derive(Default)]
pub struct Villages {
    pub running: bool,
    villages: Vec<Village>,
    complaints: HashMap<u128, Complaint>,
    /// Each musician's last note heard (game tick).
    heard: HashMap<u128, i64>,
    musicians: Vec<Musician>,
    now: i64,
    pub debug: bool,
    perf: Perf,
    /// When each world's entities were last searched for markers.
    searched: HashMap<String, i64>,
    /// `/village musique`: a player who "plays" without an instrument,
    /// until when, at what teuf.
    test_music: Option<(PlayerRef, i64, u32)>,
    /// Where the teuf of the places manchées is kept, and when it was.
    manche_file: Option<PathBuf>,
    saved: i64,
    /// The place each player is in, last time they were in one.
    visiting: HashMap<u128, Place>,
    /// When the people last greeted each player.
    greeted: HashMap<u128, i64>,
}

impl Villages {
    /// At the end of every server tick.
    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        if !self.running {
            return;
        }
        let started = Instant::now();
        let Some(over) = host.level("minecraft:overworld") else {
            return;
        };
        let (Some(now), Some(day_time)) = (over.game_time(&*host), over.day_time(&*host)) else {
            return;
        };
        self.now = now;
        let seers = seers(&*host);
        self.take_markers(host, &seers);
        self.take_unloads(host);
        if now % 20 == 0 {
            self.second(host, &seers, day_time);
        }
        self.act(host, &seers, now);
        self.test_notes(host);
        self.blows(host);
        self.measure(started.elapsed());
    }

    fn measure(&mut self, spent: Duration) {
        let p = &mut self.perf;
        p.ticks += 1;
        p.total += spent;
        p.worst = p.worst.max(spent);
        if p.ticks >= 1200 {
            let out = self.villages.iter().map(Village::bodies).sum();
            p.report = Some((p.total / p.ticks, p.worst, out));
            log::info!(
                "villages: {} villages known, {out} people out, {:.3} ms a tick on average, {:.2} ms at worst",
                self.villages.len(),
                (p.total / p.ticks).as_secs_f64() * 1000.0,
                p.worst.as_secs_f64() * 1000.0
            );
            (p.ticks, p.total, p.worst) = (0, Duration::ZERO, Duration::ZERO);
        }
    }

    /// The villages whose markers came into the world.
    ///
    /// The game doesn't tell when a marker comes in: every few seconds, the
    /// structures around each player say whether they are in a village; one
    /// not known yet has its marker looked for, among all the entities of
    /// its world. The structures of chunks loaded from disk may not be
    /// known: a world where chunks came in is searched too, now and then.
    fn take_markers(&mut self, host: &mut dyn ServerHost, seers: &[Seer]) {
        if self.now % LOOK_EVERY != 0 {
            return;
        }
        let mut search: Vec<String> =
            std::mem::take(&mut *LOADED.lock().unwrap_or_else(|e| e.into_inner()))
                .into_iter()
                .filter(|d| seers.iter().any(|s| s.dimension == *d))
                .collect();
        for s in seers {
            let Some(level) = level_of(&*host, &s.dimension) else {
                continue;
            };
            let [x, y, z] = s.at.map(|c| c.floor() as i32);
            for [dx, dz] in [[0, 0], [40, 0], [-40, 0], [0, 40], [0, -40]] {
                let pos = [x + dx, y, z + dz];
                let found = level.structures_at(&*host, pos).unwrap_or_default();
                let bourg = found.iter().any(|f| f.structure.starts_with(STRUCTURE));
                let known = self.villages.iter().any(|v| {
                    v.dimension == s.dimension && flat(v.center(), standing(pos)) <= v.radius + 16.0
                });
                if bourg && !known && !search.contains(&s.dimension) {
                    search.push(s.dimension.clone());
                }
            }
        }
        for dimension in search {
            if self
                .searched
                .get(&dimension)
                .is_some_and(|t| self.now - t < SEARCH_EVERY)
            {
                // Later: the chunks that came in still count.
                chunk_loaded(&dimension);
                continue;
            }
            self.searched.insert(dimension.clone(), self.now);
            let Some(level) = level_of(&*host, &dimension) else {
                continue;
            };
            for entity in level.all_entities(&*host).unwrap_or_default() {
                let ours = entity
                    .tags(&*host)
                    .is_some_and(|t| t.iter().any(|t| t == structure::MARKER_TAG));
                if !ours {
                    continue;
                }
                let plan = entity
                    .nbt(host)
                    .and_then(|nbt| structure::plan_of_marker(&nbt));
                if let Some(plan) = plan {
                    self.learn(&dimension, plan);
                }
            }
        }
    }

    fn learn(&mut self, dimension: &str, plan: Plan) {
        let known = self
            .villages
            .iter()
            .any(|v| v.dimension == dimension && v.plan.center == plan.center);
        if !known {
            log::info!(
                "villages: a village of size {} at {:?} in {dimension}, {} buildings",
                plan.size,
                plan.center,
                plan.buildings.len()
            );
            self.villages.push(Village::new(dimension.to_owned(), plan));
        }
    }

    /// The villages whose square left the world: forgotten until it comes
    /// back. A player at the far end of a town may see its square go: it
    /// is forgotten once nobody is there.
    fn take_unloads(&mut self, host: &mut dyn ServerHost) {
        let gone = std::mem::take(&mut *UNLOADED.lock().unwrap_or_else(|e| e.into_inner()));
        if gone.is_empty() {
            return;
        }
        let mut i = 0;
        while i < self.villages.len() {
            let v = &mut self.villages[i];
            let [x, _, z] = v.plan.center;
            let chunk = [x.div_euclid(16), z.div_euclid(16)];
            if !gone.iter().any(|(d, c)| *d == v.dimension && *c == chunk) {
                i += 1;
            } else if v.active {
                v.unloaded = true;
                i += 1;
            } else {
                let mut v = self.villages.swap_remove(i);
                hide_all(host, &mut v);
            }
        }
    }

    /// Once a second: who is out, where each goes, the lights, the music,
    /// the night's complaints, what the clients are told.
    fn second(&mut self, host: &mut dyn ServerHost, seers: &[Seer], day_time: i64) {
        self.musicians = musicians(&*host);
        if let Some(m) = self.test_musician(&*host) {
            self.musicians.push(m);
        }
        for m in &self.musicians {
            self.heard.insert(m.player, self.now);
        }
        self.heard.retain(|_, t| self.now - *t < 20 * 60);
        let now = self.now;
        for n in 0..self.villages.len() {
            let v = &mut self.villages[n];
            let nearest = nearest(seers, &v.dimension, v.center());
            let active = nearest < v.radius + ACTIVE_MARGIN;
            if !active {
                if v.active {
                    hide_all(host, v);
                    v.active = false;
                }
                continue;
            }
            v.active = true;
            for (i, p) in v.people.iter_mut().enumerate() {
                p.activity = Some(schedule::activity(&v.residents[i], day_time));
                p.at = p.body.as_ref().and_then(|b| b.entity.position(&*host));
            }
            // Woken by music: awake at home.
            v.woken.retain(|_, until| *until > now);
            for (i, p) in v.people.iter_mut().enumerate() {
                if p.activity == Some(Activity::Sleep) && v.woken.contains_key(&v.residents[i].home)
                {
                    p.activity = Some(Activity::Home);
                }
            }
        }
        self.villages.retain(|v| v.active || !v.unloaded);
        let mut ground = |at: [f64; 3]| standable(&*host, at);
        self.listen(now, &mut ground);
        self.night(host, day_time);
        let total: usize = self.villages.iter().map(Village::bodies).sum();
        let mut room = MOST.saturating_sub(total);
        for v in self.villages.iter_mut().filter(|v| v.active) {
            targets(v, now, day_time);
            share_counters(&*host, v);
            show(host, v, seers, &mut room, self.debug);
            lights(host, v, day_time);
        }
        self.tell_clients(host, seers);
        self.report_dancers();
        self.busk(host, seers);
        self.greet(host, seers);
    }

    /// The village `at` is in (or within `margin` of), the closest.
    fn village_at(&self, dimension: &str, at: [f64; 3], margin: f64) -> Option<&Village> {
        self.villages
            .iter()
            .filter(|v| v.dimension == dimension && flat(v.center(), at) <= v.radius + margin)
            .min_by(|a, b| flat(a.center(), at).total_cmp(&flat(b.center(), at)))
    }

    /// The active village that hears music at `at`.
    pub fn minding(&self, dimension: &str, at: [f64; 3]) -> Option<usize> {
        self.villages.iter().position(|v| {
            v.active && v.dimension == dimension && flat(at, v.center()) <= v.radius + 8.0
        })
    }

    /// The middle of the French village or town `at` is in.
    pub fn town_at(&self, dimension: &str, at: [f64; 3]) -> Option<[f64; 3]> {
        let v = self.village_at(dimension, at, 8.0)?;
        (v.plan.style == Style::French).then(|| v.center())
    }

    /// The server started: the teuf of the places manchées, from the
    /// world's folder.
    pub fn start(&mut self, host: &dyn ServerHost) {
        self.running = true;
        self.manche_file = host.world_dir().map(|d| d.join(manche::FILE));
        let ledger = match &self.manche_file {
            Some(file) => match std::fs::read_to_string(file) {
                Ok(text) => manche::Ledger::from_text(&text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => manche::Ledger::default(),
                Err(e) => {
                    // Not written over: it may come back.
                    log::error!("villages: reading {}: {e}", file.display());
                    self.manche_file = None;
                    manche::Ledger::default()
                }
            },
            None => {
                log::warn!("villages: no world folder, the teuf of the places won't be kept");
                manche::Ledger::default()
            }
        };
        *manche::ledger() = ledger;
    }

    /// Writes the ledger, through a file renamed over the old one.
    fn save_ledger(&mut self) {
        self.saved = self.now;
        let Some(file) = &self.manche_file else {
            return;
        };
        let text = {
            let mut ledger = manche::ledger();
            ledger.dirty = false;
            ledger.to_text()
        };
        let tmp = file.with_extension("tmp");
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&tmp, text))
            .and_then(|()| std::fs::rename(&tmp, file));
        if let Err(e) = written {
            log::error!("villages: writing {}: {e}", file.display());
        }
    }

    /// The concerts played in the villages, to each player's teuf there;
    /// whoever makes a place theirs hears it, and the whole server too.
    fn busk(&mut self, host: &mut dyn ServerHost, seers: &[Seer]) {
        let mut buskers = Vec::new();
        for m in &self.musicians {
            let (Some(band), Some(v)) = (m.band, self.village_at(&m.dimension, m.at, 0.0)) else {
                continue;
            };
            let Some(s) = seers.iter().find(|s| s.player.uuid() == m.player) else {
                continue;
            };
            buskers.push(Busker {
                player: m.player,
                name: s.player.name(&*host).unwrap_or_default(),
                band,
                place: v.place(),
                place_name: v.name.clone(),
                teuf: m.teuf,
            });
        }
        let (done, dirty) = {
            let mut ledger = manche::ledger();
            (ledger.hear(&buskers), ledger.dirty)
        };
        for m in &done {
            self.announce(host, seers, m);
        }
        if dirty && (!done.is_empty() || self.now - self.saved >= SAVE_EVERY) {
            self.save_ledger();
        }
    }

    /// A big title for the player who made `m.place` theirs, a line for
    /// everyone.
    fn announce(&self, host: &mut dyn ServerHost, seers: &[Seer], m: &Manched) {
        log::info!("villages: {} manched {}", m.name, m.place_name);
        let town = self
            .villages
            .iter()
            .find(|v| v.place() == m.place)
            .is_some_and(|v| v.plan.is_town());
        if let Some(s) = seers.iter().find(|s| s.player.uuid() == m.player) {
            let what = if town {
                "Ville manchée !"
            } else {
                "Village manché !"
            };
            s.player.title_times(host, 10, 80, 30);
            let _ = s.player.subtitle(host, Text::literal(what));
            let _ = s.player.title(host, Text::literal(m.place_name.clone()));
        }
        let line = format!("{} a manché {} !", m.name, m.place_name);
        for p in host.players().server_players() {
            let _ = p.tell(host, Text::literal(line.clone()));
        }
    }

    /// Who walks into a place reads its name; who manched it hears its
    /// people greet them, now and then.
    fn greet(&mut self, host: &mut dyn ServerHost, seers: &[Seer]) {
        for s in seers {
            let uuid = s.player.uuid();
            let Some(v) = self.village_at(&s.dimension, s.at, 0.0) else {
                if self.village_at(&s.dimension, s.at, 24.0).is_none() {
                    self.visiting.remove(&uuid);
                }
                continue;
            };
            let place = v.place();
            let manched = manche::ledger().manched(&place, uuid);
            if self.visiting.get(&uuid) != Some(&place) {
                let line = if manched {
                    let mark = if v.plan.is_town() {
                        "manchée"
                    } else {
                        "manché"
                    };
                    format!("{} · {} {mark} par toi", v.name, v.kind())
                } else {
                    format!("{} · {}", v.name, v.kind())
                };
                let _ = s.player.action_bar(host, Text::literal(line));
                self.visiting.insert(uuid, place);
                continue;
            }
            let last = self.greeted.get(&uuid).copied().unwrap_or(i64::MIN / 2);
            let roll = rng::hash(&[uuid as u64, (uuid >> 64) as u64, self.now as u64]);
            if !manched || self.now - last < GREET_EVERY || !roll.is_multiple_of(GREET_ODDS) {
                continue;
            }
            let near = v.people.iter().enumerate().find_map(|(i, p)| {
                let body = p.body.as_ref()?;
                let free = !body.asleep && p.listening.is_none() && p.duty.is_none();
                let at = body.entity.position(&*host)?;
                (free && flat(at, s.at) < GREET_NEAR).then(|| v.residents[i].name.clone())
            });
            let Some(who) = near else {
                continue;
            };
            let name = s.player.name(&*host).unwrap_or_default();
            let line =
                GREETINGS[(roll / GREET_ODDS) as usize % GREETINGS.len()].replace("{}", &name);
            let _ = s
                .player
                .action_bar(host, Text::literal(format!("§e{who}§r : « {line} »")));
            self.greeted.insert(uuid, self.now);
        }
    }

    /// `/village` and `/village info`: the place `player` is in, and their
    /// teuf there.
    pub fn info(&self, dimension: &str, at: [f64; 3], player: u128) -> Vec<String> {
        let Some(v) = self.village_at(dimension, at, 16.0) else {
            return vec!["Aucun village ici.".into()];
        };
        let total = manche::ledger().total(&v.place(), player);
        let teuf = if total >= manche::GOAL {
            format!("Tu as manché {} : {total} de teuf.", v.name)
        } else {
            format!("Ta teuf ici : {total}/{} de teuf.", manche::GOAL)
        };
        vec![
            format!(
                "{} : {}, {} habitants.",
                v.name,
                v.kind(),
                v.residents.len()
            ),
            teuf,
        ]
    }

    /// The people who hear a player play stop, come and dance; those whose
    /// music stopped go back to their day.
    fn listen(&mut self, now: i64, ground: &mut dyn FnMut([f64; 3]) -> Option<[f64; 3]>) {
        let night_music: HashSet<u128> = self
            .complaints
            .iter()
            .filter(|(_, c)| c.stage != Stage::Calm)
            .map(|(u, _)| *u)
            .collect();
        for v in self.villages.iter_mut().filter(|v| v.active) {
            // The music that stopped.
            for p in &mut v.people {
                if let Some(l) = p.listening
                    && now - l.heard > music::SILENCE
                {
                    p.listening = None;
                }
            }
            for m in &self.musicians {
                if m.dimension != v.dimension
                    || night_music.contains(&m.player)
                    || flat(m.at, v.center()) > v.radius + music::reach(m.teuf)
                {
                    continue;
                }
                let reach = music::reach(m.teuf);
                for (i, p) in v.people.iter_mut().enumerate() {
                    let r = &v.residents[i];
                    let awake =
                        !matches!(p.activity, Some(Activity::Sleep | Activity::Watch) | None);
                    if !awake || p.duty.is_some() {
                        continue;
                    }
                    let at = where_is(p);
                    let Some(at) = at.filter(|a| flat(*a, m.at) <= reach) else {
                        continue;
                    };
                    let dance = dance_index(m.teuf, r.seed);
                    match &mut p.listening {
                        Some(l) if l.musician == m.player => {
                            l.heard = now;
                            l.center = m.at;
                            l.dance = dance;
                            l.beat = m.beat;
                        }
                        Some(_) => {}
                        None => {
                            p.listening = Some(Listening {
                                musician: m.player,
                                since: now,
                                phase: Phase::Stop,
                                spot: at,
                                center: m.at,
                                heard: now,
                                dance,
                                beat: m.beat,
                            });
                        }
                    }
                }
                // Their places in the ring, each on their side.
                let who: Vec<usize> = (0..v.people.len())
                    .filter(|&i| {
                        v.people[i]
                            .listening
                            .is_some_and(|l| l.musician == m.player)
                    })
                    .collect();
                let from: Vec<[f64; 3]> =
                    who.iter().filter_map(|&i| where_is(&v.people[i])).collect();
                if from.len() != who.len() {
                    continue;
                }
                // A whole ring or more, of the places one can stand on.
                let ring: Vec<[f64; 3]> = music::ring(m.at, (who.len() * 2).max(16), 0.0)
                    .into_iter()
                    .filter_map(&mut *ground)
                    .collect();
                let place = music::assign(&from, &ring);
                for (k, &i) in who.iter().enumerate() {
                    let Some(l) = v.people[i].listening.as_mut() else {
                        continue;
                    };
                    if let Some(spot) = ring.get(place[k]) {
                        l.spot = *spot;
                    }
                    let distance = flat(from[k], l.spot);
                    l.phase = music::phase(l.since, now, distance, l.phase);
                }
            }
        }
    }

    /// Music near sleepers at night: lights, "Chut !", the police.
    fn night(&mut self, host: &mut dyn ServerHost, day_time: i64) {
        let now = self.now;
        let police_allowed = host
            .level("minecraft:overworld")
            .zip(NIGHT_POLICE.get().copied())
            .and_then(|(l, key)| l.game_rule_bool(&*host, key))
            .unwrap_or(true);
        let playing: HashMap<u128, &Musician> =
            self.musicians.iter().map(|m| (m.player, m)).collect();
        let mut uuids: Vec<u128> = self.complaints.keys().copied().collect();
        for m in &self.musicians {
            if !uuids.contains(&m.player) {
                uuids.push(m.player);
            }
        }
        for uuid in uuids {
            let musician = playing.get(&uuid).copied();
            let Some(player) = host.player(uuid) else {
                self.complaints.remove(&uuid);
                continue;
            };
            let Some(at) = player.entity().position(&*host) else {
                continue;
            };
            let dimension = player
                .dimension(&*host)
                .map(|d| d.to_string())
                .unwrap_or_default();
            let Some(n) = self.minding(&dimension, at) else {
                self.complaints.remove(&uuid);
                continue;
            };
            let v = &mut self.villages[n];
            let teuf = musician.map_or(0, |m| m.teuf);
            let reach = music::wakes(teuf);
            let sleepers = (0..v.residents.len()).any(|i| {
                schedule::activity(&v.residents[i], day_time) == Activity::Sleep
                    && v.plan
                        .beds()
                        .get(v.residents[i].bed)
                        .is_some_and(|(_, head, _)| flat(standing(*head), at) <= reach)
            });
            if !self.complaints.contains_key(&uuid) && (!sleepers || musician.is_none()) {
                continue;
            }
            let police_here = v.people.iter().any(|p| {
                p.duty == Some(uuid)
                    && p.body
                        .as_ref()
                        .and_then(|b| b.entity.position(&*host))
                        .is_some_and(|b| flat(b, at) <= POLICE_HERE)
            });
            let complaint = self
                .complaints
                .entry(uuid)
                .or_insert_with(|| Complaint::new(now));
            let events = complaint.second(now, musician.map(|m| m.teuf), police_here);
            for event in events {
                match event {
                    Event::Wake | Event::Hush => {
                        for (b, building) in v.plan.buildings.iter().enumerate() {
                            if building.kind.is_home() && flat(building.middle(), at) <= reach + 4.0
                            {
                                v.woken.insert(b, now + night::QUIET_LIGHTS * 20);
                            }
                        }
                        let line = if event == Event::Wake {
                            "Chut ! Des gens dorment, ici."
                        } else {
                            "« Chut ! On dort ! » crie un voisin à sa fenêtre."
                        };
                        let _ = player.action_bar(host, Text::literal(line));
                        if let Some(lamp) = nearest_house(v, at) {
                            let _ = level_of(&*host, &v.dimension).map(|l| {
                                l.play_sound(
                                    host,
                                    "minecraft:block.wooden_trapdoor.open",
                                    lamp,
                                    SoundSource::Neutral,
                                    0.8,
                                    0.9,
                                )
                            });
                        }
                    }
                    Event::Call if police_allowed => {
                        let mut sent = 0;
                        for (i, p) in v.people.iter_mut().enumerate() {
                            if v.residents[i].is_officer() {
                                p.duty = Some(uuid);
                                p.listening = None;
                                sent += 1;
                            }
                        }
                        if sent > 0 {
                            let _ = player.action_bar(
                                host,
                                Text::literal("Les voisins ont appelé la police…"),
                            );
                        }
                    }
                    Event::Call => {}
                    Event::Warn => {
                        let officer = v
                            .people
                            .iter()
                            .enumerate()
                            .find(|(_, p)| p.duty == Some(uuid))
                            .map(|(i, _)| v.residents[i].name.clone())
                            .unwrap_or_default();
                        let line = format!(
                            "<{officer}> Police ! Il est tard, les gens dorment : on arrête la musique, ou ça va mal finir."
                        );
                        let _ = player.tell(host, Text::literal(line));
                    }
                    Event::Leave => {
                        for p in &mut v.people {
                            if p.duty == Some(uuid) {
                                p.duty = None;
                            }
                        }
                        let _ = player.action_bar(
                            host,
                            Text::literal("La police repart. Le village se rendort."),
                        );
                    }
                    Event::Sleep => {
                        for (b, building) in v.plan.buildings.iter().enumerate() {
                            if flat(building.middle(), at) <= reach + 4.0 {
                                v.woken.remove(&b);
                            }
                        }
                    }
                }
            }
            if complaint.stage == Stage::Calm && musician.is_none() {
                self.complaints.remove(&uuid);
            }
        }
    }

    /// Every tick: the officers strike a musician who goes on.
    fn blows(&mut self, host: &mut dyn ServerHost) {
        let now = self.now;
        let striking: Vec<u128> = self
            .complaints
            .iter()
            .filter(|(_, c)| c.stage == Stage::Striking)
            .map(|(u, _)| *u)
            .collect();
        for uuid in striking {
            let Some(player) = host.player(uuid) else {
                continue;
            };
            let Some(at) = player.entity().position(&*host) else {
                continue;
            };
            let playing = self.heard.get(&uuid).is_some_and(|t| now - *t <= 40);
            let mut officer = None;
            for v in &self.villages {
                for p in &v.people {
                    if p.duty != Some(uuid) {
                        continue;
                    }
                    if let Some(b) = &p.body
                        && b.entity
                            .position(&*host)
                            .is_some_and(|o| flat(o, at) <= POLICE_HERE)
                    {
                        officer = Some((b.entity, b.mob, b.living, v.dimension.clone()));
                    }
                }
            }
            let Some(complaint) = self.complaints.get_mut(&uuid) else {
                continue;
            };
            if !complaint.blow(now, playing, officer.is_some()) {
                continue;
            }
            let enough = complaint.blows >= night::ARREST;
            let Some((entity, mob, living, dimension)) = officer else {
                continue;
            };
            if player.is_creative(&*host) == Some(true) || player.is_spectator(&*host) == Some(true)
            {
                continue;
            }
            mob.look_at(host, [at[0], at[1] + 1.0, at[2]]);
            living.swing(host, mod_api::Hand::Main, false);
            // Blows that hurt, but never kill: past that, only a shove. The
            // push is ours, never toward water, lava or a drop: the blow
            // itself (no direct source) knocks nobody back.
            let health = host
                .living(player.entity())
                .and_then(|l| l.health(&*host))
                .unwrap_or(0.0);
            let low = health <= SPARED;
            if !low {
                let _ =
                    player
                        .entity()
                        .hurt(host, "minecraft:mob_attack", BLOW, None, Some(entity));
            }
            let way = match (entity.position(&*host), level_of(&*host, &dimension)) {
                (Some(from), Some(level)) => {
                    let away = [at[0] - from[0], at[2] - from[2]];
                    night::push_way(away, low, &mut |way| safe_push(&*host, level, at, way))
                }
                _ => None,
            };
            if let Some([dx, dz]) = way {
                let (strength, up) = if low { (0.6, 0.3) } else { (0.4, 0.1) };
                player
                    .entity()
                    .push(host, [dx * strength, up, dz * strength]);
            }
            if let Some(level) = level_of(&*host, &dimension) {
                let near = players_near(&*host, level, at);
                let bytes = PayloadBytes(entity.id().to_le_bytes().to_vec());
                let _ = host.send_payload_to_players(&near, &PayloadId(SWING.into()), bytes);
            }
            if enough && lock_up(host, player) {
                self.drop_case(uuid);
            }
        }
    }

    /// The police are done with this musician.
    fn drop_case(&mut self, musician: u128) {
        self.complaints.remove(&musician);
        for p in self.villages.iter_mut().flat_map(|v| &mut v.people) {
            if p.duty == Some(musician) {
                p.duty = None;
            }
        }
    }

    /// `player` clicks on the person `entity`. The barman and the cashier of
    /// a supérette sell, at their counter only: true lets the game open
    /// their shop.
    pub fn trade(&mut self, host: &mut dyn ServerHost, player: PlayerRef, entity: i32) -> bool {
        for v in &mut self.villages {
            let is_them = |p: &Person| {
                p.body
                    .as_ref()
                    .is_some_and(|b| b.entity.id() as i32 == entity)
            };
            let Some(i) = v.people.iter().position(is_them) else {
                continue;
            };
            let Some((b, goods)) = v.residents[i].workplace().and_then(|b| {
                let goods = trade::goods(v.plan.buildings[b].kind)?;
                Some((b, goods))
            }) else {
                return false;
            };
            let name = &v.residents[i].name;
            let p = &mut v.people[i];
            let Some(body) = p.body.as_mut() else {
                return false;
            };
            let at = body.entity.position(&*host);
            let there = at.is_some_and(|at| walk::inside(&v.plan, at) == Some(b));
            if p.activity != Some(Activity::Work) || p.duty.is_some() || !there {
                let line = format!("« Je ne vends qu'à mon comptoir. » ({name})");
                let _ = player.action_bar(host, Text::literal(line));
                return false;
            }
            let Some(merchant) = host.merchant(body.entity) else {
                return false;
            };
            if let Some(other) = merchant.trading_player(&*host)
                && other != player
            {
                let line = format!("« Un instant, je sers quelqu'un. » ({name})");
                let _ = player.action_bar(host, Text::literal(line));
                return false;
            }
            let day = self.now.div_euclid(24000);
            if body.stocked != Some(day) {
                body.stocked = Some(day);
                trade::stock(host, merchant, goods);
            }
            return true;
        }
        false
    }

    /// Every tick, those due act: walk, stop, sit, chat, dance, sleep.
    fn act(&mut self, host: &mut dyn ServerHost, seers: &[Seer], now: i64) {
        for v in self.villages.iter_mut().filter(|v| v.active) {
            let Some(level) = level_of(&*host, &v.dimension) else {
                continue;
            };
            let mut paths = PATHS;
            let musicians: HashMap<u128, [f64; 3]> =
                self.musicians.iter().map(|m| (m.player, m.at)).collect();
            for i in 0..v.people.len() {
                let Some(at) = v.people[i]
                    .body
                    .as_ref()
                    .and_then(|b| b.entity.position(&*host))
                else {
                    if v.people[i].body.is_some() {
                        v.people[i].body = None;
                    }
                    continue;
                };
                let near = nearest(seers, &v.dimension, at) <= NEAR;
                let every = if near { EVERY } else { FAR_EVERY };
                if (now + i as i64) % every != 0 {
                    continue;
                }
                // An officer on duty heads for the musician as they move.
                let duty = v.people[i].duty.and_then(|u| {
                    musicians
                        .get(&u)
                        .copied()
                        .or_else(|| host.player(u).and_then(|p| p.entity().position(&*host)))
                });
                if let Some(m) = duty {
                    v.people[i].target = Some(Target {
                        at: m,
                        pose: Pose::Stand,
                        look: Some([m[0], m[1] + 1.6, m[2]]),
                    });
                }
                step(host, v, level, i, at, now, &mut paths, near, duty.is_some());
            }
            close_doors(host, v, level, now);
        }
    }

    /// The dancers' and sitters' state to the players around.
    fn tell_clients(&self, host: &mut dyn ServerHost, seers: &[Seer]) {
        for v in self.villages.iter().filter(|v| v.active) {
            let mut bytes = Vec::new();
            for p in &v.people {
                let Some(b) = &p.body else {
                    continue;
                };
                if b.shown == STANDING {
                    continue;
                }
                let (dance, beat) = match (p.listening, p.target.map(|t| t.pose)) {
                    (Some(l), _) if b.shown == DANCING => (l.dance, l.beat),
                    // A sleeper: the way their bed points.
                    (_, Some(Pose::Sleep(_, facing))) => (facing as u8, (10, 0)),
                    _ => (0, (10, 0)),
                };
                bytes.extend(b.entity.id().to_le_bytes());
                bytes.extend([b.shown, dance]);
                bytes.extend((beat.0.clamp(1, 60) as u16).to_le_bytes());
                bytes.extend(beat.1.to_le_bytes());
            }
            if bytes.is_empty() {
                continue;
            }
            let near: Vec<PlayerRef> = seers
                .iter()
                .filter(|s| {
                    s.dimension == v.dimension && flat(s.at, v.center()) < v.radius + SEEN_FROM
                })
                .map(|s| s.player)
                .collect();
            if !near.is_empty() {
                let _ = host.send_payload_to_players(
                    &near,
                    &PayloadId(PEOPLE.into()),
                    PayloadBytes(bytes),
                );
            }
        }
    }

    /// The dancing people to the instruments' teuf.
    fn report_dancers(&self) {
        let dancing: Vec<[f64; 3]> = self
            .villages
            .iter()
            .flat_map(|v| v.people.iter())
            .filter(|p| p.listening.is_some_and(|l| l.phase == Phase::Dance))
            .filter_map(|p| p.listening.map(|l| l.spot))
            .collect();
        set_dancers(dancing);
    }

    /// `/village musique`: `player` plays for `seconds` (0 stops), as if
    /// with an instrument, at `teuf`. For tests, and players without one.
    pub fn test_music(&mut self, player: PlayerRef, seconds: i64, teuf: u32) {
        self.test_music = (seconds > 0).then_some((player, self.now + seconds * 20, teuf));
    }

    fn test_musician(&mut self, host: &dyn ServerHost) -> Option<Musician> {
        let (player, until, teuf) = self.test_music?;
        if self.now > until {
            self.test_music = None;
            return None;
        }
        Some(Musician {
            player: player.uuid(),
            dimension: player.dimension(host)?.to_string(),
            at: player.entity().position(host)?,
            teuf,
            beat: (TEST_BEAT, 0),
            band: None,
        })
    }

    /// The test music's notes: a bell on each beat, a little tune.
    fn test_notes(&mut self, host: &mut dyn ServerHost) {
        let Some((player, _, _)) = self.test_music else {
            return;
        };
        if self.now % TEST_BEAT != 0 {
            return;
        }
        let (Some(level), Some(at)) = (player.level(&*host), player.entity().position(&*host))
        else {
            return;
        };
        const TUNE: [f32; 8] = [1.0, 1.26, 1.5, 1.26, 1.0, 0.75, 0.84, 1.0];
        let pitch = TUNE[(self.now / TEST_BEAT) as usize % TUNE.len()];
        let _ = level.play_sound(
            host,
            "minecraft:block.note_block.bell",
            at,
            SoundSource::Records,
            1.0,
            pitch,
        );
    }

    /// The server stops: everyone out of the world, the concerts counted.
    pub fn stop(&mut self, host: &mut dyn ServerHost) {
        for v in &mut self.villages {
            hide_all(host, v);
        }
        for m in manche::ledger().close() {
            log::info!("villages: {} manched {}", m.name, m.place_name);
        }
        self.save_ledger();
        self.villages.clear();
        self.complaints.clear();
        self.running = false;
    }

    /// `/village ici`, `/village poser`: a village of `size` with its
    /// square at `center`, in `level`. Err: why not, in French.
    pub fn place(
        &mut self,
        host: &mut dyn ServerHost,
        dimension: &str,
        center: [i32; 3],
        size: u8,
        style: Option<Style>,
    ) -> Result<String, String> {
        let level = level_of(&*host, dimension).ok_or("Ce monde n'est pas chargé.")?;
        let biome = level.biome_at(&*host, center).unwrap_or_default();
        let style = style.unwrap_or_else(|| Style::of_biome(&biome));
        let seed = rng::hash(&[center[0] as u64, center[2] as u64, self.now as u64]);
        let mut canvas = LevelCanvas {
            host: &mut *host,
            level,
            states: HashMap::new(),
            written: 0,
        };
        let near = center[1];
        let mut ground = |x: i32, z: i32| match canvas.surface(x, z, near) {
            Some((y, false)) => Some(y),
            _ => None,
        };
        let plan = Plan::generate(seed, size, style, [center[0], center[2]], &mut ground)
            .ok_or("Pas de terrain pour un village ici (de l'eau au milieu ?).")?;
        build::village(&mut canvas, &plan);
        let written = canvas.written;
        // Its marker, kept with the world, says it is there, now and after a restart.
        let marker = structure::marker(&plan);
        let pos = standing([plan.center[0], plan.center[1] + 1, plan.center[2]]);
        let mut nbt = marker;
        nbt.remove(&"id".into());
        nbt.remove(&"Pos".into());
        host.summon(dimension, "minecraft:marker", pos, nbt)
            .ok_or("Le village est posé, mais son repère n'a pas pu être placé.")?;
        let people = people::residents(&plan).len();
        let answer = format!(
            "{} posé : taille {}, style {}, {} bâtiments, {people} habitants, {written} blocs, au centre {} {} {}.",
            names::of_place(&plan),
            plan.size,
            plan.style.name(),
            plan.buildings.len(),
            plan.center[0],
            plan.center[1],
            plan.center[2],
        );
        self.learn(dimension, plan);
        Ok(answer)
    }

    /// `/village debug`: who does what in the village closest to `at`.
    pub fn describe(&self, dimension: &str, at: [f64; 3], day_time: i64) -> Vec<String> {
        let h = schedule::hour(day_time);
        let mut lines = vec![format!(
            "Villages connus : {}, {} habitants dehors. Il est {}h{:02}.",
            self.villages.len(),
            self.villages.iter().map(Village::bodies).sum::<usize>(),
            h as u32,
            ((h.fract()) * 60.0) as u32
        )];
        if let Some((mean, worst, out)) = self.perf.report {
            lines.push(format!(
                "Dernière minute : {:.3} ms par tick en moyenne, {:.2} ms au pire, {out} dehors.",
                mean.as_secs_f64() * 1000.0,
                worst.as_secs_f64() * 1000.0
            ));
        }
        let Some(v) = self
            .villages
            .iter()
            .filter(|v| v.dimension == dimension)
            .min_by(|a, b| flat(a.center(), at).total_cmp(&flat(b.center(), at)))
        else {
            lines.push("Aucun village dans ce monde.".into());
            return lines;
        };
        let [x, y, z] = v.plan.center;
        lines.push(format!(
            "Village le plus proche : {} ({}), {x} {y} {z} ({} blocs), taille {}, {} bâtiments, {} habitants, {} dehors{}.",
            v.name,
            v.kind(),
            flat(v.center(), at) as i32,
            v.plan.size,
            v.plan.buildings.len(),
            v.residents.len(),
            v.bodies(),
            if v.active { "" } else { ", endormi (aucun joueur près)" }
        ));
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for (i, p) in v.people.iter().enumerate() {
            let what = doing(p, &v.residents[i], day_time);
            *counts.entry(what).or_default() += 1;
        }
        let mut counts: Vec<_> = counts.into_iter().collect();
        counts.sort();
        lines.push(
            counts
                .iter()
                .map(|(w, n)| format!("{n} {w}"))
                .collect::<Vec<_>>()
                .join(", "),
        );
        for (i, p) in v.people.iter().enumerate() {
            if p.body.is_none() {
                continue;
            }
            let r = &v.residents[i];
            let job = match r.job {
                Job::None => String::new(),
                Job::Bar(_) => " (barman)".into(),
                Job::Shop(_) => " (commerçant)".into(),
                Job::Police(_) => " (police)".into(),
                Job::Field(_) => " (agriculteur)".into(),
            };
            lines.push(format!("· {}{job} : {}", r.name, doing(p, r, day_time)));
        }
        lines
    }
}

/// What someone is doing, in words.
fn doing(p: &Person, r: &Resident, day_time: i64) -> &'static str {
    if p.duty.is_some() {
        return "en intervention";
    }
    if let Some(l) = p.listening {
        return match l.phase {
            Phase::Stop => "écoute",
            Phase::Come => "s'approche",
            Phase::Dance => "danse",
        };
    }
    p.activity
        .unwrap_or_else(|| schedule::activity(r, day_time))
        .name()
}

#[cfg(feature = "instruments")]
fn set_dancers(dancing: Vec<[f64; 3]>) {
    instruments::set_dancers("villages", dancing);
}

#[cfg(not(feature = "instruments"))]
fn set_dancers(_: Vec<[f64; 3]>) {}

fn musicians(host: &dyn ServerHost) -> Vec<Musician> {
    #[allow(unused_mut)]
    let mut out = Vec::new();
    mod_api::if_installed!(host, instruments, {
        out = instruments::playing(host)
            .into_iter()
            .map(|p| Musician {
                player: p.player,
                dimension: p.dimension,
                at: p.at,
                teuf: p.teuf,
                beat: p.beat,
                band: p.band,
            })
            .collect();
    });
    out
}

/// The dance for the teuf: calm, each their own of three, then lively.
fn dance_index(teuf: u32, seed: u64) -> u8 {
    music::dance_for(teuf, seed).map_or(0, |d| d as u8)
}

/// Where someone is: their mob, or where their day puts them.
fn where_is(p: &Person) -> Option<[f64; 3]> {
    p.at.or(p.target.map(|t| t.at))
}

/// Where one can stand near `at`: on a solid block, with room above, not
/// in water; the same height or a block up or down.
/// Whether pushing a player at `at` along `way` keeps them on safe ground,
/// looking three blocks that way, each from the feet down three blocks.
fn safe_push(host: &dyn ServerHost, level: LevelRef, at: [f64; 3], way: [f64; 2]) -> bool {
    let states = host.block_states();
    let ground = |pos: [i32; 3]| {
        let Some(name) = level.block(host, pos).and_then(|k| states.name(k).ok()) else {
            return Ground::Danger;
        };
        if name.contains("lava") || name.ends_with("fire") {
            return Ground::Danger;
        }
        match structure::cell_of(name) {
            Cell::Air | Cell::Plant => Ground::Free,
            Cell::Solid => Ground::Firm,
            Cell::Water | Cell::Unknown => Ground::Danger,
        }
    };
    let y = at[1].floor() as i32;
    night::safe_way((1..=3).map(|k| {
        let x = (at[0] + way[0] * f64::from(k)).floor() as i32;
        let z = (at[2] + way[1] * f64::from(k)).floor() as i32;
        [0, 1, 2, 3].map(|d| ground([x, y - d, z]))
    }))
}

fn standable(host: &dyn ServerHost, at: [f64; 3]) -> Option<[f64; 3]> {
    let level = host.level("minecraft:overworld")?;
    let [x, y, z] = at.map(|c| c.floor() as i32);
    let cell = |pos: [i32; 3]| match level.block(host, pos) {
        Some(k) => match host.block_states().name(k) {
            Ok(name) => structure::cell_of(name),
            Err(_) => Cell::Unknown,
        },
        None => Cell::Unknown,
    };
    let free = |c: Cell| matches!(c, Cell::Air | Cell::Plant);
    for dy in [0, 1, -1] {
        let feet = [x, y + dy, z];
        if cell([x, y + dy - 1, z]) == Cell::Solid
            && free(cell(feet))
            && free(cell([x, y + dy + 1, z]))
        {
            return Some([at[0], f64::from(y + dy), at[2]]);
        }
    }
    None
}

fn seers(host: &dyn ServerHost) -> Vec<Seer> {
    host.players()
        .server_players()
        .into_iter()
        .filter(|p| p.is_spectator(host) != Some(true))
        .filter_map(|p| {
            Some(Seer {
                player: p,
                dimension: p.dimension(host)?.to_string(),
                at: p.entity().position(host)?,
            })
        })
        .collect()
}

fn nearest(seers: &[Seer], dimension: &str, at: [f64; 3]) -> f64 {
    seers
        .iter()
        .filter(|s| s.dimension == dimension)
        .map(|s| flat(s.at, at))
        .fold(f64::INFINITY, f64::min)
}

fn level_of(host: &dyn ServerHost, dimension: &str) -> Option<LevelRef> {
    host.level(dimension)
}

fn players_near(host: &dyn ServerHost, level: LevelRef, at: [f64; 3]) -> Vec<PlayerRef> {
    host.players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(host) == Some(level))
        .filter(|p| {
            p.entity()
                .position(host)
                .is_some_and(|pos| flat(pos, at) < SEEN_FROM)
        })
        .collect()
}

fn nearest_house(v: &Village, at: [f64; 3]) -> Option<[f64; 3]> {
    v.plan
        .buildings
        .iter()
        .filter(|b| b.kind.is_home())
        .map(|b| standing(b.lamp()))
        .min_by(|a, b| flat(*a, at).total_cmp(&flat(*b, at)))
}

/// Where each person goes this second, for what they do.
fn targets(v: &mut Village, now: i64, day_time: i64) {
    let minute = now / 1200;
    let mut benches: HashSet<usize> = HashSet::new();
    let mut circles: Vec<Vec<usize>> = vec![Vec::new(); v.chats.len()];
    let mut workers: HashMap<usize, usize> = HashMap::new();
    let mut guests: HashMap<usize, usize> = HashMap::new();
    let beds = v.plan.beds();
    let plan = &v.plan;
    let center = standing(plan.center);
    for i in 0..v.people.len() {
        let r = &v.residents[i];
        let p = &v.people[i];
        if p.duty.is_some() {
            continue;
        }
        if let Some(l) = p.listening {
            let pose = if l.phase == Phase::Dance {
                Pose::Dance
            } else {
                Pose::Stand
            };
            let at = match (l.phase, &p.target) {
                (Phase::Stop, Some(t)) => t.at,
                _ => l.spot,
            };
            v.people[i].target = Some(Target {
                at,
                pose,
                look: Some([l.center[0], l.center[1] + 1.5, l.center[2]]),
            });
            continue;
        }
        let activity = p
            .activity
            .unwrap_or_else(|| schedule::activity(r, day_time));
        let home = &plan.buildings[r.home];
        let target = match activity {
            Activity::Sleep => {
                let (_, head, facing) = beds[r.bed];
                let [dx, dz] = facing.step();
                Target {
                    at: standing([head[0] - 2 * dx, head[1], head[2] - 2 * dz]),
                    pose: Pose::Sleep(head, facing),
                    look: None,
                }
            }
            Activity::Home => {
                let spots = home.guest_spots();
                let k = i % spots.len().max(1);
                Target {
                    at: standing(spots[k]),
                    pose: Pose::Stand,
                    look: None,
                }
            }
            Activity::Work | Activity::Watch => match r.workplace() {
                Some(b) => {
                    let spots = plan.buildings[b].work_spots();
                    let k = workers.entry(b).or_default();
                    let spot = spots[*k % spots.len()];
                    *k += 1;
                    Target {
                        at: standing(spot),
                        pose: Pose::Stand,
                        look: trade::goods(plan.buildings[b].kind)
                            .is_some()
                            .then(|| standing(plan.buildings[b].guest_spots()[0])),
                    }
                }
                None => {
                    let n = circles.len();
                    if n > 0 {
                        circles[i % n].push(i);
                    }
                    continue;
                }
            },
            Activity::Bar => match plan.nearest(Kind::Bar, home.doorstep()) {
                Some(b) => {
                    let spots = plan.buildings[b].guest_spots();
                    let n = guests.entry(b).or_default();
                    let k = (rng::hash(&[r.seed, minute as u64 / 3]) as usize + *n) % spots.len();
                    *n += 1;
                    let counter = standing(plan.buildings[b].work_spots()[0]);
                    Target {
                        at: standing(spots[k]),
                        pose: Pose::Chat(counter),
                        look: Some(counter),
                    }
                }
                None => Target {
                    at: center,
                    pose: Pose::Stand,
                    look: None,
                },
            },
            Activity::Square => {
                let roll = rng::unit(&[r.seed, minute as u64]);
                let bench =
                    rng::hash(&[r.seed, minute as u64, 2]) as usize % v.benches.len().max(1);
                if roll < 0.3 && !v.benches.is_empty() && benches.insert(bench) {
                    let (seat, back) = v.benches[bench];
                    let ahead = back.opposite().step();
                    let seat_at = [
                        f64::from(seat[0]) + 0.5,
                        f64::from(seat[1]) + 0.5,
                        f64::from(seat[2]) + 0.5,
                    ];
                    Target {
                        at: seat_at,
                        pose: Pose::Sit(back),
                        look: Some([
                            seat_at[0] + f64::from(ahead[0]) * 4.0,
                            seat_at[1] + 1.2,
                            seat_at[2] + f64::from(ahead[1]) * 4.0,
                        ]),
                    }
                } else {
                    let n = circles.len();
                    if n > 0 {
                        circles[rng::hash(&[r.seed, minute as u64, 3]) as usize % n].push(i);
                    }
                    continue;
                }
            }
        };
        v.people[i].target = Some(target);
    }
    // The chatting circles: each in their place around the middle, facing it.
    for (k, members) in circles.iter().enumerate() {
        let Some(&middle) = v.chats.get(k) else {
            continue;
        };
        let middle = standing(middle);
        let n = members.len();
        for (rank, &i) in members.iter().enumerate() {
            let a = std::f64::consts::TAU * rank as f64 / n as f64 + k as f64;
            let r = if n <= 2 { 0.9 } else { 1.3 };
            let at = [middle[0] + r * a.cos(), middle[1], middle[2] + r * a.sin()];
            v.people[i].target = Some(Target {
                at,
                pose: if n > 1 {
                    Pose::Chat(middle)
                } else {
                    Pose::Stand
                },
                look: Some([middle[0], middle[1] + 1.5, middle[2]]),
            });
        }
    }
}

/// Two people working behind the same counter can't pass each other: the
/// first there takes the far place.
fn share_counters(host: &dyn ServerHost, v: &mut Village) {
    let mut at_work: HashMap<usize, Vec<(usize, [f64; 3])>> = HashMap::new();
    for (i, p) in v.people.iter().enumerate() {
        if p.activity != Some(Activity::Work) || p.duty.is_some() || p.listening.is_some() {
            continue;
        }
        let at = p.body.as_ref().and_then(|b| b.entity.position(host));
        if let (Some(b), Some(at)) = (v.residents[i].workplace(), at) {
            at_work.entry(b).or_default().push((i, at));
        }
    }
    for workers in at_work.values() {
        for (n, &(a, a_at)) in workers.iter().enumerate() {
            for &(b, b_at) in &workers[n + 1..] {
                let (Some(mut to_a), Some(mut to_b)) = (v.people[a].target, v.people[b].target)
                else {
                    continue;
                };
                if better_swapped(a_at, b_at, to_a.at, to_b.at) {
                    std::mem::swap(&mut to_a.at, &mut to_b.at);
                    v.people[a].target = Some(to_a);
                    v.people[b].target = Some(to_b);
                }
            }
        }
    }
}

/// Squared, the distances also favour the swap when one stands in the
/// other's way.
fn better_swapped(a: [f64; 3], b: [f64; 3], to_a: [f64; 3], to_b: [f64; 3]) -> bool {
    let sq = |p: [f64; 3], q: [f64; 3]| flat(p, q).powi(2);
    sq(a, to_b) + sq(b, to_a) + 0.01 < sq(a, to_a) + sq(b, to_b)
}

/// Into the world and out of it: the people near the players, the closest first.
fn show(host: &mut dyn ServerHost, v: &mut Village, seers: &[Seer], room: &mut usize, debug: bool) {
    let mut wanted: Vec<(f64, usize)> = Vec::new();
    for i in 0..v.people.len() {
        let p = &v.people[i];
        let Some(t) = p.target else {
            continue;
        };
        let at = p
            .body
            .as_ref()
            .and_then(|b| b.entity.position(&*host))
            .unwrap_or(t.at);
        let d = nearest(seers, &v.dimension, at);
        let asleep = matches!(t.pose, Pose::Sleep(..)) && p.duty.is_none();
        let reach = if asleep { SHOW_ASLEEP } else { SHOW };
        if d <= reach || (p.body.is_some() && d <= HIDE && !asleep) || p.duty.is_some() {
            wanted.push((d, i));
        } else if let Some(body) = v.people[i].body.take() {
            body.entity.discard(host);
        }
    }
    wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let Some(level) = level_of(&*host, &v.dimension) else {
        return;
    };
    let most = if v.plan.is_town() {
        MOST_IN_TOWN
    } else {
        MOST_IN_VILLAGE
    };
    for (rank, (_, i)) in wanted.into_iter().enumerate() {
        if rank >= most {
            if let Some(body) = v.people[i].body.take() {
                body.entity.discard(host);
                *room += 1;
            }
            continue;
        }
        if v.people[i].body.is_some() {
            if debug {
                let label = label(&v.residents[i], &v.people[i]);
                if let Some(b) = v.people[i].body.as_mut()
                    && b.name != label
                {
                    let _ = b
                        .entity
                        .set_custom_name(host, Some(Text::literal(label.clone())));
                    b.name = label;
                }
            }
            continue;
        }
        if *room == 0 {
            continue;
        }
        let Some(target) = v.people[i].target else {
            continue;
        };
        // An officer called out appears at the station, or near the musician.
        let at = match (v.people[i].duty, v.residents[i].workplace()) {
            (Some(_), Some(b)) => standing(v.plan.buildings[b].doorstep()),
            (Some(_), None) => standing(v.plan.center),
            _ => target.at,
        };
        let block = at.map(|c| c.floor() as i32);
        if level.entity_ticking(&*host, block) != Some(true) {
            continue;
        }
        let r = &v.residents[i];
        let kind = if r.is_officer() { OFFICER } else { RESIDENT };
        let name = if debug {
            label(r, &v.people[i])
        } else {
            r.name.clone()
        };
        let Some(body) = spawn(host, &v.dimension, kind, at, &name, debug) else {
            continue;
        };
        *room -= 1;
        v.people[i].body = Some(body);
    }
}

/// The name shown with `/village debug`: what they do.
fn label(r: &Resident, p: &Person) -> String {
    format!("{} · {}", r.name, doing(p, r, 0))
}

/// One person, unsaved, with only the goals they need.
fn spawn(
    host: &mut dyn ServerHost,
    dimension: &str,
    kind: &str,
    at: [f64; 3],
    name: &str,
    shown: bool,
) -> Option<Body> {
    let nbt = Compound::from([
        ("PersistenceRequired".into(), Tag::Byte(1)),
        ("CanPickUpLoot".into(), Tag::Byte(0)),
        // Offers of their own, none yet: the game rolls none.
        ("Offers".into(), Tag::Compound(Compound::new())),
        (
            "Tags".into(),
            Tag::List(vec![Tag::String(PERSON_TAG.into())]),
        ),
    ]);
    let id = host.summon(dimension, kind, at, nbt)?;
    let entity = host.entity(id)?;
    let (Some(mob), Some(living)) = (host.mob(entity), host.living(entity)) else {
        entity.discard(host);
        return None;
    };
    // Never written with the chunk: a restart leaves nobody behind.
    entity.set_saved(host, false);
    entity.set_tracking_range(host, Some(TRACKED));
    // Zombies and raiders leave them alone.
    entity.set_targetable(host, false);
    for goal in mob.goals(&*host).unwrap_or_default() {
        if !KEPT_GOALS.contains(&goal.id) {
            mob.remove_goal(host, goal.id);
        }
    }
    for goal in mob.target_goals(&*host).unwrap_or_default() {
        mob.remove_target_goal(host, goal.id);
    }
    living.set_attribute_base(host, "minecraft:follow_range", 64.0);
    let _ = entity.set_custom_name(host, Some(Text::literal(name.to_owned())));
    entity.set_custom_name_visible(host, shown);
    Some(Body {
        entity,
        mob,
        living,
        going: None,
        asked: i64::MIN / 2,
        best: (f64::INFINITY, 0),
        shown: STANDING,
        asleep: false,
        name: name.to_owned(),
        stocked: None,
    })
}

/// Everyone of `v` out of the world.
fn hide_all(host: &mut dyn ServerHost, v: &mut Village) {
    for p in &mut v.people {
        if let Some(b) = p.body.take() {
            b.entity.discard(host);
        }
        p.listening = None;
        p.duty = None;
    }
}

/// Where someone getting up steps to: the floor beside their bed, toward
/// where they go if it is in the same room.
fn target_in_room(plan: &Plan, at: [f64; 3], to: [f64; 3]) -> [f64; 3] {
    let floor = (at[1] - BED_TOP).round();
    match walk::inside(plan, at) {
        Some(b) => standing(plan.buildings[b].inside()),
        None => [to[0], floor, to[2]],
    }
}

/// One person's half second.
#[allow(clippy::too_many_arguments)]
fn step(
    host: &mut dyn ServerHost,
    v: &mut Village,
    level: LevelRef,
    i: usize,
    at: [f64; 3],
    now: i64,
    paths: &mut usize,
    seen: bool,
    hurry: bool,
) {
    let Some(target) = v.people[i].target else {
        return;
    };
    // Coming to the music: they dance once at their place in the ring.
    let coming = v.people[i]
        .listening
        .is_some_and(|l| l.phase == Phase::Come);
    let plan = &v.plan;
    let Some(body) = v.people[i].body.as_mut() else {
        return;
    };
    keep_free(host, body.entity);
    let distance = flat(at, target.at);
    // In bed: lying on it, still, until the day comes. The game's own
    // sleep doesn't hold for these mobs; the clients lay them down.
    match target.pose {
        Pose::Sleep(head, _) => {
            if body.asleep {
                body.shown = SLEEPING;
                return;
            }
            let room = walk::inside(plan, at) == walk::inside(plan, target.at);
            if distance <= 1.6 && room {
                body.mob.stop(host);
                let on_bed = [
                    f64::from(head[0]) + 0.5,
                    f64::from(head[1]) + BED_TOP,
                    f64::from(head[2]) + 0.5,
                ];
                body.entity.teleport_to(host, on_bed, None);
                body.asleep = true;
                body.shown = SLEEPING;
                return;
            }
        }
        _ if body.asleep => {
            // Up: off the bed, beside it.
            body.entity
                .teleport_to(host, target_in_room(plan, at, target.at), None);
            body.asleep = false;
        }
        _ => {}
    }
    let idle = body.mob.is_done(&*host).unwrap_or(true);
    let there = match target.pose {
        Pose::Sleep(..) => false,
        Pose::Sit(_) => distance <= THERE,
        _ if coming => distance <= THERE,
        // Their spot may be taken, or the path end a step short of it.
        _ => distance <= THERE || (distance <= CLOSE_BY && idle),
    };
    if there {
        if body.going.take().is_some() {
            body.mob.stop(host);
        }
        body.best = (0.0, now);
        body.shown = match target.pose {
            Pose::Sit(_) => SITTING,
            Pose::Chat(_) => CHATTING,
            Pose::Dance => DANCING,
            _ => STANDING,
        };
        let look = match target.pose {
            Pose::Chat(middle) => Some([middle[0], middle[1] + 1.5, middle[2]]),
            _ => target.look,
        };
        if let Some(look) = look {
            body.mob.look_at(host, look);
        }
        return;
    }
    body.shown = STANDING;
    // Stuck out of sight: put where they go.
    if distance < body.best.0 - 0.5 {
        body.best = (distance, now);
    } else if now - body.best.1 > STUCK && !seen {
        body.entity.teleport_to(host, target.at, None);
        body.best = (0.0, now);
        return;
    }
    let (go, door) = walk::next(plan, at, target.at);
    // The door first, then the path through it.
    if let Some(b) = door
        && !v.doors.contains_key(&b)
    {
        set_door(host, v, level, b, true);
        v.doors.insert(b, now);
    }
    let body = v.people[i].body.as_mut().expect("checked above");
    let moved = body.going.is_none_or(|g| flat(g, go) > 1.0);
    if (idle || moved || now - body.asked > 100) && *paths > 0 {
        *paths -= 1;
        let speed = if hurry { HURRY } else { WALK };
        body.mob.move_to(host, go, speed);
        body.going = Some(go);
        body.asked = now;
    }
}

/// Opens or closes building `b`'s door, as a person does.
fn set_door(host: &mut dyn ServerHost, v: &Village, level: LevelRef, b: usize, open: bool) {
    let door = v.plan.buildings[b].door();
    let value = if open { "true" } else { "false" };
    for pos in [door, [door[0], door[1] + 1, door[2]]] {
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        if state
            .property(&host.block_states(), "open")
            .ok()
            .flatten()
            .is_none()
        {
            return;
        }
        if let Ok(state) = state.with(&host.block_states(), "open", value) {
            let _ = level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS);
        }
    }
    let sound = if open {
        "minecraft:block.wooden_door.open"
    } else {
        "minecraft:block.wooden_door.close"
    };
    let _ = level.play_sound(host, sound, standing(door), SoundSource::Blocks, 0.7, 1.0);
}

/// The doors opened a while ago close, once nobody stands in them.
fn close_doors(host: &mut dyn ServerHost, v: &mut Village, level: LevelRef, now: i64) {
    let due: Vec<usize> = v
        .doors
        .iter()
        .filter(|(_, at)| now - **at > DOOR_OPEN)
        .map(|(b, _)| *b)
        .collect();
    for b in due {
        let door = standing(v.plan.buildings[b].door());
        let busy = v.people.iter().any(|p| {
            p.body
                .as_ref()
                .and_then(|body| body.entity.position(&*host))
                .is_some_and(|at| flat(at, door) < 1.8)
        });
        if !busy {
            set_door(host, v, level, b, false);
            v.doors.remove(&b);
        }
    }
}

/// The houses lit at night while someone is up, the bar while open.
fn lights(host: &mut dyn ServerHost, v: &mut Village, day_time: i64) {
    let h = schedule::hour(day_time);
    let dark = !(7.0..19.0).contains(&h);
    let mut lit = HashSet::new();
    if dark {
        for (i, p) in v.people.iter().enumerate() {
            let r = &v.residents[i];
            match p.activity {
                Some(Activity::Home) => {
                    lit.insert(r.home);
                }
                Some(Activity::Work | Activity::Watch) => {
                    if let Some(b) = r.workplace() {
                        lit.insert(b);
                    }
                }
                Some(Activity::Bar) => {
                    let home = v.plan.buildings[r.home].doorstep();
                    if let Some(b) = v.plan.nearest(Kind::Bar, home) {
                        lit.insert(b);
                    }
                }
                _ => {}
            }
        }
        lit.extend(v.woken.keys().copied());
        lit.retain(|b| v.plan.buildings[*b].kind != Kind::Field);
    }
    if lit == v.lit {
        return;
    }
    let Some(level) = level_of(&*host, &v.dimension) else {
        return;
    };
    let changed: Vec<(usize, bool)> = lit
        .symmetric_difference(&v.lit)
        .map(|b| (*b, lit.contains(b)))
        .collect();
    for (b, on) in changed {
        let lamp = v.plan.buildings[b].lamp();
        if !level.is_loaded(&*host, lamp) {
            continue;
        }
        let is_bulb = level.block(&*host, lamp).is_some()
            && level.block(&*host, lamp) == structure::key("minecraft:waxed_copper_bulb");
        if !is_bulb {
            continue;
        }
        if let Some(state) = level.block_state(&*host, lamp).and_then(|s| {
            s.with(
                &host.block_states(),
                "lit",
                if on { "true" } else { "false" },
            )
            .ok()
        }) {
            let _ = level.set_block(host, lamp, state, BlockUpdateFlags::CLIENTS);
        }
    }
    v.lit = lit;
}

/// Takes `player` to the cell of the hub's police station; false without
/// one.
#[cfg_attr(not(feature = "hub"), allow(unused_variables, unused_mut))]
fn lock_up(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    let mut cell: Option<([f64; 3], f32)> = None;
    mod_api::if_installed!(&*host, hub, {
        cell = hub::cell(&*host);
    });
    let Some((at, yaw)) = cell else {
        return false;
    };
    let entity = player.entity();
    entity.stop_riding(host);
    if !entity.teleport_to_level(host, "minecraft:overworld", at, Some([yaw, 0.0])) {
        return false;
    }
    let line = "Tu es en état d'arrestation : direction le commissariat. La cellule s'ouvre dans 20 secondes.";
    let _ = player.tell(host, Text::literal(line));
    true
}

/// Nobody leads them away on a lead or carries them off in a boat.
fn keep_free(host: &mut dyn ServerHost, entity: EntityRef) {
    if !matches!(
        entity.leash_holder(&*host),
        None | Some(LeashHolder::Unleashed)
    ) {
        entity.detach_leash(host, true);
    }
    if entity.is_passenger(&*host) == Some(true) {
        entity.stop_riding(host);
    }
}

/// The world, for `/village ici`.
struct LevelCanvas<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    states: HashMap<Block, Option<BlockState>>,
    written: usize,
}

impl LevelCanvas<'_> {
    fn state(&mut self, block: Block) -> Option<BlockState> {
        if let Some(s) = self.states.get(&block) {
            return *s;
        }
        let key = structure::key(block.name).or_else(|| self.host.block_key(block.name));
        let constraints: Vec<mod_api::StateConstraint> = block
            .props()
            .iter()
            .map(|(k, v)| mod_api::StateConstraint::new(*k, *v))
            .collect();
        let state =
            key.and_then(|k| BlockState::of(&self.host.block_states(), k, &constraints).ok());
        self.states.insert(block, state);
        state
    }
}

impl Canvas for LevelCanvas<'_> {
    fn read(&mut self, pos: [i32; 3]) -> Cell {
        let host = &*self.host;
        if !self.level.is_loaded(host, pos) {
            return Cell::Unknown;
        }
        match self.level.block(host, pos) {
            Some(k) => match host.block_states().name(k) {
                Ok(name) => structure::cell_of(name),
                Err(_) => Cell::Unknown,
            },
            None => Cell::Unknown,
        }
    }

    fn set(&mut self, pos: [i32; 3], block: Block) {
        if !self.level.is_loaded(&*self.host, pos) {
            return;
        }
        if let Some(state) = self.state(block)
            && self.level.block_state(&*self.host, pos) != Some(state)
        {
            let _ = self
                .level
                .set_block(self.host, pos, state, BlockUpdateFlags::CLIENTS);
            self.written += 1;
        }
    }

    fn surface(&mut self, x: i32, z: i32, near: i32) -> Option<(i32, bool)> {
        for y in (near - 24..=near + 24).rev() {
            match self.read([x, y, z]) {
                Cell::Solid => return Some((y, false)),
                Cell::Water => return Some((y, true)),
                Cell::Unknown => return None,
                _ => {}
            }
        }
        None
    }

    fn loot(&mut self, pos: [i32; 3], table: &'static str, seed: u64) {
        if let Some(chest) = self.host.block_entity(self.level, pos) {
            let _ = chest.merge_data(self.host, crate::loot::waiting(table, seed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn village() -> Village {
        let mut flat = |_: i32, _: i32| Some(64);
        let plan = Plan::generate(21, 3, Style::Plains, [0, 0], &mut flat).unwrap();
        Village::new("minecraft:overworld".into(), plan)
    }

    #[test]
    fn everyone_has_a_place_at_any_hour() {
        let mut v = village();
        for h in 0..24 {
            let day_time = (h * 1000 - 6000 + 24000) % 24000;
            for (i, p) in v.people.iter_mut().enumerate() {
                p.activity = Some(schedule::activity(&v.residents[i], day_time));
            }
            targets(&mut v, h * 1200, day_time);
            for (i, p) in v.people.iter().enumerate() {
                let t = p
                    .target
                    .unwrap_or_else(|| panic!("{h}h: {} nowhere", v.residents[i].name));
                assert!(flat(t.at, v.center()) < v.radius + 2.0);
            }
            // Nobody shares a bench.
            let seats: Vec<_> = v
                .people
                .iter()
                .filter_map(|p| match p.target.map(|t| t.pose) {
                    Some(Pose::Sit(_)) => Some(p.target.unwrap().at.map(|c| (c * 2.0) as i64)),
                    _ => None,
                })
                .collect();
            let mut unique = seats.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(seats.len(), unique.len());
        }
    }

    #[test]
    fn at_night_they_go_to_their_beds() {
        let mut v = village();
        let night = 20000;
        for (i, p) in v.people.iter_mut().enumerate() {
            p.activity = Some(schedule::activity(&v.residents[i], night));
        }
        targets(&mut v, 0, night);
        let beds = v.plan.beds();
        for (i, p) in v.people.iter().enumerate() {
            let r = &v.residents[i];
            if r.night_watch {
                continue;
            }
            match p.target.unwrap().pose {
                Pose::Sleep(head, _) => assert_eq!(head, beds[r.bed].1),
                other => panic!("{} {other:?}", r.name),
            }
            // In their own house.
            assert_eq!(walk::inside(&v.plan, p.target.unwrap().at), Some(r.home));
        }
    }

    #[test]
    fn barmen_never_block_each_other() {
        let (near, far) = ([2.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        // Come from the left: the first is at the near place, the second behind.
        assert!(better_swapped(near, [1.4, 0.0, 0.0], near, far));
        // Once in their places, they stay.
        assert!(!better_swapped(far, near, far, near));
        assert!(better_swapped(far, near, near, far));
    }

    #[test]
    fn listeners_come_round_the_musician_then_dance() {
        let mut v = village();
        v.active = true;
        let day = 6000;
        for (i, p) in v.people.iter_mut().enumerate() {
            p.activity = Some(schedule::activity(&v.residents[i], day));
        }
        targets(&mut v, 0, day);
        let mut villages = Villages {
            running: true,
            ..Villages::default()
        };
        let middle = v.center();
        villages.villages.push(v);
        villages.musicians = vec![Musician {
            player: 1,
            dimension: "minecraft:overworld".into(),
            at: middle,
            teuf: 0,
            beat: (10, 0),
            band: None,
        }];
        villages.listen(100, &mut Some);
        let v = &villages.villages[0];
        let listening: Vec<_> = v.people.iter().filter_map(|p| p.listening).collect();
        assert!(!listening.is_empty());
        assert!(listening.iter().all(|l| l.phase == Phase::Stop));
        for l in &listening {
            let d = flat(l.spot, middle);
            assert!(d >= music::RING - 0.01, "{d}");
        }
        // Later, still playing: they come, then dance once there.
        villages.listen(100 + music::STOP, &mut Some);
        let v = &villages.villages[0];
        assert!(
            v.people
                .iter()
                .filter_map(|p| p.listening)
                .all(|l| l.phase != Phase::Stop)
        );
        // The music stops: back to their day.
        villages.musicians.clear();
        villages.listen(100 + music::STOP + music::SILENCE + 1, &mut Some);
        assert!(
            villages.villages[0]
                .people
                .iter()
                .all(|p| p.listening.is_none())
        );
    }
}
