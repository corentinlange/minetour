//! The client half: the shopkeepers drawn as players are, each with a skin
//! of their own, their hands moving a little as they talk. With the
//! animations mod they are posed its way.
use mod_api::{
    BlockEntityDrawContext, CubeDeformation, CubeListBuilder, EntityRenderState, EntityRenderer,
    LayerDefinition, LivingRenderState, MeshDefinition, ModelPart, PartPose,
};
use std::sync::atomic::{AtomicBool, Ordering};

static ANIMATED: AtomicBool = AtomicBool::new(false);

/// The animations mod is there.
#[cfg_attr(not(feature = "animations"), allow(dead_code))]
pub fn animate() {
    ANIMATED.store(true, Ordering::Relaxed);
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

/// Standing at the counter: a breath, a hand that rises now and then to
/// make a point, each at their own time.
fn pose(model: &mut ModelPart, living: &LivingRenderState, id: u32, age: f32) {
    let t = (age + (id % 97) as f32 * 7.0) * 0.08;
    let breath = (age * 0.067).sin() * 0.05;
    let talking = if (t * 0.21).sin() > 0.3 { 1.0 } else { 0.0 };
    let raised = talking * (0.4 + 0.3 * (t * 2.3).sin().max(0.0));
    let mut set = |name: &str, r: [f32; 3]| {
        if let Some(part) = model.get_child_mut(name) {
            (part.x_rot, part.y_rot, part.z_rot) = (r[0], r[1], r[2]);
        }
    };
    let head = [living.x_rot.to_radians(), living.y_rot.to_radians(), 0.0];
    set("head", head);
    set("right_arm", [breath - raised, 0.0, 0.05]);
    set("left_arm", [-breath, 0.0, -0.05]);
}

pub struct Person {
    skin: String,
    model: ModelPart,
}

impl Person {
    pub fn new(who: &str) -> Self {
        Self {
            skin: format!("hub:entity/{who}"),
            model: player_model(),
        }
    }

    fn model(&self, entity: &EntityRenderState, living: &LivingRenderState) -> ModelPart {
        #[cfg(feature = "animations")]
        if ANIMATED.load(Ordering::Relaxed)
            && let Some(bones) = animations::person_pose(entity)
        {
            return animations::person_model(&bones);
        }
        let mut model = self.model.clone();
        pose(&mut model, living, entity.id, entity.age);
        model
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
        let model = self.model(entity, &living);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0 - living.body_rot, [0.0; 3]);
        let scale = living.scale * 0.9375;
        draw.scale([-scale, -scale, scale]);
        draw.translate([0.0, -1.501, 0.0]);
        if draw.model_part(&model, &self.skin, 0xFFFFFF) {
            Ok(())
        } else {
            Err(format!("no sprite {}", self.skin))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_person_has_every_limb() {
        assert_eq!(player_model().children().count(), 6);
    }

    #[test]
    fn everyone_has_a_skin_and_a_type() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for k in &crate::shops::KEEPERS {
            for file in [
                format!("assets/hub/textures/entity/{}.png", k.who),
                format!("data/hub/horizon/entity_type/{}.json", k.who),
            ] {
                assert!(root.join(&file).is_file(), "{file}");
            }
        }
    }
}
