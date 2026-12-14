//! The vehicles the game leaves out, drawn again as copies of their parts'
//! models (`models.rs`).
//!
//! The game draws a vehicle as the mob it is made from, a cat: it leaves it
//! out once that cat's little box is off the screen, even with the rest of
//! the vehicle on it, and past the distance it draws a cat at (60 blocks at
//! a render distance of 12). Our renderer notes each vehicle it is asked to
//! draw (`drawn`); after it, in `submit_custom_geometry`, the ones left out
//! up to `FAR` blocks away are drawn here, where the game culls each copy
//! with its own bounds.
use crate::client::Look;
use crate::kind::{Kind, TRACKING};
use crate::models::{CENTRE, Part, SCALE};
use crate::ride;
use crate::shapes::Opening;
use mod_api::{
    ClientHost, Identifier, LightCoords, ModelInstance, ModelRef, Overlay, WorldDrawContext,
};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// How far away a vehicle left out is drawn again, in blocks: as far as it
/// is sent.
pub const FAR: f64 = TRACKING;

/// The vehicles the game drew this frame.
static DRAWN: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
/// The parts' models, from the last resource load.
static MODELS: Mutex<Option<HashMap<(Kind, Part), ModelRef>>> = Mutex::new(None);

/// Our renderer drew `vehicle` this frame.
pub fn drawn(vehicle: u32) {
    let mut drawn = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
    drawn.get_or_insert_with(HashSet::new).insert(vehicle);
}

/// The vehicles drawn since the last call: once a frame.
pub fn take_drawn() -> HashSet<u32> {
    let mut drawn = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
    drawn.take().unwrap_or_default()
}

/// The models to bake, for `standalone_models`.
pub fn model_ids() -> Vec<String> {
    let mut ids = Vec::new();
    for kind in Kind::ALL {
        for part in Part::all(kind.spec().shape) {
            ids.push(part.id(kind));
        }
    }
    ids
}

/// `model_baking_completed`: the models, baked again.
pub fn resolve(host: &dyn ClientHost) {
    let mut models = HashMap::new();
    for kind in Kind::ALL {
        for part in Part::all(kind.spec().shape) {
            let id = part.id(kind);
            let found = Identifier::parse(&id)
                .ok()
                .and_then(|id| host.render_assets().model(&id).ok());
            match found {
                Some(model) => {
                    models.insert((kind, part), model);
                }
                None => log::warn!("vehicles: no model {id}"),
            }
        }
    }
    *MODELS.lock().unwrap_or_else(|e| e.into_inner()) = Some(models);
}

/// A vehicle to draw: where it is at this frame, its heading and its look.
pub struct Far {
    pub kind: Kind,
    pub at: [f64; 3],
    pub yaw: f32,
    pub look: Look,
    pub light: LightCoords,
    pub partial: f32,
}

/// Draws `vehicles`, each part's copies in one batch.
pub fn draw(vehicles: &[Far], draw: &mut dyn WorldDrawContext) {
    if vehicles.is_empty() {
        return;
    }
    let models = MODELS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(models) = models.as_ref() else {
        return;
    };
    let mut batches: HashMap<ModelRef, Vec<ModelInstance>> = HashMap::new();
    for v in vehicles {
        for (part, transform, tint, light) in copies(v) {
            let Some(model) = models.get(&(v.kind, part)) else {
                continue;
            };
            let copy = ModelInstance::new(v.at, flat(transform), tint, light, Overlay::NONE);
            batches.entry(*model).or_default().push(copy);
        }
    }
    for (model, copies) in batches {
        if let Err(e) = draw.draw_model_instances(model, &copies) {
            log::debug!("vehicles: copies refused: {e:?}");
        }
    }
}

/// Each part of `v`: how it is placed from the vehicle's feet, its tint and
/// its light. As `render.rs` draws them.
fn copies(v: &Far) -> Vec<(Part, Affine, u32, LightCoords)> {
    let shape = v.kind.spec().shape;
    let look = &v.look;
    let lit = |on: bool| {
        if on {
            LightCoords::FULL_BRIGHT
        } else {
            v.light
        }
    };
    let paint = 0xFF00_0000 | look.color;
    let mut out = Vec::new();

    let heading = rotate([0.0, 1.0, 0.0], -v.yaw, [0.0; 3]);
    // The body on its springs, about the middle of its axles.
    let sway = look.sway_before.lerp(look.sway, v.partial);
    let axles = blocks([0.0, shape.wheels[0].0[1], 0.0]);
    let body = heading
        .then(translate([0.0, sway.lift, 0.0]))
        .then(rotate([1.0, 0.0, 0.0], -sway.pitch, axles))
        .then(rotate([0.0, 0.0, 1.0], -sway.roll, axles));
    let model = body.then(from_model());
    out.push((Part::Paint, model, paint, v.light));
    out.push((Part::Trim, model, WHITE, v.light));
    out.push((Part::HeadLights, model, WHITE, lit(look.lit)));
    let tail = if look.lit && !look.brake {
        0xFFA0_A0A0
    } else {
        WHITE
    };
    out.push((Part::TailLights, model, tail, lit(look.brake)));

    for (i, door) in shape.doors.iter().enumerate() {
        let open = if i < crate::client::DOORS {
            look.door(i, v.partial)
        } else {
            0.0
        };
        let at = body.then(translate(blocks(door.hinge)));
        let moved = match door.opening {
            Opening::Swing(side) => at.then(rotate([0.0, 1.0, 0.0], -side * 65.0 * open, [0.0; 3])),
            Opening::Slide(side) => {
                let out = (open * 4.0).min(1.0) * 1.5 / 16.0;
                let back = ((open - 0.25) / 0.75).max(0.0) * 15.0 / 16.0;
                at.then(translate([side * out, 0.0, -back]))
            }
            Opening::Lift => at.then(rotate([1.0, 0.0, 0.0], 80.0 * open, [0.0; 3])),
        };
        out.push((Part::Door(i), moved.then(from_model()), paint, v.light));
    }

    let steer = look.steer_at(v.partial);
    let steering = body.then(translate(blocks(shape.steering_at))).then(rotate(
        [0.0, 0.0, 1.0],
        -steer * ride::STEERING_RATIO,
        [0.0; 3],
    ));
    out.push((Part::Steering, steering.then(from_model()), WHITE, v.light));

    let spin = look.wheel - look.wheel_step * (1.0 - v.partial);
    for (at, steers) in shape.wheels {
        let mut wheel = heading.then(translate(blocks(*at)));
        if *steers {
            wheel = wheel.then(rotate([0.0, 1.0, 0.0], steer, [0.0; 3]));
        }
        let wheel = wheel.then(rotate([1.0, 0.0, 0.0], spin, [0.0; 3]));
        out.push((Part::Wheel, wheel.then(from_model()), WHITE, v.light));
    }
    out
}

const WHITE: u32 = 0xFFFF_FFFF;

/// Texels to blocks.
fn blocks(at: [f32; 3]) -> [f32; 3] {
    at.map(|c| c / 16.0)
}

/// An affine map: three rows of a 3×4 matrix.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Affine([[f32; 4]; 3]);

impl Affine {
    /// This map after `inner`: `inner` applies first, as a pose stack's
    /// later steps do.
    fn then(self, inner: Affine) -> Affine {
        let (a, b) = (self.0, inner.0);
        Affine(std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                let sum = (0..3).map(|k| a[r][k] * b[k][c]).sum::<f32>();
                if c == 3 { sum + a[r][3] } else { sum }
            })
        }))
    }

    #[cfg(test)]
    fn apply(self, p: [f32; 3]) -> [f32; 3] {
        self.0
            .map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3])
    }
}

fn flat(a: Affine) -> [f32; 12] {
    let r = a.0;
    std::array::from_fn(|i| r[i / 4][i % 4])
}

fn translate(by: [f32; 3]) -> Affine {
    Affine(std::array::from_fn(|r| {
        std::array::from_fn(|c| match c {
            3 => by[r],
            _ if c == r => 1.0,
            _ => 0.0,
        })
    }))
}

/// Turned `degrees` about `axis` (of length 1) through `pivot`,
/// anticlockwise seen from the axis' end: as the draw context's
/// `rotate_about`.
fn rotate(axis: [f32; 3], degrees: f32, pivot: [f32; 3]) -> Affine {
    let (s, c) = degrees.to_radians().sin_cos();
    let [x, y, z] = axis;
    let t = 1.0 - c;
    let m = [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ];
    let turn = Affine(std::array::from_fn(|r| {
        std::array::from_fn(|col| if col == 3 { 0.0 } else { m[r][col] })
    }));
    translate(pivot)
        .then(turn)
        .then(translate(pivot.map(|p| -p)))
}

/// A model's frame (blocks, its origin at 8 8 8 sixteenths, half size) to
/// the part's (blocks).
fn from_model() -> Affine {
    let k = 1.0 / SCALE;
    let shift = -CENTRE / 16.0 * k;
    let mut a = translate([shift; 3]);
    for (r, row) in a.0.iter_mut().enumerate() {
        row[r] = k;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    /// The vehicle's frame turns into the world as the seats' does.
    #[test]
    fn the_heading_turns_as_the_seats_do() {
        for yaw in [0.0_f32, 30.0, 90.0, -135.0] {
            let heading = rotate([0.0, 1.0, 0.0], -yaw, [0.0; 3]);
            for p in [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.3, 0.5, -2.0]] {
                let seat = crate::seats::to_world(p.map(f64::from), f64::from(yaw));
                assert!(
                    close(heading.apply(p), seat.map(|c| c as f32)),
                    "{yaw} {p:?}"
                );
            }
        }
    }

    /// A model's point lands where the part's texel is, from the part's
    /// origin.
    #[test]
    fn a_model_is_drawn_twice_its_size_about_its_centre() {
        let m = from_model();
        assert!(close(m.apply([0.5; 3]), [0.0; 3]));
        // 16 texels right of the centre: 8 sixteenths in the model, a block.
        assert!(close(m.apply([1.0, 0.5, 0.5]), [1.0, 0.0, 0.0]));
    }

    #[test]
    fn steps_apply_innermost_first() {
        let a = translate([1.0, 0.0, 0.0]).then(rotate([0.0, 0.0, 1.0], 90.0, [0.0; 3]));
        // Turned first: x becomes y, then moved along x.
        assert!(close(a.apply([1.0, 0.0, 0.0]), [1.0, 1.0, 0.0]));
        let pivot = rotate([0.0, 1.0, 0.0], 180.0, [1.0, 0.0, 0.0]);
        assert!(close(pivot.apply([0.0; 3]), [2.0, 0.0, 0.0]));
    }

    #[test]
    fn every_part_has_its_model() {
        let ids = model_ids();
        for kind in Kind::ALL {
            let shape = kind.spec().shape;
            let v = Far {
                kind,
                at: [0.0; 3],
                yaw: 0.0,
                look: Look::new(0),
                light: LightCoords::FULL_BRIGHT,
                partial: 0.0,
            };
            let parts = copies(&v);
            assert_eq!(parts.len(), 4 + shape.doors.len() + 1 + shape.wheels.len());
            for (part, ..) in parts {
                assert!(ids.contains(&part.id(kind)));
            }
        }
    }
}
