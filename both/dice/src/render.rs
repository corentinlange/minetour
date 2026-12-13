//! Drawing a die: a cube of ivory, tinted with its body colour, and its pips
//! over it, tinted with theirs, turned as the server turned it.
use crate::client;
use crate::colors::{self, Paint};
use crate::orient;
use crate::physics::HALF;
use mod_api::{
    BlockEntityDrawContext, CubeDeformation, CubeListBuilder, EntityRenderState, EntityRenderer,
    LayerDefinition, MeshDefinition, ModelPart, PartPose,
};
use std::sync::OnceLock;

/// The die's body: faces of one colour, the texels' own shading showing through.
pub const BODY: &str = "dice:entity/die";
/// The pips, white on nothing, to be tinted.
pub const PIPS: &str = "dice:entity/die_pips";

/// The model is a cube of 16 texels, each face a 16 by 16 square of a 64 by
/// 32 texture; drawn scaled to a quarter of a block.
const CUBE: f32 = 16.0;

struct Model {
    body: ModelPart,
    pips: ModelPart,
}

fn cube(grow: f32) -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let boxes = CubeListBuilder::create().tex_offs(0, 0).add_box_with(
        [-CUBE / 2.0; 3],
        [CUBE; 3],
        CubeDeformation::new(grow),
    );
    mesh.add_or_replace_child(root, "cube", boxes, PartPose::ZERO);
    LayerDefinition::create(mesh, 64, 32).bake_root()
}

fn model() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| Model {
        body: cube(0.0),
        // A hair out, so the pips never fight the body for the same depth.
        pips: cube(0.12),
    })
}

pub struct DieRenderer;

impl EntityRenderer for DieRenderer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let look = client::look(entity.id);
        let paint = look.map_or_else(Paint::default, |l| l.paint);
        let rot = look.map_or(orient::IDENTITY, |l| l.rot(entity.partial));
        let [x, y, z] = look.map_or([0.0; 3], |l| l.lag(entity.partial));
        let model = model();
        // The entity's origin is under the die: up to its centre, turned as it lies.
        draw.push();
        draw.translate([x, y + HALF as f32, z]);
        let (axis, degrees) = axis_angle(rot);
        draw.rotate_about(axis, degrees, [0.0; 3]);
        // The model's own frame: y down, its front towards -z; a quarter of a block.
        let size = (2.0 * HALF) as f32;
        draw.scale([size, -size, -size]);
        draw.model_part(&model.body, BODY, colors::body_rgb(paint.back));
        draw.model_part(&model.pips, PIPS, colors::pips_rgb(paint.pips));
        draw.pop();
        Ok(())
    }
}

/// A turn as an axis and an angle in degrees.
pub fn axis_angle(q: orient::Quat) -> ([f32; 3], f32) {
    let q = if q.w < 0.0 {
        orient::Quat::new(-q.w, -q.x, -q.y, -q.z)
    } else {
        q
    };
    let s = (q.x * q.x + q.y * q.y + q.z * q.z).sqrt();
    if s < 1e-9 {
        return ([0.0, 1.0, 0.0], 0.0);
    }
    let angle = 2.0 * s.atan2(q.w);
    (
        [(q.x / s) as f32, (q.y / s) as f32, (q.z / s) as f32],
        angle.to_degrees() as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use orient::Quat;

    #[test]
    fn the_axis_and_angle_turn_what_the_quaternion_turns() {
        let q = Quat::about([1.0, 2.0, -1.0], 1.1).normalized();
        let (axis, degrees) = axis_angle(q);
        let back = Quat::about(axis.map(f64::from), f64::from(degrees).to_radians());
        assert!(q.dot(back).abs() > 1.0 - 1e-5);
        assert_eq!(axis_angle(orient::IDENTITY).1, 0.0);
        // The same turn with the opposite sign of the quaternion.
        let flipped = Quat::new(-q.w, -q.x, -q.y, -q.z);
        let (a2, d2) = axis_angle(flipped);
        assert!((d2 - degrees).abs() < 1e-3 && a2 == axis);
    }

    /// The faces of the model are where `scripts/dessiner-des.py` draws their
    /// pips: seen from outside, after the frame's flip of y and z that the
    /// renderer applies, the top (+y) is the first cell of the texture and so on.
    #[test]
    fn each_face_of_the_cube_is_on_the_cell_that_draws_its_number() {
        let part = cube(0.0);
        let (_, cube) = part.children().next().expect("a cube");
        assert_eq!(cube.polygons.len(), 6);
        // The cells of the 64 by 32 texture: top-left corner of each number.
        let cell = |n: u8| match n {
            1 => [16.0, 0.0],
            6 => [32.0, 0.0],
            4 => [0.0, 16.0],
            2 => [16.0, 16.0],
            3 => [32.0, 16.0],
            _ => [48.0, 16.0],
        };
        for polygon in &cube.polygons {
            // The normal after the renderer's flip: y and z reversed.
            let n = polygon.normal;
            let world = [n[0], -n[1], -n[2]];
            let number = orient::FACES
                .iter()
                .find(|(_, axis)| (0..3).all(|i| (axis[i] as f32 - world[i]).abs() < 1e-4))
                .expect("a face of the die")
                .0;
            let [u0, v0] = cell(number);
            let (mut u_min, mut v_min) = (f32::MAX, f32::MAX);
            for v in &polygon.vertices {
                u_min = u_min.min(v.u * 64.0);
                v_min = v_min.min(v.v * 32.0);
            }
            assert!(
                (u_min - u0).abs() < 1e-3 && (v_min - v0).abs() < 1e-3,
                "face {number}: starts at ({u_min}, {v_min}), its cell is ({u0}, {v0})"
            );
        }
    }
}
