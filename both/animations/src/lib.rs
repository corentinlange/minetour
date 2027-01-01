//! Whole-body animations for players, and a library other mods add theirs to.
//!
//! Two kinds stack, each frame, on the game's own pose:
//! - layers (`add_layer`): a function a mod gives that poses the bones from
//!   how the person moves (`State`); walking and running (`locomotion`) is
//!   the first;
//! - clips (`add_clips`, `play`, `stop`): Blockbench animations the server
//!   starts on a player, played in time on every client around.
//!
//! The dances (`dance`) are clips a mod's people dance in time with music.
//!
//! Each client draws the parts the animations move itself, with the
//! player's skin (`model`) and the armour on them (`armor`); a part that
//! holds something is left to the game, which draws it where it posed it.
mod armor;
mod clip;
mod dance;
mod drawn;
mod locomotion;
mod model;
mod motion;
mod play;
mod pose;
#[cfg(test)]
mod preview;

pub use dance::{DANCE_BEAT, DANCES, dance_title, own_dance};
pub use drawn::{DrawnPart, DrawnPose};
pub use pose::{Bone, BonePose, Bones, Layer, State, add_layer, rest, stride};

use armor::{Equipment, Piece, Worn};
use clip::Clip;
use mod_api::{
    AtlasRegion, ClientDisconnectingEvent, ClientHost, ClientResourcesReloadedEvent,
    ClientSetupEvent, ClientTickPreEvent, Command, CommandArgumentValue, CommandSource, EntityRef,
    EntityRenderState, EquipmentRenderPart, EquipmentSlot, Flow, GameMode, GetArmPoseEvent, Hooks,
    HumanoidPart, IPayloadContext, IPayloadHandler, Identifier, ModelPart, PartPose, PayloadBytes,
    PayloadHandleError, PayloadId, PlayerLoggedOutEvent, PlayerRef, PlayerSkin,
    RegisterCommandsEvent, Registrar, RegistrationContext, RenderFramePreEvent,
    RenderPlayerPostEvent, RenderPlayerPreEvent, RenderWornEquipmentEvent, RunModCommandEvent,
    ServerAboutToStartEvent, ServerHost, ServerTickEvent, ServerTickPhase, Text,
};
use motion::Motion;
use play::Play;
use pose::Laid;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// A clip's priority among the layers: over them all, as an emote is.
pub const CLIP_PRIORITY: i32 = 100;
/// A dance an operator starts: over a mod's own.
const FORCED_PRIORITY: i32 = 60;
/// An operator's dance reaches the people this far around.
const DANCE_RANGE: f64 = 16.0;

/// Players this far away are told.
const RANGE: f64 = 64.0;
/// The server says again what plays this often (ticks), for players who come near.
const REPEAT: u64 = 40;
/// A client forgets an animation it hasn't heard of for this long (seconds).
const FORGET: f32 = 5.0;
/// A client stops following someone it hasn't drawn for this long.
const UNSEEN: Duration = Duration::from_secs(2);
/// How long a layer takes to come and go (seconds).
const FADE: f32 = 0.3;
/// How long a dance takes to come in, to go, or to give way to another.
const DANCE_FADE: f32 = 0.5;
/// A player's own dance (`set_dance_source`), as a layer that fades.
const OWN_DANCE: &str = "animations:own_dance";
/// What a player's own dance moves: all but the head, which keeps looking
/// around.
const DANCING: [Bone; 7] = [
    Bone::Body,
    Bone::RightArm,
    Bone::LeftArm,
    Bone::RightLeg,
    Bone::LeftLeg,
    Bone::Torso,
    Bone::Root,
];
/// The bones of a dance to take for someone whose arms are busy (playing
/// an instrument): legs, hips, waist and head. The waist turns the arms
/// with it, so what they hold leans and sways with the dance.
pub const WITHOUT_ARMS: [Bone; 6] = [
    Bone::Head,
    Bone::Body,
    Bone::RightLeg,
    Bone::LeftLeg,
    Bone::Torso,
    Bone::Root,
];
/// How long someone drawn dancing counts as dancing (`people_dancing`).
const DANCER_KEPT: Duration = Duration::from_millis(300);
/// How long the pose a person was drawn in is kept (`drawn_parts`).
const DRAWN_KEPT: Duration = Duration::from_secs(1);

// ---- Clips ----

static CLIPS: Mutex<Vec<Clip>> = Mutex::new(Vec::new());

fn clips() -> MutexGuard<'static, Vec<Clip>> {
    CLIPS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Adds the animations of a Blockbench file (Bedrock animation JSON, as
/// exported for Player Animation Library), named `<namespace>:<name>`, in
/// place of those of the same names. Call it on both sides: the server
/// times the clips, the clients draw them. Answers how many were read.
pub fn add_clips(namespace: &str, json: &str) -> Result<usize, String> {
    let read = clip::read(namespace, json)?;
    let count = read.len();
    let mut clips = clips();
    clips.retain(|c| !read.iter().any(|r| r.name == c.name));
    clips.extend(read);
    Ok(count)
}

/// The bones of clip `name` at `seconds` into it (looped, or held at its
/// ends), for a layer that plays a clip its own way.
pub fn clip_pose(name: &str, seconds: f32, mirror: bool) -> Option<Bones> {
    let clips = clips();
    let clip = clips.iter().find(|c| c.name == name)?;
    Some(clip.pose(clip.time(seconds), mirror))
}

/// `beats` into the music, the bones of dance `name` (one of `DANCES`), or
/// of the person's own (`own_dance`, with its lag and side), the head still
/// looking where it does. Whoever asks for it is seen dancing it
/// (`people_dancing`).
pub fn dance_pose(name: Option<&str>, state: &State, beats: f32) -> Option<Bones> {
    let (own, lag, mirror) = own_dance(state.entity);
    let name = name.unwrap_or(own);
    let mut bones = dance_bones(name, state.entity, beats + lag, mirror)?;
    if !state.player
        && let Some(dance) = DANCES.iter().position(|d| *d == name)
    {
        let mut client = client();
        client.dancers.insert(state.entity, (dance, Instant::now()));
    }
    let mut head = bones.get(Bone::Head).unwrap_or_default();
    head.rotation[0] += state.look[1];
    head.rotation[1] += state.look[0];
    bones.set(Bone::Head, head);
    Some(bones)
}

/// Dance `name` `beats` into the music, as `entity` dances it: each round
/// of eight beats one of its takes, one way round or the other
/// (`dance::take`), the next coming in over the last beat of the round.
fn dance_bones(name: &str, entity: u32, beats: f32, mirror: bool) -> Option<Bones> {
    let seconds = beats * DANCE_BEAT;
    let bis = format!("{name}_bis");
    let has_bis = has_clip(&bis);
    let round = (beats / 8.0).floor();
    let pose = |round: f32| {
        let (second, flip) = dance::take(entity, round as i64);
        let clip = if second && has_bis { &bis } else { name };
        clip_pose(clip, seconds, mirror ^ flip)
    };
    let this = pose(round)?;
    let next = eased(beats - round * 8.0 - 7.0);
    if next > 0.0 {
        return Some(this.blend(&pose(round + 1.0)?, next));
    }
    Some(this)
}

/// What a player dances when standing still, as a mod says: one of
/// `DANCES` (its index) and how many beats into the music it is now, with
/// the fraction (the dances' moves land on whole beats; from a tempo alone,
/// `seconds * bpm / 60`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dancing {
    pub dance: usize,
    pub beats: f32,
}

/// Asked each frame, for each player drawn (the window's own too, in the
/// first person as well): the dance that player does if they stand still,
/// or None.
pub type DanceSource = fn(&dyn ClientHost, u32) -> Option<Dancing>;

static DANCE_SOURCE: Mutex<Option<DanceSource>> = Mutex::new(None);

/// Client: makes players dance when they stand still, on the ground, not
/// sneaking, riding or using an item, while `source` says so: the dance
/// fades in over their standing pose, and out as soon as they move. The
/// head keeps looking where they look. In place of the last source set.
pub fn set_dance_source(source: DanceSource) {
    *DANCE_SOURCE.lock().unwrap_or_else(|e| e.into_inner()) = Some(source);
}

/// A dance several players do together, the same moves at the same time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choreography {
    /// One of `DANCES` (its index), and how many beats into it they are.
    pub dance: usize,
    pub beats: f32,
    /// Whose takes and sides they all dance: the same for the whole group.
    pub leader: u32,
}

pub type ChoreographySource = fn(&dyn ClientHost, u32) -> Option<Choreography>;

static CHOREOGRAPHY_SOURCE: Mutex<Option<ChoreographySource>> = Mutex::new(None);

/// Client: the choreography a player is in, asked and shown as
/// `set_dance_source`'s dances and before them. In place of the last one set.
pub fn set_choreography_source(source: ChoreographySource) {
    *CHOREOGRAPHY_SOURCE
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(source);
}

/// Client: the mods' people drawn dancing in the last instant: their entity
/// and which of `DANCES`.
pub fn people_dancing() -> Vec<(u32, usize)> {
    client()
        .dancers
        .iter()
        .filter(|(_, (_, at))| at.elapsed() < DANCER_KEPT)
        .map(|(id, (dance, _))| (*id, *dance))
        .collect()
}

/// Client: the pose `entity` (a player, the window's own included, or a
/// mod's person) was drawn in at the last frame, its parts placed in the
/// world; None if it wasn't drawn for a second. Each part is the box the
/// model drew: its corners come out of `DrawnPart::point` where they were.
/// The window's own player is posed in the first person too, though not
/// drawn. A part the game drew itself (holding something) is where the game
/// posed it.
pub fn drawn_parts(entity: u32) -> Option<DrawnPose> {
    let client = client();
    let (pose, at) = client.drawn.get(&entity)?;
    (at.elapsed() < DRAWN_KEPT).then_some(*pose)
}

fn has_clip(name: &str) -> bool {
    clips().iter().any(|c| c.name == name)
}

fn own_clips() {
    let files = [
        include_str!("../assets/animations/player_animations/marche.json"),
        include_str!("../assets/animations/player_animations/danses.json"),
    ];
    for json in files {
        if let Err(e) = add_clips("animations", json) {
            log::error!("animations: {e}");
        }
    }
}

// ---- Server ----

/// Plays clip `name` (`mymod:wave`) on `player` for everyone around, until
/// `stop` or its end; `mirror` swaps its left and right.
pub fn play(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    name: &str,
    mirror: bool,
) -> Result<(), String> {
    if !has_clip(name) {
        return Err(format!("no animation {name}"));
    }
    let start = player
        .level(&*host)
        .and_then(|l| l.game_time(&*host))
        .ok_or("the player is in no level")?;
    let play = Play {
        entity: player.entity().id(),
        clip: name.to_owned(),
        start,
        mirror,
        fade_in: 4,
        fade_out: 6,
    };
    let bytes = play::write_plays(&[&play]);
    send(host, player, play::PLAY, bytes);
    server().plays.insert(play.entity, (player, play));
    Ok(())
}

/// Stops `player`'s clip, fading back to the layers and the game's pose.
pub fn stop(host: &mut dyn ServerHost, player: PlayerRef) {
    let entity = player.entity().id();
    if server().plays.remove(&entity).is_none() {
        return;
    }
    if let Some(now) = player.level(&*host).and_then(|l| l.game_time(&*host)) {
        send(host, player, play::STOP, play::write_stop(entity, now));
    }
}

#[derive(Default)]
struct Server {
    tick: u64,
    /// What plays, by entity.
    plays: HashMap<u32, (PlayerRef, Play)>,
    /// The players last said to be hidden.
    hidden: Vec<u32>,
    /// The dance an operator started on the people around them.
    forced: Option<(PlayerRef, dance::Forced)>,
    /// What `/animer moi` made a player dance, standing still.
    own: HashMap<u32, (PlayerRef, dance::Forced)>,
}

static SERVER: LazyLock<Mutex<Server>> = LazyLock::new(Default::default);

fn server() -> MutexGuard<'static, Server> {
    SERVER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sends `bytes` to the players near `player`, `player` included.
fn send(host: &mut dyn ServerHost, player: PlayerRef, id: &str, bytes: Vec<u8>) {
    let level = player.level(&*host);
    let Some(at) = player.entity().position(&*host) else {
        return;
    };
    let near: Vec<PlayerRef> = host
        .players()
        .server_players()
        .into_iter()
        .filter(|p| level.is_some() && p.level(&*host) == level)
        .filter(|p| {
            p.entity().position(&*host).is_some_and(|pos| {
                let d = [pos[0] - at[0], pos[1] - at[1], pos[2] - at[2]];
                d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= RANGE * RANGE
            })
        })
        .collect();
    let _ = host.send_payload_to_players(&near, &PayloadId(id.into()), PayloadBytes(bytes));
}

/// Makes the people (not players) within `DANCE_RANGE` of `op` dance `name`
/// (`*`: each their own) at `bpm`, or stop with an empty name; answers how
/// many there are.
fn force_dance(host: &mut dyn ServerHost, op: PlayerRef, name: &str, bpm: u16) -> usize {
    let previous = server().forced.take();
    let (Some(level), Some(at)) = (op.level(&*host), op.entity().position(&*host)) else {
        return 0;
    };
    let entities = if name.is_empty() {
        previous
            .as_ref()
            .map(|(_, f)| f.entities.clone())
            .unwrap_or_default()
    } else {
        let players: HashSet<u32> = host
            .players()
            .server_players()
            .iter()
            .map(|p| p.entity().id())
            .collect();
        let r = DANCE_RANGE;
        let near = level.entities_in(
            &*host,
            [at[0] - r, at[1] - r, at[2] - r],
            [at[0] + r, at[1] + r, at[2] + r],
        );
        near.unwrap_or_default()
            .iter()
            .map(|e| e.id())
            .filter(|id| !players.contains(id))
            .collect()
    };
    let forced = dance::Forced {
        name: name.to_owned(),
        start: level.game_time(&*host).unwrap_or(0),
        bpm,
        entities,
    };
    // The people the last one was on stop, wherever its operator is now.
    if let Some((before, mut last)) = previous
        && !name.is_empty()
    {
        last.name.clear();
        send(host, before, dance::DANCE, dance::write(&last));
    }
    send(host, op, dance::DANCE, dance::write(&forced));
    let count = forced.entities.len();
    if !name.is_empty() {
        server().forced = Some((op, forced));
    }
    count
}

fn server_tick(host: &mut dyn ServerHost) {
    let tick = {
        let mut server = server();
        server.tick += 1;
        server.tick
    };
    let forced = server().forced.clone();
    if let Some((op, forced)) = forced
        && tick.is_multiple_of(REPEAT)
    {
        send(host, op, dance::DANCE, dance::write(&forced));
    }
    if tick.is_multiple_of(REPEAT) {
        let own: Vec<_> = server().own.values().cloned().collect();
        for (player, own) in own {
            send(host, player, dance::OWN, dance::write(&own));
        }
    }
    let plays: Vec<(PlayerRef, Play)> = server().plays.values().cloned().collect();
    for (player, play) in plays {
        let now = player.level(&*host).and_then(|l| l.game_time(&*host));
        let over = match now {
            // A second late, for the fade out.
            Some(now) => clips()
                .iter()
                .find(|c| c.name == play.clip)
                .is_none_or(|c| play::over(c, (now - play.start) as f32 - 20.0)),
            None => true,
        };
        if over {
            server().plays.remove(&play.entity);
        } else if tick.is_multiple_of(REPEAT) {
            send(host, player, play::PLAY, play::write_plays(&[&play]));
        }
    }

    // A client can't tell another player is invisible: it would draw them.
    let players = host.players().server_players();
    let mut hidden: Vec<u32> = players
        .iter()
        .filter(|p| {
            p.entity().is_invisible(&*host) == Some(true)
                || p.game_mode(&*host) == Some(GameMode::Spectator)
        })
        .map(|p| p.entity().id())
        .collect();
    hidden.sort_unstable();
    let changed = server().hidden != hidden;
    if changed || tick.is_multiple_of(REPEAT) {
        let id = PayloadId(play::HIDDEN.into());
        let bytes = PayloadBytes(play::write_ids(&hidden));
        let _ = host.send_payload_to_players(&players, &id, bytes);
        server().hidden = hidden;
    }
}

// ---- Client ----

/// What a client heard and follows, and what it draws this frame.
#[derive(Default)]
struct Client {
    /// The game time at the last client tick, and when that tick was.
    clock: Option<(i64, Instant)>,
    heard: HashMap<u32, Heard>,
    hidden: HashSet<u32>,
    motion: HashMap<u32, Motion>,
    /// Each layer's weight on each person, as it fades.
    fades: HashMap<(u32, &'static str), (f32, Instant)>,
    left_handed: HashMap<u32, bool>,
    shown: HashMap<u32, Shown>,
    /// What an operator made a person dance.
    forced: HashMap<u32, Danced>,
    /// The dance an operator stopped or replaced on a person, going, and
    /// since when.
    left: HashMap<u32, (dance::Forced, Instant)>,
    /// What `/animer moi` made a player dance, and when it was last heard.
    own: HashMap<u32, (dance::Forced, Instant)>,
    /// The last dance each player's own source gave, kept while it goes.
    last_dance: HashMap<u32, (&'static str, f32, u32)>,
    /// The mods' people drawn dancing: which of `DANCES`, and when.
    dancers: HashMap<u32, (usize, Instant)>,
    /// Where each player drawn stands and faces this frame, and whether
    /// their skin has slim arms, for `render_player_post`.
    placed: HashMap<u32, ([f64; 3], f32, bool)>,
    /// The pose each person was drawn in last, and when.
    drawn: HashMap<u32, (DrawnPose, Instant)>,
    /// The window's own player's body, which the game tells nobody: its
    /// yaw at the last two ticks, that tick, and where the player stood.
    own_body: Option<OwnBody>,
}

struct OwnBody {
    yaw: [f32; 2],
    tick: i32,
    at: Option<[f64; 3]>,
}

struct Danced {
    forced: dance::Forced,
    /// When it was last heard, and when it started here.
    heard: Instant,
    since: Instant,
}

struct Heard {
    play: Play,
    stopped: Option<i64>,
    at: Instant,
}

struct Shown {
    laid: Vec<Laid<'static>>,
    /// The parts drawn by the mod, in `Bone::PARTS`' order.
    drawn: [bool; 6],
    /// Whether the waist and root move: only with every part drawn.
    joints: bool,
    /// The armour drawn by the mod, in `armor::SLOTS`' order: on every part,
    /// those the game draws too.
    armor: [Option<Arc<Piece>>; 4],
    skin: PlayerSkin,
    sheet: AtlasRegion,
}

static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Default::default);

fn client() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner())
}

static MODEL: LazyLock<model::Model> = LazyLock::new(model::Model::new);

impl Client {
    fn now(&self) -> Option<f32> {
        let (time, at) = self.clock?;
        Some(time as f32 + (at.elapsed().as_secs_f32() * 20.0).min(1.0))
    }

    /// The bones of entity `id`'s clip now, and how much of it shows.
    fn clip(&self, id: u32) -> Option<(Bones, f32)> {
        let heard = self.heard.get(&id)?;
        let clips = clips();
        let clip = clips.iter().find(|c| c.name == heard.play.clip)?;
        let ticks = self.now()? - heard.play.start as f32;
        let stopped = heard.stopped.map(|s| (s - heard.play.start) as f32);
        let weight = play::weight(&heard.play, clip, ticks, stopped);
        let bones = clip.pose(clip.time(ticks / 20.0), heard.play.mirror);
        (weight > 0.0).then_some((bones, weight))
    }

    /// Layer `layer`'s weight on `entity`, going toward `to` in `over`
    /// seconds, eased at both ends.
    fn fade(&mut self, entity: u32, layer: &'static str, to: f32, over: f32) -> f32 {
        let now = Instant::now();
        let (weight, at) = self.fades.entry((entity, layer)).or_insert((0.0, now));
        *weight = toward(*weight, to, now.duration_since(*at).as_secs_f32(), over);
        *at = now;
        eased(*weight)
    }

    /// Every layer of `entity` fading out, while the game poses it alone.
    fn calm(&mut self, entity: u32) {
        let layers: Vec<_> = self
            .fades
            .keys()
            .filter(|k| k.0 == entity)
            .copied()
            .collect();
        for (_, layer) in layers {
            self.fade(entity, layer, 0.0, FADE);
        }
    }

    /// Following `id`, drawn this frame facing `yaw`.
    fn follow(&mut self, id: u32, yaw: f32, on_ground: Option<bool>) -> &mut Motion {
        let motion = self.motion.entry(id).or_insert_with(Motion::new);
        motion.seen = Instant::now();
        motion.yaw = yaw;
        motion.on_ground = on_ground;
        motion
    }

    fn tick(&mut self, host: &dyn ClientHost) {
        let time = host
            .local_player()
            .and_then(|p| p.entity().level(host))
            .and_then(|l| l.game_time(host));
        self.clock = time.map(|t| (t, Instant::now()));
        let now = self.now();
        let clips = clips();
        self.heard.retain(|_, h| {
            let ended = match (now, clips.iter().find(|c| c.name == h.play.clip)) {
                (Some(now), Some(clip)) => {
                    let ticks = now - h.play.start as f32;
                    let stopped = h.stopped.map(|s| (s - h.play.start) as f32);
                    play::weight(&h.play, clip, ticks, stopped) == 0.0 && ticks > 0.0
                }
                _ => true,
            };
            !ended && h.at.elapsed().as_secs_f32() < FORGET
        });
        drop(clips);
        // A dance not heard of for a while goes, as one stopped.
        let forgotten: Vec<u32> = self
            .forced
            .iter()
            .filter(|(_, d)| d.heard.elapsed().as_secs_f32() >= FORGET)
            .map(|(id, _)| *id)
            .collect();
        for id in forgotten {
            self.leave(id);
        }
        self.left
            .retain(|_, (_, at)| at.elapsed().as_secs_f32() < DANCE_FADE);
        self.own
            .retain(|_, (_, heard)| heard.elapsed().as_secs_f32() < FORGET);
        self.drawn.retain(|_, (_, at)| at.elapsed() < DRAWN_KEPT);
        self.motion.retain(|_, m| m.seen.elapsed() < UNSEEN);
        for (id, motion) in &mut self.motion {
            motion.tick(host.entity(*id).and_then(|e| e.position(host)));
        }
        let motion = &self.motion;
        self.fades.retain(|(id, _), _| motion.contains_key(id));
        self.left_handed.retain(|id, _| motion.contains_key(id));
        self.last_dance.retain(|id, _| motion.contains_key(id));
        self.dancers.retain(|_, (_, at)| at.elapsed() < DANCER_KEPT);
        self.shown.clear();
    }

    /// The operator's dance on `id` goes, fading out.
    fn leave(&mut self, id: u32) {
        if let Some(d) = self.forced.remove(&id) {
            self.left.insert(id, (d.forced, Instant::now()));
        }
    }

    /// An operator's dance heard: it replaces the last one on every person
    /// (one at a time), or stops it when it has no name.
    fn heard_dance(&mut self, forced: dance::Forced) {
        let now = Instant::now();
        let ids: Vec<u32> = self.forced.keys().copied().collect();
        for id in ids {
            let d = &self.forced[&id];
            let same = d.forced.name == forced.name
                && d.forced.start == forced.start
                && d.forced.bpm == forced.bpm
                && forced.entities.contains(&id);
            if !same {
                self.leave(id);
            }
        }
        if forced.name.is_empty() {
            return;
        }
        for id in &forced.entities {
            match self.forced.get_mut(id) {
                Some(d) => d.heard = now,
                None => {
                    let d = Danced {
                        forced: forced.clone(),
                        heard: now,
                        since: now,
                    };
                    self.forced.insert(*id, d);
                }
            }
        }
    }

    /// Keeps the pose `id` was drawn in.
    fn keep_drawn(&mut self, id: u32, pose: DrawnPose) {
        self.drawn.insert(id, (pose, Instant::now()));
    }
}

/// A weight `seconds` on toward `to`, the whole way taking `over` seconds.
fn toward(weight: f32, to: f32, seconds: f32, over: f32) -> f32 {
    let step = seconds.min(0.5) / over;
    if to > weight {
        (weight + step).min(to)
    } else {
        (weight - step).max(to)
    }
}

/// Whether a player stands still enough for their own dance.
fn may_dance(state: &State, using: bool) -> bool {
    state.speed < 0.02
        && state.on_ground
        && state.air < 0.05
        && !state.crouching
        && !state.riding
        && !using
}

/// A player's own dance `beats` into the music, showing `weight` of it, with
/// the takes of `entity`: all but the head, over the layers and under a clip.
fn own_dance_laid(name: &str, entity: u32, beats: f32, weight: f32) -> Option<Laid<'static>> {
    Some(Laid {
        priority: FORCED_PRIORITY,
        bones: &DANCING,
        pose: dance_bones(name, entity, beats, false)?,
        weight,
        head_adds: false,
    })
}

/// 0 to 1, eased at both ends.
fn eased(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The layers' poses for `state`, each eased in and out.
fn layered(state: &State) -> Vec<Laid<'static>> {
    let layers: Vec<Layer> = pose::layers().clone();
    // Asked with nothing locked: a layer may call back into the library.
    let asked: Vec<_> = layers
        .into_iter()
        .map(|l| {
            let mut bones = Bones::default();
            let weight = (l.pose)(state, &mut bones).clamp(0.0, 1.0);
            (l, bones, weight)
        })
        .collect();
    let mut client = client();
    asked
        .into_iter()
        .map(|(l, pose, to)| Laid {
            priority: l.priority,
            bones: l.bones,
            pose,
            weight: client.fade(state.entity, l.id, to, FADE),
            head_adds: false,
        })
        .filter(|l| l.weight > 0.0)
        .collect()
}

/// The bones the layers give a person of a mod's (a police officer, a
/// passer-by) this frame, from its rest pose. Ask it from the renderer's
/// frame: its motion is followed from the first ask. None while dead or
/// lying, swimming or flying, which the renderer poses as it likes.
pub fn person_pose(state: &EntityRenderState) -> Option<[BonePose; 8]> {
    let living = state.living?;
    if living.death_time > 0.0 {
        return None;
    }
    let crouching = match living.pose {
        mod_api::Pose::Standing => false,
        mod_api::Pose::Crouching => true,
        _ => return None,
    };
    let partial = state.partial;
    let now = client()
        .follow(state.id, living.body_rot, Some(true))
        .now(partial);
    let state = State {
        entity: state.id,
        player: false,
        ticks: state.age,
        speed: now.speed,
        accel: now.accel,
        turn: now.turn,
        step: now.step,
        on_ground: true,
        air: 0.0,
        rise: 0.0,
        crouching,
        riding: false,
        holding: [false; 2],
        look: [living.y_rot.to_radians(), living.x_rot.to_radians()],
    };
    let mut laid = layered(&state);
    // The operator's dance comes in over the last one as that one goes.
    let (dances, now) = {
        let client = client();
        let going = client.left.get(&state.entity).map(|(f, at)| {
            let w = 1.0 - eased(at.elapsed().as_secs_f32() / DANCE_FADE);
            (f.clone(), w, FORCED_PRIORITY)
        });
        let coming = client.forced.get(&state.entity).map(|d| {
            let w = eased(d.since.elapsed().as_secs_f32() / DANCE_FADE);
            (d.forced.clone(), w, FORCED_PRIORITY + 1)
        });
        ([going, coming], client.now())
    };
    for (forced, weight, priority) in dances.into_iter().flatten() {
        let Some(now) = now else {
            break;
        };
        let beats = (now - forced.start as f32) / 20.0 * f32::from(forced.bpm) / 60.0;
        let name = (forced.name != "*").then_some(forced.name.as_str());
        if let Some(pose) = dance_pose(name, &state, beats) {
            laid.push(Laid {
                priority,
                bones: &Bone::ALL,
                pose,
                weight,
                head_adds: false,
            });
        }
    }
    let (bones, _) = pose::mix([BonePose::default(); 8], laid);
    let mut client = client();
    let at = client
        .motion
        .get(&state.entity)
        .and_then(|m| m.drawn_at(partial));
    if let Some(at) = at {
        let pose = drawn::drawn(&bones, false, at, living.body_rot, living.scale);
        client.keep_drawn(state.entity, pose);
    }
    Some(bones)
}

/// Where each of the six parts of a person posed by `bones` stands (as
/// `person_pose` gives them), in the model's frame, the waist's and the
/// root's turns folded in: for a renderer that draws its own model, or
/// hangs what a person carries on its parts. In `Bone::PARTS`' order.
pub fn part_poses(bones: &[BonePose; 8]) -> [PartPose; 6] {
    model::part_poses(bones, false)
}

/// A person's model posed by `bones`, its arms and legs bending, on a 64x64
/// skin laid out as a player's (wide arms): draw it with the person's
/// sprite in the model frame (`model_part`). Its parts are named as the
/// game's (`head`, `body`, `right_arm`...).
pub fn person_model(bones: &[BonePose; 8]) -> ModelPart {
    let whole = AtlasRegion::new([0.0, 0.0, 1.0, 1.0], [64, 64]);
    MODEL.posed(bones, [true; 6], [true; 6], false, whole, whole)
}

/// The height of `entity`'s box against its width: lying (swimming,
/// crawling, gliding, asleep) and crouching, as a client can see on others.
fn stance(host: &dyn ClientHost, entity: EntityRef) -> (bool, bool) {
    let Some([lo, hi]) = entity.bounding_box(host) else {
        return (false, false);
    };
    let width = (hi[0] - lo[0]).max(1e-3);
    let ratio = (hi[1] - lo[1]) / width;
    // Standing 3, crouching 2.5, lying 1 or less.
    (ratio < 2.0, ratio < 2.75)
}

/// Which parts the game must draw itself, in `Bone::PARTS`' order: those
/// holding something or wearing what the mod can't draw, which it draws where
/// it posed them, the body under a cape or an elytra, and the arms and body
/// while a hand swings.
fn covered(worn: &[Worn; 4], holding: [bool; 2], cape: bool, busy: bool) -> [bool; 6] {
    let foreign = |i: usize| matches!(worn[i], Worn::Foreign);
    let item = |i: usize| matches!(worn[i], Worn::Item);
    let chest = foreign(1);
    let trousers = foreign(2);
    let legs = trousers || foreign(3);
    [
        foreign(0) || item(0),
        chest || item(1) || trousers || cape || busy,
        chest || holding[0] || busy,
        chest || holding[1] || busy,
        legs,
        legs,
    ]
}

/// A player drawn this frame, as the game tells.
struct Seen {
    id: u32,
    /// Degrees: the way the body faces, the head's turn from it and pitch.
    body_yaw: f32,
    look: [f32; 2],
    /// Ticks lived, with the partial tick.
    age: f32,
    partial: f32,
    /// None when the game can't say (the window's own player).
    on_ground: Option<bool>,
    dying: bool,
}

/// What poses a player this frame: the state the layers are asked with,
/// their poses, a clip's and the player's own dance on top, and whether a
/// hand swings. None while the game poses them alone: dying, asleep,
/// lying, gliding, or unseen.
fn player_layers(
    host: &dyn ClientHost,
    seen: &Seen,
    equipment: &Equipment,
) -> Option<(State, Vec<Laid<'static>>, bool)> {
    let id = seen.id;
    let entity = host.entity(id);
    let living = entity.and_then(|e| host.living(e));
    let (lying, crouching) = entity.map_or((false, false), |e| stance(host, e));
    let gliding = living.and_then(|l| l.is_gliding(host)) == Some(true);
    let sleeping = living.and_then(|l| l.is_sleeping(host)) == Some(true);
    let (now, busy, left_handed) = {
        let mut client = client();
        let motion = client.follow(id, seen.body_yaw, seen.on_ground);
        let busy = motion.busy.is_some_and(|until| Instant::now() < until);
        let now = motion.now(seen.partial);
        let left = client.left_handed.get(&id).copied().unwrap_or(false);
        if seen.dying || sleeping || lying || gliding || client.hidden.contains(&id) {
            client.calm(id);
            return None;
        }
        (now, busy, left)
    };
    let held = |slot| equipment[slot as usize].is_some();
    let (main, off) = (held(EquipmentSlot::MainHand), held(EquipmentSlot::OffHand));
    let state = State {
        entity: id,
        player: true,
        ticks: seen.age,
        speed: now.speed,
        accel: now.accel,
        turn: now.turn,
        step: now.step,
        on_ground: seen.on_ground.unwrap_or(now.air < 0.5),
        air: now.air,
        rise: now.rise,
        crouching,
        riding: entity.and_then(|e| e.vehicle(host)).is_some(),
        holding: if left_handed {
            [off, main]
        } else {
            [main, off]
        },
        look: seen.look.map(f32::to_radians),
    };
    let mut laid = layered(&state);

    // Their own dance, standing still.
    let using = living.and_then(|l| l.used_item_hand(host)).is_some();
    let still = may_dance(&state, using);
    let cue = player_dance(host, id);
    let (weight, cue) = {
        let mut client = client();
        if let Some(cue) = cue {
            client.last_dance.insert(id, cue);
        }
        let to = if cue.is_some() && still { 1.0 } else { 0.0 };
        let weight = client.fade(id, OWN_DANCE, to, DANCE_FADE);
        (weight, cue.or_else(|| client.last_dance.get(&id).copied()))
    };
    if weight > 0.0
        && let Some((name, beats, takes)) = cue
    {
        laid.extend(own_dance_laid(name, takes, beats, weight));
    }
    if let Some((pose, weight)) = client().clip(id) {
        laid.push(Laid {
            priority: CLIP_PRIORITY,
            bones: &Bone::ALL,
            pose,
            weight,
            head_adds: true,
        });
    }
    Some((state, laid, busy))
}

/// The dance player `id` does when standing still, if a mod (or
/// `/animer moi`) says so: its clip, the beats into the music and whose
/// takes.
fn player_dance(host: &dyn ClientHost, id: u32) -> Option<(&'static str, f32, u32)> {
    let together = *CHOREOGRAPHY_SOURCE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(c) = together.and_then(|f| f(host, id)) {
        return DANCES.get(c.dance).map(|name| (*name, c.beats, c.leader));
    }
    let source = *DANCE_SOURCE.lock().unwrap_or_else(|e| e.into_inner());
    // Asked with nothing locked: it may call back into the library.
    if let Some(dancing) = source.and_then(|f| f(host, id)) {
        return DANCES
            .get(dancing.dance)
            .map(|name| (*name, dancing.beats, id));
    }
    let client = client();
    let (own, _) = client.own.get(&id)?;
    let name = DANCES.iter().find(|n| **n == own.name)?;
    let beats = (client.now()? - own.start as f32) / 20.0 * f32::from(own.bpm) / 60.0;
    Some((name, beats, id))
}

#[derive(Default)]
struct Animations;

#[mod_api::horizon_mod]
impl Hooks for Animations {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        for id in [
            play::PLAY,
            play::STOP,
            play::HIDDEN,
            dance::DANCE,
            dance::OWN,
        ] {
            channels.play_to_client(PayloadId(id.into()), Some(Arc::new(ToClient(id))));
        }
    }

    // ---- Server ----

    fn server_about_to_start(&self, _: &mut dyn ServerHost, _: &mut ServerAboutToStartEvent) {
        own_clips();
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::op("animer", 2));
        event.commands.push(Command::op("animer stop", 2));
        event.commands.push(Command::op("animer <nom:word>", 2));
        event.commands.push(Command::op("animer pnj stop", 2));
        event
            .commands
            .push(Command::op("animer pnj <danse:word>", 2));
        event
            .commands
            .push(Command::op("animer pnj <danse:word> <bpm:integer>", 2));
        event.commands.push(Command::op("animer moi stop", 2));
        event
            .commands
            .push(Command::op("animer moi <danse:word>", 2));
        event
            .commands
            .push(Command::op("animer moi <danse:word> <bpm:integer>", 2));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        if event.command.literals.first().map(String::as_str) != Some("animer") {
            return Flow::Continue;
        }
        let CommandSource::Player { player, .. } = event.source else {
            return Flow::Cancel;
        };
        let player = *player;
        let second = event.command.literals.get(1).map(String::as_str);
        if second == Some("pnj") || second == Some("moi") {
            let answer = if second == Some("pnj") {
                people_dance(host, player, event)
            } else {
                dance_still(host, player, event)
            };
            let _ = player.tell(host, Text::literal(&answer));
            return Flow::Cancel;
        }
        let answer = match event.command.argument("nom") {
            _ if event.command.literals.get(1).map(String::as_str) == Some("stop") => {
                stop(host, player);
                None
            }
            Some(CommandArgumentValue::String(name)) => {
                let name = if name.contains(':') {
                    name.clone()
                } else {
                    format!("animations:{name}")
                };
                play(host, player, &name, false)
                    .err()
                    .map(|_| format!("Animation inconnue : {name}"))
            }
            _ => {
                let names: Vec<String> = clips().iter().map(|c| c.name.clone()).collect();
                Some(format!("Animations : {}", names.join(", ")))
            }
        };
        if let Some(answer) = answer {
            let _ = player.tell(host, Text::literal(&answer));
        }
        Flow::Cancel
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if let ServerTickPhase::ServerTickEnd { .. } = event.phase {
            server_tick(host);
        }
    }

    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        let mut server = server();
        server.plays.retain(|_, (p, _)| p.uuid() != event.player);
        server.own.retain(|_, (p, _)| p.uuid() != event.player);
        if server
            .forced
            .as_ref()
            .is_some_and(|(op, _)| op.uuid() == event.player)
        {
            server.forced = None;
        }
    }

    // ---- Client ----

    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        own_clips();
        locomotion::add();
        armor::load(host);
    }

    fn client_resources_reloaded(
        &self,
        host: &mut dyn ClientHost,
        _: &mut ClientResourcesReloadedEvent,
    ) {
        armor::load(host);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        client().tick(&*host);
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        *client() = Client::default();
    }

    fn get_arm_pose(
        &self,
        _: &dyn ClientHost,
        event: &mut GetArmPoseEvent<'_>,
    ) -> Option<mod_api::ArmPose> {
        let left = event.humanoid.main_arm_left;
        client().left_handed.insert(event.entity_id, left);
        None
    }

    fn render_frame_pre(&self, host: &mut dyn ClientHost, event: &mut RenderFramePreEvent) {
        let host = &*host;
        {
            let mut client = client();
            for (id, motion) in &mut client.motion {
                motion.here = host.entity(*id).and_then(|e| e.position(host));
            }
        }
        // The window's own player in the first person: not drawn, but posed
        // all the same, for `drawn_parts`.
        if !host.camera_type().is_first_person() {
            return;
        }
        let Some(entity) = host.local_player().map(|p| p.entity()) else {
            return;
        };
        let (Some([yaw, pitch]), Some(age)) = (entity.rotation(host), entity.tick_count(host))
        else {
            return;
        };
        let partial = event.world_partial_tick;
        // The game tells a client the body's yaw of the others only: its
        // own player's is followed here as the game turns it.
        let body_yaw = entity.body_yaw(host).unwrap_or_else(|| {
            let at = entity.position(host);
            let mut client = client();
            let body = client.own_body.get_or_insert(OwnBody {
                yaw: [yaw; 2],
                tick: age,
                at,
            });
            for _ in 0..(age - body.tick).clamp(0, 5) {
                let moved = match (body.at, at) {
                    (Some(a), Some(b)) => [b[0] - a[0], b[2] - a[2]],
                    _ => [0.0; 2],
                };
                body.yaw = [body.yaw[1], motion::body_follows(body.yaw[1], yaw, moved)];
                body.at = at;
            }
            body.tick = age;
            body.yaw[0] + motion::wrap(body.yaw[1] - body.yaw[0]) * partial
        });
        let seen = Seen {
            id: entity.id(),
            body_yaw,
            look: [(yaw - body_yaw + 180.0).rem_euclid(360.0) - 180.0, pitch],
            age: age as f32 + partial,
            partial,
            on_ground: None,
            dying: false,
        };
        let equipment = armor::equipment(host, Some(entity));
        let Some((_, laid, _)) = player_layers(host, &seen, &equipment) else {
            return;
        };
        let (bones, _) = pose::mix([BonePose::default(); 8], laid);
        let slim = host.player_skin(entity).is_some_and(|s| s.slim);
        let mut client = client();
        let at = client
            .motion
            .get(&seen.id)
            .and_then(|m| m.drawn_at(partial));
        if let Some(at) = at {
            client.keep_drawn(seen.id, drawn::drawn(&bones, slim, at, body_yaw, 1.0));
        }
    }

    fn render_player_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut RenderPlayerPreEvent<'_>,
    ) -> Flow {
        let r = event.player;
        let id = r.id;
        let entity = host.entity(id);
        let seen = Seen {
            id,
            body_yaw: r.body_yaw,
            look: [r.head_yaw, r.pitch],
            age: r.age,
            partial: r.partial,
            // The game's model of this window's own player is never on the
            // ground (`on_ground` false): the motion tells, from its height.
            on_ground: (!event.who.local).then_some(r.on_ground),
            dying: r.death_time > 0,
        };
        let skin = entity.and_then(|e| host.player_skin(e));
        {
            let mut client = client();
            let at = client.motion.get(&id).and_then(|m| m.drawn_at(r.partial));
            let slim = skin.as_ref().is_some_and(|s| s.slim);
            if let Some(at) = at {
                client.placed.insert(id, (at, r.body_yaw, slim));
            }
        }
        let equipment = armor::equipment(host, entity);
        let Some((state, laid, busy)) = player_layers(host, &seen, &equipment) else {
            return Flow::Continue;
        };
        let sheet = Identifier::parse(&format!("minecraft:{}", model::SHEET))
            .ok()
            .and_then(|s| host.gui_sprite(&s));
        let (Some(skin), Some(sheet)) = (skin, sheet) else {
            return Flow::Continue;
        };

        let mut moved = [false; 8];
        for l in &laid {
            for bone in l.bones.iter().filter(|b| l.pose.get(**b).is_some()) {
                moved[*bone as usize] = true;
            }
        }
        let worn = armor::worn(host, id, &equipment);
        let covered = covered(&worn, state.holding, skin.cape.is_some(), busy);
        let joints =
            !covered.contains(&true) && (moved[Bone::Torso as usize] || moved[Bone::Root as usize]);
        let drawn: [bool; 6] =
            std::array::from_fn(|i| !covered[i] && (joints || moved[Bone::PARTS[i] as usize]));
        if !drawn.contains(&true) {
            return Flow::Continue;
        }
        for (i, bone) in Bone::PARTS.into_iter().enumerate() {
            if drawn[i] {
                event.hidden.hide(model::parts(bone)[0]);
            }
        }
        let shown = Shown {
            laid,
            drawn,
            joints,
            armor: worn.map(|w| match w {
                Worn::Piece(piece) => Some(piece),
                _ => None,
            }),
            skin,
            sheet,
        };
        client().shown.insert(id, shown);
        Flow::Continue
    }

    /// The armour the mod draws, the game doesn't.
    fn render_worn_equipment(&self, _: &dyn ClientHost, event: &mut RenderWornEquipmentEvent<'_>) {
        let mut client = client();
        let Some(shown) = client.shown.get_mut(&event.entity.id) else {
            return;
        };
        for (piece, (_, slot, ..)) in shown.armor.iter_mut().zip(armor::SLOTS) {
            if event.equipment.hides(slot, EquipmentRenderPart::Base) {
                // Another mod's wish.
                *piece = None;
            } else if piece.is_some() {
                event.equipment.hide(slot, EquipmentRenderPart::Base);
            }
        }
    }

    fn render_player_post(&self, _: &dyn ClientHost, event: &mut RenderPlayerPostEvent<'_>) {
        let id = event.player.id;
        let mut client = client();
        // The game turns the body only to swing a hand: the arms are its own
        // for a moment.
        let swinging = event
            .parts
            .and_then(|p| p.get(HumanoidPart::Body))
            .is_some_and(|b| b.pose.y_rot.abs() > 1e-3);
        if swinging && let Some(motion) = client.motion.get_mut(&id) {
            motion.busy = Some(Instant::now() + Duration::from_millis(300));
        }
        let placed = client.placed.remove(&id);
        let Some(shown) = client.shown.remove(&id) else {
            // All the game's own.
            if let Some((at, yaw, slim)) = placed {
                let bones = model::vanilla(event.parts, slim);
                client.keep_drawn(id, drawn::drawn(&bones, slim, at, yaw, 1.0));
            }
            return;
        };
        drop(client);
        let slim = shown.skin.slim;
        let base = model::vanilla(event.parts, slim);
        let (mut bones, _) = pose::mix(base, shown.laid);
        if !shown.joints {
            bones[Bone::Torso as usize] = BonePose::default();
            bones[Bone::Root as usize] = BonePose::default();
        }
        // The parts the game drew stay where it posed them.
        for (i, bone) in Bone::PARTS.into_iter().enumerate() {
            if !shown.drawn[i] {
                bones[bone as usize] = base[bone as usize];
            }
        }
        if let Some((at, yaw, slim)) = placed {
            self::client().keep_drawn(id, drawn::drawn(&bones, slim, at, yaw, 1.0));
        }
        let outer = Bone::PARTS.map(|b| model::outer(event.parts, b));
        let (skin, sheet) = (shown.skin.skin, shown.sheet);
        let body = MODEL.posed(&bones, shown.drawn, outer, slim, skin, sheet);
        let tint = if event.player.hurt_time > 0 {
            0xFF_9999
        } else {
            0xFF_FFFF
        };
        // The game's model frame (`LivingEntityRenderer`), a player's 15/16.
        let draw = &mut *event.draw;
        draw.push();
        draw.scale([1.0, -1.0, -1.0]);
        draw.scale([0.9375; 3]);
        draw.translate([0.0, -1.501, 0.0]);
        draw.model_part(&body, model::SHEET, tint);
        armor::draw(draw, &shown.armor, &bones, slim);
        draw.pop();
    }
}

/// `/animer pnj …`: the operator's answer, in French.
fn people_dance(
    host: &mut dyn ServerHost,
    op: PlayerRef,
    event: &RunModCommandEvent<'_>,
) -> String {
    if event.command.literals.get(2).map(String::as_str) == Some("stop") {
        force_dance(host, op, "", 0);
        return "Danses arrêtées.".into();
    }
    let Some(CommandArgumentValue::String(asked)) = event.command.argument("danse") else {
        return "Danse manquante.".into();
    };
    let bpm = match event.command.argument("bpm") {
        Some(CommandArgumentValue::Integer(bpm)) => (*bpm).clamp(40, 240) as u16,
        _ => 120,
    };
    let name = match asked.as_str() {
        "toutes" => "*".to_owned(),
        n if n.contains(':') => n.to_owned(),
        n => format!("animations:{n}"),
    };
    if name != "*" && !has_clip(&name) {
        let names: Vec<&str> = DANCES
            .iter()
            .map(|d| d.trim_start_matches("animations:"))
            .collect();
        return format!("Danse inconnue. Danses : {}, toutes.", names.join(", "));
    }
    let count = force_dance(host, op, &name, bpm);
    let title = dance_title(&name).unwrap_or(asked);
    format!(
        "{title} à {bpm} BPM pour {count} entités autour (seuls les personnages des mods dansent)."
    )
}

/// `/animer moi …`: the operator dances whenever they stand still, as a
/// mod's `set_dance_source` would make them; answers in French.
fn dance_still(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    event: &RunModCommandEvent<'_>,
) -> String {
    let entity = player.entity().id();
    let mut own = dance::Forced {
        name: String::new(),
        start: player
            .level(&*host)
            .and_then(|l| l.game_time(&*host))
            .unwrap_or(0),
        bpm: 120,
        entities: vec![entity],
    };
    if event.command.literals.get(2).map(String::as_str) == Some("stop") {
        server().own.remove(&entity);
        send(host, player, dance::OWN, dance::write(&own));
        return "Danse arrêtée.".into();
    }
    let Some(CommandArgumentValue::String(asked)) = event.command.argument("danse") else {
        return "Danse manquante.".into();
    };
    if let Some(CommandArgumentValue::Integer(bpm)) = event.command.argument("bpm") {
        own.bpm = (*bpm).clamp(40, 240) as u16;
    }
    own.name = format!("animations:{asked}");
    if !DANCES.contains(&own.name.as_str()) {
        let names: Vec<&str> = DANCES
            .iter()
            .map(|d| d.trim_start_matches("animations:"))
            .collect();
        return format!("Danse inconnue. Danses : {}.", names.join(", "));
    }
    send(host, player, dance::OWN, dance::write(&own));
    let bpm = own.bpm;
    let title = dance_title(&own.name).unwrap_or(asked);
    server().own.insert(entity, (player, own));
    format!("{title} à {bpm} BPM dès que tu restes immobile ; /animer moi stop pour arrêter.")
}

/// What the server sends.
struct ToClient(&'static str);

impl IPayloadHandler for ToClient {
    fn handle(
        &self,
        payload: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let bytes = &payload.0;
        let mut client = client();
        let now = Instant::now();
        if self.0 == dance::DANCE {
            if let Some(forced) = dance::read(bytes) {
                client.heard_dance(forced);
            }
            return Ok(());
        }
        if self.0 == dance::OWN {
            if let Some(own) = dance::read(bytes) {
                for id in &own.entities {
                    if own.name.is_empty() {
                        client.own.remove(id);
                    } else {
                        client.own.insert(*id, (own.clone(), now));
                    }
                }
            }
            return Ok(());
        }
        if self.0 == play::HIDDEN {
            client.hidden = play::read_ids(bytes).into_iter().collect();
            return Ok(());
        }
        if self.0 == play::STOP {
            if let Some((entity, at)) = play::read_stop(bytes)
                && let Some(heard) = client.heard.get_mut(&entity)
            {
                heard.stopped = Some(at);
            }
            return Ok(());
        }
        for play in play::read_plays(bytes).unwrap_or_default() {
            let entity = play.entity;
            let again = client
                .heard
                .get(&entity)
                .is_some_and(|h| h.play == play && h.stopped.is_none());
            if again {
                if let Some(h) = client.heard.get_mut(&entity) {
                    h.at = now;
                }
            } else {
                let heard = Heard {
                    play,
                    stopped: None,
                    at: now,
                };
                client.heard.insert(entity, heard);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{Value, json};

    /// Writes the model posed through a walk and a run cycle and each dance,
    /// as the game would draw it, to look at outside the game:
    /// `ANIMATIONS_SHEET=cycles.json cargo test -- --ignored cycles`.
    #[test]
    #[ignore]
    fn cycles() {
        fn part(name: &str, p: &mod_api::ModelPart) -> Value {
            let polygons: Vec<Value> = p
                .polygons
                .iter()
                .map(|q| json!(q.vertices.map(|v| [v.pos[0], v.pos[1], v.pos[2], v.u, v.v])))
                .collect();
            let children: Vec<Value> = p.children().map(|(n, c)| part(n, c)).collect();
            json!({
                "name": name,
                "at": [p.x, p.y, p.z],
                "turn": [p.x_rot, p.y_rot, p.z_rot],
                "polygons": polygons,
                "children": children,
            })
        }
        locomotion::add();
        let skin = AtlasRegion::new([0.0, 0.0, 1.0, 1.0], [64, 64]);
        let mut out = mod_api::serde_json::Map::new();
        for (name, speed) in [("walk", 0.216), ("run", 0.28)] {
            let frames: Vec<Value> = (0..8)
                .map(|i| {
                    let state = State {
                        speed,
                        step: i as f32 * std::f32::consts::TAU / 8.0,
                        on_ground: true,
                        look: [0.0, 0.1],
                        ..State::default()
                    };
                    let laid = pose::layers()
                        .iter()
                        .map(|l| {
                            let mut pose = Bones::default();
                            let weight = (l.pose)(&state, &mut pose);
                            Laid {
                                priority: l.priority,
                                bones: l.bones,
                                pose,
                                weight,
                                head_adds: false,
                            }
                        })
                        .collect();
                    let (bones, _) = pose::mix(model::vanilla(None, false), laid);
                    let body = MODEL.posed(&bones, [true; 6], [true; 6], false, skin, skin);
                    part("root", &body)
                })
                .collect();
            out.insert(name.into(), frames.into());
        }
        own_clips();
        for dance in DANCES {
            let frames: Vec<Value> = (0..8)
                .map(|i| {
                    // Each beat: once its move is made, or on it.
                    let beats = i as f32 + if i % 4 < 2 { 0.4 } else { 0.0 };
                    let pose = clip_pose(dance, beats * DANCE_BEAT, false).unwrap();
                    let laid = vec![Laid {
                        priority: 0,
                        bones: &Bone::ALL,
                        pose,
                        weight: 1.0,
                        head_adds: true,
                    }];
                    let (bones, _) = pose::mix([BonePose::default(); 8], laid);
                    part("root", &person_model(&bones))
                })
                .collect();
            out.insert(dance.into(), frames.into());
        }
        let path = std::env::var("ANIMATIONS_SHEET").unwrap_or("cycles.json".into());
        std::fs::write(path, Value::Object(out).to_string()).unwrap();
    }

    #[test]
    fn a_new_operator_dance_replaces_the_last_on_everyone() {
        let mut client = Client::default();
        let dance = |name: &str, start, entities| dance::Forced {
            name: name.into(),
            start,
            bpm: 120,
            entities,
        };
        client.heard_dance(dance("animations:disco", 10, vec![1, 2]));
        // Said again: nothing changes.
        client.heard_dance(dance("animations:disco", 10, vec![1, 2]));
        assert!(client.left.is_empty());
        // Another, around someone else: the first two stop, fading out.
        client.heard_dance(dance("animations:robot", 50, vec![3]));
        let mut dancing: Vec<_> = client.forced.keys().copied().collect();
        dancing.sort();
        assert_eq!(dancing, [3]);
        assert!(client.left.contains_key(&1) && client.left.contains_key(&2));
        // A stop ends it.
        client.heard_dance(dance("", 50, vec![3]));
        assert!(client.forced.is_empty() && client.left.contains_key(&3));
    }

    #[test]
    fn players_dance_only_standing_still() {
        let still = State {
            on_ground: true,
            ..State::default()
        };
        assert!(may_dance(&still, false));
        assert!(!may_dance(&still, true));
        let walking = State {
            speed: 0.2,
            ..still
        };
        let sneaking = State {
            crouching: true,
            ..still
        };
        assert!(!may_dance(&walking, false) && !may_dance(&sneaking, false));
        // Fading in over `DANCE_FADE`, eased.
        let half = toward(0.0, 1.0, DANCE_FADE / 2.0, DANCE_FADE);
        assert!((eased(half) - 0.5).abs() < 1e-6);
        own_clips();
        let laid = own_dance_laid(DANCES[0], 1, 1.0, 0.5).unwrap();
        assert!(laid.pose.get(Bone::Head).is_some() && !laid.bones.contains(&Bone::Head));
    }

    #[test]
    fn the_shipped_animations_read() {
        own_clips();
        for name in ["animations:marche", "animations:salut"]
            .iter()
            .chain(&DANCES)
        {
            assert!(has_clip(name), "{name}");
        }
    }

    #[test]
    fn a_dance_goes_from_round_to_round_without_a_jump() {
        own_clips();
        let gap = |a: &Bones, b: &Bones| {
            Bone::ALL
                .iter()
                .filter_map(|bone| Some((a.get(*bone)?, b.get(*bone)?)))
                .flat_map(|(a, b)| (0..3).map(move |i| (a.rotation[i] - b.rotation[i]).abs()))
                .fold(0.0f32, f32::max)
        };
        for name in DANCES {
            for entity in 0..6 {
                for round in 1..4 {
                    let seam = round as f32 * 8.0;
                    let before = dance_bones(name, entity, seam - 0.001, false).unwrap();
                    let after = dance_bones(name, entity, seam + 0.001, false).unwrap();
                    // A turn all the way round faces the same way.
                    let jump = gap(&before, &after) % std::f32::consts::TAU;
                    let jump = jump.min(std::f32::consts::TAU - jump);
                    assert!(jump < 0.05, "{name}, {entity}, round {round}: {jump}");
                }
            }
        }
    }
}
