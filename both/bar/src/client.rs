//! What is seen of someone smoking: the arm to the mouth and back, in first
//! and in third person, and the thread of smoke from a lit schmeg.
use crate::smoke::{self, DRAG_TICKS, SMOKE};
use mod_api::{
    ArmPose, ArmPoseTransformEvent, ClientHost, CustomArmPose, EntityRef, GetArmPoseEvent, Hand,
    HandRender, ItemKey, LivingEntityUseItemTickEvent, ParticleOptions, Registrar,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};

/// The arm goes up in this many ticks, and comes down in as many.
const RAISE: f32 = 9.0;
/// A wisp each this many ticks, for the smokers within `WISP_NEAR` blocks.
const WISP_EVERY: i32 = 5;
const WISP_NEAR: f64 = 24.0;
/// The right arm holding something, and at the mouth: pitch, yaw, roll.
const AT_REST: [f32; 3] = [-0.31, 0.0, 0.0];
const AT_MOUTH: [f32; 3] = [-1.75, -0.55, 0.0];

static POSE: OnceLock<CustomArmPose> = OnceLock::new();
/// Ticks since the player here began their drag.
static USED: AtomicI32 = AtomicI32::new(0);
static TICKS: AtomicI32 = AtomicI32::new(0);

/// Who was drawn with a lit schmeg since the last tick: how far up their
/// arm is, and whether it is the left one.
static SEEN: LazyLock<Mutex<HashMap<u32, (f32, bool)>>> = LazyLock::new(Default::default);

pub fn register(r: &mut dyn Registrar) {
    let _ = POSE.set(r.register_arm_pose("bar:smoke", false, true));
}

/// How far the hand is to the mouth, `ticks` into a drag: 0 to 1 and back.
fn raised(ticks: f32) -> f32 {
    let last = DRAG_TICKS as f32;
    let t = (ticks.min(last - ticks) / RAISE).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `get_arm_pose`: the arm of someone who takes a drag.
pub fn arm_pose(event: &GetArmPoseEvent<'_>, schmeg: Option<ItemKey>) -> Option<ArmPose> {
    if !smoke::is_schmeg(event.stack, schmeg) {
        return None;
    }
    let humanoid = event.humanoid;
    let using = humanoid.use_hand == Some(event.hand);
    if smoke::drags(event.stack) > 0 {
        let up = if using {
            raised(humanoid.ticks_using_item as f32)
        } else {
            0.0
        };
        let left = humanoid.main_arm_left == (event.hand == Hand::Main);
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        seen.insert(event.entity_id, (up, left));
    }
    using.then_some(ArmPose::Custom(*POSE.get()?))
}

pub fn arm_angles(event: &mut ArmPoseTransformEvent<'_>) {
    if POSE.get() != Some(&event.pose) {
        return;
    }
    let up = raised(event.humanoid.ticks_using_item as f32);
    let (angles, side) = if event.right_arm {
        (&mut event.angles.right, 1.0)
    } else {
        (&mut event.angles.left, -1.0)
    };
    for (i, angle) in angles.iter_mut().enumerate() {
        let turned = AT_REST[i] + (AT_MOUTH[i] - AT_REST[i]) * up;
        *angle = if i == 0 { turned } else { turned * side };
    }
}

pub fn use_tick(event: &LivingEntityUseItemTickEvent<'_>) {
    USED.store(DRAG_TICKS - event.duration, Ordering::Relaxed);
}

/// The player's own hand, in first person: to the mouth and back.
pub fn hand(host: &dyn ClientHost, render: &mut HandRender<'_>, schmeg: Option<ItemKey>) {
    let Some(stack) = render.stack else {
        return;
    };
    let using = host
        .local_player()
        .and_then(|p| host.living(p.entity()))
        .and_then(|l| l.used_item_hand(host));
    if !smoke::is_schmeg(stack, schmeg) || using != Some(render.hand) {
        return;
    }
    let up = raised(USED.load(Ordering::Relaxed) as f32 + render.partial);
    let side = if render.hand == Hand::Main { 1.0 } else { -1.0 };
    render.translation = [-0.46 * side * up, 0.2 * up, 0.12 * up];
    render.rotation = [6.0 * up, 10.0 * side * up, 0.0];
}

/// Every tick: the smoke of the lit ones around.
pub fn tick(host: &mut dyn ClientHost, schmeg: Option<ItemKey>) {
    let ticks = TICKS.fetch_add(1, Ordering::Relaxed);
    if ticks % WISP_EVERY != 0 {
        return;
    }
    let mut seen = std::mem::take(&mut *SEEN.lock().unwrap_or_else(|e| e.into_inner()));
    let Some(me) = host.local_player().map(|p| p.entity()) else {
        return;
    };
    // The player here isn't drawn in first person.
    if let Some(living) = host.living(me) {
        for hand in [Hand::Main, Hand::Off] {
            let lit = living
                .hand_item(&*host, hand)
                .is_some_and(|s| smoke::is_schmeg(&s, schmeg) && smoke::drags(&s) > 0);
            if lit {
                seen.entry(me.id()).or_insert((0.0, hand == Hand::Off));
            }
        }
    }
    let (Some(eyes), Some(smoke)) = (me.eye_position(&*host), SMOKE.get().copied()) else {
        return;
    };
    for (id, (up, left)) in seen {
        let at = host.entity(id).and_then(|e| tip(&*host, e, up, left));
        if let Some(at) = at.filter(|at| near(*at, eyes)) {
            let rise = [0.0, 0.012, 0.0];
            host.add_particle(&ParticleOptions::simple(smoke), at, rise);
        }
    }
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>() < WISP_NEAR * WISP_NEAR
}

/// Where the lit end is: by the hip, or before the mouth with the arm up.
fn tip(host: &dyn ClientHost, entity: EntityRef, up: f32, left: bool) -> Option<[f64; 3]> {
    let feet = entity.position(host)?;
    let eyes = entity.eye_position(host)?;
    let yaw = f64::from(entity.body_yaw(host)?).to_radians();
    let up = f64::from(up);
    let mix = |low: f64, high: f64| low + (high - low) * up;
    let side = mix(0.38, 0.1) * if left { 1.0 } else { -1.0 };
    let ahead = mix(0.35, 0.75);
    Some([
        feet[0] + side * yaw.cos() - ahead * yaw.sin(),
        feet[1] + mix(0.85, eyes[1] - feet[1] - 0.05),
        feet[2] + side * yaw.sin() + ahead * yaw.cos(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_goes_to_the_mouth_and_comes_back() {
        assert_eq!(raised(0.0), 0.0);
        assert_eq!(raised(DRAG_TICKS as f32), 0.0);
        assert_eq!(raised(DRAG_TICKS as f32 / 2.0), 1.0);
        let mut last = 0.0;
        for t in 0..=16 {
            assert!(raised(t as f32) >= last);
            last = raised(t as f32);
        }
        // A use that goes on past its end stays down.
        assert_eq!(raised(DRAG_TICKS as f32 + 5.0), 0.0);
    }
}
