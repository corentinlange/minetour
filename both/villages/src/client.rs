//! The client half: the village's people drawn as players are, each with
//! a look of their own (`look`) laid in tinted layers on a player's model:
//! skin, top, bottom, hair, shoes, or the police's uniform and baton. The
//! server says who sits, chats or dances (`PEOPLE`) and who strikes
//! (`SWING`); the rest is the game's: walking, turning heads, sleeping in
//! a bed.
//!
//! With the animations mod, they walk with bending knees and elbows, sit
//! with their legs folded and dance its dances on the music's beat.
use crate::look::{self, Look};
use crate::rng;
use mod_api::{
    BlockEntityDrawContext, ClientHost, CubeDeformation, CubeListBuilder, Direction,
    EntityRenderState, EntityRenderer, LayerDefinition, LivingRenderState, MeshDefinition,
    ModelPart, PartPose,
};
use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What someone does, as the server tells it (`PEOPLE`).
pub const STANDING: u8 = 0;
pub const SITTING: u8 = 1;
pub const CHATTING: u8 = 2;
pub const DANCING: u8 = 3;
/// In bed; the dance byte holds the way the bed points (north, east,
/// south, west), as the game's own sleeper pose may not reach the client.
pub const SLEEPING: u8 = 4;

/// Someone not heard of for this long stands again (out of range).
const HEARD: Duration = Duration::from_secs(3);
/// A baton's blow lasts this long.
const SWING_TIME: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug)]
struct Shown {
    state: u8,
    dance: u8,
    beat: i64,
    start: i64,
    heard: Instant,
}

#[derive(Default)]
struct Seen {
    shown: HashMap<u32, Shown>,
    looks: HashMap<u32, (Look, Instant)>,
    wanted: HashSet<u32>,
    swings: HashMap<u32, Instant>,
    /// The game time at the last client tick, and when that tick was.
    clock: Option<(i64, Instant)>,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

fn seen<T>(f: impl FnOnce(&mut Seen) -> T) -> T {
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    f(seen.get_or_insert_with(Seen::default))
}

/// The server's word on who does what: 16 bytes each, entity id (u32),
/// state, dance, beat in ticks (u16), a tick on the beat (i64).
pub fn people(bytes: &[u8]) -> bool {
    let (entries, rest) = bytes.as_chunks::<16>();
    if !rest.is_empty() {
        return false;
    }
    let now = Instant::now();
    seen(|s| {
        for e in entries {
            let id = u32::from_le_bytes([e[0], e[1], e[2], e[3]]);
            let shown = Shown {
                state: e[4],
                dance: e[5],
                beat: i64::from(u16::from_le_bytes([e[6], e[7]])).max(1),
                start: i64::from_le_bytes(e[8..16].try_into().unwrap_or_default()),
                heard: now,
            };
            s.shown.insert(id, shown);
        }
    });
    true
}

/// These officers strike now.
pub fn swung(bytes: &[u8]) -> bool {
    let (ids, rest) = bytes.as_chunks::<4>();
    let now = Instant::now();
    seen(|s| {
        for id in ids {
            s.swings.insert(u32::from_le_bytes(*id), now);
        }
    });
    rest.is_empty()
}

/// Each client tick: the clock, the looks of the people seen lately (from
/// their names), and forgetting the rest.
pub fn tick(host: &dyn ClientHost) {
    let time = host
        .level("minecraft:overworld")
        .and_then(|l| l.game_time(host));
    let wanted: Vec<u32> = seen(|s| {
        if let Some(t) = time {
            s.clock = Some((t, Instant::now()));
        }
        s.shown.retain(|_, d| d.heard.elapsed() < HEARD);
        s.swings.retain(|_, at| at.elapsed() < SWING_TIME);
        s.looks
            .retain(|_, (_, at)| at.elapsed() < Duration::from_secs(30));
        s.wanted.drain().collect()
    });
    let mut found = Vec::new();
    for id in wanted {
        if let Some(name) = host.entity(id).and_then(|e| e.name(host)) {
            found.push((id, Look::of(rng::of_text(&name))));
        }
    }
    let now = Instant::now();
    seen(|s| {
        for (id, look) in found {
            s.looks.insert(id, (look, now));
        }
    });
}

/// `id`'s look: from their name once known, from their id until then.
fn look_of(id: u32) -> Look {
    seen(|s| match s.looks.get_mut(&id) {
        Some((look, at)) => {
            *at = Instant::now();
            *look
        }
        None => {
            s.wanted.insert(id);
            Look::of(u64::from(id))
        }
    })
}

fn shown(id: u32) -> Option<Shown> {
    seen(|s| s.shown.get(&id).copied())
}

/// How many beats `id` is into the music, while dancing.
fn beats(id: u32) -> Option<f64> {
    seen(|s| {
        let d = s.shown.get(&id).filter(|d| d.state == DANCING)?;
        let (time, at) = s.clock?;
        let ticks = (time - d.start) as f64 + at.elapsed().as_secs_f64() * 20.0;
        Some(ticks / d.beat as f64)
    })
}

/// How far through a blow `id` is, 0 to 1.
fn swing_of(id: u32) -> Option<f32> {
    seen(|s| {
        let done = s.swings.get(&id)?.elapsed().as_secs_f32() / SWING_TIME.as_secs_f32();
        (done < 1.0).then_some(done)
    })
}

#[cfg(feature = "animations")]
static ANIMATED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The dances, as the instruments' teuf picks them: calm, warm, lively.
#[cfg(feature = "animations")]
const DANCES: [&str; 9] = [
    "animations:balancement",
    "animations:claquements",
    "animations:chasses",
    "animations:sauts",
    "animations:disco",
    "animations:twerk",
    "animations:shuffle",
    "animations:floss",
    "animations:moulinets",
];

#[cfg(feature = "animations")]
pub fn animate() {
    use animations::Bone;
    ANIMATED.store(true, std::sync::atomic::Ordering::Relaxed);
    animations::add_layer(animations::Layer {
        id: "villages:dance",
        priority: 55,
        bones: &Bone::ALL,
        pose: dance,
    });
    animations::add_layer(animations::Layer {
        id: "villages:sit",
        priority: 50,
        bones: &[Bone::RightLeg, Bone::LeftLeg, Bone::Root],
        pose: sit,
    });
    animations::add_layer(animations::Layer {
        id: "villages:chat",
        priority: 45,
        bones: &[Bone::RightArm, Bone::LeftArm, Bone::Head],
        pose: chat,
    });
}

#[cfg(feature = "animations")]
fn dance(s: &animations::State, out: &mut animations::Bones) -> f32 {
    let (Some(beats), Some(d)) = (beats(s.entity), shown(s.entity)) else {
        return 0.0;
    };
    // 255: each their own dance.
    let name = DANCES.get(usize::from(d.dance)).copied();
    match animations::dance_pose(name, s, beats as f32) {
        Some(bones) => {
            *out = bones;
            1.0
        }
        None => 0.0,
    }
}

#[cfg(feature = "animations")]
fn sit(s: &animations::State, out: &mut animations::Bones) -> f32 {
    use animations::{Bone, BonePose};
    if shown(s.entity).is_none_or(|d| d.state != SITTING) || s.speed > 0.03 {
        return 0.0;
    }
    let leg = |y: f32| BonePose {
        rotation: [-1.45, y, 0.0],
        offset: [0.0; 3],
        bend: 1.4,
    };
    out.set(Bone::RightLeg, leg(0.12));
    out.set(Bone::LeftLeg, leg(-0.12));
    out.set(
        Bone::Root,
        BonePose {
            offset: [0.0, 9.0, 0.0],
            ..BonePose::default()
        },
    );
    1.0
}

#[cfg(feature = "animations")]
fn chat(s: &animations::State, out: &mut animations::Bones) -> f32 {
    use animations::{Bone, BonePose};
    if shown(s.entity).is_none_or(|d| d.state != CHATTING) || s.speed > 0.03 {
        return 0.0;
    }
    let [right, left, nod] = gesture(s.entity, s.ticks);
    out.set(
        Bone::RightArm,
        BonePose {
            rotation: [right, 0.1, 0.05],
            offset: [0.0; 3],
            bend: -0.6 * (right / -0.9).clamp(0.0, 1.0),
        },
    );
    out.set(Bone::LeftArm, BonePose::turned(left, -0.1, -0.05));
    let mut head = BonePose::turned(s.look[1] + nod, s.look[0], 0.0);
    head.rotation[0] = head.rotation[0].clamp(-0.8, 0.8);
    out.set(Bone::Head, head);
    1.0
}

/// Someone chatting: one hand that rises now and then to make a point, the
/// other at rest, a nod. Each their own rhythm.
fn gesture(id: u32, ticks: f32) -> [f32; 3] {
    let phase = (id % 97) as f32;
    let t = (ticks + phase * 7.0) * 0.08;
    // Talking a few seconds, then listening a few.
    let talking = ((t * 0.21).sin() > -0.1) as u8 as f32;
    let right = -0.15 - talking * (0.45 + 0.35 * (t * 2.3).sin().max(0.0));
    let left = -0.05 - 0.1 * (t * 1.1).sin().abs();
    let nod = 0.08 * (t * 3.1).sin() * (1.0 - talking) + 0.05 * talking * (t * 2.0).sin();
    [right, left, nod]
}

/// A player's model (wide arms) on a 64x64 skin, each limb with its outer
/// layer: the police mod's way of drawing people.
fn player_model() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    for limb in LIMBS {
        let base = CubeListBuilder::create()
            .tex_offs(limb.base[0], limb.base[1])
            .add_box(limb.origin, limb.size);
        let [x, y, z] = limb.pivot;
        let part = mesh.add_or_replace_child(root, limb.name, base, PartPose::offset(x, y, z));
        let outer = CubeListBuilder::create()
            .tex_offs(limb.outer[0], limb.outer[1])
            .add_box_with(limb.origin, limb.size, CubeDeformation::new(limb.grow));
        let name = format!("{}_outer", limb.name);
        mesh.add_or_replace_child(part, &name, outer, PartPose::ZERO);
    }
    LayerDefinition::create(mesh, 64, 64).bake_root()
}

/// The baton, on a model of its own whose right arm is the player model's.
fn baton_model() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let arm = mesh.add_or_replace_child(
        root,
        "right_arm",
        CubeListBuilder::create(),
        PartPose::offset(-5.0, 2.0, 0.0),
    );
    let baton = CubeListBuilder::create()
        .tex_offs(0, 0)
        .add_box([-0.5, -2.0, -0.5], [1.0, 10.0, 1.0]);
    let laid = PartPose::offset_and_rotation(-1.0, 9.0, 0.0, -PI / 2.0, 0.0, 0.0);
    mesh.add_or_replace_child(arm, "baton", baton, laid);
    LayerDefinition::create(mesh, 64, 64).bake_root()
}

struct Limb {
    name: &'static str,
    base: [i32; 2],
    outer: [i32; 2],
    origin: [f32; 3],
    size: [f32; 3],
    pivot: [f32; 3],
    grow: f32,
}

const ARM: [f32; 3] = [4.0, 12.0, 4.0];

const LIMBS: [Limb; 6] = [
    Limb {
        name: "head",
        base: [0, 0],
        outer: [32, 0],
        origin: [-4.0, -8.0, -4.0],
        size: [8.0, 8.0, 8.0],
        pivot: [0.0, 0.0, 0.0],
        grow: 0.5,
    },
    Limb {
        name: "body",
        base: [16, 16],
        outer: [16, 32],
        origin: [-4.0, 0.0, -2.0],
        size: [8.0, 12.0, 4.0],
        pivot: [0.0, 0.0, 0.0],
        grow: 0.25,
    },
    Limb {
        name: "right_arm",
        base: [40, 16],
        outer: [40, 32],
        origin: [-3.0, -2.0, -2.0],
        size: ARM,
        pivot: [-5.0, 2.0, 0.0],
        grow: 0.25,
    },
    Limb {
        name: "left_arm",
        base: [32, 48],
        outer: [48, 48],
        origin: [-1.0, -2.0, -2.0],
        size: ARM,
        pivot: [5.0, 2.0, 0.0],
        grow: 0.25,
    },
    Limb {
        name: "right_leg",
        base: [0, 16],
        outer: [0, 32],
        origin: [-2.0, 0.0, -2.0],
        size: ARM,
        pivot: [-1.9, 12.0, 0.0],
        grow: 0.25,
    },
    Limb {
        name: "left_leg",
        base: [16, 48],
        outer: [0, 48],
        origin: [-2.0, 0.0, -2.0],
        size: ARM,
        pivot: [1.9, 12.0, 0.0],
        grow: 0.25,
    },
];

/// The turns of the parts (x, y, z radians) without the animations mod.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    head: [f32; 2],
    body: f32,
    right_arm: [f32; 3],
    left_arm: [f32; 3],
    right_leg: [f32; 2],
    left_leg: [f32; 2],
}

/// `HumanoidModel.setupAnim`'s walk and breath, and what the server says
/// they do: sit, chat, dance, strike.
fn pose(living: &LivingRenderState, age: f32, id: u32, officer: bool) -> Pose {
    let swing = living.walk_animation_pos * 0.6662;
    let speed = living.walk_animation_speed;
    let arm = swing.cos() * speed;
    let leg = swing.cos() * 1.4 * speed;
    let breathe = (age * 0.067).sin() * 0.05;
    let mut p = Pose {
        head: [living.x_rot.to_radians(), living.y_rot.to_radians()],
        body: 0.0,
        right_arm: [-arm + breathe, 0.0, 0.05],
        left_arm: [arm - breathe, 0.0, -0.05],
        right_leg: [leg, 0.0],
        left_leg: [-leg, 0.0],
    };
    if officer {
        p.right_arm[0] = -arm * 0.5 - PI / 10.0;
    }
    match shown(id).map(|d| d.state) {
        Some(SLEEPING) => {
            // Still, the head straight on the pillow.
            p.head = [0.0, 0.0];
            p.right_arm = [0.0, 0.0, 0.05];
            p.left_arm = [0.0, 0.0, -0.05];
            p.right_leg = [0.0, 0.0];
            p.left_leg = [0.0, 0.0];
        }
        Some(SITTING) => {
            p.right_leg = [-1.41, 0.31];
            p.left_leg = [-1.41, -0.31];
        }
        Some(CHATTING) => {
            let [right, left, nod] = gesture(id, age);
            p.right_arm[0] = right;
            p.left_arm[0] = left;
            p.head[0] += nod;
        }
        Some(DANCING) => {
            let b = beats(id).unwrap_or(0.0) as f32;
            let beat = (b * PI).sin();
            // Calm dances sway the arms low, lively ones throw them up.
            let lively = shown(id).is_some_and(|d| d.dance >= 3);
            let up = if lively { -2.6 } else { -0.6 };
            p.right_arm = [up + 0.4 * beat, 0.0, 0.3];
            p.left_arm = [up - 0.4 * beat, 0.0, -0.3];
            p.right_leg[0] = 0.2 * beat;
            p.left_leg[0] = -0.2 * beat;
            p.body = 0.15 * beat;
        }
        _ => {}
    }
    if let Some(attack) = swing_of(id) {
        let eased = 1.0 - (1.0 - attack).powi(4);
        p.body = (attack.sqrt() * 2.0 * PI).sin() * 0.2;
        p.right_arm[0] -= (eased * PI).sin() * 1.2 + (attack * PI).sin() * 0.5;
        p.right_arm[1] += p.body * 3.0;
    }
    p
}

fn apply(model: &mut ModelPart, p: &Pose) {
    let mut set = |name: &str, r: [f32; 3]| {
        if let Some(part) = model.get_child_mut(name) {
            (part.x_rot, part.y_rot, part.z_rot) = (r[0], r[1], r[2]);
        }
    };
    set("head", [p.head[0], p.head[1], 0.0]);
    set("body", [0.0, p.body, 0.0]);
    set("right_arm", p.right_arm);
    set("left_arm", p.left_arm);
    set("right_leg", [p.right_leg[0], p.right_leg[1], 0.0]);
    set("left_leg", [p.left_leg[0], p.left_leg[1], 0.0]);
}

/// How far a dead body has tipped over, in degrees.
fn fall(death_time: f32) -> f32 {
    if death_time <= 0.0 {
        return 0.0;
    }
    let f = ((death_time - 1.0) / 20.0 * 1.6).max(0.0).sqrt();
    f.min(1.0) * 90.0
}

/// The way a bed points, as the game turns a sleeper
/// (`LivingEntityRenderer.sleepDirectionToRotation`), and the step it points.
fn bed_yaw(d: Direction) -> Option<(f32, [f32; 2])> {
    match d {
        Direction::South => Some((90.0, [0.0, 1.0])),
        Direction::West => Some((0.0, [-1.0, 0.0])),
        Direction::North => Some((270.0, [0.0, -1.0])),
        Direction::East => Some((180.0, [1.0, 0.0])),
        _ => None,
    }
}

/// The way `id`'s bed points, if the server says they sleep.
fn bed_of(id: u32) -> Option<Direction> {
    let d = shown(id).filter(|d| d.state == SLEEPING)?;
    let ways = [
        Direction::North,
        Direction::East,
        Direction::South,
        Direction::West,
    ];
    ways.get(usize::from(d.dance)).copied()
}

/// Draws a resident or an officer.
pub struct Person {
    officer: bool,
    model: ModelPart,
    baton: ModelPart,
}

impl Person {
    pub fn new(officer: bool) -> Self {
        Self {
            officer,
            model: player_model(),
            baton: baton_model(),
        }
    }

    /// Turns and scales the frame as `LivingEntityRenderer` does: lying in
    /// bed, tipped over once dead, else facing the body's way; a sitter a
    /// little lower.
    fn place(
        &self,
        entity: &EntityRenderState,
        living: &LivingRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) {
        let bed = bed_of(entity.id).or(living.bed_orientation);
        let lying = living.pose == mod_api::Pose::Sleeping || bed_of(entity.id).is_some();
        let asleep = lying.then(|| bed.and_then(bed_yaw).unwrap_or((living.body_rot, [0.0; 2])));
        if let Some((yaw, [dx, dz])) = asleep {
            // Laid from the feet, which are at the foot of the bed (the
            // entity is on its head block), up on the mattress.
            draw.translate([-dx * 1.4, 0.08, -dz * 1.4]);
            draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.0; 3]);
            draw.rotate_about([0.0, 0.0, 1.0], 90.0, [0.0; 3]);
            draw.rotate_about([0.0, 1.0, 0.0], 270.0, [0.0; 3]);
        } else {
            draw.rotate_about([0.0, 1.0, 0.0], 180.0 - living.body_rot, [0.0; 3]);
            let fallen = fall(living.death_time);
            if fallen > 0.0 {
                draw.rotate_about([0.0, 0.0, 1.0], fallen, [0.0; 3]);
            }
        }
        let scale = living.scale * 0.9375;
        draw.scale([-scale, -scale, scale]);
        let sitting = asleep.is_none() && shown(entity.id).is_some_and(|d| d.state == SITTING);
        let low = if sitting { 0.55 } else { 0.0 };
        draw.translate([0.0, -1.501 + low, 0.0]);
    }

    fn layers(
        &self,
        id: u32,
        living: &LivingRenderState,
        model: &ModelPart,
        baton: &ModelPart,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let look = look_of(id);
        for (sprite, tint) in look.layers(self.officer) {
            let tint = if living.has_red_overlay {
                look::hurt(tint)
            } else {
                tint
            };
            if !draw.model_part(model, sprite, tint) {
                return Err(format!("no sprite {sprite}"));
            }
        }
        if self.officer && !draw.model_part(baton, look::GEAR, 0xFFFFFF) {
            return Err(format!("no sprite {}", look::GEAR));
        }
        Ok(())
    }
}

impl EntityRenderer for Person {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(living) = entity.living else {
            return Ok(());
        };
        #[cfg(feature = "animations")]
        if ANIMATED.load(std::sync::atomic::Ordering::Relaxed)
            && bed_of(entity.id).is_none()
            && let Some(bones) = animations::person_pose(entity)
        {
            return self.draw_animated(entity, &living, bones, draw);
        }
        let p = pose(&living, entity.age, entity.id, self.officer);
        let mut model = self.model.clone();
        let mut baton = self.baton.clone();
        apply(&mut model, &p);
        apply(&mut baton, &p);
        self.place(entity, &living, draw);
        self.layers(entity.id, &living, &model, &baton, draw)
    }
}

#[cfg(feature = "animations")]
impl Person {
    /// Posed by the animations mod, but an officer's baton arm keeps its
    /// own pose, held forward, and strikes.
    fn draw_animated(
        &self,
        entity: &EntityRenderState,
        living: &LivingRenderState,
        mut bones: [animations::BonePose; 8],
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        use animations::{Bone, BonePose};
        if self.officer {
            let own = pose(living, entity.age, entity.id, true);
            let [x, y, z] = own.right_arm;
            bones[Bone::RightArm as usize] = BonePose::turned(x, y, z);
            if swing_of(entity.id).is_some() {
                bones[Bone::Body as usize].rotation[1] = own.body;
            }
        }
        let model = animations::person_model(&bones);
        let mut baton = self.baton.clone();
        let poses = animations::part_poses(&bones);
        if let Some(part) = baton.get_child_mut("right_arm") {
            let p = poses[2];
            (part.x, part.y, part.z) = (p.x, p.y, p.z);
            (part.x_rot, part.y_rot, part.z_rot) = (p.x_rot, p.y_rot, p.z_rot);
        }
        draw.rotate_about([0.0, 1.0, 0.0], 180.0 - living.body_rot, [0.0; 3]);
        let scale = living.scale * 0.9375;
        draw.scale([-scale, -scale, scale]);
        draw.translate([0.0, -1.501, 0.0]);
        self.layers(entity.id, living, &model, &baton, draw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_says_who_dances_to_what() {
        let mut bytes = Vec::new();
        bytes.extend(7u32.to_le_bytes());
        bytes.extend([DANCING, 2]);
        bytes.extend(10u16.to_le_bytes());
        bytes.extend(100i64.to_le_bytes());
        assert!(people(&bytes));
        assert!(!people(&bytes[..15]));
        let d = shown(7).unwrap();
        assert_eq!((d.state, d.dance, d.beat, d.start), (DANCING, 2, 10, 100));
        assert!(swung(&9u32.to_le_bytes()));
        assert!(swing_of(9).is_some());
    }

    #[test]
    fn a_chat_moves_the_hands_a_little() {
        for t in 0..200 {
            let [r, l, nod] = gesture(5, t as f32);
            assert!((-1.0..0.0).contains(&r) && (-0.3..0.0).contains(&l));
            assert!(nod.abs() < 0.2);
        }
        assert_eq!(player_model().children().count(), 6);
        assert!(
            baton_model()
                .get_child("right_arm")
                .unwrap()
                .get_child("baton")
                .is_some()
        );
    }
}
