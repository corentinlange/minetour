//! The audience as the client draws it: a player's model with a skin of
//! `assets/instruments/textures/entity/listener_<n>.png`, walking as a
//! player does, dancing to the band's beat, and the arm thrown when it
//! tosses a cap. (The model is the police mod's way of drawing people.)
//!
//! With the animations mod installed, it walks as players do there and each
//! dances one of its dances, in time with the band.
use mod_api::{
    BlockEntityDrawContext, CubeDeformation, CubeListBuilder, EntityRenderState, EntityRenderer,
    LayerDefinition, LivingRenderState, MeshDefinition, ModelPart, PartPose,
};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Mutex;
#[cfg(feature = "animations")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long a toss's swing lasts.
const TOSS_TIME: Duration = Duration::from_millis(400);
/// A dancer not heard of for this long stops dancing (out of range).
const DANCE_HEARD: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Seen {
    /// The game time at the last client tick, and when that tick was.
    clock: Option<(i64, Instant)>,
    /// Dancers by entity id: the beat in ticks, a tick on it, when heard.
    dancers: HashMap<u32, (i64, i64, Instant)>,
    tosses: HashMap<u32, Instant>,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

fn seen<T>(f: impl FnOnce(&mut Seen) -> T) -> T {
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    f(seen.get_or_insert_with(Seen::default))
}

/// The client's game time, each tick.
pub fn tick(game_time: i64) {
    seen(|s| {
        s.clock = Some((game_time, Instant::now()));
        s.dancers.retain(|_, d| d.2.elapsed() < DANCE_HEARD);
        s.tosses.retain(|_, at| at.elapsed() < TOSS_TIME);
    });
}

/// The server says who dances, to which beat: 14 bytes each.
pub fn dancers(bytes: &[u8]) -> bool {
    let (dancers, rest) = bytes.as_chunks::<14>();
    if !rest.is_empty() {
        return false;
    }
    let now = Instant::now();
    seen(|s| {
        for d in dancers {
            let id = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
            let beat = i64::from(u16::from_le_bytes([d[4], d[5]])).max(1);
            let start = i64::from_le_bytes(d[6..14].try_into().unwrap_or_default());
            s.dancers.insert(id, (beat, start, now));
        }
    });
    true
}

/// The server says these toss a cap now.
pub fn tossed(bytes: &[u8]) -> bool {
    let (ids, rest) = bytes.as_chunks::<4>();
    let now = Instant::now();
    seen(|s| {
        for id in ids {
            s.tosses.insert(u32::from_le_bytes(*id), now);
        }
    });
    rest.is_empty()
}

/// Whether the animations mod poses the audience.
#[cfg(feature = "animations")]
static ANIMATED: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "animations")]
pub fn animate() {
    ANIMATED.store(true, Ordering::Relaxed);
    animations::add_layer(animations::Layer {
        id: "instruments:dance",
        priority: 50,
        bones: &animations::Bone::ALL,
        pose: dance,
    });
}

/// A listener's own dance, in time with the band it listens to.
#[cfg(feature = "animations")]
fn dance(s: &animations::State, out: &mut animations::Bones) -> f32 {
    let Some(beats) = beats(s.entity) else {
        return 0.0;
    };
    match animations::dance_pose(None, s, beats as f32) {
        Some(bones) => {
            *out = bones;
            1.0
        }
        None => 0.0,
    }
}

/// How many beats dancer `id` is into the music, if it dances.
fn beats(id: u32) -> Option<f64> {
    seen(|s| {
        let (beat, start, _) = *s.dancers.get(&id)?;
        let (time, at) = s.clock?;
        let ticks = (time - start) as f64 + at.elapsed().as_secs_f64() * 20.0;
        Some(ticks / beat as f64)
    })
}

fn toss_of(id: u32) -> Option<f64> {
    seen(|s| {
        let done = s.tosses.get(&id)?.elapsed().as_secs_f64() / TOSS_TIME.as_secs_f64();
        (done < 1.0).then_some(done)
    })
}

/// A player's model (wide arms) on a 64x64 skin: each limb with its outer
/// layer as a child.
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

/// The turns of the body's parts (radians), how far it dips (blocks) and
/// how far it turns round (degrees).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    head: [f64; 2],
    right_arm: [f64; 3],
    left_arm: [f64; 3],
    right_leg: f64,
    left_leg: f64,
    dip: f64,
    spin: f64,
}

/// Walking as `HumanoidModel.setupAnim` has it, or dancing `beats` into the
/// music in one of three ways (`style`), and the throw of a toss.
fn pose(
    walk_pos: f64,
    walk_speed: f64,
    head: [f64; 2],
    beats: Option<f64>,
    style: u32,
    toss: f64,
) -> Pose {
    let swing = walk_pos * 0.6662;
    let arm = swing.cos() * walk_speed;
    let leg = swing.cos() * 1.4 * walk_speed;
    let mut p = Pose {
        head: [head[1].to_radians(), head[0].to_radians()],
        right_arm: [-arm, 0.0, 0.05],
        left_arm: [arm, 0.0, -0.05],
        right_leg: leg,
        left_leg: -leg,
        dip: 0.0,
        spin: 0.0,
    };
    if let Some(t) = beats {
        let on = (t * PI).sin();
        let bar = (t * PI / 2.0).sin();
        p.dip = on.abs() * 0.08;
        p.head[0] += (t * 2.0 * PI).sin() * 0.12;
        match style % 3 {
            // Arms up, waving from side to side.
            0 => {
                p.right_arm = [-2.9, 0.0, 0.35 * bar];
                p.left_arm = [-2.9, 0.0, 0.35 * bar];
            }
            // Arms and legs swinging, a step on each beat.
            1 => {
                p.right_arm = [-0.9 * bar, 0.0, 0.2];
                p.left_arm = [0.9 * bar, 0.0, -0.2];
                p.right_leg = 0.35 * bar;
                p.left_leg = -0.35 * bar;
            }
            // Arms out, turning round once every four beats.
            _ => {
                p.right_arm = [0.0, 0.0, 1.3 + 0.2 * on];
                p.left_arm = [0.0, 0.0, -1.3 - 0.2 * on];
                p.spin = (t / 4.0).fract() * 360.0;
            }
        }
    }
    if toss > 0.0 {
        // The right arm goes back, then forward and up: a lob.
        let lift = (toss * PI).sin();
        p.right_arm = [-0.6 - 1.6 * lift, -0.2, 0.0];
    }
    p
}

fn apply(model: &mut ModelPart, pose: &Pose) {
    let mut set = |name: &str, [x, y, z]: [f64; 3]| {
        if let Some(part) = model.get_child_mut(name) {
            part.x_rot = x as f32;
            part.y_rot = y as f32;
            part.z_rot = z as f32;
        }
    };
    set("head", [pose.head[0], pose.head[1], 0.0]);
    set("right_arm", pose.right_arm);
    set("left_arm", pose.left_arm);
    set("right_leg", [pose.right_leg, 0.0, 0.0]);
    set("left_leg", [pose.left_leg, 0.0, 0.0]);
}

/// Draws everyone of one type of the audience with that type's skin.
pub struct Listener {
    sprite: String,
    model: ModelPart,
}

impl Listener {
    pub fn new(sprite: String) -> Self {
        Self {
            sprite,
            model: player_model(),
        }
    }
}

impl EntityRenderer for Listener {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(living) = entity.living else {
            return Ok(());
        };
        #[cfg(feature = "animations")]
        if ANIMATED.load(Ordering::Relaxed)
            && let Some(mut bones) = animations::person_pose(entity)
        {
            if let Some(toss) = toss_of(entity.id) {
                let lift = (toss * PI).sin() as f32;
                let arm = animations::BonePose::turned(-0.6 - 1.6 * lift, -0.2, 0.0);
                bones[animations::Bone::RightArm as usize] = arm;
            }
            let model = animations::person_model(&bones);
            return self.draw(&model, living, 0.0, 0.0, draw);
        }
        let mut model = self.model.clone();
        let pose = pose(
            f64::from(living.walk_animation_pos),
            f64::from(living.walk_animation_speed),
            [f64::from(living.y_rot), f64::from(living.x_rot)],
            beats(entity.id),
            entity.id,
            toss_of(entity.id).unwrap_or(0.0),
        );
        apply(&mut model, &pose);
        self.draw(&model, living, pose.spin as f32, pose.dip as f32, draw)
    }
}

impl Listener {
    /// `LivingEntityRenderer.submit`: turned with the body (and `spin`
    /// degrees more), dipped `dip` blocks, then the model's own frame (+y
    /// down, facing -z), a player's 15/16 scale.
    fn draw(
        &self,
        model: &ModelPart,
        living: LivingRenderState,
        spin: f32,
        dip: f32,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        draw.rotate_about([0.0, 1.0, 0.0], 180.0 - living.body_rot - spin, [0.0; 3]);
        let scale = living.scale * 0.9375;
        draw.translate([0.0, -dip, 0.0]);
        draw.scale([-scale, -scale, scale]);
        draw.translate([0.0, -1.501, 0.0]);
        let tint = if living.has_red_overlay {
            0xFF_9999
        } else {
            0xFF_FFFF
        };
        if !draw.model_part(model, &self.sprite, tint) {
            return Err(format!("no sprite {}", self.sprite));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_still_hangs_and_walking_swings() {
        let still = pose(0.0, 0.0, [0.0, 0.0], None, 0, 0.0);
        assert_eq!((still.right_leg, still.dip, still.spin), (0.0, 0.0, 0.0));
        let walk = pose(0.0, 1.0, [0.0, 0.0], None, 0, 0.0);
        assert!((walk.right_leg - 1.4).abs() < 1e-9);
        assert!(walk.right_arm[0] < 0.0 && walk.left_arm[0] > 0.0);
    }

    #[test]
    fn dancers_move_on_the_beat_in_three_ways() {
        // Down on the beat, up between.
        assert!(pose(0.0, 0.0, [0.0; 2], Some(2.0), 0, 0.0).dip < 1e-9);
        assert!(pose(0.0, 0.0, [0.0; 2], Some(2.5), 0, 0.0).dip > 0.07);
        assert!(pose(0.0, 0.0, [0.0; 2], Some(1.0), 0, 0.0).right_arm[0] < -2.5);
        let a = pose(0.0, 0.0, [0.0; 2], Some(1.0), 1, 0.0);
        let b = pose(0.0, 0.0, [0.0; 2], Some(3.0), 1, 0.0);
        assert!(a.right_leg > 0.3 && b.right_leg < -0.3);
        let half = pose(0.0, 0.0, [0.0; 2], Some(2.0), 2, 0.0);
        assert!((half.spin - 180.0).abs() < 1e-6);
        assert!(half.right_arm[2] > 1.0);
    }

    #[test]
    fn a_toss_lifts_the_arm_and_the_beat_is_read_back() {
        let toss = pose(0.0, 0.0, [0.0; 2], None, 0, 0.5);
        assert!(toss.right_arm[0] < -2.0);
        let mut bytes = 7u32.to_le_bytes().to_vec();
        bytes.extend(10u16.to_le_bytes());
        bytes.extend(100i64.to_le_bytes());
        assert!(dancers(&bytes));
        assert!(!dancers(&bytes[..10]));
        tick(130);
        let t = beats(7).unwrap();
        assert!((3.0..3.2).contains(&t), "{t}");
        assert_eq!(beats(8), None);
        assert!(tossed(&9u32.to_le_bytes()));
        assert!(toss_of(9).is_some());
    }
}
