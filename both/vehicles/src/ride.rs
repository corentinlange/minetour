//! How a vehicle looks as it goes, worked out by each client from what it
//! sees of it tick after tick: the wheels rolling and steering, the body on
//! its springs (squatting as it speeds up, diving as it brakes, leaning out
//! of a turn, jolted by a step), and the people in it: the driver's hands
//! on the wheel, everyone seated and swaying with the body. Pure.

/// How far the front wheels turn, at most, in degrees.
pub const MAX_STEER: f32 = 30.0;
/// The steering wheel turns this many times as far as the front wheels.
pub const STEERING_RATIO: f32 = 3.0;

/// The front wheels' turn (degrees, left above 0) after a tick in which the
/// vehicle turned `turn` degrees (right above 0, as yaws go) at `speed`
/// blocks a tick, when it turns `rate` degrees a tick at speed with its
/// wheels turned all the way. Slower, it turns less for the same wheels, as
/// `physics::step` has it. Hardly moving, they stay as they were (`was`).
pub fn steer(turn: f64, speed: f64, rate: f64, was: f32) -> f32 {
    if speed.abs() <= 0.02 {
        return was;
    }
    let grip = (speed.abs() / 0.15).min(1.0);
    let wanted = (-turn / (rate * grip) * speed.signum()).clamp(-1.0, 1.0) as f32 * MAX_STEER;
    was + (wanted - was) * 0.4
}

/// How far the wheels roll in a tick at `speed`, in degrees.
pub fn roll(speed: f64, radius: f64) -> f32 {
    (speed / radius).to_degrees() as f32
}

/// The body on its springs, in degrees: `pitch` nose up above 0, `roll`
/// leaning to its left above 0 (the left side down); `lift` in blocks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sway {
    pub pitch: f32,
    pub roll: f32,
    pub lift: f32,
    moving: [f32; 3],
}

/// What the body feels in a tick, in blocks a tick per tick: the speed
/// gained along its heading (`ahead`, braking below 0), pushed out of a
/// turn (`out`, to its left above 0) and the rise gained (`up`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Push {
    pub ahead: f32,
    pub out: f32,
    pub up: f32,
}

const MAX_PITCH: f32 = 4.0;
const MAX_ROLL: f32 = 4.0;
const MAX_LIFT: f32 = 0.12;

impl Sway {
    /// A tick on the springs: they lean toward what the body feels and swing
    /// back, a little bouncy; a jolt up or down kicks them.
    pub fn step(&mut self, push: Push) {
        let target = [
            (push.ahead * 70.0).clamp(-MAX_PITCH, MAX_PITCH),
            (push.out * 55.0).clamp(-MAX_ROLL, MAX_ROLL),
            0.0,
        ];
        // Rising onto a step squats it and lifts its nose a little.
        self.moving[2] -= push.up * 0.35;
        self.moving[0] += push.up * 4.0;
        let mut now = [self.pitch, self.roll, self.lift];
        for i in 0..3 {
            self.moving[i] += (target[i] - now[i]) * 0.25 - self.moving[i] * 0.35;
            now[i] += self.moving[i];
        }
        self.pitch = now[0].clamp(-MAX_PITCH * 1.5, MAX_PITCH * 1.5);
        self.roll = now[1].clamp(-MAX_ROLL * 1.5, MAX_ROLL * 1.5);
        self.lift = now[2].clamp(-MAX_LIFT, MAX_LIFT);
    }

    pub fn lerp(self, to: Sway, t: f32) -> Sway {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Sway {
            pitch: mix(self.pitch, to.pitch),
            roll: mix(self.roll, to.roll),
            lift: mix(self.lift, to.lift),
            moving: to.moving,
        }
    }
}

/// A seated person's pose, in the game's model frame (radians; x then y then
/// z; +x their left, +y down, -z ahead), as the animations library and the
/// game's arm poses take it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(feature = "animations"), allow(dead_code))]
pub struct Seated {
    /// Right arm, then left.
    pub arms: [[f32; 3]; 2],
    /// The elbows' bend (forward below 0).
    pub elbows: f32,
    pub legs: [[f32; 3]; 2],
    /// The knees' bend (back above 0).
    pub knees: f32,
    /// The upper body's lean: forward (x) and to the left (z).
    pub torso: [f32; 2],
    /// The head's tilt on top of where it looks: forward (x), to the left (z).
    pub head: [f32; 2],
}

/// Where the hands hold the wheel when it is straight: degrees from its top,
/// to the left above 0 (right hand, then left: twenty to four, as the wheel
/// is close to the chest and the arms reach down to it).
const GRIP: [f32; 2] = [-120.0, 120.0];

/// How someone sits in a vehicle swaying as `sway`: the driver's hands on a
/// wheel turned `wheel` degrees (left above 0), a passenger's on the knees.
/// Their body turned `body` radians from the vehicle's heading (right above
/// 0), the arms and legs still reach ahead.
pub fn seated(driver: bool, wheel: f32, sway: Sway, body: f32) -> Seated {
    let arms = if driver {
        // The hands go round with the wheel, a quarter of a turn at most.
        let turned = wheel.clamp(-90.0, 90.0);
        GRIP.map(|grip| {
            let at = (grip + turned).to_radians();
            let side = if grip < 0.0 { -1.0 } else { 1.0 };
            // A hand higher on the rim lifts the arm; across, it swings the arm in.
            let up = at.cos();
            let across = at.sin() - 1.2 * side;
            [-0.9 - 0.3 * up, -0.35 * across, 0.1 * side * up]
        })
    } else {
        [[-0.5, 0.15, 0.05], [-0.5, -0.15, -0.05]]
    };
    // Pushed back as it speeds up, forward as it brakes, out of a turn; the
    // head nods a little more than the body.
    let forward = (-sway.pitch * 0.045).clamp(-0.3, 0.3);
    let out = (sway.roll * 0.05).clamp(-0.3, 0.3);
    let ahead = |limbs: [[f32; 3]; 2]| limbs.map(|[x, y, z]| [x, y - body, z]);
    Seated {
        arms: ahead(arms),
        elbows: if driver { -0.35 } else { -0.7 },
        legs: ahead([[-1.4, 0.08, 0.0], [-1.4, -0.08, 0.0]]),
        knees: 0.7,
        torso: [forward, out],
        head: [forward * 0.6, out * 0.8],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheels_steer_the_way_it_turns() {
        // Turning left (yaw going down) going forward: wheels to the left.
        let mut a = 0.0;
        for _ in 0..20 {
            a = steer(-5.0, 0.5, 5.0, a);
        }
        assert!((a - MAX_STEER).abs() < 0.1, "{a}");
        // The same turn backing up: the wheels the other way.
        let mut b = 0.0;
        for _ in 0..20 {
            b = steer(-1.0, -0.2, 5.0, b);
        }
        assert!(b < -5.0, "{b}");
        // Slowly, a small turn is still the wheels all the way.
        let mut c = 0.0;
        for _ in 0..20 {
            c = steer(2.5, 0.075, 5.0, c);
        }
        assert!((c + MAX_STEER).abs() < 0.1, "{c}");
        // Never past the end, and still where they were when it stops.
        assert!(steer(-90.0, 0.7, 5.0, 0.0).abs() <= MAX_STEER);
        assert_eq!(steer(10.0, 0.0, 5.0, 12.0), 12.0);
        // Straight on, they come back to the middle.
        let mut d = 25.0;
        for _ in 0..20 {
            d = steer(0.0, 0.5, 5.0, d);
        }
        assert!(d.abs() < 0.01);
    }

    #[test]
    fn wheels_roll_with_the_speed() {
        // A wheel of radius r rolls a whole turn over 2 pi r.
        let r = 0.4375;
        let turn: f32 = (0..100)
            .map(|_| roll(2.0 * std::f64::consts::PI * r / 100.0, r))
            .sum();
        assert!((turn - 360.0).abs() < 0.01);
        assert!(roll(-0.3, r) < 0.0);
    }

    fn settle(push: Push, ticks: usize) -> Sway {
        let mut s = Sway::default();
        for _ in 0..ticks {
            s.step(push);
        }
        s
    }

    #[test]
    fn the_body_squats_dives_and_leans_out_of_turns() {
        let speeding = settle(
            Push {
                ahead: 0.028,
                ..Push::default()
            },
            60,
        );
        assert!(speeding.pitch > 1.0 && speeding.pitch <= MAX_PITCH);
        let braking = settle(
            Push {
                ahead: -0.07,
                ..Push::default()
            },
            60,
        );
        assert!(braking.pitch < -3.0 && braking.pitch >= -MAX_PITCH - 1e-6);
        let turning = settle(
            Push {
                out: 0.065,
                ..Push::default()
            },
            60,
        );
        assert!(turning.roll > 2.0 && turning.roll <= MAX_ROLL);
        // Let go, it comes back level.
        let mut s = braking;
        for _ in 0..80 {
            s.step(Push::default());
        }
        assert!(s.pitch.abs() < 0.05 && s.roll.abs() < 0.05);
        // A step: it sinks, then settles back.
        let mut s = Sway::default();
        s.step(Push {
            up: 0.3,
            ..Push::default()
        });
        s.step(Push {
            up: -0.3,
            ..Push::default()
        });
        assert!(s.lift < 0.0);
        for _ in 0..80 {
            s.step(Push::default());
        }
        assert!(s.lift.abs() < 0.005);
        // However hard it is shaken, it stays within bounds.
        let mut s = Sway::default();
        for i in 0..200 {
            let k = if i % 2 == 0 { 1.0 } else { -1.0 };
            s.step(Push {
                ahead: k,
                out: -k,
                up: k,
            });
            assert!(s.pitch.abs() <= MAX_PITCH * 1.5 && s.roll.abs() <= MAX_ROLL * 1.5);
            assert!(s.lift.abs() <= MAX_LIFT);
        }
    }

    #[test]
    fn the_hands_follow_the_wheel() {
        let level = Sway::default();
        let straight = seated(true, 0.0, level, 0.0);
        // Both arms ahead, the same either side.
        let [right, left] = straight.arms;
        assert!(right[0] < -0.6 && left[0] < -0.6);
        assert!((right[0] - left[0]).abs() < 1e-6 && (right[1] + left[1]).abs() < 1e-6);
        // Wheel turned left: the right hand rises, the left one drops.
        let [r, l] = seated(true, 60.0, level, 0.0).arms;
        assert!(r[0] < right[0] && l[0] > left[0]);
        let [r2, l2] = seated(true, -60.0, level, 0.0).arms;
        assert!(r2[0] > right[0] && l2[0] < left[0]);
        // A passenger's hands rest low, whatever the wheel does.
        let p = seated(false, 90.0, level, 0.0);
        assert_eq!(p.arms, seated(false, 0.0, level, 0.0).arms);
        assert!(p.arms[0][0] > -0.8);
    }

    #[test]
    fn people_sway_with_the_body() {
        let braking = Sway {
            pitch: -4.0,
            ..Sway::default()
        };
        let s = seated(false, 0.0, braking, 0.0);
        assert!(s.torso[0] > 0.1 && s.head[0] > 0.0, "forward");
        let speeding = Sway {
            pitch: 2.0,
            ..Sway::default()
        };
        assert!(seated(true, 0.0, speeding, 0.0).torso[0] < 0.0, "back");
        let leaning = Sway {
            roll: 3.0,
            ..Sway::default()
        };
        assert!(
            seated(true, 0.0, leaning, 0.0).torso[1] > 0.1,
            "to the left"
        );
        let level = seated(true, 0.0, Sway::default(), 0.0);
        assert_eq!(level.torso, [0.0, 0.0]);
        // A body the game turned right: arms and legs turn back left, ahead.
        let turned = seated(true, 0.0, Sway::default(), 0.5);
        for i in 0..2 {
            assert!((turned.arms[i][1] - (level.arms[i][1] - 0.5)).abs() < 1e-6);
            assert!((turned.legs[i][1] - (level.legs[i][1] - 0.5)).abs() < 1e-6);
        }
    }
}
