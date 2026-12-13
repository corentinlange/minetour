//! Standing, walking, running and sneaking, worked out each frame from how
//! the player really moves, no clips: the look of Smooth Player Animations
//! first (knees and elbows that bend, feet in step with the ground, a lean
//! when starting, stopping and turning), and of Fresh Animations (the bounce
//! of each step, shoulders that swing against the hips, a head that keeps
//! still). Only the public API is used, as another mod would.
use crate::{Bone, BonePose, Bones, Layer, State, add_layer};

pub fn add() {
    add_layer(Layer {
        id: "animations:locomotion",
        priority: 0,
        bones: &Bone::ALL,
        pose,
    });
}

fn pose(s: &State, out: &mut Bones) -> f32 {
    if s.riding {
        return 0.0;
    }
    // 0 standing to 1 at a walk; 0 walking to 1 sprinting.
    let walk = smooth(s.speed / 0.16);
    let run = smooth((s.speed - 0.225) / 0.045);
    let crouch = if s.crouching { 1.0 } else { 0.0 };
    let (sin, cos) = s.step.sin_cos();
    let breath = (s.ticks * 0.075).sin();
    let still = 1.0 - walk;

    // The legs swing to the phase, the knee folding and the thigh lifting
    // as a leg passes forward, so that the foot clears the ground.
    let reach = lerp(0.5, 0.6, run) * walk * (1.0 - 0.4 * crouch);
    let fold = lerp(1.1, 1.5, run) * walk;
    let lift = lerp(0.3, 0.45, run) * walk;
    let knee = lerp(0.12, 0.3, run) * walk + 0.35 * crouch + 0.04 * still;
    // Just landed: the knees take the fall and the body sinks, most as the
    // jump's pose has half gone.
    let landing = if s.on_ground {
        4.0 * s.air * (1.0 - s.air)
    } else {
        0.0
    };
    for (bone, side) in [(Bone::RightLeg, 1.0), (Bone::LeftLeg, -1.0)] {
        let swinging = soft_half(-sin * side);
        let mut leg = BonePose::turned(
            -reach * cos * side - lift * swinging - 0.6 * landing,
            0.0,
            0.0,
        );
        leg.bend = knee + fold * swinging + 1.2 * landing;
        leg.offset[2] = 4.0 * crouch;
        out.set(bone, airborne(bone, leg, s));
    }

    // The arms swing against the legs, the elbows bent, more when running.
    let swing = lerp(0.45, 0.95, run) * walk;
    let elbow = lerp(0.2, 1.3, run) * walk + 0.08 * still;
    let shoulders = lerp(0.1, 0.16, run) * walk * cos;
    // The forearms come a little after the arms, as if swung by them.
    let late = (s.step - 0.5).cos();
    for (bone, side) in [(Bone::RightArm, 1.0), (Bone::LeftArm, -1.0)] {
        let forward = soft_half(-late * side);
        let mut arm = BonePose::turned(
            swing * cos * side - 0.2 * run + 0.4 * crouch,
            0.0,
            side * (0.05 + 0.03 * breath * still + 0.1 * run),
        );
        arm.bend = -(elbow + 0.4 * walk * forward);
        // Carried by the shoulders' turn.
        arm.offset = [0.0, 3.2 * crouch, 5.0 * shoulders.sin() * side];
        out.set(bone, airborne(bone, arm, s));
    }

    let mut body = BonePose::turned(0.5 * crouch, shoulders, 0.0);
    body.offset[1] = 3.2 * crouch;
    out.set(Bone::Body, body);

    // The head looks where the player does, against the shoulders' turn,
    // nodding a little after each step lands.
    let nod = 0.03 * walk * (2.0 * s.step - 0.6).cos();
    let mut head = BonePose::turned(
        s.look[1] - 0.02 * breath * still + nod,
        s.look[0] - shoulders,
        0.0,
    );
    head.offset[1] = 4.2 * crouch;
    out.set(Bone::Head, head);

    // The upper body leans into a run and a start, back on a stop, and
    // sways over the foot it stands on.
    let lean = lerp(0.04, 0.28, run) * walk + (s.accel * 5.0).clamp(-0.2, 0.25);
    let waist = BonePose::turned(
        lean * (1.0 - crouch) + 0.015 * breath * still,
        0.0,
        0.04 * walk * sin * (1.0 - run),
    );
    out.set(Bone::Torso, waist);

    // Each step lowers the body as the legs part and lifts it as they pass;
    // a turn leans the whole player in.
    let ground = 1.0 - s.air;
    let bounce = lerp(0.5, 1.1, run) * walk * ground * (cos * cos - 0.5)
        + 2.0 * (1.0 - (0.6 * landing).cos());
    let mut root = BonePose::turned(0.0, 0.0, (4.0 * s.speed * s.turn).clamp(-0.25, 0.25));
    root.offset = [-0.3 * walk * sin * (1.0 - run), bounce, 0.0];
    out.set(Bone::Root, root);
    1.0
}

/// A limb in a jump: the legs one ahead and bent, the arms a little out.
fn airborne(bone: Bone, ground: BonePose, s: &State) -> BonePose {
    if s.air <= 0.0 {
        return ground;
    }
    let falling = smooth(-s.rise / 0.3);
    let air = match bone {
        Bone::RightLeg => BonePose {
            bend: 0.7 - 0.4 * falling,
            ..BonePose::turned(-0.45, 0.0, 0.0)
        },
        Bone::LeftLeg => BonePose {
            bend: 0.3,
            ..BonePose::turned(0.2, 0.0, 0.0)
        },
        Bone::RightArm => BonePose {
            bend: -0.5,
            ..BonePose::turned(-0.3, 0.0, 0.2 + 0.3 * falling)
        },
        _ => BonePose {
            bend: -0.5,
            ..BonePose::turned(0.25, 0.0, -0.2 - 0.3 * falling)
        },
    };
    let air_pose = BonePose {
        offset: ground.offset,
        ..air
    };
    // Back on the ground, the legs leave it sooner for the landing's.
    let weight = if s.on_ground {
        s.air * (0.5 + 0.5 * s.air)
    } else {
        s.air
    };
    ground.lerp(air_pose, weight)
}

/// For x going round from -1 to 1 and back: 0 at -1, 1 at 1, smoothly all
/// the way (no corner where it would start from 0).
fn soft_half(x: f32) -> f32 {
    let x = (1.0 + x.clamp(-1.0, 1.0)) / 2.0;
    x * x
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walking(speed: f32, step: f32) -> Bones {
        let state = State {
            speed,
            step,
            on_ground: true,
            ..State::default()
        };
        let mut out = Bones::default();
        assert_eq!(pose(&state, &mut out), 1.0);
        out
    }

    #[test]
    fn legs_and_arms_swing_against_each_other() {
        let at = walking(0.216, 0.0);
        let right_leg = at.get(Bone::RightLeg).unwrap();
        let right_arm = at.get(Bone::RightArm).unwrap();
        // The right foot ahead, the right arm back.
        assert!(right_leg.rotation[0] < -0.3 && right_arm.rotation[0] > 0.2);
        let left_leg = at.get(Bone::LeftLeg).unwrap();
        assert!(left_leg.rotation[0] > 0.3);
    }

    #[test]
    fn the_knee_folds_on_the_leg_passing_forward() {
        // A quarter turn on, the right leg swings forward.
        let at = walking(0.216, -std::f32::consts::FRAC_PI_2);
        let right = at.get(Bone::RightLeg).unwrap().bend;
        let left = at.get(Bone::LeftLeg).unwrap().bend;
        assert!(right > 0.7 && left < 0.3, "{right} {left}");
    }

    #[test]
    fn running_leans_and_swings_wider_than_walking() {
        let walk = walking(0.216, 0.0);
        let run = walking(0.28, 0.0);
        let lean = |b: &Bones| b.get(Bone::Torso).unwrap().rotation[0];
        assert!(lean(&run) > lean(&walk) + 0.15);
        let reach = |b: &Bones| b.get(Bone::RightLeg).unwrap().rotation[0];
        assert!(reach(&run) < reach(&walk));
    }

    #[test]
    fn standing_still_only_breathes() {
        let still = walking(0.0, 1.0);
        let leg = still.get(Bone::RightLeg).unwrap();
        assert_eq!(leg.rotation, [0.0; 3]);
        assert_eq!(still.get(Bone::Root).unwrap().offset, [0.0; 3]);
    }

    #[test]
    fn riders_are_left_to_the_game() {
        let state = State {
            riding: true,
            ..State::default()
        };
        assert_eq!(pose(&state, &mut Bones::default()), 0.0);
    }
}
