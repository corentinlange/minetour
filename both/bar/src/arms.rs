//! What is seen of a toast: the arm with the glass put forward, or out to
//! the side for a dab, in first and in third person. The rest of a dab is
//! the animations mod's, which leaves an arm that holds something alone.
use crate::toast::read_moves;
use mod_api::{
    ArmPose, ArmPoseTransformEvent, CustomArmPose, GetArmPoseEvent, Hand, HandRender, Registrar,
};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

/// The right arm holding something, put forward, and out in a dab (as the
/// emotes mod's): pitch, yaw, roll.
const AT_REST: [f32; 3] = [-0.31, 0.0, 0.0];
const FORWARD: [f32; 3] = [-1.5, -0.3, 0.0];
const OUT: [f32; 3] = [-2.1, 1.0, -0.55];
/// Seconds a toast and a dab last, and by when the arm is up and goes down.
const TOAST: [f32; 3] = [0.6, 0.15, 0.35];
const DAB: [f32; 3] = [1.4, 0.24, 1.1];

static POSE: OnceLock<CustomArmPose> = OnceLock::new();
static MOVES: LazyLock<Mutex<HashMap<u32, Move>>> = LazyLock::new(Default::default);

thread_local! {
    /// The player posed now: `arm_pose_transform` doesn't say.
    static POSED: Cell<u32> = const { Cell::new(0) };
}

#[derive(Clone, Copy)]
struct Move {
    since: Instant,
    hand: Hand,
    dab: bool,
}

impl Move {
    fn times(&self) -> [f32; 3] {
        if self.dab { DAB } else { TOAST }
    }

    /// How far the arm is in the move now.
    fn up(&self) -> f32 {
        raised(self.since.elapsed().as_secs_f32(), self.times())
    }
}

/// 0 to 1 and back, `t` seconds into a move of these times.
fn raised(t: f32, [end, up, down]: [f32; 3]) -> f32 {
    let x = (t / up).min((end - t) / (end - down)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn moves() -> MutexGuard<'static, HashMap<u32, Move>> {
    MOVES.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn register(r: &mut dyn Registrar) {
    let _ = POSE.set(r.register_arm_pose("bar:toast", false, false));
}

/// What the server says: whose arms move.
pub fn heard(bytes: &[u8]) {
    let mut moves = moves();
    moves.retain(|_, m| m.since.elapsed().as_secs_f32() < m.times()[0]);
    let since = Instant::now();
    for (entity, hand, dab) in read_moves(bytes) {
        moves.insert(entity, Move { since, hand, dab });
    }
}

pub fn forget() {
    moves().clear();
}

/// The move of `entity`'s `hand`, and how far it is.
fn moving(entity: u32, hand: Hand) -> Option<(Move, f32)> {
    let m = moves().get(&entity).copied().filter(|m| m.hand == hand)?;
    Some((m, m.up())).filter(|(_, up)| *up > 0.0)
}

pub fn arm_pose(event: &GetArmPoseEvent<'_>) -> Option<ArmPose> {
    if event.humanoid.use_hand.is_some() {
        return None;
    }
    moving(event.entity_id, event.hand)?;
    POSED.set(event.entity_id);
    Some(ArmPose::Custom(*POSE.get()?))
}

pub fn arm_angles(event: &mut ArmPoseTransformEvent<'_>) {
    if POSE.get() != Some(&event.pose) {
        return;
    }
    let main = event.right_arm != event.humanoid.main_arm_left;
    let hand = if main { Hand::Main } else { Hand::Off };
    let (to, up) = match moving(POSED.get(), hand) {
        Some((m, up)) => (if m.dab { OUT } else { FORWARD }, up),
        None => (AT_REST, 0.0),
    };
    let (angles, side) = if event.right_arm {
        (&mut event.angles.right, 1.0)
    } else {
        (&mut event.angles.left, -1.0)
    };
    for (i, angle) in angles.iter_mut().enumerate() {
        let turned = AT_REST[i] + (to[i] - AT_REST[i]) * up;
        *angle = if i == 0 { turned } else { turned * side };
    }
}

/// The player's own hand, in first person.
pub fn hand(render: &mut HandRender<'_>) {
    if render.stack.is_none() {
        return;
    }
    let Some((m, up)) = moving(render.player_entity_id.max(0) as u32, render.hand) else {
        return;
    };
    let side = if render.hand == Hand::Main { 1.0 } else { -1.0 };
    if m.dab {
        render.translation = [0.1 * side * up, 0.3 * up, -0.1 * up];
        render.rotation = [0.0, 0.0, -25.0 * side * up];
    } else {
        render.translation = [-0.3 * side * up, 0.15 * up, -0.35 * up];
        render.rotation = [-8.0 * up, 0.0, 12.0 * side * up];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arm_goes_up_and_comes_back() {
        for times in [TOAST, DAB] {
            let [end, up, down] = times;
            assert_eq!(raised(0.0, times), 0.0);
            assert_eq!(raised(up, times), 1.0);
            assert_eq!(raised(down, times), 1.0);
            assert_eq!(raised(end, times), 0.0);
            assert_eq!(raised(end + 9.0, times), 0.0);
        }
    }
}
