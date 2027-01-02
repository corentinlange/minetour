//! The client half: officers, courier and musicians drawn as people, a
//! player's model with their skin (`assets/police/textures/entity/`),
//! walking and turning their heads as a player does, and what they carry
//! (`gear.png`): the officers' baton that swings when they strike, the
//! courier's bag, the band's instruments and shakos.
//!
//! With the animations mod installed, they walk as players do there (knees
//! and elbows bending), what they carry hanging on the parts as before, and
//! the musicians march on the spot while they play. With the instruments
//! mod, the musicians carry its trumpets and snare drums and play them as a
//! player does: at the mouth, the sticks taking turns. A passing band's
//! musicians carry each their instrument of that mod, and play it on the
//! notes of their band, which that mod plays.
use crate::happening::RED;
use mod_api::{
    BlockEntityDrawContext, CubeDeformation, CubeListBuilder, EntityRenderState, EntityRenderer,
    LayerDefinition, MeshDefinition, ModelPart, PartPose,
};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long a blow's swing lasts: a mob's six ticks.
const SWING_TIME: Duration = Duration::from_millis(300);

/// When each officer (by entity id) last swung, as the server told, and how
/// many times in a row (a musician's notes, for the hand that plays it).
static SWINGS: Mutex<Option<HashMap<u32, (Instant, u32)>>> = Mutex::new(None);

/// A musician who played a note this recently is playing.
const PLAYING: Duration = Duration::from_secs(1);

/// The server says officer `id` strikes now (or musician `id` plays a note).
pub fn swung(id: u32) {
    let now = Instant::now();
    let mut swings = SWINGS.lock().unwrap_or_else(|e| e.into_inner());
    let swings = swings.get_or_insert_with(HashMap::new);
    swings.retain(|_, (at, _)| now.duration_since(*at) < Duration::from_secs(2));
    let count = swings.get(&id).map_or(0, |(_, n)| n.wrapping_add(1));
    swings.insert(id, (now, count));
}

/// When `id` last swung, and how many times in a row.
fn last_swing(id: u32) -> Option<(Instant, u32)> {
    let swings = SWINGS.lock().unwrap_or_else(|e| e.into_inner());
    swings.as_ref()?.get(&id).copied()
}

/// How long a throw takes, the arm up then down, and when what is thrown
/// leaves the hand: as the server times it (`throwing::WIND_UP`).
const THROW_TIME: f32 = 0.75;
const LETS_GO: f32 = 0.5 / THROW_TIME;

/// When each officer (by entity id) last raised an arm to throw.
static THROWS: Mutex<Vec<(u32, Instant)>> = Mutex::new(Vec::new());

/// The server says officer `id` raises an arm to throw something now.
pub fn throws(id: u32) {
    let mut throws = THROWS.lock().unwrap_or_else(|e| e.into_inner());
    throws.retain(|(other, at)| *other != id && at.elapsed().as_secs_f32() < THROW_TIME);
    throws.push((id, Instant::now()));
}

/// How high the arm officer `id` throws with is, as an angle from hanging
/// down; None when they don't throw.
fn throw_of(id: u32) -> Option<f32> {
    let throws = THROWS.lock().unwrap_or_else(|e| e.into_inner());
    let (_, at) = throws.iter().find(|(other, _)| *other == id)?;
    let done = at.elapsed().as_secs_f32() / THROW_TIME;
    (done < 1.0).then(|| throw_arm(done))
}

/// The arm `done` (0 to 1) of the way through a throw: up and back, held
/// there, then down in front.
fn throw_arm(done: f32) -> f32 {
    const UP: f32 = -3.3;
    const FRONT: f32 = -0.7;
    let raised = LETS_GO * 0.5;
    let held = LETS_GO * 0.85;
    if done < raised {
        UP * (done / raised)
    } else if done < held {
        UP
    } else {
        let down = ((done - held) / (1.0 - held)).min(1.0);
        UP + (FRONT - UP) * down
    }
}

/// Whether the instruments mod draws the band's instruments.
static INSTRUMENTS: AtomicBool = AtomicBool::new(false);

/// The passing bands' outfits, `happening_1.png` to this, and their jackets
/// apart (`happening_1_jacket.png`), white, drawn in the band's colour: each
/// musician wears one, by entity id.
pub const HAPPENING_OUTFITS: usize = 6;

/// What the musicians wear, by entity id, as the server told: their outfit
/// (the one they were caught in, out of a Fanfareball) and jacket.
static CLOTHES: Mutex<Option<HashMap<u32, (u8, u32)>>> = Mutex::new(None);

/// The server says musician `id` wears outfit `outfit` (from 0), its jacket
/// of the colour `jacket` (0xRRGGBB).
pub fn wears(id: u32, outfit: u8, jacket: u32) {
    let mut clothes = CLOTHES.lock().unwrap_or_else(|e| e.into_inner());
    let clothes = clothes.get_or_insert_with(HashMap::new);
    // A few bands' worth is plenty to remember.
    if clothes.len() > 256 {
        clothes.clear();
    }
    clothes.insert(id, (outfit, jacket));
}

/// What the server told of musician `id`'s clothes, if it did.
fn clothes_of(id: u32) -> Option<(u8, u32)> {
    let clothes = CLOTHES.lock().unwrap_or_else(|e| e.into_inner());
    clothes.as_ref()?.get(&id).copied()
}

/// `colour` under the light `tint`, both 0xRRGGBB.
fn tinted(colour: u32, tint: u32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |all, shift| {
        let of = |c: u32| c >> shift & 0xFF;
        all | (of(colour) * of(tint) / 0xFF) << shift
    })
}

/// How `id` plays in a band of the instruments mod, `partial` ticks after
/// this tick; None when it plays in none, or without that mod.
#[cfg(feature = "instruments")]
fn band_play(id: u32, partial: f32) -> Option<instruments::BandPlay> {
    if !INSTRUMENTS.load(Ordering::Relaxed) {
        return None;
    }
    instruments::band_play(id, partial)
}

#[cfg(feature = "instruments")]
pub fn with_instruments() {
    INSTRUMENTS.store(true, Ordering::Relaxed);
}

/// Whether the animations mod poses these people.
#[cfg(feature = "animations")]
static ANIMATED: AtomicBool = AtomicBool::new(false);

/// The musicians drawn lately, by entity id.
#[cfg(feature = "animations")]
static MUSICIANS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

#[cfg(feature = "animations")]
pub fn animate() {
    ANIMATED.store(true, Ordering::Relaxed);
    use animations::Bone;
    animations::add_layer(animations::Layer {
        id: "police:march",
        priority: 50,
        bones: &[Bone::RightLeg, Bone::LeftLeg, Bone::Torso, Bone::Root],
        pose: march,
    });
}

/// A musician marching on the spot while it plays: the band's tune has a
/// beat every ten ticks (120 a minute), and the band came all at once, so
/// counting from their age keeps them in step. The happening's musicians
/// march on the beats of the tune their band plays.
#[cfg(feature = "animations")]
fn march(s: &animations::State, out: &mut animations::Bones) -> f32 {
    let musician = MUSICIANS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&s.entity);
    if !musician || s.speed > 0.05 {
        return 0.0;
    }
    #[cfg(feature = "instruments")]
    let in_band = band_play(s.entity, s.ticks.fract()).map(|b| b.beats);
    #[cfg(not(feature = "instruments"))]
    let in_band = None;
    let beats = match in_band {
        Some(beats) => beats,
        None if playing(s.entity) => s.ticks / (2 * crate::tune::TICKS_PER_EIGHTH) as f32,
        None => return 0.0,
    };
    match animations::dance_pose(Some("animations:fanfare"), s, beats) {
        Some(bones) => {
            *out = bones;
            1.0
        }
        None => 0.0,
    }
}

/// How far officer `id` is through a swing, 0 to 1; None when it isn't swinging.
fn swing_of(id: u32) -> Option<f32> {
    let (at, _) = last_swing(id)?;
    let done = at.elapsed().as_secs_f32() / SWING_TIME.as_secs_f32();
    (done < 1.0).then_some(done)
}

/// Whether musician `id` played a note lately.
fn playing(id: u32) -> bool {
    last_swing(id).is_some_and(|(at, _)| at.elapsed() < PLAYING)
}

/// A player's model (`PlayerModel.createMesh`, wide arms) on a 64x64 skin:
/// each limb with its outer layer as a child.
pub fn player_model() -> ModelPart {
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

/// What someone carries, and so how they hold their arms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Nothing in hand (the courier: its bag is on its back).
    Nothing,
    /// An officer's baton.
    Baton,
    /// The riot police's: a baton, and a shield on the left arm.
    Riot,
    /// A trumpet, raised to play.
    Horn,
    /// A drum on the chest, a stick in the right hand.
    Drum,
}

/// The sprite of `gear_model`'s boxes.
pub const GEAR: &str = "police:entity/gear";

/// What `hold` carries, as boxes on the parts of a player's model (same
/// names, same pivots: the same pose turns them), on the 64x64 `gear.png`;
/// `bag` and `shako` add the courier's bag and the musicians' hat.
pub fn gear_model(hold: Hold, bag: bool, shako: bool) -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let laid_forward = |x, y| PartPose::offset_and_rotation(x, y, 0.0, -PI as f32 / 2.0, 0.0, 0.0);
    let mut head = CubeListBuilder::create();
    if shako {
        head = head
            .tex_offs(0, 32)
            .add_box([-4.5, -15.0, -4.5], [9.0, 7.0, 9.0])
            .tex_offs(40, 32)
            .add_box([-1.0, -19.0, -1.0], [2.0, 4.0, 2.0]);
    }
    mesh.add_or_replace_child(root, "head", head, PartPose::ZERO);
    let mut body = CubeListBuilder::create();
    if bag {
        body = body
            .tex_offs(0, 0)
            .add_box([-5.0, -1.0, 2.0], [10.0, 10.0, 7.0]);
    }
    if hold == Hold::Drum {
        body = body
            .tex_offs(0, 17)
            .add_box([-4.0, 5.0, -7.0], [8.0, 6.0, 5.0]);
    }
    mesh.add_or_replace_child(root, "body", body, PartPose::ZERO);
    let arm = mesh.add_or_replace_child(
        root,
        "right_arm",
        CubeListBuilder::create(),
        PartPose::offset(-5.0, 2.0, 0.0),
    );
    match hold {
        Hold::Nothing => {}
        Hold::Baton | Hold::Riot => {
            // Held in the fist, laid forward: its grip end behind the hand.
            let baton = CubeListBuilder::create()
                .tex_offs(54, 0)
                .add_box([-0.5, -2.0, -0.5], [1.0, 10.0, 1.0]);
            mesh.add_or_replace_child(arm, "baton", baton, laid_forward(-1.0, 9.0));
        }
        Hold::Horn => {
            // Straight on from the raised arm, its bell at the end.
            let horn = CubeListBuilder::create()
                .tex_offs(34, 0)
                .add_box([-0.5, -1.0, -0.5], [1.0, 6.0, 1.0])
                .tex_offs(38, 0)
                .add_box([-1.5, 5.0, -1.5], [3.0, 2.0, 3.0]);
            mesh.add_or_replace_child(arm, "horn", horn, PartPose::offset(-1.0, 10.0, 0.0));
        }
        Hold::Drum => {
            let stick = CubeListBuilder::create()
                .tex_offs(50, 0)
                .add_box([-0.5, -1.0, -0.5], [1.0, 7.0, 1.0]);
            mesh.add_or_replace_child(arm, "stick", stick, laid_forward(-1.0, 9.0));
        }
    }
    let left = mesh.add_or_replace_child(
        root,
        "left_arm",
        CubeListBuilder::create(),
        PartPose::offset(5.0, 2.0, 0.0),
    );
    if hold == Hold::Riot {
        // Upright in front of the fist of an arm held out by `SHIELD_ARM`.
        let shield = CubeListBuilder::create()
            .tex_offs(38, 40)
            .add_box([-5.5, -8.5, -1.5], [9.0, 15.0, 1.0]);
        let upright = PartPose::offset_and_rotation(1.0, 11.0, 0.0, -SHIELD_ARM as f32, 0.0, 0.0);
        mesh.add_or_replace_child(left, "shield", shield, upright);
    }
    LayerDefinition::create(mesh, 64, 64).bake_root()
}

/// How far the shield's arm is raised, in radians.
const SHIELD_ARM: f64 = -1.1;

/// One part of a player's model: where its faces start on the skin, for the
/// body and its outer layer, its box and where it turns.
struct Limb {
    name: &'static str,
    base: [i32; 2],
    outer: [i32; 2],
    origin: [f32; 3],
    size: [f32; 3],
    pivot: [f32; 3],
    /// How far the outer layer stands off the body, in texels.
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

/// The turns of a walking body's parts, in radians (x, y, z), as
/// `HumanoidModel.setupAnim` sets them: the head where it looks, arms and
/// legs swinging with the walk, the arms breathing a little, the right arm
/// raised a little for the baton, and the blow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub head: [f32; 2],
    pub body: f32,
    pub right_arm: [f32; 3],
    pub left_arm: [f32; 3],
    pub right_leg: f32,
    pub left_leg: f32,
}

/// `walk_pos` and `walk_speed` are the walk cycle, `age` the ticks lived,
/// `head_yaw` and `head_pitch` the head's turn from the body in degrees,
/// `hold` what is in hand, `attack` how far through a move of the arm
/// (`attackTime`, 0 when none): a blow, a hand-over, a note played.
pub fn pose(
    walk_pos: f32,
    walk_speed: f32,
    age: f32,
    head_yaw: f32,
    head_pitch: f32,
    hold: Hold,
    attack: f32,
) -> Pose {
    // In f64: the server build links against an older C library.
    let swing = f64::from(walk_pos) * 0.6662;
    let speed = f64::from(walk_speed);
    let age = f64::from(age);
    let arm = swing.cos() * speed;
    let leg = swing.cos() * 1.4 * speed;
    let breathe_z = (age * 0.09).cos() * 0.05 + 0.05;
    let breathe_x = (age * 0.067).sin() * 0.05;
    let head_x = f64::from(head_pitch).to_radians();
    let attack = f64::from(attack);
    let beat = (attack * PI).sin();
    let mut right = [-arm + breathe_x, 0.0, breathe_z];
    let mut left = [arm - breathe_x, 0.0, -breathe_z];
    match hold {
        // The baton arm swings half as far and is held a little forward.
        Hold::Baton => right[0] = -arm * 0.5 - PI / 10.0 + breathe_x,
        Hold::Riot => {
            right[0] = -arm * 0.5 - PI / 10.0 + breathe_x;
            left = [SHIELD_ARM, 0.25, 0.0];
        }
        // Both hands on the trumpet, at the mouth; it lifts on the notes.
        Hold::Horn => {
            right = [-1.45 - beat * 0.2, -0.3, 0.0];
            left = [-1.3, 0.45, 0.0];
        }
        // The stick comes down on the drum.
        Hold::Drum => {
            right = [-0.75 - beat * 0.6, -0.15, 0.0];
            left = [-0.6, 0.3, 0.0];
        }
        Hold::Nothing => {}
    }
    // `setupAttackAnimation`: the body twists, the arm comes down across it.
    let mut body = 0.0;
    if attack > 0.0 && matches!(hold, Hold::Baton | Hold::Riot | Hold::Nothing) {
        body = (attack.sqrt() * 2.0 * PI).sin() * 0.2;
        if hold != Hold::Riot {
            left[1] += body;
            left[0] += body;
        }
        let eased = 1.0 - (1.0 - attack).powi(4);
        let lift = (attack * PI).sin() * -(head_x - 0.7) * 0.75;
        right[0] -= (eased * PI).sin() * 1.2 + lift;
        right[1] += body * 3.0;
        right[2] += (attack * PI).sin() * -0.4;
    }
    Pose {
        head: [head_x as f32, head_yaw.to_radians()],
        body: body as f32,
        right_arm: right.map(|a| a as f32),
        left_arm: left.map(|a| a as f32),
        right_leg: leg as f32,
        left_leg: -leg as f32,
    }
}

/// How far a dead body has tipped over, in degrees: `LivingEntityRenderer`'s
/// fall to the side over the first second.
pub fn fall(death_time: f32) -> f32 {
    if death_time <= 0.0 {
        return 0.0;
    }
    let f = (f64::from(death_time - 1.0) / 20.0 * 1.6).max(0.0).sqrt();
    (f.min(1.0) * 90.0) as f32
}

fn apply(model: &mut ModelPart, pose: &Pose) {
    let mut set = |name: &str, x_rot: f32, y_rot: f32, z_rot: f32| {
        if let Some(part) = model.get_child_mut(name) {
            part.x_rot = x_rot;
            part.y_rot = y_rot;
            part.z_rot = z_rot;
        }
    };
    let [rx, ry, rz] = pose.right_arm;
    let [lx, ly, lz] = pose.left_arm;
    set("head", pose.head[0], pose.head[1], 0.0);
    set("body", 0.0, pose.body, 0.0);
    set("right_arm", rx, ry, rz);
    set("left_arm", lx, ly, lz);
    set("right_leg", pose.right_leg, 0.0, 0.0);
    set("left_leg", pose.left_leg, 0.0, 0.0);
}

/// Draws everyone of one type: one of the type's skins, what they carry.
pub struct Person {
    /// The skins, one by entity id, and for a passing band the jackets that
    /// go over each.
    pub sprites: Vec<String>,
    jackets: Vec<String>,
    pub model: ModelPart,
    pub hold: Hold,
    pub gear: ModelPart,
    /// The instruments mod's instrument for what it holds, and its gear
    /// without the box one (its hat kept).
    instrument: Option<(&'static str, ModelPart)>,
    /// Plays in a band of the instruments mod (a passing one): its notes
    /// come from there, not from `swung`.
    in_band: bool,
}

impl Person {
    pub fn new(sprite: String, hold: Hold, bag: bool, shako: bool) -> Self {
        let instrument = match hold {
            Hold::Horn => Some("trumpet"),
            Hold::Drum => Some("snare_drum"),
            _ => None,
        };
        Self {
            sprites: vec![sprite],
            jackets: Vec::new(),
            model: player_model(),
            hold,
            gear: gear_model(hold, bag, shako),
            instrument: instrument.map(|i| (i, gear_model(Hold::Nothing, bag, shako))),
            in_band: false,
        }
    }

    /// One of a passing band's musicians: `outfits` its skins, `instrument`
    /// the instruments mod's (a horn or a drum of the mod's own gear
    /// without that mod), its cap on its skin.
    pub fn happening(outfits: Vec<String>, instrument: &'static str) -> Self {
        let hold = if instrument.ends_with("drum") || instrument == "marimba" {
            Hold::Drum
        } else {
            Hold::Horn
        };
        Self {
            jackets: outfits.iter().map(|o| format!("{o}_jacket")).collect(),
            sprites: outfits,
            model: player_model(),
            hold,
            gear: gear_model(hold, false, false),
            instrument: Some((instrument, gear_model(Hold::Nothing, false, false))),
            in_band: true,
        }
    }

    /// The arm officers throw with: the free one, or the baton's when the
    /// other holds a shield.
    fn throwing_arm<'a>(&self, pose: &'a mut Pose) -> &'a mut [f32; 3] {
        if self.hold == Hold::Riot {
            &mut pose.right_arm
        } else {
            &mut pose.left_arm
        }
    }

    /// Draws entity `id`'s body, in the outfit the server gave it, else one
    /// by its id, in the light `tint`. Err: the type then draws as its
    /// template does, until resources reload.
    fn draw_body(
        &self,
        draw: &mut dyn BlockEntityDrawContext,
        model: &ModelPart,
        id: u32,
        tint: u32,
    ) -> Result<(), String> {
        let (outfit, jacket) =
            clothes_of(id).map_or((id as usize, RED), |(o, j)| (usize::from(o), j));
        let n = outfit % self.sprites.len().max(1);
        let worn = [
            (self.sprites.get(n), tint),
            (self.jackets.get(n), tinted(jacket, tint)),
        ];
        for (sprite, tint) in worn {
            if let Some(sprite) = sprite
                && !draw.model_part(model, sprite, tint)
            {
                return Err(format!("no sprite {sprite}"));
            }
        }
        Ok(())
    }

    /// What it plays, drawn by the instruments mod, when that is installed;
    /// `partial` ticks after this tick.
    fn played(&self, id: u32, head: [f32; 2], partial: f32) -> Option<Played> {
        if !INSTRUMENTS.load(Ordering::Relaxed) {
            return None;
        }
        let (instrument, _) = self.instrument.as_ref()?;
        if self.in_band {
            return Some(self.in_band(instrument, id, head, partial));
        }
        let (beat, notes) = match last_swing(id) {
            Some((at, n)) => {
                let done = at.elapsed().as_secs_f32() / SWING_TIME.as_secs_f32();
                ((1.0 - done).max(0.0), n)
            }
            None => (0.0, 0),
        };
        Some(Played {
            instrument,
            playing: playing(id),
            beat,
            right_hand: notes % 2 == 0,
            head,
        })
    }

    /// A passing band's musician `id`, playing `instrument` in its band or
    /// carrying it.
    #[cfg(feature = "instruments")]
    fn in_band(&self, instrument: &'static str, id: u32, head: [f32; 2], partial: f32) -> Played {
        let band = band_play(id, partial);
        Played {
            instrument,
            playing: band.is_some(),
            beat: band.map_or(0.0, |b| b.beat),
            right_hand: band.is_none_or(|b| b.right_hand),
            head,
        }
    }

    #[cfg(not(feature = "instruments"))]
    fn in_band(&self, instrument: &'static str, _: u32, head: [f32; 2], _: f32) -> Played {
        Played {
            instrument,
            playing: false,
            beat: 0.0,
            right_hand: true,
            head,
        }
    }

    /// The gear to draw: without the instrument the instruments mod draws.
    fn gear_for(&self, played: Option<&Played>) -> &ModelPart {
        match (&self.instrument, played) {
            (Some((_, bare)), Some(_)) => bare,
            _ => &self.gear,
        }
    }
}

/// A musician's instrument as the instruments mod draws it (its `Person`).
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(feature = "instruments"), allow(dead_code))]
struct Played {
    instrument: &'static str,
    playing: bool,
    beat: f32,
    right_hand: bool,
    head: [f32; 2],
}

#[cfg(feature = "instruments")]
impl Played {
    /// The arms' angles while it plays or wears it; None when it only
    /// carries it in the hand.
    fn arms(&self) -> Option<[[f32; 3]; 2]> {
        instruments::person_arms(&self.person())
    }

    /// Draws it, from the model's frame, on the parts posed `parts` (head,
    /// body, right arm, left arm).
    fn draw(&self, draw: &mut dyn BlockEntityDrawContext, parts: &[PartPose; 4], seed: i32) {
        instruments::draw_person(draw, &self.person(), parts, seed);
    }

    fn person(&self) -> instruments::Person<'static> {
        instruments::Person {
            instrument: self.instrument,
            playing: self.playing,
            beat: self.beat,
            right_hand: self.right_hand,
            head: self.head,
        }
    }
}

/// Without the instruments mod nothing is ever `Played`.
#[cfg(not(feature = "instruments"))]
impl Played {
    fn arms(&self) -> Option<[[f32; 3]; 2]> {
        None
    }

    fn draw(&self, _: &mut dyn BlockEntityDrawContext, _: &[PartPose; 4], _: i32) {}
}

/// The turns and places of a posed model's head, body and arms.
fn part_poses(model: &ModelPart) -> [PartPose; 4] {
    ["head", "body", "right_arm", "left_arm"].map(|name| {
        model.get_child(name).map_or(PartPose::ZERO, |p| {
            PartPose::offset_and_rotation(p.x, p.y, p.z, p.x_rot, p.y_rot, p.z_rot)
        })
    })
}

/// The riot police's van: the vehicles mod's minibus in their colours, blue
/// lights flashing on its roof.
pub struct Van {
    lights: [ModelPart; 2],
}

/// Full light, block and sky.
const BRIGHT: u32 = 0xF0F0;
/// Ticks each light stays on.
const FLASH: f32 = 5.0;

impl Van {
    pub fn new() -> Self {
        // On the roof, in the van's frame: +y down, the front towards -z.
        let light = |x: f32| {
            let mut mesh = MeshDefinition::new();
            let root = mesh.root();
            let light = CubeListBuilder::create()
                .tex_offs(0, 48)
                .add_box([x, -43.0, -24.0], [12.0, 3.0, 5.0]);
            mesh.add_or_replace_child(root, "light", light, PartPose::ZERO);
            LayerDefinition::create(mesh, 64, 64).bake_root()
        };
        Self {
            lights: [light(-12.5), light(0.5)],
        }
    }
}

impl EntityRenderer for Van {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(living) = entity.living else {
            return Ok(());
        };
        // Its wheels stand square once it is parked.
        #[cfg(feature = "vehicles")]
        let driven = if living.walk_animation_speed > 0.02 {
            living.walk_animation_pos / 4.0
        } else {
            0.0
        };
        #[cfg(feature = "vehicles")]
        vehicles::draw_minibus(draw, "police:entity/van", living.body_rot, driven);
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([1.0, -1.0, -1.0]);
        let light = draw.light();
        let on = (entity.age / FLASH) as usize % 2;
        for (n, part) in self.lights.iter().enumerate() {
            let tint = if n == on { 0x3C78FF } else { 0x14285A };
            draw.set_light(if n == on { BRIGHT } else { light });
            draw.model_part(part, GEAR, tint);
        }
        draw.set_light(light);
        draw.pop();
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
        if ANIMATED.load(Ordering::Relaxed)
            && let Some(bones) = animations::person_pose(entity)
        {
            return self.draw_animated(entity, living, bones, draw);
        }
        let head = [living.x_rot.to_radians(), living.y_rot.to_radians()];
        let played = self.played(entity.id, head, entity.partial);
        // Carried in the hand, the instruments mod's instrument hangs from
        // an arm held as the baton's; played, its arms are the mod's.
        let (hold, attack) = match played {
            Some(_) => (Hold::Baton, 0.0),
            None => (self.hold, swing_of(entity.id).unwrap_or(0.0)),
        };
        let mut model = self.model.clone();
        let mut gear = self.gear_for(played.as_ref()).clone();
        let mut pose = pose(
            living.walk_animation_pos,
            living.walk_animation_speed,
            entity.age,
            living.y_rot,
            living.x_rot,
            hold,
            attack,
        );
        if let Some([right, left]) = played.as_ref().and_then(Played::arms) {
            pose.right_arm = right;
            pose.left_arm = left;
        }
        if let Some(arm) = throw_of(entity.id) {
            *self.throwing_arm(&mut pose) = [arm, 0.0, 0.0];
        }
        apply(&mut model, &pose);
        apply(&mut gear, &pose);
        // `LivingEntityRenderer.submit`: turned with the body, tipped over
        // once dead, then the model's own frame (+y down, facing -z), a
        // player's 15/16 scale.
        draw.rotate_about([0.0, 1.0, 0.0], 180.0 - living.body_rot, [0.0; 3]);
        let fallen = fall(living.death_time);
        if fallen > 0.0 {
            draw.rotate_about([0.0, 0.0, 1.0], fallen, [0.0; 3]);
        }
        let scale = living.scale * 0.9375;
        draw.scale([-scale, -scale, scale]);
        draw.translate([0.0, -1.501, 0.0]);
        let tint = if living.has_red_overlay {
            0xFF_9999
        } else {
            0xFF_FFFF
        };
        self.draw_body(draw, &model, entity.id, tint)?;
        if !draw.model_part(&gear, GEAR, tint) {
            return Err(format!("no sprite {GEAR}"));
        }
        if let Some(played) = played {
            played.draw(draw, &part_poses(&model), entity.id as i32);
        }
        Ok(())
    }
}

#[cfg(feature = "animations")]
impl Person {
    /// Posed by the animations library, but for an arm that holds something
    /// (or strikes, or hands over): that one keeps the mod's own pose,
    /// straight, for what hangs from it.
    fn draw_animated(
        &self,
        entity: &EntityRenderState,
        living: mod_api::LivingRenderState,
        mut bones: [animations::BonePose; 8],
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        use animations::{Bone, BonePose};
        if matches!(self.hold, Hold::Horn | Hold::Drum) {
            let mut musicians = MUSICIANS.lock().unwrap_or_else(|e| e.into_inner());
            if !musicians.contains(&entity.id) {
                musicians.push(entity.id);
                let len = musicians.len();
                // A band at a time is plenty to remember.
                musicians.drain(..len.saturating_sub(32));
            }
        }
        let head = [living.x_rot.to_radians(), living.y_rot.to_radians()];
        let played = self.played(entity.id, head, entity.partial);
        let (hold, attack) = match played {
            Some(_) => (Hold::Baton, 0.0),
            None => (self.hold, swing_of(entity.id).unwrap_or(0.0)),
        };
        let mut own = pose(
            living.walk_animation_pos,
            living.walk_animation_speed,
            entity.age,
            living.y_rot,
            living.x_rot,
            hold,
            attack,
        );
        let striking = attack > 0.0;
        let (mut right, mut left) = match hold {
            Hold::Baton => (true, striking),
            Hold::Horn | Hold::Drum | Hold::Riot => (true, true),
            Hold::Nothing => (striking, striking),
        };
        if let Some([r, l]) = played.as_ref().and_then(Played::arms) {
            (own.right_arm, own.left_arm) = (r, l);
            (right, left) = (true, true);
        }
        if let Some(arm) = throw_of(entity.id) {
            *self.throwing_arm(&mut own) = [arm, 0.0, 0.0];
            (right, left) = (true, true);
        }
        let [x, y, z] = own.right_arm;
        if right {
            bones[Bone::RightArm as usize] = BonePose::turned(x, y, z);
        }
        let [x, y, z] = own.left_arm;
        if left {
            bones[Bone::LeftArm as usize] = BonePose::turned(x, y, z);
        }
        if striking {
            bones[Bone::Body as usize].rotation[1] = own.body;
        }
        let model = animations::person_model(&bones);
        let mut gear = self.gear_for(played.as_ref()).clone();
        let poses = animations::part_poses(&bones);
        for (name, pose) in ["head", "body", "right_arm", "left_arm"]
            .into_iter()
            .zip(0..)
        {
            if let Some(part) = gear.get_child_mut(name) {
                let p = poses[pose];
                (part.x, part.y, part.z) = (p.x, p.y, p.z);
                (part.x_rot, part.y_rot, part.z_rot) = (p.x_rot, p.y_rot, p.z_rot);
            }
        }
        draw.rotate_about([0.0, 1.0, 0.0], 180.0 - living.body_rot, [0.0; 3]);
        let scale = living.scale * 0.9375;
        draw.scale([-scale, -scale, scale]);
        draw.translate([0.0, -1.501, 0.0]);
        let tint = if living.has_red_overlay {
            0xFF_9999
        } else {
            0xFF_FFFF
        };
        self.draw_body(draw, &model, entity.id, tint)?;
        if !draw.model_part(&gear, GEAR, tint) {
            return Err(format!("no sprite {GEAR}"));
        }
        if let Some(played) = played {
            let parts = [poses[0], poses[1], poses[2], poses[3]];
            played.draw(draw, &parts, entity.id as i32);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: Hold = Hold::Baton;

    #[test]
    fn the_model_has_a_body_and_its_outer_layer() {
        let model = player_model();
        let names: Vec<_> = model.children().map(|(n, _)| n).collect();
        assert_eq!(
            names,
            [
                "head",
                "body",
                "right_arm",
                "left_arm",
                "right_leg",
                "left_leg"
            ]
        );
        let arm = model.get_child("right_arm").unwrap();
        assert_eq!((arm.x, arm.y), (-5.0, 2.0));
        assert!(arm.get_child("right_arm_outer").is_some());
        // Six faces a box.
        assert_eq!(arm.polygons.len(), 6);
    }

    #[test]
    fn the_gear_hangs_on_the_same_parts() {
        let officer = gear_model(Hold::Baton, false, false);
        let arm = officer.get_child("right_arm").unwrap();
        assert_eq!((arm.x, arm.y), (-5.0, 2.0));
        // The baton, in the hand, laid forward.
        let baton = arm.get_child("baton").unwrap();
        assert_eq!((baton.x, baton.y), (-1.0, 9.0));
        assert!((baton.x_rot + std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!(officer.get_child("body").unwrap().polygons.is_empty());
        let courier = gear_model(Hold::Nothing, true, false);
        assert_eq!(courier.get_child("body").unwrap().polygons.len(), 6);
        assert!(
            courier
                .get_child("right_arm")
                .unwrap()
                .children()
                .next()
                .is_none()
        );
        let drummer = gear_model(Hold::Drum, false, true);
        assert_eq!(drummer.get_child("head").unwrap().polygons.len(), 12);
        assert!(
            drummer
                .get_child("right_arm")
                .unwrap()
                .get_child("stick")
                .is_some()
        );
        let trumpet = gear_model(Hold::Horn, false, true);
        let horn = trumpet
            .get_child("right_arm")
            .unwrap()
            .get_child("horn")
            .unwrap();
        assert_eq!(horn.polygons.len(), 12);
    }

    #[test]
    fn standing_still_only_breathes_and_walking_swings_opposite_limbs() {
        let still = pose(0.0, 0.0, 0.0, 30.0, -10.0, B, 0.0);
        assert!((still.head[1] - 30f32.to_radians()).abs() < 1e-6);
        assert!((still.head[0] + 10f32.to_radians()).abs() < 1e-6);
        assert_eq!((still.right_leg, still.left_leg), (0.0, 0.0));
        assert!(still.right_arm[2] > 0.0 && still.left_arm[2] < 0.0);
        // The baton arm is held a little forward, an empty one hangs.
        assert!(still.right_arm[0] < -0.2);
        assert!(pose(0.0, 0.0, 0.0, 0.0, 0.0, Hold::Nothing, 0.0).right_arm[0].abs() < 0.1);
        let walking = pose(0.0, 1.0, 0.0, 0.0, 0.0, B, 0.0);
        assert!((walking.right_leg - 1.4).abs() < 1e-6);
        assert_eq!(walking.left_leg, -walking.right_leg);
        // The right arm swings with the left leg.
        assert!(walking.right_arm[0] < 0.0 && walking.left_arm[0] > 0.0);
    }

    #[test]
    fn a_blow_raises_the_arm_and_brings_it_back() {
        let rest = pose(0.0, 0.0, 0.0, 0.0, 0.0, B, 0.0);
        let mid = pose(0.0, 0.0, 0.0, 0.0, 0.0, B, 0.4);
        assert!(mid.right_arm[0] < rest.right_arm[0] - 0.8);
        assert!(mid.body != 0.0);
        let end = pose(0.0, 0.0, 0.0, 0.0, 0.0, B, 0.999);
        assert!((end.right_arm[0] - rest.right_arm[0]).abs() < 0.05);
        swung(42);
        assert!(swing_of(42).is_some_and(|f| f < 0.5));
        assert_eq!(swing_of(43), None);
    }

    #[test]
    fn a_throw_raises_the_arm_until_it_lets_go() {
        assert_eq!(throw_arm(0.0), 0.0);
        assert!(throw_arm(LETS_GO * 0.7) < -3.0);
        assert!(throw_arm(1.0) > -1.0);
        throws(44);
        assert!(throw_of(44).is_some());
        assert_eq!(throw_of(45), None);
    }

    #[test]
    fn musicians_hold_up_their_instruments_and_move_on_the_notes() {
        let horn = pose(0.0, 1.0, 0.0, 0.0, 0.0, Hold::Horn, 0.0);
        assert!(horn.right_arm[0] < -1.4 && horn.left_arm[0] < -1.2);
        let note = pose(0.0, 1.0, 0.0, 0.0, 0.0, Hold::Horn, 0.5);
        assert!(note.right_arm[0] < horn.right_arm[0]);
        assert_eq!(note.body, 0.0);
        let drum = pose(0.0, 0.0, 0.0, 0.0, 0.0, Hold::Drum, 0.0);
        let hit = pose(0.0, 0.0, 0.0, 0.0, 0.0, Hold::Drum, 0.5);
        assert!(hit.right_arm[0] < drum.right_arm[0] - 0.5);
    }

    #[test]
    fn a_jacket_takes_the_bands_colour_and_reddens_when_hit() {
        assert_eq!(tinted(0x1E3C96, 0xFF_FFFF), 0x1E3C96);
        assert_eq!(tinted(0xFF_FFFF, 0xFF_9999), 0xFF_9999);
        assert_eq!(tinted(0x00_FF00, 0xFF_9999), 0x00_9900);
        wears(77, 4, 0x1E3C96);
        assert_eq!(
            (clothes_of(77), clothes_of(78)),
            (Some((4, 0x1E3C96)), None)
        );
        let trumpet = Person::happening(vec!["a".into(), "b".into()], "trumpet");
        assert_eq!(trumpet.jackets, ["a_jacket", "b_jacket"]);
    }

    #[test]
    fn a_dead_officer_tips_over_in_a_second() {
        assert_eq!(fall(0.0), 0.0);
        assert!(fall(5.0) > 0.0 && fall(5.0) < 90.0);
        assert_eq!(fall(20.0), 90.0);
        assert_eq!(fall(40.0), 90.0);
    }

    #[test]
    fn apply_turns_the_named_parts() {
        let mut model = player_model();
        apply(&mut model, &pose(0.0, 1.0, 0.0, 45.0, 0.0, B, 0.0));
        assert!((model.get_child("right_leg").unwrap().x_rot - 1.4).abs() < 1e-6);
        assert!((model.get_child("head").unwrap().y_rot - 45f32.to_radians()).abs() < 1e-6);
    }
}
