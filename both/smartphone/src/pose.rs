//! How a player holds the phone, as everyone sees it: in the hand in front
//! of the chest, its screen read with the other hand tapping on it, the arm
//! held out for a selfie, or both hands up to film what is in front. Each
//! phone tells the server when its player's hold changes; the server tells
//! the others ([`Relay`]), and each game eases the arms there, a tick at a
//! time. With the animations mod, the tapping arm bends at the elbow
//! ([`free_arm`]) and the head looks down at the phone.
use mod_api::{ArmPose, CustomArmPose};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Hold {
    #[default]
    None,
    /// The phone in the hand, put away: held in front of the chest. Never
    /// told: everyone sees the phone in the hand.
    Held,
    /// The phone out: in front of the chest, the other hand tapping on it.
    Looking,
    /// The arm held out in front of the face, the phone turned to it.
    Selfie,
    /// Both hands up at eye height, the phone turned to the world.
    Filming,
}

impl Hold {
    pub fn byte(self) -> u8 {
        match self {
            Hold::None | Hold::Held => 0,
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

    /// The angles of the arm holding the phone (pitch, yaw, roll, in
    /// radians, as the model takes them), for a right arm: pitch -π/2 is
    /// straight ahead, a negative yaw turns it towards the middle.
    fn holding(self) -> [f32; 3] {
        match self {
            Hold::None => REST,
            // The hand in front of the chest, the phone turned up to the
            // face: low enough that the face shows over it.
            Hold::Held => [-0.75, -0.38, 0.0],
            Hold::Looking => [-0.8, -0.42, 0.0],
            // Up a little past straight ahead, out from the shoulder: the
            // hand ends beside the selfie camera, not in front of it.
            Hold::Selfie => [-1.85, 0.0, 0.0],
            Hold::Filming => [-1.75, -0.35, 0.0],
        }
    }

    /// The other arm's, for a right arm too, when the pose takes it.
    fn other(self) -> Option<[f32; 3]> {
        match self {
            // The hand over the phone's screen.
            Hold::Looking => Some(TAPPING),
            Hold::Filming => Some(self.holding()),
            _ => None,
        }
    }
}

/// An arm as the game holds an item, where the poses start and end.
const REST: [f32; 3] = [-0.3, 0.0, 0.0];
/// The free hand over the screen of the phone held in the other: from the
/// other shoulder, a straight arm reaches it there.
const TAPPING: [f32; 3] = [-1.15, -0.78, 0.0];
/// How much of the way to its pose an arm goes each tick.
const EASE: f32 = 0.45;

/// The left arm mirrors the right: yaw and roll turn the other way.
pub fn mirrored(angles: [f32; 3], left: bool) -> [f32; 3] {
    if left {
        [angles[0], -angles[1], -angles[2]]
    } else {
        angles
    }
}

fn ease(from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * EASE)
}

fn near(a: [f32; 3], b: [f32; 3], within: f32) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < within)
}

// ---- Tapping ----

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Seconds since the game started: the clock the fingers tap to.
pub fn now() -> f32 {
    START.elapsed().as_secs_f32()
}

/// Seconds a tap lasts, down and up.
const TAP: f32 = 0.18;

fn hash(a: u32, b: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ (h >> 13)
}

/// A place on the screen, -1 to 1 across and up.
fn spot(seed: u32, n: u32) -> [f32; 2] {
    let h = hash(seed, n);
    [
        f32::from((h & 0xff) as u8) / 127.5 - 1.0,
        f32::from((h >> 8 & 0xff) as u8) / 127.5 - 1.0,
    ]
}

/// A tap's press, `t` of [`TAP`] into it: down on the screen and up again.
fn press(t: f32) -> f32 {
    if (0.0..1.0).contains(&t) {
        (t * std::f32::consts::PI).sin().powi(2)
    } else {
        0.0
    }
}

/// The tapping finger at `t` seconds: how far down on the screen (0 lifted,
/// 1 on it), and where across and up it. `mine`: the player's own clicks
/// and keys, when they're this game's player: the finger taps with them,
/// and only now and then without. Others tap in bursts and pauses of their
/// own, each player their way (`seed`).
pub fn finger(t: f32, seed: u32, mine: Option<&[f32]>) -> [f32; 3] {
    let taps = mine.unwrap_or_default();
    if let Some(&last) = taps.last()
        && t - last < 2.0
    {
        let mut out = [0.0, 0.0, 0.0];
        for (n, &at) in taps.iter().enumerate() {
            let p = press((t - at) / TAP);
            if p > out[0] {
                let [x, y] = spot(seed, n as u32 + at.to_bits());
                out = [p, x, y];
            }
        }
        return out;
    }
    // Bursts: a second or so of taps, or of nothing.
    let slot = (t / TAP).floor().max(0.0) as u32;
    let phase = t / TAP - slot as f32;
    let busy = if mine.is_some() { 2 } else { 7 };
    let burst = hash(seed, slot / 7) % 10 < busy;
    let down = burst && !hash(seed ^ 0x5bd1_e995, slot).is_multiple_of(4);
    // The finger moves between taps, while up.
    let (from, to) = (spot(seed, slot.wrapping_sub(1)), spot(seed, slot));
    let move_t = (phase / 0.35).min(1.0);
    let [x, y] = [0, 1].map(|i| from[i] + (to[i] - from[i]) * move_t);
    [if down { press(phase) } else { 0.0 }, x, y]
}

// ---- Each player's arms ----

/// The arms of a player holding a phone, as shown now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    pub hold: Hold,
    /// The phone is in the left hand.
    pub left: bool,
    /// The holding arm and the other one, eased, as for a phone in the
    /// right hand (the left mirrors them).
    pub holding: [f32; 3],
    pub other: [f32; 3],
    /// How much the other hand taps, 0 to 1.
    pub tapping: f32,
}

impl Default for Arm {
    fn default() -> Self {
        Arm {
            hold: Hold::None,
            left: false,
            holding: REST,
            other: REST,
            tapping: 0.0,
        }
    }
}

impl Arm {
    /// One tick towards `wanted`; `aim`, the holding arm's own angles when
    /// they follow something (this player's own selfie). False once both
    /// arms are back down with nothing wanted.
    pub fn tick(&mut self, wanted: Hold, aim: Option<[f32; 3]>) -> bool {
        self.hold = wanted;
        let aim = aim.map(|a| mirrored(a, self.left));
        let target = aim.unwrap_or(wanted.holding());
        self.holding = ease(self.holding, target);
        // Close to the camera, the arm keeps up with it.
        if aim.is_some() && near(self.holding, target, 0.25) {
            self.holding = target;
        }
        self.other = ease(self.other, wanted.other().unwrap_or(REST));
        let tapping = if wanted == Hold::Looking { 1.0 } else { 0.0 };
        self.tapping += (tapping - self.tapping) * EASE;
        wanted != Hold::None || !near(self.holding, REST, 0.02) || self.both()
    }

    /// The other arm is in the pose too.
    pub fn both(&self) -> bool {
        self.hold.other().is_some() || !near(self.other, REST, 0.02)
    }

    /// The angles of the right arm and the left (NaN: the game's own), with
    /// the finger at `finger`.
    pub fn angles(&self, finger: [f32; 3]) -> [[f32; 3]; 2] {
        let holding = mirrored(self.holding, self.left);
        let mut other = [f32::NAN; 3];
        if self.both() {
            let [down, x, y] = finger;
            let t = self.tapping;
            let tap = [-0.16 * (1.0 - down) * t + 0.05 * y * t, -0.07 * x * t, 0.0];
            other = mirrored(std::array::from_fn(|i| self.other[i] + tap[i]), !self.left);
        }
        if self.left {
            [other, holding]
        } else {
            [holding, other]
        }
    }
}

// ---- The poses the game knows ----

/// One arm posed, and both (the other hand's item gives way).
static ONE: OnceLock<CustomArmPose> = OnceLock::new();
static BOTH: OnceLock<CustomArmPose> = OnceLock::new();

thread_local! {
    /// The player `get_arm_pose` last posed, whose arms `arm_pose_transform`
    /// turns next.
    static POSED: Cell<u32> = const { Cell::new(u32::MAX) };
}

/// Registers the poses, with `register(name, both arms, the other hand
/// gives way)`.
pub fn register(mut register: impl FnMut(&str, bool, bool) -> CustomArmPose) {
    let _ = ONE.set(register("smartphone:hold", false, false));
    let _ = BOTH.set(register("smartphone:hold_both", true, true));
}

/// The pose of `entity`'s arms, as `arm` shows them.
pub fn pose(entity: u32, arm: &Arm) -> Option<ArmPose> {
    POSED.set(entity);
    let pose = if arm.both() { BOTH.get() } else { ONE.get() };
    pose.map(|p| ArmPose::Custom(*p))
}

/// The player whose arms `pose` was last asked for, when `pose` is one of
/// the phone's.
pub fn posed(pose: CustomArmPose) -> Option<u32> {
    (ONE.get() == Some(&pose) || BOTH.get() == Some(&pose)).then(|| POSED.get())
}

// ---- With the animations mod ----

/// What the animations' layer needs of each player holding the phone with
/// both hands, written each tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub arm: Arm,
    /// This player's own clicks and keys, for their finger; None for the
    /// others.
    pub taps: Option<Vec<f32>>,
}

static SHOWN: Mutex<Option<HashMap<u32, Shown>>> = Mutex::new(None);

pub fn shown() -> MutexGuard<'static, Option<HashMap<u32, Shown>>> {
    SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The free arm of a player reading their phone, bent at the elbow, its
/// finger on the screen: its rotation (as [`Arm::angles`]) and bend, for a
/// right arm, the finger at `finger`.
#[cfg_attr(not(feature = "animations"), allow(dead_code))]
pub fn free_arm(finger: [f32; 3]) -> ([f32; 3], f32) {
    let [down, x, y] = finger;
    // The elbow's bend takes the hand half its angle forward: the shoulder
    // turns that much less than a straight arm's.
    let bend = -0.86;
    let rotation = [
        TAPPING[0] - bend / 2.0 + 0.05 * y,
        TAPPING[1] - 0.07 * x,
        0.0,
    ];
    // The finger lifts from the screen as the elbow folds.
    (rotation, bend - 0.35 * (1.0 - down))
}

/// The head of a player reading their phone looks down at it this far.
#[cfg(feature = "animations")]
const HEAD_DOWN: f32 = 0.5;

/// The animations' layer: the free arm of a player holding the phone with
/// both hands, bent at the elbow while it taps, and their head down at the
/// screen. The arm holding the phone stays the game's (the library leaves
/// an arm that holds something to it), posed by `arm_pose_transform`.
#[cfg(feature = "animations")]
pub fn layer(s: &animations::State, out: &mut animations::Bones) -> f32 {
    use animations::{Bone, BonePose};
    let shown = shown();
    let Some(seen) = shown.as_ref().and_then(|all| all.get(&s.entity)) else {
        return 0.0;
    };
    let arm = seen.arm;
    let free = if arm.left {
        Bone::RightArm
    } else {
        Bone::LeftArm
    };
    if arm.hold == Hold::Looking {
        let finger = finger(now(), s.entity, seen.taps.as_deref());
        let (rotation, bend) = free_arm(finger);
        let [x, y, z] = mirrored(rotation, !arm.left);
        out.set(
            free,
            BonePose {
                bend,
                ..BonePose::turned(x, y, z)
            },
        );
        let down = s.look[1].max(HEAD_DOWN);
        out.set(Bone::Head, BonePose::turned(down, s.look[0], 0.0));
    } else {
        let [right, left] = arm.angles([0.0; 3]);
        let [x, y, z] = if arm.left { right } else { left };
        out.set(free, BonePose::turned(x, y, z));
    }
    1.0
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

/// How often the others hear of a player's hold, at most: a game that
/// changes it faster is heard at this pace, its last hold last.
pub const GAP: Duration = Duration::from_millis(250);

/// What the others were told of each player's hold, and when.
#[derive(Default)]
pub struct Relay {
    told: HashMap<u128, (u32, Hold, Instant)>,
}

impl Relay {
    /// The holds to tell the others now, of `holds` (each player's entity
    /// and hold; a player missing holds none).
    pub fn due(&mut self, holds: &HashMap<u128, (u32, Hold)>, now: Instant) -> Vec<(u32, Hold)> {
        let mut players: Vec<u128> = holds.keys().chain(self.told.keys()).copied().collect();
        players.sort_unstable();
        players.dedup();
        let mut due = Vec::new();
        for uuid in players {
            let told = self.told.get(&uuid).copied();
            let (entity, hold) = match (holds.get(&uuid), told) {
                (Some(&current), _) => current,
                (None, Some((entity, _, _))) => (entity, Hold::None),
                (None, None) => continue,
            };
            match told {
                Some((_, said, at)) if said == hold => {
                    if hold == Hold::None && now - at >= GAP {
                        self.told.remove(&uuid);
                    }
                    continue;
                }
                Some((_, _, at)) if now - at < GAP => continue,
                None if hold == Hold::None => continue,
                _ => {}
            }
            self.told.insert(uuid, (entity, hold, now));
            due.push((entity, hold));
        }
        due
    }

    /// `uuid` left: nothing more to tell of them.
    pub fn forget(&mut self, uuid: u128) {
        self.told.remove(&uuid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_travel_as_bytes() {
        let holds = [(7, Hold::Selfie), (0x0102_0304, Hold::None)];
        assert_eq!(read(&write(&holds)), Some(holds.to_vec()));
        assert_eq!(read(&[0, 0, 0, 1, 9]), None);
        assert_eq!(read(&[0, 0, 1]), None);
        for hold in [Hold::Looking, Hold::Selfie, Hold::Filming] {
            assert_eq!(Hold::from_byte(hold.byte()), Some(hold));
        }
        // Holding the phone is never told.
        assert_eq!(Hold::Held.byte(), Hold::None.byte());
    }

    #[test]
    fn the_arms_come_up_and_go_down() {
        let mut arm = Arm::default();
        assert!(!arm.tick(Hold::None, None));
        for _ in 0..10 {
            assert!(arm.tick(Hold::Held, None));
        }
        assert!(near(arm.holding, Hold::Held.holding(), 0.01));
        assert!(!arm.both());
        // Out: the other hand comes to the screen.
        arm.tick(Hold::Looking, None);
        assert!(arm.both());
        for _ in 0..10 {
            arm.tick(Hold::Looking, None);
        }
        assert!(near(arm.other, TAPPING, 0.01) && arm.tapping > 0.99);
        // Put away: the other hand goes back down, then lets go.
        arm.tick(Hold::Held, None);
        assert!(arm.both());
        for _ in 0..10 {
            arm.tick(Hold::Held, None);
        }
        assert!(!arm.both());
        let mut ticks = 0;
        while arm.tick(Hold::None, None) {
            ticks += 1;
            assert!(ticks < 20);
        }
    }

    #[test]
    fn the_selfie_arm_keeps_up_with_the_camera() {
        let mut arm = Arm::default();
        let aim = [-1.5, 0.2, 0.0];
        for _ in 0..4 {
            arm.tick(Hold::Selfie, Some(aim));
        }
        assert_eq!(arm.holding, aim);
    }

    #[test]
    fn the_phone_hand_decides_which_arm_taps() {
        let mut arm = Arm::default();
        for _ in 0..10 {
            arm.tick(Hold::Looking, None);
        }
        let up = [0.0, 0.0, 0.0];
        let [right, left] = arm.angles(up);
        assert!(near(right, Hold::Looking.holding(), 0.01));
        // The left hand over the screen, its yaw turned the other way.
        assert!(left[1] > 0.5 && left[0] < -1.0);
        arm.left = true;
        let [right, left] = arm.angles(up);
        assert!(near(left, mirrored(Hold::Looking.holding(), true), 0.01));
        assert!(right[1] < -0.5);
        // One hand only: the other is the game's.
        let mut held = Arm::default();
        held.tick(Hold::Held, None);
        assert!(held.angles(up)[1].iter().all(|a| a.is_nan()));
    }

    #[test]
    fn the_bent_arm_lifts_its_finger_by_the_elbow() {
        let (on, bend_on) = free_arm([1.0, 0.0, 0.0]);
        let (up, bend_up) = free_arm([0.0, 0.0, 0.0]);
        assert_eq!(on, up);
        assert!(bend_up < bend_on && bend_on < 0.0);
    }

    #[test]
    fn fingers_tap_now_and_then_not_like_a_clock() {
        // Others: taps and pauses, never the same rhythm twice.
        let taps = |seed| -> Vec<bool> {
            (0..400)
                .map(|n| finger(n as f32 * 0.03, seed, None)[0] > 0.5)
                .collect()
        };
        let a = taps(1);
        let down = a.iter().filter(|d| **d).count();
        assert!(down > 20 && down < 300, "{down}");
        assert_ne!(a, taps(2));
        // A pause of a second or more somewhere.
        let longest = a.split(|d| *d).map(|still| still.len()).max().unwrap_or(0);
        assert!(longest >= 30, "{longest}");
        // The player's own: down with each click, up between them.
        let mine = [10.0];
        assert!(finger(10.0 + TAP / 2.0, 3, Some(&mine))[0] > 0.9);
        assert_eq!(finger(10.0 + TAP * 2.0, 3, Some(&mine))[0], 0.0);
    }

    #[test]
    fn the_others_hear_a_hold_at_most_every_gap() {
        let mut relay = Relay::default();
        let start = Instant::now();
        let mut holds = HashMap::new();
        holds.insert(1u128, (7u32, Hold::Looking));
        assert_eq!(relay.due(&holds, start), [(7, Hold::Looking)]);
        assert!(relay.due(&holds, start).is_empty());
        // Changed twice within the gap: the last one goes, once the gap is past.
        holds.insert(1, (7, Hold::Selfie));
        assert!(relay.due(&holds, start + GAP / 2).is_empty());
        holds.insert(1, (7, Hold::Filming));
        assert!(relay.due(&holds, start + GAP / 2).is_empty());
        assert_eq!(relay.due(&holds, start + GAP), [(7, Hold::Filming)]);
        // Put away: told too.
        holds.clear();
        assert_eq!(relay.due(&holds, start + GAP * 2), [(7, Hold::None)]);
        assert!(relay.due(&holds, start + GAP * 4).is_empty());
        assert!(relay.told.is_empty());
    }
}
