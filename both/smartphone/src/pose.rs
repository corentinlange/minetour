//! How a player holds the phone, as everyone sees it: looking at it, the
//! arm held out for a selfie, or both hands up to film what is in front.
//! Each phone tells the server when its player's hold changes; the server
//! tells the others ([`write`]), and each game poses the arm holding the
//! phone, raised over a few ticks.
use mod_api::{ArmPose, CustomArmPose};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Hold {
    #[default]
    None,
    /// The phone in front of the chest, its screen read.
    Looking,
    /// The arm held out in front of the face, the phone turned to it.
    Selfie,
    /// Both hands up at eye height, the phone turned to the world.
    Filming,
}

/// The holds a player can be seen with.
pub const HOLDS: [Hold; 3] = [Hold::Looking, Hold::Selfie, Hold::Filming];
/// Ticks for the arm to come up, or go down.
pub const STEPS: u8 = 3;

impl Hold {
    pub fn byte(self) -> u8 {
        match self {
            Hold::None => 0,
            Hold::Looking => 1,
            Hold::Selfie => 2,
            Hold::Filming => 3,
        }
    }

    pub fn from_byte(byte: u8) -> Option<Hold> {
        Some(match byte {
            0 => Hold::None,
            1 => Hold::Looking,
            2 => Hold::Selfie,
            3 => Hold::Filming,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Hold::None => "none",
            Hold::Looking => "looking",
            Hold::Selfie => "selfie",
            Hold::Filming => "filming",
        }
    }

    /// The pose fills both arms: the other hand's item gives way.
    fn both_arms(self) -> bool {
        self == Hold::Filming
    }

    /// The right arm's pitch, yaw and roll, in radians, as the model takes
    /// them (pitch -π/2 is straight ahead, yaw positive towards the middle).
    fn right_arm(self) -> [f32; 3] {
        match self {
            Hold::None => REST,
            // Arms have no elbow: the arm half up, in front of the chest.
            Hold::Looking => [-0.95, 0.4, 0.0],
            // Up a little past straight ahead, out from the shoulder: the
            // hand ends beside the selfie camera, not in front of it.
            Hold::Selfie => [-1.85, 0.0, 0.0],
            Hold::Filming => [-1.75, 0.35, 0.0],
        }
    }
}

/// An arm holding an item, as the poses start from and go back to.
const REST: [f32; 3] = [-0.3, 0.0, 0.0];

/// The angles of the arm (`right_arm` or the left), `step` of [`STEPS`]
/// of the way up to `hold`.
pub fn angles(hold: Hold, step: u8, right_arm: bool) -> [f32; 3] {
    let t = f32::from(step.min(STEPS)) / f32::from(STEPS);
    let target = hold.right_arm();
    let mut out = [0.0; 3];
    for i in 0..3 {
        out[i] = REST[i] + (target[i] - REST[i]) * t;
    }
    if !right_arm {
        // The left arm mirrors the right: yaw and roll turn the other way.
        out[1] = -out[1];
        out[2] = -out[2];
    }
    out
}

// ---- The poses the game knows ----

/// The registered poses: each hold at each step up.
static POSES: Mutex<Vec<(Hold, u8, CustomArmPose)>> = Mutex::new(Vec::new());
/// This player's own selfie, at each step up: the arm points where they
/// look, at the phone's camera ([`my_selfie_arm`]).
static MINE: Mutex<Vec<(u8, CustomArmPose)>> = Mutex::new(Vec::new());

/// Registers a pose for each hold and step, with `register(name, both
/// arms, the other hand gives way)`.
pub fn register(mut register: impl FnMut(&str, bool, bool) -> CustomArmPose) {
    let mut poses = Vec::new();
    for hold in HOLDS {
        for step in 1..=STEPS {
            let name = format!("smartphone:{}_{step}", hold.name());
            let both = hold.both_arms();
            poses.push((hold, step, register(&name, both, both)));
        }
    }
    *POSES.lock().unwrap_or_else(|e| e.into_inner()) = poses;
    let mine = (1..=STEPS)
        .map(|step| {
            (
                step,
                register(&format!("smartphone:my_selfie_{step}"), false, false),
            )
        })
        .collect();
    *MINE.lock().unwrap_or_else(|e| e.into_inner()) = mine;
}

/// This player's own selfie pose at `step`, once registered.
pub fn my_selfie(step: u8) -> Option<ArmPose> {
    let mine = MINE.lock().unwrap_or_else(|e| e.into_inner());
    mine.iter()
        .find(|(s, _)| *s == step)
        .map(|(_, pose)| ArmPose::Custom(*pose))
}

/// Which step of this player's selfie a registered pose is.
pub fn my_selfie_step(pose: CustomArmPose) -> Option<u8> {
    let mine = MINE.lock().unwrap_or_else(|e| e.into_inner());
    mine.iter().find(|(_, p)| *p == pose).map(|(s, _)| *s)
}

/// The angles of the arm holding the phone in this player's own selfie,
/// `step` of [`STEPS`] up to `arm` (pitch and yaw, `capture::selfie`).
pub fn my_selfie_arm(step: u8, arm: [f32; 2]) -> [f32; 3] {
    let t = f32::from(step.min(STEPS)) / f32::from(STEPS);
    let target = [arm[0], arm[1], 0.0];
    let mut out = [0.0; 3];
    for i in 0..3 {
        out[i] = REST[i] + (target[i] - REST[i]) * t;
    }
    out
}

/// The pose for `hold` at `step`, once registered.
pub fn pose(hold: Hold, step: u8) -> Option<ArmPose> {
    let poses = POSES.lock().unwrap_or_else(|e| e.into_inner());
    poses
        .iter()
        .find(|(h, s, _)| *h == hold && *s == step)
        .map(|(_, _, pose)| ArmPose::Custom(*pose))
}

/// Which hold and step a registered pose is.
pub fn which(pose: CustomArmPose) -> Option<(Hold, u8)> {
    let poses = POSES.lock().unwrap_or_else(|e| e.into_inner());
    poses
        .iter()
        .find(|(_, _, p)| *p == pose)
        .map(|(h, s, _)| (*h, *s))
}

// ---- What the server tells ----

/// Players' holds, by their entity id: what the server sends.
pub fn write(holds: &[(u32, Hold)]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(holds.len() * 5);
    for (entity, hold) in holds {
        bytes.extend_from_slice(&entity.to_be_bytes());
        bytes.push(hold.byte());
    }
    bytes
}

pub fn read(bytes: &[u8]) -> Option<Vec<(u32, Hold)>> {
    let (rows, rest) = bytes.as_chunks::<5>();
    if !rest.is_empty() {
        return None;
    }
    rows.iter()
        .map(|r| {
            let entity = u32::from_be_bytes([r[0], r[1], r[2], r[3]]);
            Some((entity, Hold::from_byte(r[4])?))
        })
        .collect()
}

/// An arm raised for a hold, a step at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arm {
    pub hold: Hold,
    pub step: u8,
}

impl Arm {
    /// One tick towards `wanted`: up a step, or down a step before another
    /// hold comes up. False once the arm is down with nothing wanted.
    pub fn tick(&mut self, wanted: Hold) -> bool {
        if wanted == self.hold && wanted != Hold::None {
            self.step = (self.step + 1).min(STEPS);
        } else if self.step > 0 && self.hold != Hold::None {
            self.step -= 1;
        } else {
            self.hold = wanted;
            self.step = u8::from(wanted != Hold::None);
        }
        self.hold != Hold::None && self.step > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn my_selfie_arm_comes_up_to_the_camera() {
        assert_eq!(my_selfie_arm(STEPS, [-1.5, 0.2]), [-1.5, 0.2, 0.0]);
        assert_eq!(my_selfie_arm(0, [-1.5, 0.2]), REST);
    }

    #[test]
    fn holds_travel_as_bytes() {
        let holds = [(7, Hold::Selfie), (0x0102_0304, Hold::None)];
        assert_eq!(read(&write(&holds)), Some(holds.to_vec()));
        assert_eq!(read(&[0, 0, 0, 1, 9]), None);
        assert_eq!(read(&[0, 0, 1]), None);
        for hold in HOLDS {
            assert_eq!(Hold::from_byte(hold.byte()), Some(hold));
        }
    }

    #[test]
    fn the_arm_comes_up_and_goes_down() {
        let mut arm = Arm::default();
        assert!(!arm.tick(Hold::None));
        let steps: Vec<u8> = (0..4)
            .map(|_| {
                arm.tick(Hold::Selfie);
                arm.step
            })
            .collect();
        assert_eq!(steps, [1, 2, 3, 3]);
        // To another hold: down first, then up.
        arm.tick(Hold::Looking);
        assert_eq!((arm.hold, arm.step), (Hold::Selfie, 2));
        arm.tick(Hold::Looking);
        arm.tick(Hold::Looking);
        assert_eq!((arm.hold, arm.step), (Hold::Selfie, 0));
        arm.tick(Hold::Looking);
        assert_eq!((arm.hold, arm.step), (Hold::Looking, 1));
        // Put away: down, then gone.
        for _ in 0..3 {
            arm.tick(Hold::None);
        }
        assert!(!arm.tick(Hold::None));
    }

    #[test]
    fn the_left_arm_mirrors_the_right() {
        let right = angles(Hold::Filming, STEPS, true);
        let left = angles(Hold::Filming, STEPS, false);
        assert_eq!(right, Hold::Filming.right_arm());
        assert_eq!(left, [right[0], -right[1], -right[2]]);
        assert_eq!(angles(Hold::Selfie, 0, true), REST);
        // Half way up, half way there.
        let half = angles(Hold::Looking, 1, true)[0];
        assert!(half < REST[0] && half > Hold::Looking.right_arm()[0]);
    }
}
