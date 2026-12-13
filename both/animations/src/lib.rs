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
//! player's skin (`model`); a part that wears armour or holds something is
//! left to the game, which draws those where it posed it.
mod clip;
mod dance;
mod locomotion;
mod model;
mod motion;
mod play;
mod pose;
#[cfg(test)]
mod preview;

pub use dance::{DANCE_BEAT, DANCES, own_dance};
pub use pose::{Bone, BonePose, Bones, Layer, State, add_layer, rest, stride};

use clip::Clip;
use mod_api::{
    AtlasRegion, ClientDisconnectingEvent, ClientHost, ClientSetupEvent, ClientTickPreEvent,
    Command, CommandArgumentValue, CommandSource, EntityRef, EntityRenderState, EquipmentSlot,
    Flow, GameMode, GetArmPoseEvent, Hand, Hooks, HumanoidPart, IPayloadContext, IPayloadHandler,
    Identifier, LivingRef, ModelPart, PartPose, PayloadBytes, PayloadHandleError, PayloadId,
    PlayerLoggedOutEvent, PlayerRef, PlayerSkin, RegisterCommandsEvent, Registrar,
    RegistrationContext, RenderPlayerPostEvent, RenderPlayerPreEvent, RunModCommandEvent,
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
/// How long a layer takes to come and go (seconds, to about two thirds).
const FADE: f32 = 0.12;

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
/// looking where it does.
pub fn dance_pose(name: Option<&str>, state: &State, beats: f32) -> Option<Bones> {
    let (own, lag, mirror) = own_dance(state.entity);
    let mut bones = clip_pose(name.unwrap_or(own), (beats + lag) * DANCE_BEAT, mirror)?;
    let mut head = bones.get(Bone::Head).unwrap_or_default();
    head.rotation[0] += state.look[1];
    head.rotation[1] += state.look[0];
    bones.set(Bone::Head, head);
    Some(bones)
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
        previous.map(|(_, f)| f.entities).unwrap_or_default()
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
    /// What an operator made a person dance, and when it was last heard.
    forced: HashMap<u32, (dance::Forced, Instant)>,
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

    /// Layer `layer`'s weight on `entity`, eased toward `to`.
    fn fade(&mut self, entity: u32, layer: &'static str, to: f32) -> f32 {
        let now = Instant::now();
        let (weight, at) = self.fades.entry((entity, layer)).or_insert((0.0, now));
        let dt = now.duration_since(*at).as_secs_f32().min(0.5);
        *weight += (to - *weight) * (1.0 - (-dt / FADE).exp());
        if (to - *weight).abs() < 0.01 {
            *weight = to;
        }
        *at = now;
        *weight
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
            self.fade(entity, layer, 0.0);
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
        self.forced
            .retain(|_, (_, heard)| heard.elapsed().as_secs_f32() < FORGET);
        self.motion.retain(|_, m| m.seen.elapsed() < UNSEEN);
        for (id, motion) in &mut self.motion {
            motion.tick(host.entity(*id).and_then(|e| e.position(host)));
        }
        let motion = &self.motion;
        self.fades.retain(|(id, _), _| motion.contains_key(id));
        self.left_handed.retain(|id, _| motion.contains_key(id));
        self.shown.clear();
    }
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
            weight: client.fade(state.entity, l.id, to),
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
    let now = client()
        .follow(state.id, living.body_rot, Some(true))
        .now(state.partial);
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
    let forced = {
        let client = client();
        let forced = client.forced.get(&state.entity).map(|(f, _)| f.clone());
        forced.zip(client.now())
    };
    if let Some((forced, now)) = forced {
        let beats = (now - forced.start as f32) / 20.0 * f32::from(forced.bpm) / 60.0;
        let name = (forced.name != "*").then_some(forced.name.as_str());
        if let Some(pose) = dance_pose(name, &state, beats) {
            laid.push(Laid {
                priority: FORCED_PRIORITY,
                bones: &Bone::ALL,
                pose,
                weight: client().fade(state.entity, dance::DANCE, 1.0),
                head_adds: false,
            });
        }
    }
    let (bones, _) = pose::mix([BonePose::default(); 8], laid);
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
/// wearing armour or holding something, which it draws where it posed them,
/// the body under a cape, and the arms and body while a hand swings.
fn covered(
    host: &dyn ClientHost,
    living: Option<LivingRef>,
    holding: [bool; 2],
    cape: bool,
    busy: bool,
) -> [bool; 6] {
    let worn = |slot| living.and_then(|l| l.equipment(host, slot)).is_some();
    let chest = worn(EquipmentSlot::Chest);
    let trousers = worn(EquipmentSlot::Legs);
    let legs = trousers || worn(EquipmentSlot::Feet);
    [
        worn(EquipmentSlot::Head),
        chest || trousers || cape || busy,
        chest || holding[0] || busy,
        chest || holding[1] || busy,
        legs,
        legs,
    ]
}

#[derive(Default)]
struct Animations;

#[mod_api::horizon_mod]
impl Hooks for Animations {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        for id in [play::PLAY, play::STOP, play::HIDDEN, dance::DANCE] {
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
        if second == Some("pnj") {
            let answer = people_dance(host, player, event);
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
        if server
            .forced
            .as_ref()
            .is_some_and(|(op, _)| op.uuid() == event.player)
        {
            server.forced = None;
        }
    }

    // ---- Client ----

    fn client_setup(&self, _: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        own_clips();
        locomotion::add();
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

    fn render_player_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut RenderPlayerPreEvent<'_>,
    ) -> Flow {
        let r = event.player;
        let id = r.id;
        let entity = host.entity(id);
        let living = entity.and_then(|e| host.living(e));
        let (lying, crouching) = entity.map_or((false, false), |e| stance(host, e));
        let gliding = living.and_then(|l| l.is_gliding(host)) == Some(true);
        let sleeping = living.and_then(|l| l.is_sleeping(host)) == Some(true);
        // The game's model of this window's own player is never on the
        // ground (`on_ground` false): the motion tells, from its height.
        let on_ground = (!event.who.local).then_some(r.on_ground);
        let (now, busy, left_handed) = {
            let mut client = client();
            let motion = client.follow(id, r.body_yaw, on_ground);
            let busy = motion.busy.is_some_and(|until| Instant::now() < until);
            let now = motion.now(r.partial);
            let left = client.left_handed.get(&id).copied().unwrap_or(false);
            // The game's own: dying, asleep, lying, gliding, and unseen.
            if r.death_time > 0 || sleeping || lying || gliding || client.hidden.contains(&id) {
                client.calm(id);
                return Flow::Continue;
            }
            (now, busy, left)
        };
        let hand = |h| living.and_then(|l| l.hand_item(host, h)).is_some();
        let (main, off) = (hand(Hand::Main), hand(Hand::Off));
        let state = State {
            entity: id,
            player: true,
            ticks: r.age,
            speed: now.speed,
            accel: now.accel,
            turn: now.turn,
            step: now.step,
            on_ground: on_ground.unwrap_or(now.air < 0.5),
            air: now.air,
            rise: now.rise,
            crouching,
            riding: entity.and_then(|e| e.vehicle(host)).is_some(),
            holding: if left_handed {
                [off, main]
            } else {
                [main, off]
            },
            look: [r.head_yaw.to_radians(), r.pitch.to_radians()],
        };
        let mut laid = layered(&state);
        if let Some((pose, weight)) = client().clip(id) {
            laid.push(Laid {
                priority: CLIP_PRIORITY,
                bones: &Bone::ALL,
                pose,
                weight,
                head_adds: true,
            });
        }
        let skin = entity.and_then(|e| host.player_skin(e));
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
        let covered = covered(host, living, state.holding, skin.cape.is_some(), busy);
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
            skin,
            sheet,
        };
        client().shown.insert(id, shown);
        Flow::Continue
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
        let Some(shown) = client.shown.remove(&id) else {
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
    format!(
        "{asked} à {bpm} BPM pour {count} entités autour (seuls les personnages des mods dansent)."
    )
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
            let Some(forced) = dance::read(bytes) else {
                return Ok(());
            };
            for id in &forced.entities {
                if forced.name.is_empty() {
                    client.forced.remove(id);
                } else {
                    client.forced.insert(*id, (forced.clone(), now));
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
    fn the_shipped_animations_read() {
        own_clips();
        for name in ["animations:marche", "animations:salut"]
            .iter()
            .chain(&DANCES)
        {
            assert!(has_clip(name), "{name}");
        }
    }
}
