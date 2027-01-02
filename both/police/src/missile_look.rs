//! The client's side of what officers throw: a smoke canister (a grey
//! cylinder with an orange band, spinning in the air, lying on the ground),
//! a stone, both drawn by `scripts/dessiner-fumigene.py`, and the fog of
//! someone in the smoke, grey instead of blindness's black.
use mod_api::{
    BlockEntityDrawContext, ClientHost, CubeListBuilder, EntityRenderState, EntityRenderer,
    LayerDefinition, MeshDefinition, ModelPart, PartPose,
};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Both, on a texture of 32 by 32.
pub const SPRITE: &str = "police:entity/missiles";
/// Degrees a tick, in the air.
const SPIN: f32 = 31.0;
/// The canister's radius, in blocks.
const RADIUS: f32 = 1.5 / 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Canister,
    /// The canister on the ground.
    Lying,
    Stone,
}

/// Two boxes crossed for a round canister, 7 long, its cap on top; two for a
/// stone. Each at its corner of the texture.
fn model(stone: bool) -> &'static ModelPart {
    static CANISTER: OnceLock<ModelPart> = OnceLock::new();
    static STONE: OnceLock<ModelPart> = OnceLock::new();
    let bake = |boxes: CubeListBuilder| {
        let mut mesh = MeshDefinition::new();
        let root = mesh.root();
        mesh.add_or_replace_child(root, "missile", boxes, PartPose::ZERO);
        LayerDefinition::create(mesh, 32, 32).bake_root()
    };
    if stone {
        STONE.get_or_init(|| {
            bake(
                CubeListBuilder::create()
                    .tex_offs(0, 20)
                    .add_box([-2.0, -1.0, -1.5], [4.0, 2.0, 3.0])
                    .tex_offs(14, 20)
                    .add_box([-1.5, -1.5, -1.0], [3.0, 3.0, 2.0]),
            )
        })
    } else {
        CANISTER.get_or_init(|| {
            bake(
                CubeListBuilder::create()
                    .tex_offs(0, 0)
                    .add_box([-1.5, -3.5, -1.0], [3.0, 7.0, 2.0])
                    .tex_offs(10, 0)
                    .add_box([-1.0, -3.5, -1.5], [2.0, 7.0, 3.0])
                    .tex_offs(0, 12)
                    .add_box([-0.5, -5.0, -0.5], [1.0, 2.0, 1.0]),
            )
        })
    }
}

pub struct Missile(pub Look);

impl EntityRenderer for Missile {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        draw.push();
        if self.0 == Look::Lying {
            // Each its own way.
            let way = (entity.id % 8) as f32 * 45.0;
            draw.translate([0.0, RADIUS, 0.0]);
            draw.rotate_about([0.0, 1.0, 0.0], way, [0.0; 3]);
            draw.rotate_about([0.0, 0.0, 1.0], 90.0, [0.0; 3]);
        } else {
            // A snowball's box is a quarter block: in its middle.
            draw.translate([0.0, 0.125, 0.0]);
            draw.rotate_about([0.0, 1.0, 0.0], -entity.yaw, [0.0; 3]);
            draw.rotate_about([1.0, 0.0, 0.0], entity.age * SPIN, [0.0; 3]);
        }
        // The model's frame: y down.
        draw.scale([1.0, -1.0, -1.0]);
        let drawn = draw.model_part(model(self.0 == Look::Stone), SPRITE, 0xFF_FFFF);
        draw.pop();
        if drawn {
            Ok(())
        } else {
            Err(format!("no sprite {SPRITE}"))
        }
    }
}

/// The server says so each half second: out of the smoke after this long.
const STILL_IN: Duration = Duration::from_millis(1500);
/// How long the smoke takes to close in.
const CLOSES: f32 = 0.5;
/// The smoke's grey by day, and how much of it is left at night.
const GREY: [f32; 3] = [0.72, 0.73, 0.74];
const NIGHT: f32 = 0.18;

/// Since when the player has been in the smoke, and the last they heard of it.
static IN_SMOKE: Mutex<Option<(Instant, Instant)>> = Mutex::new(None);

/// The server says the player is in the smoke.
pub fn smoked() {
    let now = Instant::now();
    let mut smoke = IN_SMOKE.lock().unwrap_or_else(|e| e.into_inner());
    let since = smoke
        .filter(|(_, last)| now.duration_since(*last) < STILL_IN)
        .map_or(now, |(since, _)| since);
    *smoke = Some((since, now));
}

/// How light the sky is at `time` of the day, 0 to 1.
fn light(time: i64) -> f32 {
    let hour = time.rem_euclid(24000) as f32;
    // Night falls from 12000 to 13500, and lifts from 22500 on.
    let dusk = ((13500.0 - hour) / 1500.0).clamp(0.0, 1.0);
    let dawn = ((hour - 22500.0) / 1500.0).clamp(0.0, 1.0);
    dusk.max(dawn)
}

/// The fog's colour for someone in the smoke.
pub fn fog(host: &dyn ClientHost, rgb: &mut [f32; 3]) {
    let Some((since, last)) = *IN_SMOKE.lock().unwrap_or_else(|e| e.into_inner()) else {
        return;
    };
    let gone = last.elapsed();
    if gone >= STILL_IN {
        return;
    }
    let time = host
        .local_player()
        .and_then(|p| p.level(host))
        .and_then(|l| l.day_time(host))
        .unwrap_or(6000);
    let bright = NIGHT + (1.0 - NIGHT) * light(time);
    let closing = (since.elapsed().as_secs_f32() / CLOSES).min(1.0);
    // Blindness lifts in its last second, and the grey with it.
    let left = (STILL_IN - gone).as_secs_f32().min(1.0);
    let part = closing * left;
    for (c, grey) in rgb.iter_mut().zip(GREY) {
        *c += (grey * bright - *c) * part;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke_is_dark_at_night() {
        assert_eq!((light(6000), light(18000)), (1.0, 0.0));
        assert_eq!(light(24000 * 3 + 12750), 0.5);
    }

    #[test]
    fn every_face_is_on_the_texture() {
        for (stone, boxes) in [(false, 3), (true, 2)] {
            let (_, part) = model(stone).children().next().expect("the model");
            assert_eq!(part.polygons.len(), boxes * 6);
            let mut corners = part.polygons.iter().flat_map(|p| p.vertices.iter());
            assert!(corners.all(|v| (0.0..=1.0).contains(&v.u) && (0.0..=1.0).contains(&v.v)));
        }
    }
}
