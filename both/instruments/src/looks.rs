//! How an instrument looks on a player: the mod draws it itself, in the hand
//! or, played, at the mouth or on the chest (a layer on the players, and the
//! first-person hand), poses the arms, and moves its parts (valves, slide,
//! sticks) with the notes. Each instrument's pose is data, `src/poses/*.json`,
//! written with its 3D model by `scripts/modeles-instruments.py` (see
//! MODELES.md); `scripts/apercu-modeles.py` draws the same from the same files.
//!
//! The arms are posed once a tick (`get_arm_pose`, `arm_pose_transform`),
//! the instrument and its parts each frame (`Layer`, `hand`).
use crate::instrument::{Instrument, Sound, Wear};
use mod_api::serde_json::Value;
use mod_api::{
    ArmPose, ArmPoseTransformEvent, BlockEntityDrawContext, CameraType, ClientHost, CustomArmPose,
    EntityRenderLayer, EntityRenderState, Hand, HandRender, HumanoidPart, HumanoidRenderState,
    Identifier, ItemDisplayContext, ItemKey, ItemStack, ModelRef, PartPose, ParticleKey,
    ParticleOptions, PosedParts,
};
use std::cell::Cell;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};

/// What a pose's arms and parts follow, each 0 to 1 (`sway` -1 to 1, and
/// only while playing).
pub const SIGNALS: [&str; 10] = [
    "beat",
    "beat_right",
    "beat_left",
    "held",
    "slide",
    "valve1",
    "valve2",
    "valve3",
    "sway",
    "playing",
];
type Signals = [f32; 10];
const BEAT: usize = 0;
const SLIDE: usize = 4;
const PLAYING: usize = 9;
/// A note's beat fades over this many ticks.
const BEAT_TICKS: f32 = 4.0;
/// A note is held this long, then let go over 3 ticks.
const HELD_TICKS: f32 = 8.0;
/// The slide takes this long to reach a note's position, the arms to get
/// ready to play or back to rest.
const SLIDE_TICKS: f32 = 2.0;
const READY_TICKS: f32 = 3.0;
/// The sway's length, in ticks, played alone: in a band, two beats.
const SWAY_TICKS: f32 = 40.0;
/// HumanoidModel's TOOT_HORN pose turns the head's pitch at most this far.
const PITCH_LIMIT: f32 = 1.2;
/// The anchors, in the model's texels (+y down, -z the front): the mouth,
/// and the top of the chest's front.
const MOUTH: [f32; 3] = [0.0, -2.0, -4.0];
const CHEST: [f32; 3] = [0.0, 0.0, -2.0];
/// The arms' pivots, right then left, standing.
const SHOULDERS: [[f32; 3]; 2] = [[-5.0, 2.0, 0.0], [5.0, 2.0, 0.0]];
const WEARS: [&str; 3] = ["", "_dented", "_very_dented"];
/// A player's notes show at most one particle every this many ticks.
const NOTE_GAP: i64 = 3;
/// How far above the bell or the drum's head a note shows, in blocks.
const LIFT: f64 = 0.3;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// At the mouth: it turns with the head.
    Head,
    /// On the chest, hung from the shoulders.
    Body,
    /// Left in the hand (an instrument not modelled yet).
    Hand,
}

/// What a moving part follows, besides its signals.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Follows {
    Instrument,
    Head,
    /// The body, and drawn only while worn (a sling).
    Body,
    /// An arm, right (0) or left (1): the part is modelled where that hand
    /// is with the arm at `modelled_at` (its `rest` by default).
    Arm(usize),
}

/// A display transform: translation in texels, then turns in degrees about
/// x, then y, then z, then scale.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    translation: [f32; 3],
    rotation: [f32; 3],
    scale: [f32; 3],
}

impl Place {
    /// As the game takes a model's `display`: clamped, and for the left
    /// hand turned the other way.
    fn display(self, left: bool) -> Place {
        let mut p = Place {
            translation: self.translation.map(|v| v.clamp(-80.0, 80.0)),
            rotation: self.rotation,
            scale: self.scale.map(|v| v.clamp(-4.0, 4.0)),
        };
        if left {
            p.translation[0] = -p.translation[0];
            p.rotation[1] = -p.rotation[1];
            p.rotation[2] = -p.rotation[2];
        }
        p
    }

    /// `k` of the way to `other`.
    fn toward(self, other: Place, k: f32) -> Place {
        let mix = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k);
        Place {
            translation: mix(self.translation, other.translation),
            rotation: mix(self.rotation, other.rotation),
            scale: mix(self.scale, other.scale),
        }
    }
}

struct Part {
    name: String,
    follows: Follows,
    /// For a part that follows an arm, that arm's angles (degrees) where
    /// it is modelled.
    modelled_at: Option<[f32; 3]>,
    pivot: [f32; 3],
    /// A signal (none: always, the part's rest), and the translation
    /// (texels) and turns (degrees) at 1.
    moves: Vec<(Option<usize>, [f32; 3], [f32; 3])>,
}

/// An arm's pitch, yaw and roll at rest, and a signal's turn at 1 (degrees).
struct Arm {
    rest: [f32; 3],
    moves: Vec<(usize, [f32; 3])>,
}

pub struct Look {
    pub anchor: Anchor,
    place: Place,
    follow_head: bool,
    /// At its anchor whenever it is held, not only while it is played.
    worn_when_held: bool,
    harmonics: Vec<u8>,
    valves: Vec<Vec<u8>>,
    /// The right arm, then the left.
    arms: [Arm; 2],
    parts: Vec<Part>,
    /// The instrument's own moves while worn (a breath, a sway), about its pivot.
    moves: Part,
    /// In the hand in the third person; in the first person, at rest and played.
    third_person: Place,
    first_person: Place,
    first_person_playing: Place,
    /// Where the notes' particles come out (the bell, a drum's head), in the
    /// model's texels; the notes take them in turn.
    notes_from: Vec<[f32; 3]>,
}

static LOOKS: LazyLock<Vec<Look>> = LazyLock::new(|| {
    Instrument::ALL
        .iter()
        .zip(crate::poses::FILES)
        .map(|(i, text)| {
            parse(text).unwrap_or_else(|e| {
                log::error!("instruments: src/poses/{}.json: {e}", i.id());
                parse(r#"{"anchor": "hand"}"#).unwrap()
            })
        })
        .collect()
});

/// The arm pose the mod registers, for a player playing.
static POSE: OnceLock<CustomArmPose> = OnceLock::new();

pub fn look(instrument: Instrument) -> &'static Look {
    &LOOKS[usize::from(instrument.index())]
}

fn parse(text: &str) -> Result<Look, String> {
    let v: Value = mod_api::serde_json::from_str(text).map_err(|e| e.to_string())?;
    let anchor = match v["anchor"].as_str() {
        Some("head") => Anchor::Head,
        Some("body") => Anchor::Body,
        Some("hand") => Anchor::Hand,
        other => return Err(format!("anchor {other:?}")),
    };
    let fingering = &v["fingering"];
    let harmonics = fingering["harmonics"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|n| n.as_u64())
                .map(|n| n as u8)
                .collect()
        })
        .unwrap_or_default();
    let valves = fingering["valves"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    c.as_array()
                        .map(|c| {
                            c.iter()
                                .filter_map(|n| n.as_u64())
                                .map(|n| n as u8)
                                .collect()
                        })
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default();
    let arm = |side: &str| -> Result<Arm, String> {
        let spec = &v["arms"][side];
        let mut moves = Vec::new();
        for (key, value) in spec.as_object().into_iter().flatten() {
            if key != "rest" {
                moves.push((signal(key)?, vec3(value, 0.0)?));
            }
        }
        Ok(Arm {
            rest: vec3(&spec["rest"], 0.0)?,
            moves,
        })
    };
    let mut parts = Vec::new();
    for (name, spec) in v["parts"].as_object().into_iter().flatten() {
        parts.push(read_part(name, spec)?);
    }
    let display = &v["display"];
    Ok(Look {
        anchor,
        place: read_place(&v["place"])?,
        follow_head: v["follow_head"].as_bool().unwrap_or(false),
        worn_when_held: v["worn_when_held"].as_bool().unwrap_or(false),
        harmonics,
        valves,
        arms: [arm("right")?, arm("left")?],
        parts,
        moves: read_part("moves", &v["moves"])?,
        third_person: read_place(&display["third_person"])?,
        first_person: read_place(&display["first_person"])?,
        first_person_playing: read_place(&display["first_person_playing"])?,
        notes_from: v["notes_from"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| vec3(p, 8.0))
            .collect::<Result<_, _>>()?,
    })
}

/// A moving part: what it follows, its pivot, and its moves by signal.
fn read_part(name: &str, spec: &Value) -> Result<Part, String> {
    let follows = match spec["follows"].as_str() {
        None | Some("instrument") => Follows::Instrument,
        Some("head") => Follows::Head,
        Some("body") => Follows::Body,
        Some("right_arm") => Follows::Arm(0),
        Some("left_arm") => Follows::Arm(1),
        Some(other) => return Err(format!("{name} follows {other:?}")),
    };
    let mut moves = Vec::new();
    for (key, value) in spec.as_object().into_iter().flatten() {
        if !["pivot", "follows", "modelled_at"].contains(&key.as_str()) {
            let signal = if key == "rest" {
                None
            } else {
                Some(signal(key)?)
            };
            moves.push((
                signal,
                vec3(&value["translation"], 0.0)?,
                vec3(&value["rotation"], 0.0)?,
            ));
        }
    }
    let modelled_at = match &spec["modelled_at"] {
        Value::Null => None,
        v => Some(vec3(v, 0.0)?),
    };
    Ok(Part {
        name: name.to_owned(),
        follows,
        modelled_at,
        pivot: vec3(&spec["pivot"], 8.0)?,
        moves,
    })
}

fn read_place(v: &Value) -> Result<Place, String> {
    let scale = vec3(&v["scale"], 1.0)?;
    if scale.contains(&0.0) {
        return Err("a scale of 0".into());
    }
    Ok(Place {
        translation: vec3(&v["translation"], 0.0)?,
        rotation: vec3(&v["rotation"], 0.0)?,
        scale,
    })
}

fn signal(key: &str) -> Result<usize, String> {
    SIGNALS
        .iter()
        .position(|s| *s == key)
        .ok_or_else(|| format!("unknown signal {key:?}"))
}

/// Three numbers, or `default` thrice when absent.
fn vec3(v: &Value, default: f32) -> Result<[f32; 3], String> {
    if v.is_null() {
        return Ok([default; 3]);
    }
    let a = v
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or("not three numbers")?;
    let mut out = [0.0; 3];
    for (o, n) in out.iter_mut().zip(a) {
        *o = n.as_f64().ok_or("not a number")? as f32;
    }
    Ok(out)
}

impl Look {
    /// How far below its nearest open note (0 to 6 semitones) `note` is
    /// played, and which valves lower it that far.
    fn fingering(&self, note: u8) -> (u8, &[u8]) {
        let lowered = self
            .harmonics
            .iter()
            .filter(|h| **h >= note)
            .min()
            .map_or(0, |h| (h - note).min(6));
        let valves = self
            .valves
            .get(usize::from(lowered))
            .map_or(&[][..], |v| &v[..]);
        (lowered, valves)
    }

    /// Each arm's pitch, yaw and roll (radians), right then left: rest, each
    /// signal times its own, and the head's pitch and yaw with `follow_head`.
    fn arm_angles(&self, signals: &Signals, head: [f32; 2]) -> [[f32; 3]; 2] {
        self.arms.each_ref().map(|arm| {
            let mut a = arm.rest;
            for (s, by) in &arm.moves {
                for (a, by) in a.iter_mut().zip(by) {
                    *a += signals[*s] * by;
                }
            }
            let mut a = a.map(f32::to_radians);
            if self.follow_head {
                a[0] += head[0].clamp(-PITCH_LIMIT, PITCH_LIMIT);
                a[1] += head[1];
            }
            a
        })
    }

    /// Point `from` of the instrument (texels), worn, in the layer's frame
    /// (blocks from the feet, +x the left, +y up, +z ahead), for a head
    /// turned `head` (pitch, yaw) from the body.
    fn emitter(&self, from: [f32; 3], head: [f32; 2]) -> [f32; 3] {
        let p = self.place;
        let mut v = std::array::from_fn(|i| (from[i] / 16.0 - 0.5) * p.scale[i]);
        v = turned(v, 2, p.rotation[2].to_radians());
        v = turned(v, 1, p.rotation[1].to_radians());
        v = turned(v, 0, p.rotation[0].to_radians());
        let offset = self.offset();
        let mut v: [f32; 3] = std::array::from_fn(|i| {
            let t = v[i] + p.translation[i] / 16.0;
            // Turned half round about x, then from the anchor.
            (if i == 0 { t } else { -t }) + offset[i] / 16.0
        });
        if self.anchor == Anchor::Head {
            v = turned(v, 0, head[0].clamp(-PITCH_LIMIT, PITCH_LIMIT));
            v = turned(v, 1, head[1]);
        }
        // From the model's frame to the layer's.
        [v[0], 1.501 - v[1], -v[2]]
    }

    fn modelled_at(&self, part: &Part, arm: usize) -> [f32; 3] {
        part.modelled_at.unwrap_or(self.arms[arm].rest)
    }

    fn offset(&self) -> [f32; 3] {
        if self.anchor == Anchor::Head {
            MOUTH
        } else {
            CHEST
        }
    }

    /// From its anchor's part to the instrument's centre, where the item is
    /// drawn: the anchor, back to +y up and +z ahead, then `place`.
    fn to_instrument(&self, draw: &mut dyn BlockEntityDrawContext) {
        draw.translate(self.offset().map(|v| v / 16.0));
        turn(draw, 0, 180.0);
        apply_place(draw, &self.place);
    }

    /// The other way.
    fn back_from_instrument(&self, draw: &mut dyn BlockEntityDrawContext) {
        let p = self.place;
        draw.scale(p.scale.map(|v| 1.0 / v));
        for axis in [2, 1, 0] {
            turn(draw, axis, -p.rotation[axis]);
        }
        draw.translate(p.translation.map(|v| -v / 16.0));
        turn(draw, 0, -180.0);
        draw.translate(self.offset().map(|v| -v / 16.0));
    }
}

// ---- Drawing ----

fn turn(draw: &mut dyn BlockEntityDrawContext, axis: usize, degrees: f32) {
    if degrees != 0.0 {
        let mut a = [0.0; 3];
        a[axis] = 1.0;
        draw.rotate_about(a, degrees, [0.0; 3]);
    }
}

/// A display transform.
fn apply_place(draw: &mut dyn BlockEntityDrawContext, p: &Place) {
    draw.translate(p.translation.map(|v| v / 16.0));
    for (axis, degrees) in p.rotation.into_iter().enumerate() {
        turn(draw, axis, degrees);
    }
    draw.scale(p.scale);
}

/// `ModelPart.translateAndRotate`: to the pivot, turned z, y, then x.
fn part_pose(draw: &mut dyn BlockEntityDrawContext, pose: &PartPose, x_rot: f32) {
    draw.translate([pose.x / 16.0, pose.y / 16.0, pose.z / 16.0]);
    turn(draw, 2, pose.z_rot.to_degrees());
    turn(draw, 1, pose.y_rot.to_degrees());
    turn(draw, 0, x_rot.to_degrees());
    draw.scale([pose.x_scale, pose.y_scale, pose.z_scale]);
}

/// A pose `k` of the way from `a` to `b`.
fn between(a: &PartPose, b: &PartPose, k: f32) -> PartPose {
    let mix = |a: f32, b: f32| a + (b - a) * k;
    let mut pose = *b;
    pose.x = mix(a.x, b.x);
    pose.y = mix(a.y, b.y);
    pose.z = mix(a.z, b.z);
    pose.x_rot = mix(a.x_rot, b.x_rot);
    pose.y_rot = mix(a.y_rot, b.y_rot);
    pose.z_rot = mix(a.z_rot, b.z_rot);
    pose
}

/// An arm standing at `angles` (radians), as `part_pose` would pose it.
fn pose_arm(draw: &mut dyn BlockEntityDrawContext, arm: usize, angles: [f32; 3]) {
    draw.translate(SHOULDERS[arm].map(|v| v / 16.0));
    for axis in [2, 1, 0] {
        turn(draw, axis, angles[axis].to_degrees());
    }
}

/// Undoes the arm at its `rest` (degrees): what a part that follows it is
/// modelled with.
fn unpose_arm(draw: &mut dyn BlockEntityDrawContext, arm: usize, rest: [f32; 3]) {
    for axis in [0, 1, 2] {
        turn(draw, axis, -rest[axis]);
    }
    draw.translate(SHOULDERS[arm].map(|v| -v / 16.0));
}

/// A part's moves: translation in texels, then turns about its pivot.
fn motion(draw: &mut dyn BlockEntityDrawContext, part: &Part, signals: &Signals) {
    let (mut moved, mut turned) = ([0.0; 3], [0.0; 3]);
    for (s, translation, rotation) in &part.moves {
        let k = s.map_or(1.0, |s| signals[s]);
        for i in 0..3 {
            moved[i] += k * translation[i];
            turned[i] += k * rotation[i];
        }
    }
    draw.translate(moved.map(|v| v / 16.0));
    let pivot = part.pivot.map(|v| v / 16.0);
    for (axis, degrees) in turned.into_iter().enumerate() {
        if degrees != 0.0 {
            let mut a = [0.0; 3];
            a[axis] = 1.0;
            draw.rotate_about(a, degrees, pivot);
        }
    }
}

/// `v` turned `angle` radians about an axis.
fn turned(v: [f32; 3], axis: usize, angle: f32) -> [f32; 3] {
    let (s, c) = f64::from(angle).sin_cos();
    let (s, c) = (s as f32, c as f32);
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut out = v;
    out[a] = v[a] * c - v[b] * s;
    out[b] = v[a] * s + v[b] * c;
    out
}

fn sin(x: f32) -> f32 {
    f64::from(x).sin() as f32
}

// ---- Who plays ----

/// An instrument a player holds, drawn by the mod.
#[derive(Clone)]
struct Held {
    instrument: Instrument,
    stack: ItemStack,
    hand: Hand,
    /// In the left arm (a left-handed player's main hand, or an off hand).
    left: bool,
    /// At its anchor (played, or `worn_when_held`), not in the hand.
    worn: bool,
}

/// A player seen with an instrument, or playing one.
struct Player {
    entity: u32,
    notes: u32,
    /// The tick of their last note.
    last: f32,
    /// The same, whole: the notes of a chord start on one tick.
    struck: i64,
    lowered: u8,
    valves: [bool; 3],
    /// Where the slide was when the last note started.
    slide_from: f32,
    /// Whether they play, eased from `from` toward `to` since `at`.
    playing: (f32, f32, f32),
    /// The head's pitch and yaw from the body, radians, as last drawn.
    head: [f32; 2],
    /// What they hold, as of `held_at` (a tick).
    held: Vec<Held>,
    held_at: i64,
    /// Drawn as a player (mobs keep their items in their hands).
    is_player: bool,
    /// The body's yaw, degrees, as last drawn.
    body_yaw: Option<f32>,
    /// The tick of the last note particle.
    shown: i64,
    /// The band they play in: its first tick, and its beat in ticks.
    band: Option<(i64, f32)>,
}

impl Player {
    fn new(entity: u32) -> Player {
        Player {
            entity,
            notes: 0,
            last: -100.0,
            struck: i64::MIN,
            lowered: 0,
            valves: [false; 3],
            slide_from: 0.0,
            playing: (0.0, 0.0, 0.0),
            head: [0.0; 2],
            held: Vec::new(),
            held_at: i64::MIN,
            is_player: false,
            body_yaw: None,
            shown: i64::MIN,
            band: None,
        }
    }

    fn set_playing(&mut self, playing: bool, now: f32) {
        let to = if playing { 1.0 } else { 0.0 };
        if to != self.playing.1 {
            self.playing = (self.signals(now)[PLAYING], to, now);
        }
    }

    fn signals(&self, now: f32) -> Signals {
        let dt = (now - self.last).max(0.0);
        let beat = (1.0 - dt / BEAT_TICKS).clamp(0.0, 1.0);
        let held = if dt < HELD_TICKS {
            1.0
        } else {
            (1.0 - (dt - HELD_TICKS) / 3.0).clamp(0.0, 1.0)
        };
        let target = f32::from(self.lowered) / 6.0;
        let slide = self.slide_from + (target - self.slide_from) * (dt / SLIDE_TICKS).min(1.0);
        let (from, to, at) = self.playing;
        let playing = from + (to - from) * ((now - at).max(0.0) / READY_TICKS).min(1.0);
        let right = self.notes % 2 == 1;
        let valve = |n: usize| if self.valves[n] { held } else { 0.0 };
        // Side to side over two beats of the band's tune, or slowly alone.
        let swing = match self.band {
            Some((start, beat)) => (now - start as f32) / beat * 0.5,
            None => now / SWAY_TICKS,
        };
        [
            beat,
            if right { beat } else { 0.0 },
            if right { 0.0 } else { beat },
            held,
            slide,
            valve(0),
            valve(1),
            valve(2),
            (f64::from(swing) * 2.0 * PI).sin() as f32 * playing,
            playing,
        ]
    }
}

/// A note particle to show: the player, which point of the instrument, and
/// the particle's colour (0 to 1 round the hues, as a note block's).
struct Note {
    entity: u32,
    instrument: Instrument,
    from: usize,
    colour: f64,
    seed: u32,
}

#[derive(Default)]
struct State {
    players: Vec<Player>,
    notes: Vec<Note>,
    now: i64,
    me: Option<u32>,
    /// The moving parts' models: instrument, part, wear.
    models: Vec<((Instrument, usize, usize), ModelRef)>,
    /// The instruments' items, for other mods' people (`draw_person`).
    items: Vec<(Instrument, ItemKey)>,
}

impl State {
    fn player(&mut self, entity: u32) -> &mut Player {
        let i = match self.players.iter().position(|p| p.entity == entity) {
            Some(i) => i,
            None => {
                self.players.push(Player::new(entity));
                self.players.len() - 1
            }
        };
        &mut self.players[i]
    }

    fn models(&self, instrument: Instrument, wear: usize) -> Vec<(usize, ModelRef)> {
        self.models
            .iter()
            .filter(|((i, _, w), _)| *i == instrument && *w == wear)
            .map(|((_, n, _), m)| (*n, *m))
            .collect()
    }
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

thread_local! {
    /// The player `get_arm_pose` last posed, whose arms `arm_pose_transform` turns next.
    static POSED: Cell<u32> = const { Cell::new(u32::MAX) };
}

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Every client tick: the time, the window's own player and whether they
/// play, and who plays in a band: the entity, the tune's first tick and its
/// beat in ticks.
pub fn tick(now: i64, me: Option<u32>, playing: bool, bands: &[(u32, i64, u32)]) {
    let mut s = state();
    s.now = now;
    s.me = me;
    if let Some(me) = me {
        s.player(me).set_playing(playing, now as f32);
    }
    for p in &mut s.players {
        p.band = bands
            .iter()
            .find(|(entity, _, _)| *entity == p.entity)
            .map(|(_, start, beat)| (*start, (*beat).max(1) as f32));
    }
    s.players
        .retain(|p| now as f32 - p.last < 400.0 || now - p.held_at < 40);
    for p in &mut s.players {
        // Asked each tick while it is held and in view.
        if now - p.held_at > 1 {
            p.held.clear();
        }
    }
}

/// How `entity`, in a band that started on tick `start` with a beat every
/// `beat` ticks, plays `partial` ticks after this tick: its last note's beat
/// and hand, and the beats since the band started.
pub fn band_play(entity: u32, start: i64, beat: u32, partial: f32) -> crate::BandPlay {
    let s = state();
    let (since, notes) = s
        .players
        .iter()
        .find(|p| p.entity == entity)
        .map_or((f32::MAX, 0), |p| {
            (s.now as f32 - p.last + partial, p.notes)
        });
    crate::BandPlay {
        beat: (1.0 - since.max(0.0) / BEAT_TICKS).clamp(0.0, 1.0),
        // As `signals`: the right hand's after an odd number of notes.
        right_hand: notes % 2 == 1,
        beats: ((s.now - start) as f32 + partial) / beat.max(1) as f32,
    }
}

/// A note (or a drum's hit) started by `entity`.
pub fn note(entity: u32, instrument: Instrument, sound: Sound, now: i64) {
    let look = look(instrument);
    let mut s = state();
    let p = s.player(entity);
    // A chord's notes are one stroke: one beat, one hand, one particle.
    if p.struck == now {
        return;
    }
    p.struck = now;
    let t = now as f32;
    p.slide_from = p.signals(t)[SLIDE];
    p.notes = p.notes.wrapping_add(1);
    p.last = t;
    if let Sound::Note(key) = sound {
        let (lowered, valves) = look.fingering(key);
        p.lowered = lowered;
        p.valves = [1, 2, 3].map(|v| valves.contains(&v));
    }
    if now.saturating_sub(p.shown) < NOTE_GAP || look.notes_from.is_empty() {
        return;
    }
    p.shown = now;
    // A note block's colours: its 25 notes from F sharp 3 once round.
    let colour = match sound {
        Sound::Note(key) => f64::from((i32::from(key) - 54).rem_euclid(24)) / 24.0,
        Sound::Hit(hit) => f64::from(hit.index() * 5 % 24) / 24.0,
        Sound::Extra(n) => f64::from((u32::from(n) * 7 + 3) % 24) / 24.0,
    };
    let note = Note {
        entity,
        instrument,
        // Right hand first, as `beat_right`.
        from: (p.notes as usize + 1) % 2 % look.notes_from.len(),
        colour,
        seed: p.notes.wrapping_mul(2_654_435_761) ^ entity,
    };
    s.notes.push(note);
}

/// The note particle, asked for at registration.
static NOTE: OnceLock<ParticleKey> = OnceLock::new();

/// After each client tick: shows the notes' particles. They come out of
/// the instrument where it is worn; in the first person, ahead of the eyes.
/// The game moves a note particle up by itself.
pub fn show_notes(host: &mut dyn ClientHost) {
    let Some(key) = NOTE.get() else {
        if DEBUG.load(Ordering::Relaxed) {
            log::info!("instruments: no note particle registered");
        }
        return;
    };
    let (notes, places) = {
        let mut s = state();
        let notes = std::mem::take(&mut s.notes);
        let places: Vec<_> = notes
            .iter()
            .map(|n| {
                let p = s.players.iter().find(|p| p.entity == n.entity);
                p.map(|p| (p.head, p.body_yaw))
            })
            .collect();
        (notes, places)
    };
    let me = host.local_player().map(|p| p.entity().id());
    let first_person = host.camera_type() == CameraType::FirstPerson;
    for (note, place) in notes.iter().zip(places) {
        let Some((head, body_yaw)) = place else {
            continue;
        };
        let jitter = |n: u32| f64::from((note.seed >> n) & 15) / 15.0 - 0.5;
        let at = if me == Some(note.entity) && first_person {
            let Some(entity) = host.entity(note.entity) else {
                continue;
            };
            let (Some(eye), Some([yaw, pitch])) =
                (entity.eye_position(host), entity.rotation(host))
            else {
                continue;
            };
            let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
            // Two blocks ahead, on the right of the crosshair, rising past
            // it: the instrument, drawn over the world, would hide it lower
            // down.
            let ahead = [
                -yaw.sin() * pitch.cos(),
                -pitch.sin(),
                yaw.cos() * pitch.cos(),
            ];
            let right = [-yaw.cos(), 0.0, -yaw.sin()];
            [0, 1, 2]
                .map(|i| eye[i] + ahead[i] * 2.0 + right[i] * 0.6 - if i == 1 { 0.1 } else { 0.0 })
        } else {
            let Some(entity) = host.entity(note.entity) else {
                continue;
            };
            let (Some(feet), Some([yaw, _])) = (entity.position(host), entity.rotation(host))
            else {
                continue;
            };
            let look = look(note.instrument);
            let Some(from) = look.notes_from.get(note.from) else {
                continue;
            };
            let [x, y, z] = look.emitter(*from, head).map(f64::from);
            let yaw = f64::from(body_yaw.unwrap_or(yaw)).to_radians();
            let (left, ahead) = ([yaw.cos(), yaw.sin()], [-yaw.sin(), yaw.cos()]);
            // Just above the bell or the drum, as above a note block.
            [
                feet[0] + x * left[0] + z * ahead[0],
                feet[1] + y + LIFT,
                feet[2] + x * left[1] + z * ahead[1],
            ]
        };
        let at = [
            at[0] + 0.15 * jitter(0),
            at[1] + 0.1 * jitter(4),
            at[2] + 0.15 * jitter(8),
        ];
        let shown = host.add_particle(&ParticleOptions::simple(*key), at, [note.colour, 0.0, 0.0]);
        if DEBUG.load(Ordering::Relaxed) {
            log::info!(
                "instruments: note of {} ({}) at {at:.2?}, colour {:.2}: {}",
                note.entity,
                note.instrument.id(),
                note.colour,
                if shown { "shown" } else { "refused" }
            );
        }
    }
}

/// Logs each note particle (`/instruments-notes`), to see them come out.
static DEBUG: AtomicBool = AtomicBool::new(false);

/// Turns the notes' log on or off; true when it is now on.
pub fn toggle_debug() -> bool {
    !DEBUG.fetch_xor(true, Ordering::Relaxed)
}

pub fn register(r: &mut dyn mod_api::Registrar) {
    let _ = POSE.set(r.register_arm_pose("instruments:play", true, true));
    let _ = NOTE.set(r.particle_key("minecraft:note"));
}

fn modelled(stack: Option<&ItemStack>) -> Option<Instrument> {
    let (instrument, _) = crate::server::identify(stack?)?;
    (look(instrument).anchor != Anchor::Hand).then_some(instrument)
}

/// `get_arm_pose`: notes what a player holds, for the layer. Played (or
/// worn whenever held), an instrument goes to its anchor and the main arm
/// takes the mod's pose; one not modelled yet goes to the mouth as a goat
/// horn does (not a drum).
pub fn arm_pose(
    entity: u32,
    hand: Hand,
    stack: &ItemStack,
    humanoid: &HumanoidRenderState<'_>,
    playing: bool,
) -> Option<ArmPose> {
    let instrument = crate::server::identify(stack).map(|(i, _)| i);
    if let Some(i) = instrument.filter(|i| look(*i).anchor == Anchor::Hand) {
        return (playing && !i.is_struck()).then_some(ArmPose::TootHorn);
    }
    let mut held = Vec::new();
    for (h, stack) in [
        (Hand::Main, humanoid.main_hand),
        (Hand::Off, humanoid.off_hand),
    ] {
        if let (Some(instrument), Some(stack)) = (modelled(stack), stack) {
            held.push(Held {
                instrument,
                stack: stack.clone(),
                hand: h,
                left: humanoid.main_arm_left == (h == Hand::Main),
                worn: h == Hand::Main && (playing || look(instrument).worn_when_held),
            });
        }
    }
    let worn = held.iter().any(|h| h.worn);
    let mut s = state();
    if held.is_empty() && !s.players.iter().any(|p| p.entity == entity) {
        return None;
    }
    let (now, me) = (s.now, s.me);
    let p = s.player(entity);
    p.held = held;
    p.held_at = now;
    p.set_playing(playing, now as f32);
    if hand != Hand::Main || !worn || !(p.is_player || me == Some(entity)) {
        return None;
    }
    POSED.set(entity);
    Some(ArmPose::Custom(*POSE.get()?))
}

/// `arm_pose_transform`: the arms of the player just posed.
pub fn arm_angles(event: &mut ArmPoseTransformEvent<'_>) {
    if POSE.get() != Some(&event.pose) {
        return;
    }
    let s = state();
    let entity = POSED.get();
    let Some(p) = s.players.iter().find(|p| p.entity == entity) else {
        return;
    };
    let Some(held) = p.held.iter().find(|h| h.worn) else {
        return;
    };
    let [right, left] = look(held.instrument).arm_angles(&p.signals(s.now as f32), p.head);
    event.angles.right = right;
    event.angles.left = left;
}

/// The arms' angles (radians, right then left) of a player wearing an
/// instrument, as `arm_angles` gives them to the game this tick: for the
/// animations mod, which draws the arm that holds nothing again.
#[cfg(feature = "animations")]
fn worn_arms(entity: u32) -> Option<[[f32; 3]; 2]> {
    let s = state();
    let p = s.players.iter().find(|p| p.entity == entity)?;
    let held = p.held.iter().find(|h| h.worn)?;
    Some(look(held.instrument).arm_angles(&p.signals(s.now as f32), p.head))
}

/// With the animations mod: it draws again the parts of a player that hold
/// nothing, from its walk, and the free arm would swing off the instrument.
/// This layer, over the walk, keeps both arms where the pose puts them, the
/// body and the head as the game poses them (the instrument hangs on those).
#[cfg(feature = "animations")]
pub fn animate() {
    use animations::Bone;
    animations::add_layer(animations::Layer {
        id: "instruments:worn",
        priority: 90,
        bones: &[Bone::Head, Bone::Body, Bone::RightArm, Bone::LeftArm],
        pose: worn_pose,
    });
}

#[cfg(feature = "animations")]
fn worn_pose(s: &animations::State, out: &mut animations::Bones) -> f32 {
    use animations::{Bone, BonePose};
    let Some(arms) = worn_arms(s.entity).filter(|_| s.player) else {
        return 0.0;
    };
    // Sneaking, as HumanoidModel lowers and leans them.
    let crouch = if s.crouching { 1.0 } else { 0.0 };
    for (bone, [x, y, z]) in [(Bone::RightArm, arms[0]), (Bone::LeftArm, arms[1])] {
        let mut arm = BonePose::turned(x + 0.4 * crouch, y, z);
        arm.offset[1] = 3.2 * crouch;
        out.set(bone, arm);
    }
    let mut body = BonePose::turned(0.5 * crouch, 0.0, 0.0);
    body.offset[1] = 3.2 * crouch;
    out.set(Bone::Body, body);
    let mut head = BonePose::turned(s.look[1], s.look[0], 0.0);
    head.offset[1] = 4.2 * crouch;
    out.set(Bone::Head, head);
    1.0
}

/// `render_worn_equipment`: keeps where a player looks, for their arms, and
/// says which hands' items the mod draws (main, off), to hide them.
pub fn seen(entity: u32, body_yaw: f32, head_yaw: f32, pitch: f32, is_player: bool) -> [bool; 2] {
    let mut s = state();
    let Some(p) = s.players.iter_mut().find(|p| p.entity == entity) else {
        return [false; 2];
    };
    p.is_player = is_player;
    if !is_player {
        return [false; 2];
    }
    p.head = [pitch.to_radians(), head_yaw.to_radians()];
    p.body_yaw = Some(body_yaw);
    [Hand::Main, Hand::Off].map(|h| p.held.iter().any(|held| held.hand == h))
}

fn wear(stack: &ItemStack) -> usize {
    crate::server::identify(stack).map_or(0, |(_, rarity)| {
        match Wear::of(stack.damage(), rarity.durability()) {
            Wear::Fine => 0,
            Wear::Dented => 1,
            Wear::VeryDented | Wear::Broken => 2,
        }
    })
}

fn enchanted(stack: &ItemStack) -> bool {
    crate::server::enchantment_level(stack, "instruments:lustre") > 0
        || crate::server::enchantment_level(stack, "instruments:justesse") > 0
        || crate::server::enchantment_level(stack, crate::client::OCTAVE) > 0
}

/// `render_hand`: in the first person, draws the instrument in place of
/// the game's (true: the game's is cancelled). Played, it goes from the
/// rest display to the played one; the parts that follow an arm move as
/// that arm would.
pub fn hand(render: &HandRender<'_>, draw: &mut dyn BlockEntityDrawContext) -> bool {
    let Some(instrument) = modelled(render.stack) else {
        return false;
    };
    let Some(stack) = render.stack else {
        return false;
    };
    let look = look(instrument);
    let main = render.hand == Hand::Main;
    let wear = wear(stack);
    let (signals, models) = {
        let s = state();
        let me =
            s.me.and_then(|me| s.players.iter().find(|p| p.entity == me));
        let signals = match me {
            Some(p) if main => p.signals(s.now as f32 + render.partial),
            _ => [0.0; 10],
        };
        (signals, s.models(instrument, wear))
    };
    // The main hand on the right: a left-handed player's too.
    let left = !main;
    let side = if left { -1.0 } else { 1.0 };
    draw.push();
    // A note pushes a wind instrument to the mouth.
    if !instrument.is_struck() {
        let beat = signals[BEAT];
        draw.translate([0.0, -0.01 * beat, 0.02 * beat]);
    }
    // FirstPersonHandsAndItems: the arm's place, then its swing.
    let attack = render.swing;
    let root = attack.sqrt();
    let pi = std::f32::consts::PI;
    draw.translate([side * 0.56, -0.52 - render.equip * 0.6, -0.72]);
    draw.translate([
        side * -0.4 * sin(root * pi),
        0.2 * sin(root * 2.0 * pi),
        -0.2 * sin(attack * pi),
    ]);
    turn(draw, 1, side * (45.0 - sin(attack * attack * pi) * 20.0));
    turn(draw, 2, side * sin(root * pi) * -20.0);
    turn(draw, 0, sin(root * pi) * -80.0);
    turn(draw, 1, side * -45.0);
    let display = look
        .first_person
        .toward(look.first_person_playing, signals[PLAYING]);
    apply_place(draw, &display.display(left));
    draw.item(stack, ItemDisplayContext::None, None, 0);
    draw.translate([-0.5; 3]);
    crate::percussion::draw_mounted(draw, instrument, stack);
    draw.set_glint(enchanted(stack));
    let arms = look.arm_angles(&signals, [0.0; 2]);
    for (n, model) in models {
        let Some(part) = look.parts.get(n) else {
            continue;
        };
        if part.follows == Follows::Body {
            continue;
        }
        draw.push();
        if let (Follows::Arm(a), true) = (part.follows, main) {
            draw.translate([0.5; 3]);
            look.back_from_instrument(draw);
            pose_arm(draw, a, arms[a]);
            unpose_arm(draw, a, look.modelled_at(part, a));
            look.to_instrument(draw);
            draw.translate([-0.5; 3]);
        }
        motion(draw, part, &signals);
        let _ = draw.model(model, 0xFFFF_FFFF);
        draw.pop();
    }
    draw.set_glint(false);
    draw.pop();
    true
}

// ---- The moving parts' models ----

fn part_id(instrument: Instrument, part: &str, wear: usize) -> String {
    format!("instruments:item/{}_{part}{}", instrument.id(), WEARS[wear])
}

/// `standalone_models`: the moving parts, drawn apart from the instrument.
pub fn standalone_models(models: &mut Vec<String>) {
    for instrument in Instrument::ALL {
        let look = look(instrument);
        if look.anchor == Anchor::Hand {
            continue;
        }
        for part in &look.parts {
            for wear in 0..WEARS.len() {
                models.push(part_id(instrument, &part.name, wear));
            }
        }
    }
}

/// `model_baking_completed`: the parts' models, again after each reload.
pub fn baked(host: &dyn mod_api::ClientHost) {
    let mut models = Vec::new();
    let mut items = Vec::new();
    for instrument in Instrument::ALL {
        let item = Identifier::parse(&format!("instruments:{}", instrument.id()))
            .ok()
            .and_then(|id| host.item_key(&id));
        if let Some(item) = item {
            items.push((instrument, item));
        }
        for (n, part) in look(instrument).parts.iter().enumerate() {
            for wear in 0..WEARS.len() {
                let id = part_id(instrument, &part.name, wear);
                let model = Identifier::parse(&id)
                    .ok()
                    .and_then(|id| host.render_assets().model(&id).ok());
                match model {
                    Some(model) => models.push(((instrument, n, wear), model)),
                    None => log::warn!("instruments: no model {id}"),
                }
            }
        }
    }
    let mut s = state();
    s.models = models;
    s.items = items;
}

// ---- The layer ----

/// Draws a player's instruments: in the hand, or at the anchor while worn,
/// with their moving parts.
pub struct Layer;

impl EntityRenderLayer for Layer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        parts: Option<&PosedParts>,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(posed) = parts.and_then(Posed::of) else {
            return Ok(());
        };
        // Copied out, so that no lock is held while the game draws.
        let (held, signals, models) = {
            let s = state();
            let Some(p) = s.players.iter().find(|p| p.entity == entity.id) else {
                return Ok(());
            };
            if p.held.is_empty() {
                return Ok(());
            }
            let models: Vec<_> = p
                .held
                .iter()
                .map(|h| s.models(h.instrument, wear(&h.stack)))
                .collect();
            let signals = p.signals(s.now as f32 + draw.partial());
            (p.held.clone(), signals, models)
        };
        for (h, models) in held.iter().zip(models) {
            let signals = if h.hand == Hand::Main {
                signals
            } else {
                [0.0; 10]
            };
            draw.push();
            // From the layer's frame (feet, +y up, +z ahead) to the model's
            // (LivingEntityRenderer: +y down, -z ahead, 1.501 up).
            draw.translate([0.0, 1.501, 0.0]);
            turn(draw, 0, 180.0);
            draw_held(draw, h, &posed, &signals, &models, entity.id as i32);
            draw.pop();
        }
        Ok(())
    }
}

/// The parts of a person an instrument hangs on, as posed this frame.
struct Posed {
    head: PartPose,
    body: PartPose,
    /// Right, then left.
    arms: [PartPose; 2],
}

impl Posed {
    fn of(parts: &PosedParts) -> Option<Posed> {
        let pose = |part| parts.get(part).map(|p| p.pose);
        Some(Posed {
            head: pose(HumanoidPart::Head)?,
            body: pose(HumanoidPart::Body)?,
            arms: [pose(HumanoidPart::RightArm)?, pose(HumanoidPart::LeftArm)?],
        })
    }
}

/// An instrument and its moving parts, from the model's frame: in the hand,
/// or at its anchor while worn.
fn draw_held(
    draw: &mut dyn BlockEntityDrawContext,
    h: &Held,
    posed: &Posed,
    signals: &Signals,
    models: &[(usize, ModelRef)],
    seed: i32,
) {
    let look = look(h.instrument);
    draw.push();
    if to_instrument(draw, look, h, posed) {
        if h.worn {
            own_motion(draw, look, signals);
        }
        draw.item(&h.stack, ItemDisplayContext::None, None, seed);
        draw.translate([-0.5; 3]);
        crate::percussion::draw_mounted(draw, h.instrument, &h.stack);
    }
    draw.pop();
    draw.set_glint(enchanted(&h.stack));
    for (n, model) in models {
        let Some(part) = look.parts.get(*n) else {
            continue;
        };
        draw.push();
        let placed = match (part.follows, h.worn) {
            // With the head while played, else with the body.
            (Follows::Head, true) => {
                let pose = between(&posed.body, &posed.head, signals[PLAYING]);
                part_pose(draw, &pose, pose.x_rot.clamp(-PITCH_LIMIT, PITCH_LIMIT));
                look.to_instrument(draw);
                true
            }
            (Follows::Body, true) => {
                part_pose(draw, &posed.body, posed.body.x_rot);
                look.to_instrument(draw);
                true
            }
            (Follows::Body, false) => false,
            (Follows::Arm(a), true) => {
                let arm = &posed.arms[a];
                part_pose(draw, arm, arm.x_rot);
                unpose_arm(draw, a, look.modelled_at(part, a));
                look.to_instrument(draw);
                true
            }
            _ => {
                let placed = to_instrument(draw, look, h, posed);
                if placed && h.worn {
                    own_motion(draw, look, signals);
                }
                placed
            }
        };
        if placed {
            draw.translate([-0.5; 3]);
            motion(draw, part, signals);
            let _ = draw.model(*model, 0xFFFF_FFFF);
        }
        draw.pop();
    }
    draw.set_glint(false);
}

// ---- Other mods' people ----

/// A person of another mod with an instrument (the police band's
/// musicians), as it is this frame: for `person_arms` and `draw_person`.
#[derive(Clone, Copy, Debug)]
pub struct Person<'a> {
    /// The instrument's id, as `instrument_kinds` gives them: "trumpet".
    pub instrument: &'a str,
    /// Playing it (at the mouth, the sticks up), not only carrying it.
    pub playing: bool,
    /// 1 as a note starts, down to 0 after it.
    pub beat: f32,
    /// The note was the right hand's (a drum's sticks take turns).
    pub right_hand: bool,
    /// The head's pitch and yaw from the body, radians.
    pub head: [f32; 2],
}

impl Person<'_> {
    /// Its instrument, if modelled, and whether it is at its anchor.
    fn held(&self) -> Option<(Instrument, bool)> {
        let instrument = Instrument::ALL
            .into_iter()
            .find(|i| i.id() == self.instrument)?;
        let look = look(instrument);
        (look.anchor != Anchor::Hand).then_some((instrument, self.playing || look.worn_when_held))
    }

    fn signals(&self) -> Signals {
        let beat = self.beat.clamp(0.0, 1.0);
        let mut s = [0.0; 10];
        s[BEAT] = beat;
        s[if self.right_hand { 1 } else { 2 }] = beat;
        s[3] = if beat > 0.0 { 1.0 } else { 0.0 };
        s[PLAYING] = if self.playing { 1.0 } else { 0.0 };
        s
    }
}

/// The arms' angles (radians, right then left, as `ModelPart`'s) of a person
/// playing or wearing its instrument; None when it only carries it in the
/// hand, its arms then its own.
pub fn person_arms(person: &Person) -> Option<[[f32; 3]; 2]> {
    let (instrument, worn) = person.held()?;
    worn.then(|| look(instrument).arm_angles(&person.signals(), person.head))
}

/// Draws a person's instrument, from its model's frame (LivingEntityRenderer's:
/// +y down, facing -z, 1.501 above the feet), its head, body, right arm and
/// left arm posed as `parts`: in its right hand, or played at its anchor.
/// False when there is nothing to draw (an unknown instrument, the
/// resources not loaded yet).
pub fn draw_person(
    draw: &mut dyn BlockEntityDrawContext,
    person: &Person,
    parts: &[PartPose; 4],
    seed: i32,
) -> bool {
    let Some((instrument, worn)) = person.held() else {
        return false;
    };
    let (item, models) = {
        let s = state();
        let item = s.items.iter().find(|(i, _)| *i == instrument).map(|i| i.1);
        (item, s.models(instrument, 0))
    };
    let Some(item) = item else {
        return false;
    };
    let held = Held {
        instrument,
        stack: ItemStack::of(item),
        hand: Hand::Main,
        left: false,
        worn,
    };
    let posed = Posed {
        head: parts[0],
        body: parts[1],
        arms: [parts[2], parts[3]],
    };
    draw_held(draw, &held, &posed, &person.signals(), &models, seed);
    true
}

/// The instrument's own moves while worn, from its centre.
fn own_motion(draw: &mut dyn BlockEntityDrawContext, look: &Look, signals: &Signals) {
    draw.translate([-0.5; 3]);
    motion(draw, &look.moves, signals);
    draw.translate([0.5; 3]);
}

/// From the model's frame to the instrument's centre: at its anchor while
/// worn, otherwise in the hand as ItemInHandLayer holds an item.
fn to_instrument(
    draw: &mut dyn BlockEntityDrawContext,
    look: &Look,
    held: &Held,
    posed: &Posed,
) -> bool {
    if held.worn {
        match look.anchor {
            Anchor::Head => {
                let head = &posed.head;
                part_pose(draw, head, head.x_rot.clamp(-PITCH_LIMIT, PITCH_LIMIT));
            }
            Anchor::Body => part_pose(draw, &posed.body, posed.body.x_rot),
            Anchor::Hand => return false,
        }
        look.to_instrument(draw);
        return true;
    }
    let arm = &posed.arms[usize::from(held.left)];
    part_pose(draw, arm, arm.x_rot);
    turn(draw, 0, -90.0);
    turn(draw, 1, 180.0);
    let side = if held.left { -1.0 } else { 1.0 };
    draw.translate([side / 16.0, 2.0 / 16.0, -10.0 / 16.0]);
    apply_place(draw, &look.third_person.display(held.left));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pose_reads() {
        for (i, text) in Instrument::ALL.iter().zip(crate::poses::FILES) {
            let look = parse(text).unwrap_or_else(|e| panic!("{}: {e}", i.id()));
            // Played at an anchor, its arms must be posed.
            if look.anchor != Anchor::Hand {
                assert!(look.arms.iter().all(|a| a.rest != [0.0; 3]), "{}", i.id());
            }
        }
    }

    #[test]
    fn trumpet_fingering() {
        let look = look(Instrument::Trumpet);
        // Concert B flat 3 is open, A is the second valve, F sharp all three.
        assert_eq!(look.fingering(58), (0, &[][..]));
        assert_eq!(look.fingering(57), (1, &[2][..]));
        assert_eq!(look.fingering(54), (4, &[2, 3][..]));
        assert_eq!(look.fingering(84), (0, &[][..]));
    }

    #[test]
    fn notes_show_particles_but_not_too_many() {
        let entity = 77_001;
        let shown = || state().notes.iter().filter(|n| n.entity == entity).count();
        // The very first note shows one too.
        note(entity, Instrument::Trumpet, Sound::Note(54), 100);
        assert_eq!(shown(), 1);
        note(entity, Instrument::Trumpet, Sound::Note(66), 101);
        assert_eq!(shown(), 1);
        note(entity, Instrument::Trumpet, Sound::Note(66), 103);
        assert_eq!(shown(), 2);
        let colours: Vec<f64> = state()
            .notes
            .iter()
            .filter(|n| n.entity == entity)
            .map(|n| n.colour)
            .collect();
        assert_eq!(colours, [0.0, 0.5]);
        state().notes.retain(|n| n.entity != entity);
    }

    #[test]
    fn a_chord_is_one_stroke() {
        let entity = 77_002;
        let strokes = || state().player(entity).notes;
        for key in [77, 72, 69, 65] {
            note(entity, Instrument::Marimba, Sound::Note(key), 200);
        }
        assert_eq!(strokes(), 1);
        note(entity, Instrument::Marimba, Sound::Note(72), 204);
        assert_eq!(strokes(), 2);
        state().notes.retain(|n| n.entity != entity);
    }

    #[test]
    fn signals_after_a_note() {
        let look = look(Instrument::Trumpet);
        let mut p = Player::new(1);
        p.notes = 1;
        p.last = 100.0;
        p.lowered = 3;
        p.valves = [true, true, false];
        let s = p.signals(100.0);
        assert_eq!(&s[..8], &[1.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0]);
        let s = p.signals(102.0);
        assert_eq!((s[BEAT], s[SLIDE]), (0.5, 0.5));
        p.notes = 2;
        assert_eq!(p.signals(120.0)[..5], [0.0, 0.0, 0.0, 0.0, 0.5]);
        // Playing comes and goes over a few ticks.
        p.set_playing(true, 120.0);
        assert_eq!(p.signals(120.0)[PLAYING], 0.0);
        assert_eq!(p.signals(123.0)[PLAYING], 1.0);
        p.set_playing(false, 124.0);
        assert!((p.signals(125.5)[PLAYING] - 0.5).abs() < 1e-6);
        // The arms follow the head, its pitch no further than the horn's.
        let rest = look.arm_angles(&[0.0; 10], [0.0, 0.0]);
        let up = look.arm_angles(&[0.0; 10], [-2.0, 0.3]);
        assert!((up[0][0] - rest[0][0] + PITCH_LIMIT).abs() < 1e-6);
        assert!((up[1][1] - rest[1][1] - 0.3).abs() < 1e-6);
    }

    #[test]
    fn display_mirrors_and_clamps() {
        let p = Place {
            translation: [100.0, 2.0, 3.0],
            rotation: [10.0, 20.0, 30.0],
            scale: [5.0, 1.0, 1.0],
        };
        let left = p.display(true);
        assert_eq!(left.translation, [-80.0, 2.0, 3.0]);
        assert_eq!(left.rotation, [10.0, -20.0, -30.0]);
        assert_eq!(left.scale, [4.0, 1.0, 1.0]);
        let none = Place {
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
        };
        assert_eq!(none.toward(p, 0.5).rotation, [5.0, 10.0, 15.0]);
    }
}
