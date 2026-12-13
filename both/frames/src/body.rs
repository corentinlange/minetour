//! A person's shape, for the shadow a projector casts of them: the boxes
//! of their head, body, arms and legs, posed as the game drew them, and of
//! what they hold. Each box ends up in the world by its eight corners.
//!
//! The parts are the game's humanoid model's (`PartPose`): a pivot in
//! texels of the model's frame (+x the person's left, +y down, -z ahead)
//! and turns in radians about x, then y, then z. The model stands as
//! `LivingEntityRenderer` stands it: turned with the body, flipped, a
//! player's 15/16, its feet 1.501 blocks below its origin.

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

/// The sousaphone, worn round the body, its bell over the head facing
/// ahead: boxes in the item's texels (+y up, +z ahead), roughly those of
/// the instruments mod's model.
const SOUSAPHONE: &[[f32; 6]] = &[
    // The bell's mouth, round as three boxes make it, and its flare.
    [1.75, 19.5, 9.9, 15.25, 26.5, 15.9],
    [3.5, 17.5, 9.9, 13.5, 28.5, 15.9],
    [5.0, 16.8, 9.9, 12.0, 29.2, 15.9],
    [4.5, 19.0, 6.6, 12.5, 27.0, 9.9],
    [6.4, 20.9, 1.6, 10.6, 25.1, 6.6],
    // The tube up to it, and the loop round the body.
    [12.0, 8.0, -1.5, 16.2, 21.0, 5.5],
    [3.0, -3.4, 7.5, 13.0, 1.7, 15.9],
    [1.9, -3.4, 0.3, 5.4, 3.0, 13.9],
    [12.8, 4.0, -0.3, 15.6, 12.5, 11.9],
    [4.5, 1.5, -3.9, 13.5, 9.8, 1.2],
    // The valves and the mouthpipe.
    [0.75, -6.8, 7.8, 5.6, -1.0, 17.4],
];

/// The bass drum, on the belly, its heads to the sides.
const BASS_DRUM: &[[f32; 6]] = &[
    [4.2, -4.5, 12.5, 11.8, 7.5, 17.5],
    [4.2, -3.0, 10.0, 11.8, 6.0, 20.0],
    [4.2, -1.0, 8.5, 11.8, 4.0, 21.5],
];

/// The snare drum, at the hip.
const SNARE_DRUM: &[[f32; 6]] = &[[6.1, -5.55, 8.4, 13.1, -1.55, 15.4]];

/// What a person holds, as their shadow shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Held {
    /// Worn on the chest: its boxes, in the item's texels.
    Worn(&'static [[f32; 6]]),
    /// In a hand: a cube this many texels across.
    Hand { left: bool, size: f32 },
}

/// What the item `id` held in a hand looks like in a shadow. The
/// instruments worn whenever they are held hang on the chest, as the
/// instruments mod draws them; anything else is a cube in the hand.
pub fn held(id: &str, main: bool) -> Held {
    let worn = [
        ("instruments:sousaphone", SOUSAPHONE),
        ("instruments:bass_drum", BASS_DRUM),
        ("instruments:snare_drum", SNARE_DRUM),
    ];
    if main && let Some((_, boxes)) = worn.iter().find(|(name, _)| id.starts_with(name)) {
        return Held::Worn(boxes);
    }
    // An instrument in the hand is larger than most things.
    let size = if id.starts_with("instruments:") {
        10.0
    } else {
        6.0
    };
    Held::Hand { left: !main, size }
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
    pub held: Vec<Held>,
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

    /// Their boxes in the world: each part, then what they hold.
    pub fn solids(&self) -> Vec<Solid> {
        let mut out = Vec::new();
        for (part, b) in self.parts.iter().zip(&BOXES) {
            out.push(corners(b, 16.0).map(|p| self.world(on_part(part, p))));
        }
        for held in &self.held {
            match *held {
                Held::Worn(boxes) => {
                    let body = &self.parts[BODY];
                    for b in boxes {
                        // On the chest, as the instruments mod hangs it: the
                        // item turned half round about x, two texels ahead.
                        let to_body = |q: [f32; 3]| {
                            let l = [q[0] - 0.5, 0.5 - q[1], 0.5 - q[2] - 2.0 / 16.0];
                            self.world(on_part(body, l))
                        };
                        out.push(corners(b, 16.0).map(to_body));
                    }
                }
                Held::Hand { left, size } => {
                    // Where `ItemInHandLayer` holds an item, past the hand.
                    let (arm, x) = if left {
                        (LEFT_ARM, 1.0)
                    } else {
                        (RIGHT_ARM, -1.0)
                    };
                    let h = size / 2.0;
                    let b = [x - h, 10.0 - h, -2.0 - h, x + h, 10.0 + h, -2.0 + h];
                    let arm = &self.parts[arm];
                    out.push(corners(&b, 16.0).map(|p| self.world(on_part(arm, p))));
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
            held,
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
        let (leg_lo, _) = bounds(&solids[4]);
        assert!(near(leg_lo[1], 64.0 + 0.001 * 0.9375), "the feet");
        // Facing south, their right arm is to the west.
        let (right, _) = bounds(&solids[RIGHT_ARM]);
        let (_, left) = bounds(&solids[LEFT_ARM]);
        assert!(right[0] < -0.4 && left[0] > 0.4);
        // Facing east, it is to the south.
        let east = standing(-90.0, vec![]).solids();
        let (_, right) = bounds(&east[RIGHT_ARM]);
        assert!(right[2] > 0.4, "{right:?}");
    }

    #[test]
    fn a_raised_arm_goes_up() {
        let mut person = standing(0.0, vec![]);
        // Straight up, as the game turns it: -pi about x. Its hand is as
        // high as the top of the head.
        person.parts[RIGHT_ARM].turn[0] = -std::f32::consts::PI;
        let (_, hi) = bounds(&person.solids()[RIGHT_ARM]);
        assert!(near(hi[1], 64.0 + 2.001 * 0.9375), "{hi:?}");
    }

    #[test]
    fn a_sousaphone_s_bell_is_over_the_head_facing_ahead() {
        let held = held("instruments:sousaphone_epic", true);
        assert_eq!(held, Held::Worn(SOUSAPHONE));
        let solids = standing(0.0, vec![held]).solids();
        let (_, head) = bounds(&solids[HEAD]);
        let (lo, hi) = bounds(&solids[6]);
        assert!(
            lo[1] > head[1] - 0.1 && hi[1] > head[1] + 0.5,
            "{lo:?} {hi:?}"
        );
        // Wider than the head, and ahead of it (south).
        assert!(hi[0] - lo[0] > 0.7);
        assert!(lo[2] > 0.0);
    }

    #[test]
    fn other_things_are_a_cube_in_the_hand() {
        assert_eq!(
            held("minecraft:diamond_sword", true),
            Held::Hand {
                left: false,
                size: 6.0
            }
        );
        assert_eq!(
            held("instruments:trumpet", false),
            Held::Hand {
                left: true,
                size: 10.0
            }
        );
        assert_eq!(
            held("instruments:sousaphone", false),
            Held::Hand {
                left: true,
                size: 10.0
            },
            "worn only from the main hand"
        );
        let person = standing(0.0, vec![held("minecraft:torch", true)]);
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
