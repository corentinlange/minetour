//! Drawing the vehicles: their boxes (`shapes`, written with their textures
//! by `scripts/dessiner-vehicules.py`), the body tinted with its colour and
//! leaning on its springs above the wheels (`ride::Sway`), the lights lit
//! with the engine (the tail lights brighter when braking), the wheels
//! turning and steering, the steering wheel, the doors opening. The seats
//! draw nothing.
use crate::client::{self, Look};
use crate::far;
use crate::kind::Kind;
use crate::ride;
use crate::shapes::{Cuboid, Opening, Shape};
use mod_api::{
    BlockEntityDrawContext, CubeListBuilder, EntityRenderState, EntityRenderer, LayerDefinition,
    MeshDefinition, ModelPart, PartPose,
};
use std::sync::OnceLock;

/// Full light, block and sky.
const BRIGHT: u32 = 0xF0F0;

struct Model {
    paint: ModelPart,
    trim: ModelPart,
    head_lights: ModelPart,
    tail_lights: ModelPart,
    doors: Vec<ModelPart>,
    wheel: ModelPart,
    steering: ModelPart,
}

fn part(shape: &Shape, cuboids: &[&Cuboid]) -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let mut cubes = CubeListBuilder::create();
    for c in cuboids {
        cubes = cubes
            .tex_offs(c.uv[0], c.uv[1])
            .add_box_faces(c.origin, c.size, c.faces);
    }
    mesh.add_or_replace_child(root, "boxes", cubes, PartPose::ZERO);
    let [w, h] = shape.texture_size;
    LayerDefinition::create(mesh, w, h).bake_root()
}

fn build(shape: &Shape) -> Model {
    let all = |cs: &'static [Cuboid]| cs.iter().collect::<Vec<_>>();
    Model {
        paint: part(shape, &all(shape.paint)),
        trim: part(shape, &all(shape.trim)),
        head_lights: part(shape, &all(shape.head_lights)),
        tail_lights: part(shape, &all(shape.tail_lights)),
        doors: shape
            .doors
            .iter()
            .map(|d| part(shape, &all(d.parts)))
            .collect(),
        wheel: part(shape, &[&shape.wheel]),
        steering: part(shape, &[&shape.steering]),
    }
}

fn model(kind: Kind) -> &'static Model {
    static CAR: OnceLock<Model> = OnceLock::new();
    static MINIBUS: OnceLock<Model> = OnceLock::new();
    let cell = match kind {
        Kind::Car => &CAR,
        Kind::Minibus => &MINIBUS,
    };
    cell.get_or_init(|| build(kind.spec().shape))
}

/// Texels to blocks.
fn blocks(at: [f32; 3]) -> [f32; 3] {
    at.map(|c| c / 16.0)
}

pub struct VehicleRenderer(pub Kind);

impl EntityRenderer for VehicleRenderer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        far::drawn(entity.id);
        let spec = self.0.spec();
        let shape = spec.shape;
        let model = model(self.0);
        let look = client::look(entity.id).unwrap_or_else(|| Look::new(spec.color));
        // From here: x to the vehicle's left, y up, z forward, in blocks.
        // The game gives its yaw (and its place) at the frame's partial tick.
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -entity.yaw, [0.0; 3]);

        // The body on its springs, about the middle of its axles; the
        // wheels stay on the ground.
        let sway = look.sway_before.lerp(look.sway, entity.partial);
        let axles = blocks([0.0, shape.wheels[0].0[1], 0.0]);
        draw.push();
        draw.translate([0.0, sway.lift, 0.0]);
        draw.rotate_about([1.0, 0.0, 0.0], -sway.pitch, axles);
        draw.rotate_about([0.0, 0.0, 1.0], -sway.roll, axles);

        // The model's own frame: y down, its front towards -z.
        draw.push();
        draw.scale([1.0, -1.0, -1.0]);
        draw.model_part(&model.paint, shape.texture, look.color);
        draw.model_part(&model.trim, shape.texture, 0xFFFFFF);
        let light = draw.light();
        if look.lit {
            draw.set_light(BRIGHT);
        }
        draw.model_part(&model.head_lights, shape.texture, 0xFFFFFF);
        // Tail lights: dim when lit, bright when braking.
        let tail = match (look.brake, look.lit) {
            (true, _) => 0xFFFFFF,
            (false, true) => 0xA0A0A0,
            (false, false) => 0xFFFFFF,
        };
        if look.brake {
            draw.set_light(BRIGHT);
        }
        draw.model_part(&model.tail_lights, shape.texture, tail);
        draw.set_light(light);
        draw.pop();

        for (i, (door, part)) in shape.doors.iter().zip(&model.doors).enumerate() {
            let open = if i < client::DOORS {
                look.door(i, entity.partial)
            } else {
                0.0
            };
            draw.push();
            draw.translate(blocks(door.hinge));
            match door.opening {
                // The back edge out to its side, about the front edge.
                Opening::Swing(side) => {
                    draw.rotate_about([0.0, 1.0, 0.0], -side * 65.0 * open, [0.0; 3]);
                }
                // Out a little, then back along the side.
                Opening::Slide(side) => {
                    let out = (open * 4.0).min(1.0) * 1.5 / 16.0;
                    let back = ((open - 0.25) / 0.75).max(0.0) * 15.0 / 16.0;
                    draw.translate([side * out, 0.0, -back]);
                }
                // Up about the top edge.
                Opening::Lift => {
                    draw.rotate_about([1.0, 0.0, 0.0], 80.0 * open, [0.0; 3]);
                }
            }
            draw.scale([1.0, -1.0, -1.0]);
            draw.model_part(part, shape.texture, look.color);
            draw.pop();
        }

        let steer = look.steer_at(entity.partial);
        draw.push();
        draw.translate(blocks(shape.steering_at));
        draw.rotate_about([0.0, 0.0, 1.0], -steer * ride::STEERING_RATIO, [0.0; 3]);
        draw.scale([1.0, -1.0, -1.0]);
        draw.model_part(&model.steering, shape.texture, 0xFFFFFF);
        draw.pop();
        draw.pop();

        let spin = look.wheel - look.wheel_step * (1.0 - entity.partial);
        for (at, steers) in shape.wheels {
            draw.push();
            draw.translate(blocks(*at));
            if *steers {
                draw.rotate_about([0.0, 1.0, 0.0], steer, [0.0; 3]);
            }
            draw.rotate_about([1.0, 0.0, 0.0], spin, [0.0; 3]);
            draw.scale([1.0, -1.0, -1.0]);
            draw.model_part(&model.wheel, shape.texture, 0xFFFFFF);
            draw.pop();
        }

        draw.pop();
        Ok(())
    }
}

/// The invisible seats.
pub struct Nothing;

impl EntityRenderer for Nothing {
    fn submit(
        &self,
        _: &EntityRenderState,
        _: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every box fits on its texture, and every model has its parts.
    #[test]
    fn the_boxes_fit_their_textures() {
        for kind in Kind::ALL {
            let shape = kind.spec().shape;
            let [w, h] = shape.texture_size;
            let mut all: Vec<&Cuboid> = shape
                .paint
                .iter()
                .chain(shape.trim)
                .chain(shape.head_lights)
                .chain(shape.tail_lights)
                .chain(shape.doors.iter().flat_map(|d| d.parts))
                .collect();
            all.push(&shape.wheel);
            all.push(&shape.steering);
            for c in all {
                let [x, y, z] = c.size;
                let (nw, nh) = (2.0 * (z + x), z + y);
                assert!(c.uv[0] as f32 + nw <= w as f32, "{kind:?}: {:?}", c.uv);
                assert!(c.uv[1] as f32 + nh <= h as f32, "{kind:?}: {:?}", c.uv);
            }
            assert_eq!(shape.wheels.len(), 4);
            let m = build(shape);
            assert!(!m.paint.children().next().unwrap().1.polygons.is_empty());
            assert!(!m.wheel.children().next().unwrap().1.polygons.is_empty());
        }
    }

    /// The bodies the physics knows match what is drawn.
    #[test]
    fn the_bodies_match_the_drawings() {
        for kind in Kind::ALL {
            let spec = kind.spec();
            let mut top = 0.0f32;
            let mut long = 0.0f32;
            for c in spec.shape.paint {
                top = top.max(-c.origin[1]);
                long = long
                    .max((c.origin[2] + c.size[2]).abs())
                    .max(c.origin[2].abs());
            }
            assert!(
                (f64::from(top) / 16.0 - spec.body.height).abs() < 0.1,
                "{kind:?} height"
            );
            assert!(
                f64::from(long) / 16.0 * 2.0 <= spec.body.length + 1e-9,
                "{kind:?} length"
            );
        }
    }
}
