//! The people in the vehicles, as every client draws them: the driver's
//! hands on the wheel, going round with it, the passengers sitting up, and
//! everyone swaying as the vehicle speeds up, brakes and turns
//! (`ride::seated`). The client tells who sits where each tick.
//!
//! With the animations mod, a layer poses their arms, legs, body and head.
//! Without it, only a driver holding something gets their hands on the
//! wheel: the game asks a mod for the pose of a hand that holds something,
//! never of an empty one.
use crate::client;
use crate::ride::{self, Seated};
use mod_api::{ArmPose, ArmPoseTransformEvent, CustomArmPose, Registrar};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Someone seated: the vehicle, whether at the wheel, where they look (the
/// head's turn from the vehicle's heading, radians, right above 0) and
/// whether they wear and hold nothing (then the animations mod draws all of
/// them, and their body can be turned).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(feature = "animations"), allow(dead_code))]
pub struct Rider {
    pub vehicle: u32,
    pub driver: bool,
    pub look: f32,
    pub bare: bool,
}

/// Read while drawing, which has no host: only locked for a moment.
static RIDERS: Mutex<Option<HashMap<u32, Rider>>> = Mutex::new(None);

fn riders() -> MutexGuard<'static, Option<HashMap<u32, Rider>>> {
    RIDERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Who sits where, from the client's tick; None when it leaves the world.
pub fn seat(seated: Option<HashMap<u32, Rider>>) {
    let mut turned = TURNED.lock().unwrap_or_else(|e| e.into_inner());
    match (&seated, turned.as_mut()) {
        (Some(seated), Some(turned)) => turned.retain(|id, _| seated.contains_key(id)),
        _ => *turned = None,
    }
    drop(turned);
    *riders() = seated;
}

fn rider(entity: u32) -> Option<Rider> {
    riders().as_ref()?.get(&entity).copied()
}

/// How far the game turned each seated body from its vehicle's heading
/// (radians, right above 0), as the animations layer last saw it: the game
/// turns a seated body toward where its head looks.
static TURNED: Mutex<Option<HashMap<u32, f32>>> = Mutex::new(None);

fn turned(entity: u32) -> f32 {
    let turned = TURNED.lock().unwrap_or_else(|e| e.into_inner());
    turned
        .as_ref()
        .and_then(|t| t.get(&entity).copied())
        .unwrap_or(0.0)
}

/// How `entity` sits at `partial` of a tick, if in one of our vehicles, its
/// body turned `body` from the vehicle's heading.
pub fn pose(entity: u32, partial: f32, body: f32) -> Option<Seated> {
    let rider = rider(entity)?;
    let look = client::look(rider.vehicle)?;
    let sway = look.sway_before.lerp(look.sway, partial);
    let wheel = look.steer_at(partial) * ride::STEERING_RATIO;
    Some(ride::seated(rider.driver, wheel, sway, body))
}

/// The game's arm pose for a driver's hands on the wheel.
static WHEEL: OnceLock<CustomArmPose> = OnceLock::new();
/// The arms of the driver the game just asked about, for `arm_angles`.
static ARMS: Mutex<Option<[[f32; 3]; 2]>> = Mutex::new(None);

pub fn register(r: &mut dyn Registrar) {
    let _ = WHEEL.set(r.register_arm_pose("vehicles:wheel", true, true));
}

/// `get_arm_pose`: a driver's hands go to the wheel, both of them.
pub fn arm_pose(entity: u32) -> Option<ArmPose> {
    let seated = pose(entity, 1.0, turned(entity)).filter(|_| is_driver(entity))?;
    *ARMS.lock().unwrap_or_else(|e| e.into_inner()) = Some(seated.arms);
    Some(ArmPose::Custom(*WHEEL.get()?))
}

/// `arm_pose_transform`: where those hands are.
pub fn arm_angles(event: &mut ArmPoseTransformEvent<'_>) {
    if WHEEL.get() != Some(&event.pose) {
        return;
    }
    if let Some([right, left]) = *ARMS.lock().unwrap_or_else(|e| e.into_inner()) {
        event.angles.right = right;
        event.angles.left = left;
    }
}

fn is_driver(entity: u32) -> bool {
    rider(entity).is_some_and(|r| r.driver)
}

/// With the animations mod: everyone seated, posed over the game's sitting.
#[cfg(feature = "animations")]
pub fn animate() {
    use animations::Bone;
    animations::add_layer(animations::Layer {
        id: "vehicles:seated",
        priority: 50,
        bones: &[
            Bone::Head,
            Bone::RightArm,
            Bone::LeftArm,
            Bone::RightLeg,
            Bone::LeftLeg,
            Bone::Torso,
            Bone::Root,
        ],
        pose: seated_pose,
    });
}

#[cfg(feature = "animations")]
fn seated_pose(s: &animations::State, out: &mut animations::Bones) -> f32 {
    use animations::{Bone, BonePose};
    use std::f32::consts::{PI, TAU};
    if !s.riding {
        return 0.0;
    }
    let Some(rider) = rider(s.entity) else {
        return 0.0;
    };
    // Seated, the body faces the way the vehicle goes, the head alone
    // turned: the whole of it when the mod draws all of it, else the arms
    // and legs (the game draws the body where it turned it).
    let body = (rider.look - s.look[0] + PI).rem_euclid(TAU) - PI;
    let mut yaw = s.look[0];
    if rider.bare {
        out.set(Bone::Root, BonePose::turned(0.0, -body, 0.0));
        yaw = rider.look;
    }
    let limbs = if rider.bare { 0.0 } else { body };
    TURNED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(s.entity, limbs);
    let Some(p) = pose(s.entity, s.ticks.fract(), limbs) else {
        return 0.0;
    };
    for (bone, [x, y, z]) in [(Bone::RightArm, p.arms[0]), (Bone::LeftArm, p.arms[1])] {
        let arm = BonePose::turned(x, y, z);
        out.set(
            bone,
            BonePose {
                bend: p.elbows,
                ..arm
            },
        );
    }
    for (bone, [x, y, z]) in [(Bone::RightLeg, p.legs[0]), (Bone::LeftLeg, p.legs[1])] {
        let leg = BonePose::turned(x, y, z);
        out.set(
            bone,
            BonePose {
                bend: p.knees,
                ..leg
            },
        );
    }
    out.set(Bone::Torso, BonePose::turned(p.torso[0], 0.0, p.torso[1]));
    out.set(
        Bone::Head,
        BonePose::turned(s.look[1] + p.head[0], yaw, p.head[1]),
    );
    1.0
}
