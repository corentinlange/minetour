//! A person's shape, for the shadow a projector casts of them: the boxes
//! of their head, body, arms and legs, with their skin's outer layer and
//! cape, posed as the game drew them, and what they hold, an instrument
//! worn on the chest by its own model's boxes. Each box ends up in the
//! world by its eight corners.
//!
//! The parts are the game's humanoid model's (`PartPose`): a pivot in
//! texels of the model's frame (+x the person's left, +y down, -z ahead)
//! and turns in radians about x, then y, then z. The model stands as
//! `LivingEntityRenderer` stands it: turned with the body, flipped, a
//! player's 15/16, its feet 1.501 blocks below its origin.

use mod_api::serde_json::{self, Value};
use std::sync::Arc;

/// A part as the game posed it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Part {
    /// Its pivot, in texels.
    pub at: [f32; 3],
    /// About x, y and z, in radians.
    pub turn: [f32; 3],
}

/// The parts, in this order: head, body, right arm, left arm, right leg,
/// left leg.
pub const BODY: usize = 1;
pub const RIGHT_ARM: usize = 2;
pub const LEFT_ARM: usize = 3;
pub const RIGHT_LEG: usize = 4;
pub const LEFT_LEG: usize = 5;

/// Each part's box about its pivot, in texels (a player's, wide arms):
/// head, body, right arm, left arm, right leg, left leg.
const BOXES: [[f32; 6]; 6] = [
    [-4.0, -8.0, -4.0, 4.0, 0.0, 4.0],
    [-4.0, 0.0, -2.0, 4.0, 12.0, 2.0],
    [-3.0, -2.0, -2.0, 1.0, 10.0, 2.0],
    [-1.0, -2.0, -2.0, 3.0, 10.0, 2.0],
    [-2.0, 0.0, -2.0, 2.0, 12.0, 2.0],
    [-2.0, 0.0, -2.0, 2.0, 12.0, 2.0],
];

/// A slim skin's arms, three texels wide.
const SLIM_ARMS: [[f32; 6]; 2] = [
    [-2.0, -2.0, -2.0, 1.0, 10.0, 2.0],
    [-1.0, -2.0, -2.0, 2.0, 10.0, 2.0],
];

/// How much larger than its part the skin's outer layer is, in texels on
/// each side: the hat, then the jacket, the sleeves and the trousers.
const HAT: f32 = 0.5;
const OUTER: f32 = 0.25;

/// The cape, about the body's pivot, hanging a little back.
const CAPE: [f32; 6] = [-5.0, 0.0, 2.0, 5.0, 16.0, 3.0];
const CAPE_TILT: f32 = 0.1;

/// How far a person's body trails their look, at most, in degrees.
const BODY_TRAILS: f32 = 50.0;

/// A box, or a turned one, by its eight corners.
pub type Corners = [[f32; 3]; 8];

/// The instruments worn on the chest whenever they are held in the main
/// hand: their items, and the models drawn there.
const WORN: [(&str, &str); 3] = [
    (
        "instruments:sousaphone",
        "instruments:models/item/sousaphone_3d.json",
    ),
    (
        "instruments:bass_drum",
        "instruments:models/item/bass_drum_3d.json",
    ),
    (
        "instruments:snare_drum",
        "instruments:models/item/snare_drum_3d.json",
    ),
];

/// What a person holds, as their shadow shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Held {
    /// Worn on the chest: its model's boxes, in the item's texels.
    Worn(Arc<Vec<Corners>>),
    /// In a hand: a cube this many texels across.
    Hand { left: bool, size: f32 },
}

/// The model of the instrument worn on the chest when the item `id` is
/// held in the main hand; None for anything else. Its qualities
/// (`sousaphone_epic`) have the same shape.
pub fn worn_model(id: &str, main: bool) -> Option<&'static str> {
    let qualities = ["", "_uncommon", "_rare", "_epic", "_legendary"];
    let (_, model) = WORN.iter().find(|(item, _)| {
        id.strip_prefix(item)
            .is_some_and(|rest| qualities.contains(&rest))
    })?;
    main.then_some(*model)
}

/// What the item `id` held in a hand looks like in a shadow, when it isn't
/// worn: a cube in the hand, larger for an instrument.
pub fn in_hand(id: &str, main: bool) -> Held {
    let size = if id.starts_with("instruments:") {
        10.0
    } else {
        6.0
    };
    Held::Hand { left: !main, size }
}

fn numbers<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let a = v.as_array().filter(|a| a.len() == N)?;
    let mut out = [0.0; N];
    for (o, n) in out.iter_mut().zip(a) {
        *o = n.as_f64()? as f32;
    }
    Some(out)
}

fn about(axis: usize, degrees: f32) -> [[f32; 3]; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    match axis {
        0 => [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]],
        1 => [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]],
        _ => [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
    }
}

fn times(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

/// An element's turn about its origin: about one axis by `angle`, or by
/// `x`, then `y`, then `z`; `rescale` stretches it back across the turn,
/// as the game does.
fn element_turn(rotation: &Value) -> Option<([[f32; 3]; 3], [f32; 3])> {
    let origin = numbers::<3>(&rotation["origin"])?;
    let mut m = if let Some(axis) = rotation["axis"].as_str() {
        let axis = ["x", "y", "z"].iter().position(|a| *a == axis)?;
        about(axis, rotation["angle"].as_f64()? as f32)
    } else {
        let angle = |k: &str| rotation[k].as_f64().unwrap_or(0.0) as f32;
        times(
            about(2, angle("z")),
            times(about(1, angle("y")), about(0, angle("x"))),
        )
    };
    if rotation["rescale"].as_bool() == Some(true) {
        for j in 0..3 {
            let most = (0..3).map(|i| m[i][j].abs()).fold(0.0, f32::max);
            if most > 1e-6 {
                for row in &mut m {
                    row[j] /= most;
                }
            }
        }
    }
    Some((m, origin))
}

/// The boxes of an item model's `elements`, each by its corners in the
/// model's texels, turned as the model turns them.
pub fn model_boxes(json: &str) -> Vec<Corners> {
    let Ok(model) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let Some(elements) = model["elements"].as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in elements {
        let (Some(from), Some(to)) = (numbers::<3>(&e["from"]), numbers::<3>(&e["to"])) else {
            continue;
        };
        let mut c = corners(&[from[0], from[1], from[2], to[0], to[1], to[2]], 1.0);
        if let Some((m, o)) = element_turn(&e["rotation"]) {
            for p in &mut c {
                let d = [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
                *p = std::array::from_fn(|i| o[i] + (0..3).map(|k| m[i][k] * d[k]).sum::<f32>());
            }
        }
        out.push(c);
    }
    out
}

/// A part as the animations mod drew it, placed in the world
/// (`animations::DrawnPart`): its box from its pivot in texels, an arm's or
/// a leg's lower half folded about x at its joint, and the way from the
/// part's frame (texels) to the world (blocks).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placed {
    pub from: [f32; 3],
    pub size: [f32; 3],
    pub bend: f32,
    pub joint: [f32; 2],
    pub to_world: [[f64; 4]; 3],
}

impl Placed {
    /// Point `p` of the part (texels from its pivot) in the world: below
    /// the joint folded by the bend, on it by half, as the model folds it.
    pub fn point(&self, p: [f32; 3]) -> [f64; 3] {
        let [jy, jz] = self.joint;
        let angle = if self.bend == 0.0 || p[1] < jy - 1e-3 {
            0.0
        } else if p[1] > jy + 1e-3 {
            self.bend
        } else {
            self.bend / 2.0
        };
        let (sin, cos) = angle.sin_cos();
        let (y, z) = (p[1] - jy, p[2] - jz);
        let p = if angle == 0.0 {
            p
        } else {
            [p[0], jy + y * cos - z * sin, jz + y * sin + z * cos]
        };
        self.to_world.map(|r| {
            r[0] * f64::from(p[0]) + r[1] * f64::from(p[1]) + r[2] * f64::from(p[2]) + r[3]
        })
    }
}

/// A person to cast a shadow of.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    /// Where their feet are.
    pub feet: [f64; 3],
    /// Which way their body faces, in degrees (0 is south, 90 west).
    pub yaw: f32,
    /// The model's scale: a player's 15/16.
    pub scale: f32,
    pub parts: [Part; 6],
    /// What their skin shows: arms three texels wide, the outer layer of
    /// each part (hat, jacket, sleeves, trousers), a cape.
    pub skin: Skin,
    pub held: Vec<Held>,
    /// Their parts as the animations mod drew them, in the world, when it
    /// did: in place of `parts`, `feet`, `yaw` and `scale`.
    pub placed: Option<[Placed; 6]>,
}

/// What a person's skin adds to their shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    pub slim: bool,
    pub outer: [bool; 6],
    pub cape: bool,
}

impl Default for Skin {
    /// Wide arms, the outer layer shown (the game's own choice), no cape.
    fn default() -> Skin {
        Skin {
            slim: false,
            outer: [true; 6],
            cape: false,
        }
    }
}

/// A box in the world, by its eight corners.
pub type Solid = [[f64; 3]; 8];

/// A player's model's scale.
pub const PLAYER_SCALE: f32 = 0.9375;

/// The parts of a person standing still, arms down, their head turned
/// `head` (pitch, then yaw from the body, in radians), as the game's
/// humanoid model poses them, crouching or not.
pub fn rest(head: [f32; 2], crouching: bool) -> [Part; 6] {
    let part = |at: [f32; 3], x: f32| Part {
        at,
        turn: [x, 0.0, 0.0],
    };
    if crouching {
        [
            Part {
                at: [0.0, 4.2, 0.0],
                turn: [head[0], head[1], 0.0],
            },
            part([0.0, 3.2, 0.0], 0.5),
            part([-5.0, 5.2, 0.0], 0.4),
            part([5.0, 5.2, 0.0], 0.4),
            part([-1.9, 12.2, 4.0], 0.0),
            part([1.9, 12.2, 4.0], 0.0),
        ]
    } else {
        [
            Part {
                at: [0.0; 3],
                turn: [head[0], head[1], 0.0],
            },
            part([0.0; 3], 0.0),
            part([-5.0, 2.0, 0.0], 0.0),
            part([5.0, 2.0, 0.0], 0.0),
            part([-1.9, 12.0, 0.0], 0.0),
            part([1.9, 12.0, 0.0], 0.0),
        ]
    }
}

/// The arms and legs of a person walking, swung as the game's humanoid
/// model swings them: `phase` how far they walked, `speed` 0 to 1.
pub fn walking(parts: &mut [Part; 6], phase: f32, speed: f32) {
    let swing = (phase * 0.6662).cos();
    parts[RIGHT_ARM].turn[0] -= swing * speed;
    parts[LEFT_ARM].turn[0] += swing * speed;
    parts[RIGHT_LEG].turn[0] += swing * 1.4 * speed;
    parts[LEFT_LEG].turn[0] -= swing * 1.4 * speed;
}

/// A body's yaw a tick on (degrees), after a look turned to `look`, as the
/// game turns a person's body: towards the look while they walk, and never
/// more than 50 degrees from it.
pub fn body_follows(body: f32, look: f32, walking: bool) -> f32 {
    let mut off = (look - body + 180.0).rem_euclid(360.0) - 180.0;
    if walking {
        off *= 0.7;
    }
    look - off.clamp(-BODY_TRAILS, BODY_TRAILS)
}

fn turned(p: [f32; 3], turn: [f32; 3]) -> [f32; 3] {
    let [mut x, mut y, mut z] = p;
    let (s, c) = turn[0].sin_cos();
    (y, z) = (y * c - z * s, y * s + z * c);
    let (s, c) = turn[1].sin_cos();
    (x, z) = (x * c + z * s, -x * s + z * c);
    let (s, c) = turn[2].sin_cos();
    (x, y) = (x * c - y * s, x * s + y * c);
    [x, y, z]
}

/// Point `p` of a part, in blocks from its pivot, in the model's frame.
fn on_part(part: &Part, p: [f32; 3]) -> [f32; 3] {
    let t = turned(p, part.turn);
    [0, 1, 2].map(|i| part.at[i] / 16.0 + t[i])
}

/// The eight corners of box `b` (texels, or blocks with `unit` 1).
fn corners(b: &[f32; 6], unit: f32) -> [[f32; 3]; 8] {
    std::array::from_fn(|i| {
        [0, 1, 2].map(|k| {
            let high = i & (1 << k) != 0;
            b[if high { k + 3 } else { k }] / unit
        })
    })
}

impl Person {
    /// A point of the model's frame, in blocks, in the world.
    fn world(&self, m: [f32; 3]) -> [f64; 3] {
        let s = self.scale;
        let [x, y, z] = [-m[0] * s, -(m[1] - 1.501) * s, m[2] * s];
        let (sin, cos) = (180.0 - self.yaw).to_radians().sin_cos();
        let (x, z) = (x * cos + z * sin, -x * sin + z * cos);
        [
            self.feet[0] + f64::from(x),
            self.feet[1] + f64::from(y),
            self.feet[2] + f64::from(z),
        ]
    }

    /// Point `p` of part `i` (texels from its pivot), in the world: as
    /// placed when it was drawn, or from the part's pose.
    fn at(&self, i: usize, p: [f32; 3]) -> [f64; 3] {
        match &self.placed {
            Some(placed) => placed[i].point(p),
            None => self.world(on_part(&self.parts[i], p.map(|v| v / 16.0))),
        }
    }

    /// Their boxes in the world: each part, larger by its outer layer (an
    /// arm or a leg bent in two halves), their cape, then what they hold.
    pub fn solids(&self) -> Vec<Solid> {
        let mut out = Vec::new();
        for i in 0..6 {
            let (mut b, bend) = match &self.placed {
                Some(placed) => {
                    let p = &placed[i];
                    let [x, y, z] = p.from;
                    let [w, h, d] = p.size;
                    (
                        [x, y, z, x + w, y + h, z + d],
                        (p.bend != 0.0).then_some(p.joint[0]),
                    )
                }
                None if self.skin.slim && (i == RIGHT_ARM || i == LEFT_ARM) => {
                    (SLIM_ARMS[i - RIGHT_ARM], None)
                }
                None => (BOXES[i], None),
            };
            if self.skin.outer[i] {
                let grow = if i == 0 { HAT } else { OUTER };
                for (k, v) in b.iter_mut().enumerate() {
                    *v += if k < 3 { -grow } else { grow };
                }
            }
            let halves = match bend {
                Some(joint) => {
                    let mut upper = b;
                    let mut lower = b;
                    upper[4] = joint;
                    lower[1] = joint;
                    vec![upper, lower]
                }
                None => vec![b],
            };
            for b in halves {
                out.push(corners(&b, 1.0).map(|p| self.at(i, p)));
            }
        }
        if self.skin.cape {
            let on_body = |p| self.at(BODY, turned(p, [CAPE_TILT, 0.0, 0.0]));
            out.push(corners(&CAPE, 1.0).map(on_body));
        }
        for held in &self.held {
            match held {
                Held::Worn(boxes) => {
                    // On the chest, as the instruments mod hangs it: two
                    // texels ahead of the body, the item turned half round
                    // about x, its centre there.
                    let to_body = |q: [f32; 3]| self.at(BODY, [q[0] - 8.0, 8.0 - q[1], 6.0 - q[2]]);
                    out.extend(boxes.iter().map(|c| c.map(to_body)));
                }
                &Held::Hand { left, size } => {
                    // Where `ItemInHandLayer` holds an item, past the hand.
                    let (arm, x) = if left {
                        (LEFT_ARM, 1.0)
                    } else {
                        (RIGHT_ARM, -1.0)
                    };
                    let h = size / 2.0;
                    let b = [x - h, 10.0 - h, -2.0 - h, x + h, 10.0 + h, -2.0 + h];
                    out.push(corners(&b, 1.0).map(|p| self.at(arm, p)));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: usize = 0;

    fn standing(yaw: f32, held: Vec<Held>) -> Person {
        Person {
            feet: [0.0, 64.0, 0.0],
            yaw,
            scale: PLAYER_SCALE,
            parts: rest([0.0, 0.0], false),
            skin: Skin {
                outer: [false; 6],
                ..Skin::default()
            },
            held,
            placed: None,
        }
    }

    fn bounds(solid: &Solid) -> ([f64; 3], [f64; 3]) {
        let mut lo = solid[0];
        let mut hi = solid[0];
        for p in solid {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        (lo, hi)
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn a_person_stands_on_their_feet_head_up() {
        let solids = standing(0.0, vec![]).solids();
        assert_eq!(solids.len(), 6);
        let (head_lo, head_hi) = bounds(&solids[HEAD]);
        assert!(near(head_hi[1], 64.0 + 2.001 * 0.9375), "{head_hi:?}");
        assert!(near(head_lo[1], 64.0 + 1.501 * 0.9375));
        let (leg_lo, _) = bounds(&solids[RIGHT_LEG]);
        assert!(near(leg_lo[1], 64.0 + 0.001 * 0.9375), "the feet");
        // Facing south, their right arm is to the west, their left to the
        // east.
        let (right, _) = bounds(&solids[RIGHT_ARM]);
        let (_, left) = bounds(&solids[LEFT_ARM]);
        assert!(right[0] < -0.4 && left[0] > 0.4);
        // Facing east, the right is to the south; facing north, to the east.
        let east = standing(-90.0, vec![]).solids();
        let (_, right) = bounds(&east[RIGHT_ARM]);
        assert!(right[2] > 0.4, "{right:?}");
        let north = standing(180.0, vec![]).solids();
        assert!(bounds(&north[RIGHT_ARM]).1[0] > 0.4);
    }

    #[test]
    fn a_raised_arm_goes_up() {
        let mut person = standing(0.0, vec![]);
        // Straight up, as the game turns it: -pi about x. Its hand is as
        // high as the top of the head.
        person.parts[LEFT_ARM].turn[0] = -std::f32::consts::PI;
        let solids = person.solids();
        let (lo, hi) = bounds(&solids[LEFT_ARM]);
        assert!(near(hi[1], 64.0 + 2.001 * 0.9375), "{hi:?}");
        assert!(lo[0] > 0.2, "on their left, east");
        assert!(bounds(&solids[RIGHT_ARM]).1[1] < 64.0 + 1.5);
    }

    /// The parts of `person` as the animations mod would hand them over.
    fn placed_like(person: &Person) -> [Placed; 6] {
        std::array::from_fn(|i| {
            let o = person.at(i, [0.0; 3]);
            let way: [[f64; 3]; 3] = std::array::from_fn(|k| {
                let mut e = [0.0; 3];
                e[k] = 1.0;
                let p = person.at(i, e);
                [p[0] - o[0], p[1] - o[1], p[2] - o[2]]
            });
            let b = BOXES[i];
            Placed {
                from: [b[0], b[1], b[2]],
                size: [b[3] - b[0], b[4] - b[1], b[5] - b[2]],
                to_world: std::array::from_fn(|r| [way[0][r], way[1][r], way[2][r], o[r]]),
                ..Placed::default()
            }
        })
    }

    #[test]
    fn parts_placed_by_the_animations_mod_stand_where_it_drew_them() {
        let mut person = standing(30.0, vec![in_hand("minecraft:torch", true)]);
        person.parts[LEFT_ARM].turn = [-2.0, 0.3, 0.4];
        let posed = person.solids();
        let placed = Person {
            placed: Some(placed_like(&person)),
            parts: rest([0.0, 0.0], true),
            ..person.clone()
        };
        let drawn = placed.solids();
        assert_eq!(posed.len(), drawn.len());
        for (a, b) in posed.iter().zip(&drawn) {
            for (p, q) in a.iter().zip(b) {
                assert!((0..3).all(|k| (p[k] - q[k]).abs() < 1e-4), "{p:?} {q:?}");
            }
        }
        // A knee bent: the leg in two halves, its foot back and up.
        let mut parts = placed_like(&person);
        parts[RIGHT_LEG].bend = 1.2;
        parts[RIGHT_LEG].joint = [6.0, 0.0];
        let bent = Person {
            placed: Some(parts),
            ..person.clone()
        };
        let solids = bent.solids();
        assert_eq!(solids.len(), drawn.len() + 1);
        let (low, _) = bounds(&solids[RIGHT_LEG + 1]);
        let (straight, _) = bounds(&drawn[RIGHT_LEG]);
        assert!(low[1] > straight[1] + 0.1, "{low:?} {straight:?}");
    }

    #[test]
    fn the_body_follows_the_look() {
        let near = |a: f32, b: f32| ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs() < 1e-3;
        // Standing, a look within 50 degrees leaves the body; past it, the
        // body comes along, 50 degrees behind.
        assert!(near(body_follows(0.0, 30.0, false), 0.0));
        assert!(near(body_follows(0.0, 90.0, false), 40.0));
        assert!(near(body_follows(0.0, -170.0, false), -120.0));
        assert!(
            near(body_follows(170.0, -170.0, false), 170.0),
            "across 180"
        );
        // Walking, it turns to the look.
        let mut body = 0.0;
        for _ in 0..40 {
            body = body_follows(body, 90.0, true);
        }
        assert!(near(body, 90.0), "{body}");
    }

    #[test]
    fn walking_swings_arms_and_legs_against_each_other() {
        let mut parts = rest([0.0, 0.0], false);
        walking(&mut parts, 0.0, 1.0);
        assert!(parts[RIGHT_ARM].turn[0] < -0.9 && parts[LEFT_ARM].turn[0] > 0.9);
        assert!(parts[RIGHT_LEG].turn[0] > 1.3 && parts[LEFT_LEG].turn[0] < -1.3);
        let mut still = rest([0.0, 0.0], false);
        walking(&mut still, 3.0, 0.0);
        assert_eq!(still, rest([0.0, 0.0], false));
    }

    #[test]
    fn the_skin_s_outer_layer_slim_arms_and_cape() {
        let bare = standing(0.0, vec![]);
        let width = |p: &Person, i: usize| {
            let (lo, hi) = bounds(&p.solids()[i]);
            hi[0] - lo[0]
        };
        assert!(near(width(&bare, HEAD), 0.5 * 0.9375));
        let dressed = Person {
            skin: Skin::default(),
            ..bare.clone()
        };
        assert!(near(width(&dressed, HEAD), 9.0 / 16.0 * 0.9375));
        assert!(near(width(&dressed, BODY), 8.5 / 16.0 * 0.9375));
        let slim = Person {
            skin: Skin {
                slim: true,
                outer: [false; 6],
                cape: true,
            },
            ..bare.clone()
        };
        assert!(near(width(&slim, LEFT_ARM), 3.0 / 16.0 * 0.9375));
        // The cape hangs behind, north of someone facing south.
        let solids = slim.solids();
        assert_eq!(solids.len(), 7);
        let (lo, hi) = bounds(&solids[6]);
        assert!(hi[2] < -0.1 && lo[1] < 64.0 + 0.8 && hi[1] > 64.0 + 1.3);
    }

    /// A model like an instrument's: a box, and one turned 45 degrees
    /// about y, both above.
    const MODEL: &str = r#"{"elements": [
        {"from": [4, 20, 8], "to": [12, 28, 16], "faces": {}},
        {"from": [6, 18, 6], "to": [10, 22, 10],
         "rotation": {"origin": [8, 20, 8], "axis": "y", "angle": 45}},
        {"from": [0, 0, 0], "to": [2, 2, 2],
         "rotation": {"origin": [0, 0, 0], "x": 90, "y": 0, "z": 0}}
    ]}"#;

    #[test]
    fn a_model_s_boxes_turned_as_it_turns_them() {
        let boxes = model_boxes(MODEL);
        assert_eq!(boxes.len(), 3);
        assert_eq!(boxes[0][0], [4.0, 20.0, 8.0]);
        assert_eq!(boxes[0][7], [12.0, 28.0, 16.0]);
        // Turned 45 degrees: its corners as far as 2 * sqrt 2 from the axis.
        let far = boxes[1]
            .iter()
            .map(|p| (p[0] - 8.0).abs().max((p[2] - 8.0).abs()))
            .fold(0.0, f32::max);
        assert!((far - 8f32.sqrt()).abs() < 1e-4, "{far}");
        // 90 degrees about x takes +y to +z.
        let p = boxes[2][2];
        assert!(p[0].abs() < 1e-5 && p[1].abs() < 1e-5 && (p[2] - 2.0).abs() < 1e-5);
        assert!(model_boxes("{").is_empty());
        assert!(model_boxes(r#"{"parent": "item/generated"}"#).is_empty());
    }

    #[test]
    fn an_instrument_worn_on_the_chest_by_its_model() {
        assert_eq!(
            worn_model("instruments:sousaphone_epic", true),
            Some("instruments:models/item/sousaphone_3d.json")
        );
        assert_eq!(worn_model("instruments:sousaphone", false), None);
        assert_eq!(worn_model("instruments:snare_drum_stick", true), None);
        assert_eq!(worn_model("minecraft:stick", true), None);
        let held = Held::Worn(Arc::new(model_boxes(MODEL)));
        let solids = standing(0.0, vec![held]).solids();
        assert_eq!(solids.len(), 9);
        // Its top box over the head, ahead of it (south).
        let (_, head) = bounds(&solids[HEAD]);
        let (lo, hi) = bounds(&solids[6]);
        assert!(hi[1] > head[1] + 0.2, "{lo:?} {hi:?}");
        assert!(lo[2] > 0.0 && hi[2] > 0.5);
        assert!(near(hi[0] - lo[0], 0.5 * 0.9375));
    }

    #[test]
    fn other_things_are_a_cube_in_the_hand() {
        assert_eq!(
            in_hand("minecraft:diamond_sword", true),
            Held::Hand {
                left: false,
                size: 6.0
            }
        );
        assert_eq!(
            in_hand("instruments:trumpet", false),
            Held::Hand {
                left: true,
                size: 10.0
            }
        );
        let person = standing(0.0, vec![in_hand("minecraft:torch", true)]);
        let solids = person.solids();
        let (lo, hi) = bounds(&solids[6]);
        let (arm, _) = bounds(&solids[RIGHT_ARM]);
        // At the bottom of the right arm.
        assert!(lo[1] < arm[1] + 0.2 && hi[1] > arm[1]);
        assert!(lo[0] < -0.3);
    }

    #[test]
    fn crouching_lowers_the_head_and_takes_the_hips_back() {
        let mut person = standing(0.0, vec![]);
        let up = bounds(&person.solids()[HEAD]).1[1];
        person.parts = rest([0.0, 0.0], true);
        let solids = person.solids();
        assert!(bounds(&solids[HEAD]).1[1] < up - 0.2);
        // Facing south, the bent body's hips go back, north.
        assert!(bounds(&solids[BODY]).0[2] < -0.2);
    }
}
