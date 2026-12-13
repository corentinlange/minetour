//! The skeleton the animations pose, and the layers that pose it.
//!
//! The game's model frame: texels, +x the player's left, +y down, -z the
//! front. Turns in radians about z, then y, then x, as `ModelPart` has them.
use std::sync::{Mutex, MutexGuard};

/// A part of the player's model, or one of the two joints above them:
/// `Torso` turns the upper body (head, body, arms) about the hips, the head
/// keeping its own turn; `Root` moves and turns the whole player about the
/// feet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bone {
    Head,
    Body,
    RightArm,
    LeftArm,
    RightLeg,
    LeftLeg,
    Torso,
    Root,
}

impl Bone {
    pub const ALL: [Bone; 8] = [
        Bone::Head,
        Bone::Body,
        Bone::RightArm,
        Bone::LeftArm,
        Bone::RightLeg,
        Bone::LeftLeg,
        Bone::Torso,
        Bone::Root,
    ];
    /// The six parts the model draws.
    pub const PARTS: [Bone; 6] = [
        Bone::Head,
        Bone::Body,
        Bone::RightArm,
        Bone::LeftArm,
        Bone::RightLeg,
        Bone::LeftLeg,
    ];

    pub fn mirrored(self) -> Bone {
        match self {
            Bone::RightArm => Bone::LeftArm,
            Bone::LeftArm => Bone::RightArm,
            Bone::RightLeg => Bone::LeftLeg,
            Bone::LeftLeg => Bone::RightLeg,
            other => other,
        }
    }
}

/// One bone's pose. `rotation` replaces the part's turn; `offset` moves it
/// from where it stands at rest; `bend` folds an arm or a leg at its middle,
/// positive taking the lower half back (a knee), negative forward (an elbow).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BonePose {
    pub rotation: [f32; 3],
    pub offset: [f32; 3],
    pub bend: f32,
}

impl BonePose {
    pub fn turned(x: f32, y: f32, z: f32) -> Self {
        Self {
            rotation: [x, y, z],
            ..Self::default()
        }
    }

    pub fn lerp(self, to: BonePose, t: f32) -> BonePose {
        let mix = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
        BonePose {
            rotation: mix(self.rotation, to.rotation),
            offset: mix(self.offset, to.offset),
            bend: self.bend + (to.bend - self.bend) * t,
        }
    }
}

/// What a layer poses: the bones it sets, the others left as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bones {
    bones: [Option<BonePose>; 8],
}

impl Bones {
    pub fn set(&mut self, bone: Bone, pose: BonePose) {
        self.bones[bone as usize] = Some(pose);
    }

    pub fn get(&self, bone: Bone) -> Option<BonePose> {
        self.bones[bone as usize]
    }

    /// `t` of the way from these bones to `to`'s, each turn the short way
    /// round (a dancer turned all the way round faces as one who isn't); a
    /// bone only one of them sets is taken as it is.
    pub(crate) fn blend(&self, to: &Bones, t: f32) -> Bones {
        let mut out = *self;
        for (mine, theirs) in out.bones.iter_mut().zip(to.bones) {
            *mine = match (*mine, theirs) {
                (Some(a), Some(mut b)) => {
                    for (to, from) in b.rotation.iter_mut().zip(a.rotation) {
                        let tau = std::f32::consts::TAU;
                        *to = from + (*to - from + tau / 2.0).rem_euclid(tau) - tau / 2.0;
                    }
                    Some(a.lerp(b, t))
                }
                (a, b) => a.or(b),
            };
        }
        out
    }
}

/// What a layer knows of the entity it poses, this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct State {
    pub entity: u32,
    /// A player (not a mod's person).
    pub player: bool,
    /// Ticks lived, with the partial tick.
    pub ticks: f32,
    /// Horizontal speed, in blocks a tick (walking 0.22, sprinting 0.28).
    pub speed: f32,
    /// How the speed changes, in blocks a tick per tick: positive starting,
    /// negative stopping.
    pub accel: f32,
    /// How fast the body turns, in radians a tick, positive to its left.
    pub turn: f32,
    /// The walk's phase, in radians: a whole turn is two steps, the right
    /// foot ahead at 0. It goes on with the distance walked, one turn every
    /// [`stride`] blocks, so feet that swing to it don't slide.
    pub step: f32,
    pub on_ground: bool,
    /// 0 on the ground, toward 1 a while after leaving it.
    pub air: f32,
    /// Vertical speed, in blocks a tick, up positive.
    pub rise: f32,
    pub crouching: bool,
    pub riding: bool,
    /// Something in the right arm's hand, in the left arm's.
    pub holding: [bool; 2],
    /// The head's turn from the body and its pitch (down positive), radians.
    pub look: [f32; 2],
}

/// The length of a whole walk cycle (two steps) at `speed`: longer strides
/// for a run, as people take them.
pub fn stride(speed: f32) -> f32 {
    let run = ((speed - 0.12) / 0.16).clamp(0.0, 1.0);
    1.4 + run * 1.0
}

/// A procedural animation, asked every frame for every person drawn.
/// `pose` writes the bones it moves and answers how much of it shows (0 to
/// 1); only the bones of `bones` are taken. Layers stack by `priority`, the
/// highest on top.
#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub id: &'static str,
    pub priority: i32,
    pub bones: &'static [Bone],
    pub pose: fn(&State, &mut Bones) -> f32,
}

static LAYERS: Mutex<Vec<Layer>> = Mutex::new(Vec::new());

pub fn layers() -> MutexGuard<'static, Vec<Layer>> {
    LAYERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Adds `layer`, in place of one with the same id.
pub fn add_layer(layer: Layer) {
    let mut layers = layers();
    layers.retain(|l| l.id != layer.id);
    layers.push(layer);
    layers.sort_by_key(|l| l.priority);
}

/// Where a part stands at rest, in texels.
pub fn rest(bone: Bone, slim: bool) -> [f32; 3] {
    let shoulder = if slim { 2.5 } else { 2.0 };
    match bone {
        Bone::RightArm => [-5.0, shoulder, 0.0],
        Bone::LeftArm => [5.0, shoulder, 0.0],
        Bone::RightLeg => [-1.9, 12.0, 0.0],
        Bone::LeftLeg => [1.9, 12.0, 0.0],
        Bone::Torso => [0.0, 12.0, 0.0],
        Bone::Root => [0.0, 24.0, 0.0],
        Bone::Head | Bone::Body => [0.0; 3],
    }
}

/// One layer's say this frame.
pub struct Laid<'a> {
    pub priority: i32,
    pub bones: &'a [Bone],
    pub pose: Bones,
    pub weight: f32,
    /// A clip's head turns add to where the player looks.
    pub head_adds: bool,
}

/// The bones after every layer, lowest priority first, over `base`; and
/// which of them a layer moved.
pub fn mix(base: [BonePose; 8], mut laid: Vec<Laid>) -> ([BonePose; 8], [bool; 8]) {
    laid.sort_by_key(|l| l.priority);
    let mut out = base;
    let mut moved = [false; 8];
    for l in laid.iter().filter(|l| l.weight > 0.0) {
        for bone in l.bones {
            let Some(mut pose) = l.pose.get(*bone) else {
                continue;
            };
            let i = *bone as usize;
            if l.head_adds && *bone == Bone::Head {
                for (r, now) in pose.rotation.iter_mut().zip(out[i].rotation) {
                    *r += now;
                }
            }
            out[i] = out[i].lerp(pose, l.weight.min(1.0));
            moved[i] = true;
        }
    }
    (out, moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laid(priority: i32, bone: Bone, x: f32, weight: f32) -> Laid<'static> {
        let mut pose = Bones::default();
        pose.set(bone, BonePose::turned(x, 0.0, 0.0));
        Laid {
            priority,
            bones: &Bone::ALL,
            pose,
            weight,
            head_adds: false,
        }
    }

    #[test]
    fn layers_stack_by_priority_and_weight() {
        let base = [BonePose::default(); 8];
        let (out, moved) = mix(
            base,
            vec![
                laid(10, Bone::RightArm, 2.0, 0.5),
                laid(0, Bone::RightArm, 1.0, 1.0),
            ],
        );
        // 1, then half way to 2.
        assert_eq!(out[Bone::RightArm as usize].rotation[0], 1.5);
        assert!(moved[Bone::RightArm as usize] && !moved[Bone::Head as usize]);
    }

    #[test]
    fn a_mask_keeps_bones_out_and_clips_add_to_the_look() {
        let mut base = [BonePose::default(); 8];
        base[Bone::Head as usize].rotation[0] = 0.5;
        let mut masked = laid(0, Bone::LeftLeg, 1.0, 1.0);
        masked.bones = &[Bone::Head];
        let mut head = laid(1, Bone::Head, 0.25, 1.0);
        head.head_adds = true;
        let (out, moved) = mix(base, vec![masked, head]);
        assert!(!moved[Bone::LeftLeg as usize]);
        assert_eq!(out[Bone::Head as usize].rotation[0], 0.75);
    }

    #[test]
    fn a_layer_of_the_same_id_is_replaced() {
        fn none(_: &State, _: &mut Bones) -> f32 {
            0.0
        }
        let layer = Layer {
            id: "test:a",
            priority: 3,
            bones: &[],
            pose: none,
        };
        add_layer(layer);
        add_layer(Layer {
            priority: 7,
            ..layer
        });
        let found: Vec<_> = layers()
            .iter()
            .filter(|l| l.id == "test:a")
            .map(|l| l.priority)
            .collect();
        assert_eq!(found, [7]);
    }

    #[test]
    fn strides_grow_with_speed() {
        assert!(stride(0.1) < stride(0.22) && stride(0.22) < stride(0.3));
    }
}
