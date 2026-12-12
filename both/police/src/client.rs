//! The client half: the officers drawn as people, a player's model with
//! one of the police skins (`assets/police/textures/entity/officer_N.png`),
//! walking and turning their heads as a player does.
use mod_api::{
    BlockEntityDrawContext, CubeDeformation, CubeListBuilder, EntityRenderState, EntityRenderer,
    LayerDefinition, MeshDefinition, ModelPart, PartPose,
};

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

/// The turns of a walking body's parts, in radians, as `HumanoidModel.setupAnim`
/// sets them: the head where it looks, arms and legs swinging with the walk,
/// the arms breathing a little.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub head: [f32; 2],
    pub right_arm: [f32; 2],
    pub left_arm: [f32; 2],
    pub right_leg: f32,
    pub left_leg: f32,
}

/// `walk_pos` and `walk_speed` are the walk cycle, `age` the ticks lived,
/// `head_yaw` and `head_pitch` the head's turn from the body in degrees.
pub fn pose(walk_pos: f32, walk_speed: f32, age: f32, head_yaw: f32, head_pitch: f32) -> Pose {
    // In f64: the server build links against an older C library.
    let swing = f64::from(walk_pos) * 0.6662;
    let speed = f64::from(walk_speed);
    let age = f64::from(age);
    let arm = swing.cos() * speed;
    let leg = swing.cos() * 1.4 * speed;
    let breathe_z = (age * 0.09).cos() * 0.05 + 0.05;
    let breathe_x = (age * 0.067).sin() * 0.05;
    Pose {
        head: [head_pitch.to_radians(), head_yaw.to_radians()],
        right_arm: [(-arm + breathe_x) as f32, breathe_z as f32],
        left_arm: [(arm - breathe_x) as f32, -breathe_z as f32],
        right_leg: leg as f32,
        left_leg: -leg as f32,
    }
}

fn apply(model: &mut ModelPart, pose: &Pose) {
    let mut set = |name: &str, x_rot: f32, y_rot: f32, z_rot: f32| {
        if let Some(part) = model.get_child_mut(name) {
            part.x_rot = x_rot;
            part.y_rot = y_rot;
            part.z_rot = z_rot;
        }
    };
    set("head", pose.head[0], pose.head[1], 0.0);
    set("right_arm", pose.right_arm[0], 0.0, pose.right_arm[1]);
    set("left_arm", pose.left_arm[0], 0.0, pose.left_arm[1]);
    set("right_leg", pose.right_leg, 0.0, 0.0);
    set("left_leg", pose.left_leg, 0.0, 0.0);
}

/// Draws every officer of one type with that type's skin.
pub struct Officer {
    pub sprite: String,
    pub model: ModelPart,
}

impl EntityRenderer for Officer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(living) = entity.living else {
            return Ok(());
        };
        let mut model = self.model.clone();
        let pose = pose(
            living.walk_animation_pos,
            living.walk_animation_speed,
            entity.age,
            living.y_rot,
            living.x_rot,
        );
        apply(&mut model, &pose);
        // `LivingEntityRenderer.submit`: turned with the body, then the model's
        // own frame (+y down, facing -z), a player's 15/16 scale.
        draw.rotate_about([0.0, 1.0, 0.0], 180.0 - living.body_rot, [0.0; 3]);
        let scale = living.scale * 0.9375;
        draw.scale([-scale, -scale, scale]);
        draw.translate([0.0, -1.501, 0.0]);
        let tint = if living.has_red_overlay {
            0xFF_9999
        } else {
            0xFF_FFFF
        };
        if draw.model_part(&model, &self.sprite, tint) {
            Ok(())
        } else {
            // The type then draws as its template does, until resources reload.
            Err(format!("no sprite {}", self.sprite))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn standing_still_only_breathes_and_walking_swings_opposite_limbs() {
        let still = pose(0.0, 0.0, 0.0, 30.0, -10.0);
        assert!((still.head[1] - 30f32.to_radians()).abs() < 1e-6);
        assert!((still.head[0] + 10f32.to_radians()).abs() < 1e-6);
        assert_eq!((still.right_leg, still.left_leg), (0.0, 0.0));
        assert!(still.right_arm[1] > 0.0 && still.left_arm[1] < 0.0);
        let walking = pose(0.0, 1.0, 0.0, 0.0, 0.0);
        assert!((walking.right_leg - 1.4).abs() < 1e-6);
        assert_eq!(walking.left_leg, -walking.right_leg);
        // The right arm swings with the left leg.
        assert!(walking.right_arm[0] < 0.0 && walking.left_arm[0] > 0.0);
    }

    #[test]
    fn apply_turns_the_named_parts() {
        let mut model = player_model();
        apply(&mut model, &pose(0.0, 1.0, 0.0, 45.0, 0.0));
        assert!((model.get_child("right_leg").unwrap().x_rot - 1.4).abs() < 1e-6);
        assert!((model.get_child("head").unwrap().y_rot - 45f32.to_radians()).abs() < 1e-6);
    }
}
