//! The client's Fanfareball: drawn as a brass ball (three crossed boxes, so
//! its edges are cut off) girt with a red braid, a small trumpet bell
//! standing out of one side (`fanfareball.png`, drawn by
//! `scripts/dessiner-fanfareball.py`). In the air it spins end over end; on
//! the ground, catching a band, it drops, waits for the band to shrink into
//! it and wobbles `ball::WOBBLES` times, on the capture's timeline (its age
//! is the ticks since the hit). And its tooltip.
use crate::ball;
use crate::balls;
use mod_api::{
    BlockEntityDrawContext, CubeListBuilder, EntityRenderState, EntityRenderer, ItemStack,
    LayerDefinition, MeshDefinition, ModelPart, PartPose, Text,
};
use std::sync::OnceLock;

/// The ball's texture, 64 by 32.
pub const SPRITE: &str = "police:entity/fanfareball";
/// The model is 8 texels across; drawn this much of its size.
const SIZE: f32 = 0.75;
/// Its radius in blocks, drawn.
const RADIUS: f32 = 4.0 / 16.0 * SIZE;
/// How fast it spins in the air, in degrees a tick.
const SPIN: f32 = 40.0;
/// Caught, it falls from this high (blocks) in this many ticks.
const DROP: f32 = 0.8;
const DROP_TICKS: f32 = 6.0;

/// Three boxes crossed, each 8 long one way and 6 the others, and the bell
/// in front (-z), on the texture's net (each box's at its corner).
fn model() -> &'static ModelPart {
    static MODEL: OnceLock<ModelPart> = OnceLock::new();
    MODEL.get_or_init(|| {
        let mut mesh = MeshDefinition::new();
        let root = mesh.root();
        let boxes = CubeListBuilder::create()
            .tex_offs(0, 0)
            .add_box([-4.0, -3.0, -3.0], [8.0, 6.0, 6.0])
            .tex_offs(28, 0)
            .add_box([-3.0, -4.0, -3.0], [6.0, 8.0, 6.0])
            .tex_offs(0, 14)
            .add_box([-3.0, -3.0, -4.0], [6.0, 6.0, 8.0])
            .tex_offs(28, 14)
            .add_box([-2.0, -2.0, -5.0], [4.0, 4.0, 1.0]);
        mesh.add_or_replace_child(root, "ball", boxes, PartPose::ZERO);
        LayerDefinition::create(mesh, 64, 32).bake_root()
    })
}

/// Draws the model at the pose's origin, its middle there.
fn draw_ball(draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
    let scale = SIZE;
    // The model's frame: y down; texels to blocks is the model's own sixteenth.
    draw.scale([scale, -scale, -scale]);
    if draw.model_part(model(), SPRITE, 0xFF_FFFF) {
        Ok(())
    } else {
        Err(format!("no sprite {SPRITE}"))
    }
}

/// A ball in the air: spinning end over end, the way it flies.
pub struct Flying;

impl EntityRenderer for Flying {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        draw.push();
        // A snowball's box is a quarter block: the ball in its middle.
        draw.translate([0.0, 0.125, 0.0]);
        draw.rotate_about([0.0, 1.0, 0.0], -entity.yaw, [0.0; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], entity.age * SPIN, [0.0; 3]);
        let drawn = draw_ball(draw);
        draw.pop();
        drawn
    }
}

/// A ball on the ground, catching a band: it drops, then wobbles.
pub struct Landed;

impl EntityRenderer for Landed {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let age = entity.age;
        let fall = (age / DROP_TICKS).min(1.0);
        let height = DROP * (1.0 - fall * fall);
        draw.push();
        draw.translate([0.0, RADIUS + height, 0.0]);
        // Rocking on the point it rests on.
        draw.rotate_about([0.0, 0.0, 1.0], ball::wobble(age), [0.0, -RADIUS, 0.0]);
        // Turning a little as it takes the band in, its bell up a bit.
        let turn = (age.min(ball::SHRINK_TICKS as f32) * 9.0).min(180.0);
        draw.rotate_about([0.0, 1.0, 0.0], 30.0 + turn, [0.0; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], -20.0, [0.0; 3]);
        let drawn = draw_ball(draw);
        draw.pop();
        drawn
    }
}

/// The ball's tooltip: what it holds, and how to use it.
pub fn tooltip(stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    if !balls::is_ball(stack) {
        return;
    }
    let line = |text: &str, color: &str| {
        let mut line = Text::literal(text);
        line.style.color = Some(color.to_owned());
        (line, u32::MAX)
    };
    match balls::fanfare_of(stack) {
        Some(fanfare) => {
            lines.push(line(&fanfare.label(), "gold"));
            lines.push(line("Clic droit : la lancer, la fanfare joue", "dark_gray"));
            lines.push(line(
                "Clic droit sur un de ses musiciens : la rappeler",
                "dark_gray",
            ));
        }
        None => {
            lines.push(line("Vide", "gray"));
            lines.push(line(
                "Lance-la sur la fanfare du happening que tu as appelée",
                "dark_gray",
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bell's front (its face furthest towards -z) is on the texels
    /// `scripts/dessiner-fanfareball.py` draws its opening on, and every face
    /// is within the 64 by 32 texture.
    #[test]
    fn the_bells_mouth_is_where_the_texture_draws_it() {
        let (_, ball) = model().children().next().expect("the ball");
        assert_eq!(ball.polygons.len(), 4 * 6);
        let front = ball
            .polygons
            .iter()
            .filter(|p| p.normal[2] < -0.5)
            .min_by(|a, b| a.vertices[0].pos[2].total_cmp(&b.vertices[0].pos[2]))
            .expect("a front face");
        assert_eq!(front.vertices[0].pos[2], -5.0);
        let u = front.vertices.iter().map(|v| v.u * 64.0);
        let v = front.vertices.iter().map(|v| v.v * 32.0);
        let (u_min, u_max) = (u.clone().fold(f32::MAX, f32::min), u.fold(0.0, f32::max));
        let (v_min, v_max) = (v.clone().fold(f32::MAX, f32::min), v.fold(0.0, f32::max));
        assert_eq!([u_min, v_min, u_max, v_max], [29.0, 15.0, 33.0, 19.0]);
        for polygon in &ball.polygons {
            for vertex in &polygon.vertices {
                assert!((0.0..=1.0).contains(&vertex.u) && (0.0..=1.0).contains(&vertex.v));
            }
        }
    }
}
