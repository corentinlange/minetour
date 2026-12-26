//! The people in the vehicles, as every client draws them, each frame, over
//! the game's own sitting (`set_player_pose`): the whole of them facing the
//! vehicle's front, in their place on its body as it is drawn, leaning with
//! it; the head turned to where they look; the driver's hands on the wheel.
//!
//! The game alone turns their body half way to where they look, from a seat
//! it draws a little late, and never leans it.
use crate::kind::{Seat, Spec};
use crate::physics::wrap;
use crate::ride::{self, Sway};
use crate::seats::to_world;
use crate::solid::{Pose, add, sub};
use crate::turn::{self, Turn};
use mod_api::{HumanoidPart, PartPose, PlayerBodyPose, PoseError};

/// How far a neck turns, in degrees.
const NECK: f64 = 75.0;
/// A rider's feet are drawn this far under the point they ride at.
const FEET: f64 = 0.6;
/// The game draws a player at this scale, and turns the whole of them about
/// the middle of their body, this high in their model (in blocks, y down).
const SCALE: f64 = 0.9375;
const MIDDLE: [f64; 3] = [0.0, 0.75, 0.0];
/// Their waist, in texels.
const WAIST: [f64; 3] = [0.0, 12.0, 0.0];

/// Someone seated, this frame.
pub struct Rider<'a> {
    pub spec: &'a Spec,
    pub place: usize,
    /// The vehicle, its springs and its steering wheel (degrees, left above
    /// 0) as they are drawn.
    pub vehicle: Pose,
    pub sway: Sway,
    pub wheel: f32,
    /// Where the game draws them, and the way it turned their body.
    pub at: [f64; 3],
    pub body: f64,
    /// Where they look: the yaw, and the pitch (degrees).
    pub look: [f64; 2],
    /// Something in a hand: a passenger's arms are then the game's.
    pub holding: bool,
}

pub fn pose(r: &Rider, out: &mut PlayerBodyPose) -> Result<(), PoseError> {
    let driver = r.place == 0;
    let p = ride::seated(driver, r.wheel, r.sway);
    let (turned, moved) = whole(r);
    out.set_root(placed(PartPose::ZERO, moved.map(|c| c * 16.0), &turned))?;

    let lean = turn::euler([p.torso[0].into(), 0.0, p.torso[1].into()]);
    let head = [
        r.look[1].to_radians() as f32 + p.head[0],
        head_yaw(r.look[0], r.vehicle.yaw).to_radians() as f32,
        p.head[1],
    ];
    set(out, HumanoidPart::Head, Some(head), &lean)?;
    set(out, HumanoidPart::Body, Some([0.0; 3]), &lean)?;
    let ours = driver || !r.holding;
    for (part, angles) in [HumanoidPart::RightArm, HumanoidPart::LeftArm]
        .into_iter()
        .zip(p.arms)
    {
        set(out, part, ours.then_some(angles), &lean)?;
        if ours {
            out.set_bend(part, 0.0, p.elbows)?;
        }
    }
    let level = turn::euler([0.0; 3]);
    for (part, angles) in [HumanoidPart::RightLeg, HumanoidPart::LeftLeg]
        .into_iter()
        .zip(p.legs)
    {
        set(out, part, Some(angles), &level)?;
        out.set_bend(part, 0.0, p.knees)?;
    }
    Ok(())
}

/// The head's turn from the vehicle's heading, as far as a neck goes: right
/// above 0. Past straight behind, it goes over to the other shoulder.
fn head_yaw(look: f64, vehicle: f64) -> f64 {
    wrap(look - vehicle).clamp(-NECK, NECK)
}

/// `part` at `angles` (or as the game posed it), then leaning at the waist.
fn set(
    out: &mut PlayerBodyPose,
    part: HumanoidPart,
    angles: Option<[f32; 3]>,
    lean: &Turn,
) -> Result<(), PoseError> {
    let from = match angles {
        Some(_) => out.at_rest(part),
        None => out.vanilla(part),
    };
    let from = from.ok_or(PoseError::NotPosable)?;
    let own = angles.unwrap_or([from.x_rot, from.y_rot, from.z_rot]);
    let from_waist = sub([from.x, from.y, from.z].map(f64::from), WAIST);
    let at = add(WAIST, turn::apply(lean, from_waist));
    let turned = turn::mul(lean, &turn::euler(own.map(f64::from)));
    out.set(part, placed(from, at, &turned))
}

/// `pose` moved to `at` (texels) and turned as `t`.
fn placed(mut pose: PartPose, at: [f64; 3], t: &Turn) -> PartPose {
    [pose.x, pose.y, pose.z] = at.map(|c| c as f32);
    [pose.x_rot, pose.y_rot, pose.z_rot] = turn::angles(t).map(|a| a as f32);
    pose
}

/// From a model's frame (+x its left, y down, -z ahead) facing `yaw` to the
/// world's.
fn model(yaw: f64) -> Turn {
    let (sin, cos) = (180.0 - yaw).to_radians().sin_cos();
    [[-cos, 0.0, sin], [0.0, -1.0, 0.0], [sin, 0.0, cos]]
}

/// From the vehicle's frame to the world's.
fn frame(yaw: f64) -> Turn {
    let [x, y, z] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|a| to_world(a, yaw));
    turn::undo(&[x, y, z])
}

/// Where the feet of the one in `seat` are on a body swaying as `sway`
/// (vehicle's frame), and its turn, as the renderer leans it about its axles.
fn on_the_body(spec: &Spec, seat: Seat, sway: Sway) -> ([f64; 3], Turn) {
    let [pitch, roll] = [sway.pitch, sway.roll].map(|a| -f64::from(a).to_radians());
    let turned = turn::mul(
        &turn::euler([pitch, 0.0, 0.0]),
        &turn::euler([0.0, 0.0, roll]),
    );
    let axles = [0.0, f64::from(spec.shape.wheels[0].0[1]) / 16.0, 0.0];
    let feet = [seat[0], seat[1] - FEET, seat[2]];
    let mut at = add(axles, turn::apply(&turned, sub(feet, axles)));
    at[1] += f64::from(sway.lift);
    (at, turned)
}

/// How the whole model turns and moves (blocks, in its own frame) from where
/// the game draws it to its place on the vehicle.
fn whole(r: &Rider) -> (Turn, [f64; 3]) {
    let (feet, leaning) = on_the_body(r.spec, r.spec.seats[r.place], r.sway);
    let (vehicle, to_model) = (frame(r.vehicle.yaw), turn::undo(&model(r.body)));
    let leaning = turn::mul(&vehicle, &turn::mul(&leaning, &turn::undo(&vehicle)));
    let turned = turn::mul(&to_model, &turn::mul(&leaning, &model(r.vehicle.yaw)));
    let feet = add(r.vehicle.pos, turn::apply(&vehicle, feet));
    let moved = turn::apply(&to_model, sub(feet, r.at)).map(|c| c / SCALE);
    let about_middle = sub(MIDDLE, turn::apply(&turned, MIDDLE));
    (turned, add(moved, about_middle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;

    const YAWS: [f64; 8] = [0.0, 45.0, 90.0, 179.0, 180.0, -179.0, -90.0, -30.0];

    fn rider(vehicle: f64, body: f64, look: f64) -> Rider<'static> {
        let spec = Kind::Car.spec();
        let pos = [10.0, 64.0, -20.0];
        let feet = add(spec.seats[1], [0.0, -FEET, 0.0]);
        Rider {
            spec,
            place: 1,
            vehicle: Pose { pos, yaw: vehicle },
            sway: Sway::default(),
            wheel: 0.0,
            at: add(pos, to_world(feet, vehicle)),
            body,
            look: [look, 10.0],
            holding: false,
        }
    }

    /// A point of the model (blocks, y down from the feet) in the world, as
    /// the game draws it with the root's turn and move.
    fn drawn(r: &Rider, p: [f64; 3]) -> [f64; 3] {
        let (turned, moved) = whole(r);
        let p = add(turn::apply(&turned, add(p, MIDDLE)), sub(moved, MIDDLE));
        add(r.at, turn::apply(&model(r.body), p.map(|c| c * SCALE)))
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
    }

    #[test]
    fn the_body_faces_the_front_whatever_the_game_did() {
        for vehicle in YAWS {
            for body in YAWS {
                let r = rider(vehicle, body, 0.0);
                let feet = drawn(&r, [0.0; 3]);
                assert!(close(feet, r.at), "{vehicle} {body}");
                let ahead = sub(drawn(&r, [0.0, 0.0, -1.0 / SCALE]), feet);
                assert!(close(ahead, to_world([0.0, 0.0, 1.0], vehicle)));
                let up = sub(drawn(&r, [0.0, -1.0 / SCALE, 0.0]), feet);
                assert!(close(up, [0.0, 1.0, 0.0]));
            }
        }
    }

    /// Drawn a tick late by the game, they are still in their place; and on
    /// a body leaning, they lean with it.
    #[test]
    fn they_stay_in_their_place_and_lean() {
        let mut r = rider(130.0, -60.0, 0.0);
        let place = r.at;
        r.at = add(r.at, [0.6, -0.1, 0.3]);
        assert!(close(drawn(&r, [0.0; 3]), place));
        r.sway = Sway::leaning(4.0, 0.0);
        let up = sub(drawn(&r, [0.0, -1.0, 0.0]), drawn(&r, [0.0; 3]));
        let back = to_world([0.0, 0.0, -1.0], 130.0);
        assert!(up[0] * back[0] + up[2] * back[2] > 0.05, "nose up: back");
        r.sway = Sway::leaning(0.0, 4.0);
        let up = sub(drawn(&r, [0.0, -1.0, 0.0]), drawn(&r, [0.0; 3]));
        let left = to_world([1.0, 0.0, 0.0], 130.0);
        assert!(up[0] * left[0] + up[2] * left[2] > 0.05, "to its left");
    }

    #[test]
    fn the_head_goes_where_they_look_as_far_as_a_neck() {
        for vehicle in YAWS {
            for turned in [-60.0, 0.0, 30.0, 75.0] {
                assert!((head_yaw(vehicle + turned, vehicle) - turned).abs() < 1e-9);
                // The game's yaws don't stop at a turn.
                assert!((head_yaw(vehicle + turned + 720.0, vehicle) - turned).abs() < 1e-9);
            }
            assert_eq!(head_yaw(vehicle + 120.0, vehicle), NECK);
            assert_eq!(head_yaw(vehicle - 120.0, vehicle), -NECK);
        }
        assert!((head_yaw(-170.0, 170.0) - 20.0).abs() < 1e-9);
    }

    #[test]
    fn everyone_is_posed() {
        let rest = |part| {
            let mut pose = PartPose::ZERO;
            pose.y = if part == HumanoidPart::LeftLeg {
                12.0
            } else {
                0.0
            };
            pose
        };
        let vanilla = |_| {
            let mut pose = PartPose::ZERO;
            pose.x_rot = -0.6;
            pose
        };
        let posed = |r: &Rider| {
            let mut out = PlayerBodyPose::new(rest, vanilla);
            pose(r, &mut out).unwrap();
            out
        };
        let mut r = rider(90.0, 20.0, 120.0);
        let p = posed(&r);
        let head = p.get(HumanoidPart::Head).unwrap();
        assert!((head.y_rot - 30f32.to_radians()).abs() < 1e-5);
        assert!((head.x_rot - 10f32.to_radians()).abs() < 1e-5);
        assert!(p.root().is_some() && p.is_bent(HumanoidPart::LeftLeg));
        assert!((p.get(HumanoidPart::LeftLeg).unwrap().y - 12.0).abs() < 1e-5);
        // A passenger's arms holding something are left to the game; the
        // driver's hands stay on the wheel.
        r.holding = true;
        let arm = |p: &PlayerBodyPose| p.get(HumanoidPart::RightArm).unwrap().x_rot;
        assert!((arm(&posed(&r)) + 0.6).abs() < 1e-5);
        r.place = 0;
        assert!(arm(&posed(&r)) < -0.7);
    }
}
