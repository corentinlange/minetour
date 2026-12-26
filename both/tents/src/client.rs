//! The client's side: the tent springing open and standing, the bag spinning
//! in the air, and its tooltip.
use crate::bag;
use crate::flight::THROW;
use crate::keys;
use crate::opening::{self, Pose};
use crate::shape::{self, Face, Paint};
use crate::site::{Facing, Part, Side, Site};
use mod_api::{
    BlockEntityDrawContext, BlockEntitySubmitEvent, BlockState, ClientHost, Compound,
    EntityRenderState, EntityRenderer, Holder, ItemDisplayContext, ItemStack, Tag, Text,
};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

fn faces() -> &'static [Face] {
    static FACES: OnceLock<Vec<Face>> = OnceLock::new();
    FACES.get_or_init(shape::tent)
}

/// `colour` seen through the cloth.
fn dimmed(colour: u32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |all, shift| {
        all | ((colour >> shift & 0xFF) * 5 / 8) << shift
    })
}

/// Its box around the first block, wide enough for the pegs and the bounce.
pub fn bounds(facing: Facing) -> [f32; 6] {
    let [x, y, z] = middle(facing);
    [
        x - 1.6,
        y - 0.1,
        z - 1.6,
        x + 1.6,
        y + shape::TOP * 1.4,
        z + 1.6,
    ]
}

/// The middle of the tent's floor, from its first block's corner.
fn middle(facing: Facing) -> [f32; 3] {
    let site = Site::around([0; 3], facing, Part::Foot, Side::Left);
    site.centre().map(|c| c as f32)
}

pub fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let facing = facing(host, event.state);
    let data = &event.entity.nbt;
    let Some(Tag::Compound(item)) = data.get(&"item".into()) else {
        return;
    };
    let patch = bag::saved_patch(item);
    let colour = bag::colour(patch);
    let draw = &mut *event.draw;
    let age = match data.get(&"opened".into()) {
        Some(Tag::Long(opened)) => (draw.game_time() - opened) as f32 + draw.partial(),
        _ => opening::TICKS,
    };
    let pose = opening::pose(age);

    draw.push();
    draw.translate(middle(facing));
    draw.rotate_about([0.0, 1.0, 0.0], -facing.yaw() - pose.turn, [0.0; 3]);
    if age < opening::HELD {
        draw_bag(draw, colour, 0.0);
    } else {
        draw_tent(draw, colour, pose);
        if let Some(owner) = bag::owner(patch) {
            draw_name(draw, &owner.name, pose);
        }
    }
    draw.pop();
    if age >= opening::TICKS {
        draw.keep();
    }
}

pub fn facing(host: &dyn ClientHost, state: BlockState) -> Facing {
    let state = host.block_state_string(state);
    state
        .and_then(|state| facing_in(&state))
        .unwrap_or(Facing::South)
}

/// The facing in a state written out, `tents:open_tent[facing=east,...]`.
fn facing_in(state: &str) -> Option<Facing> {
    let (_, rest) = state.split_once("facing=")?;
    Facing::parse(rest.split([',', ']']).next()?)
}

fn draw_tent(draw: &mut dyn BlockEntityDrawContext, colour: u32, pose: Pose) {
    let lining = dimmed(colour);
    let Pose { across, height, .. } = pose;
    for face in faces() {
        let corners = face
            .corners
            .map(|[x, y, z]| [x * across, y * height, z * across]);
        let tint = match face.paint {
            Paint::Dyed => colour,
            Paint::Lining => lining,
            Paint::Plain | Paint::Bright => 0xFF_FFFF,
        };
        draw.unlit(face.paint == Paint::Bright);
        draw.quad(face.sprite.id(), corners, face.uv, tint);
    }
    draw.unlit(false);
}

/// The owner's name, sewn over the door.
fn draw_name(draw: &mut dyn BlockEntityDrawContext, name: &str, pose: Pose) {
    const SIZE: f32 = 1.0 / 100.0;
    let text = Text::literal(name);
    let Ok(width) = draw.text_width(&text) else {
        return;
    };
    // A long name shrinks to what the arch leaves it.
    let size = SIZE.min(0.8 / width.max(1.0));
    draw.push();
    draw.translate([0.0, 0.965 * pose.height, -1.012 * pose.across]);
    draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
    draw.scale([size, -size, size]);
    let _ = draw.text(&text, [-width / 2.0, 0.0], 0xF4_F0E4, false, None);
    draw.pop();
}

/// The bag lying flat at the pose's origin, turned by `spin` degrees.
fn draw_bag(draw: &mut dyn BlockEntityDrawContext, colour: u32, spin: f32) {
    let Some(mut bag) = keys().and_then(|k| ItemStack::new(k.item, 1)) else {
        return;
    };
    let dyed = Compound::from([("minecraft:dyed_color".into(), Tag::Int(colour as i32))]);
    if bag.apply_components(&dyed).is_err() {
        return;
    }
    draw.push();
    draw.translate([0.0, 0.06, 0.0]);
    draw.rotate_about([0.0, 1.0, 0.0], spin, [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0; 3]);
    draw.item(&bag, ItemDisplayContext::Fixed, None, 0);
    draw.pop();
}

/// A bag in the air drawn lately: its colour, once the server has told it,
/// and the ticks since it was last drawn.
#[derive(Default)]
struct Seen {
    colour: Option<u32>,
    idle: u32,
}

/// A renderer can't read what the server keeps on an entity; the client's
/// tick can, and leaves it here.
static SEEN: Mutex<BTreeMap<u32, Seen>> = Mutex::new(BTreeMap::new());

fn seen() -> MutexGuard<'static, BTreeMap<u32, Seen>> {
    SEEN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn tick(host: &mut dyn ClientHost) {
    let mut seen = seen();
    seen.retain(|_, bag| {
        bag.idle += 1;
        bag.idle < 40
    });
    for (id, bag) in seen.iter_mut().filter(|(_, bag)| bag.colour.is_none()) {
        let throw = THROW.get_existing(host, Holder::Entity(*id));
        bag.colour = throw.ok().flatten().map(|throw| throw.colour);
    }
}

/// The bag in the air, spinning flat like a disc.
pub struct Flying;

/// Degrees a tick.
const SPIN: f32 = 38.0;

impl EntityRenderer for Flying {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let known = {
            let mut seen = seen();
            let bag = seen.entry(entity.id).or_default();
            bag.idle = 0;
            bag.colour
        };
        let colour = match known {
            Some(colour) => colour,
            // Better not there for a tick than green before red.
            None if entity.age < 10.0 => return Ok(()),
            None => bag::GREEN,
        };
        draw.push();
        // Tipped a little, for its face to be seen from the thrower's eyes.
        draw.rotate_about([0.0, 1.0, 0.0], -entity.yaw, [0.0; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], -18.0, [0.0; 3]);
        draw_bag(draw, colour, entity.age * SPIN);
        draw.pop();
        Ok(())
    }
}

pub fn tooltip(stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    if keys().is_none_or(|k| stack.item() != k.item) {
        return;
    }
    let mut line = |text: &str, colour: &str| {
        let mut text = Text::literal(text);
        text.style.color = Some(colour.to_owned());
        lines.push((text, u32::MAX));
    };
    if let Some(owner) = bag::owner(bag::patch(stack)) {
        line(&format!("Tente de {}", owner.name), "gold");
    }
    line("Clic droit : la lancer, elle s'ouvre où elle tombe", "gray");
    line("Deux places pour la nuit", "gray");
    line("Ne change pas ton point de réapparition", "gray");
    line("Accroupi + clic droit à main nue : la replier", "dark_gray");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_facing_is_read_from_the_state() {
        let state = "tents:open_tent[facing=east,occupied=false,part=foot,side=left]";
        assert_eq!(facing_in(state), Some(Facing::East));
        assert_eq!(facing_in("tents:open_tent"), None);
    }

    #[test]
    fn the_box_holds_the_four_blocks() {
        for facing in Facing::ALL {
            let site = Site::around([0; 3], facing, Part::Foot, Side::Left);
            let bounds = bounds(facing);
            for cell in site.cells() {
                for i in [0, 2] {
                    assert!(bounds[i] <= cell[i] as f32);
                    assert!(bounds[i + 3] >= cell[i] as f32 + 1.0);
                }
            }
        }
    }

    #[test]
    fn the_lining_is_darker() {
        assert_eq!(dimmed(0xFF_8000), 0x9F_5000);
    }
}
