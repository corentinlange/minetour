//! How a person drawn moves, followed tick by tick from where it is: its
//! real speed, the walk's phase, how it turns and rises. Each value is kept
//! for the last two ticks, and a frame takes it between them.
use crate::pose::stride;
use std::f32::consts::TAU;
use std::time::Instant;

pub struct Motion {
    pub seen: Instant,
    /// What the last frame drawn said: the body's yaw (degrees), on the
    /// ground (None when it can't say: see `tick`).
    pub yaw: f32,
    pub on_ground: Option<bool>,
    /// Until when the game moves the arms itself (a swing).
    pub busy: Option<Instant>,
    /// Where it is this frame, at the last tick (drawn between that and `at`).
    pub here: Option<[f64; 3]>,
    at: Option<[f64; 3]>,
    last_yaw: Option<f32>,
    speed: [f32; 2],
    accel: [f32; 2],
    turn: [f32; 2],
    step: [f32; 2],
    rise: [f32; 2],
    air: [f32; 2],
    /// Where `air` is heading: two easings one after the other, so that
    /// it sets off and arrives gently.
    air_aim: f32,
}

/// Its motion between two ticks, `partial` of the way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    pub speed: f32,
    pub accel: f32,
    pub turn: f32,
    pub step: f32,
    pub rise: f32,
    pub air: f32,
}

impl Motion {
    pub fn new() -> Self {
        Self {
            seen: Instant::now(),
            yaw: 0.0,
            on_ground: Some(true),
            busy: None,
            here: None,
            at: None,
            last_yaw: None,
            speed: [0.0; 2],
            accel: [0.0; 2],
            turn: [0.0; 2],
            step: [0.0; 2],
            rise: [0.0; 2],
            air: [0.0; 2],
            air_aim: 0.0,
        }
    }

    /// One tick, the entity now at `at`.
    pub fn tick(&mut self, at: Option<[f64; 3]>) {
        let (mut moved, mut dy) = (0.0, 0.0);
        if let (Some(a), Some(b)) = (self.at, at) {
            let flat = (b[0] - a[0]).hypot(b[2] - a[2]) as f32;
            // Further is a teleport.
            if flat < 2.0 {
                moved = flat;
                dy = (b[1] - a[1]) as f32;
            }
        }
        self.at = at;
        let turned = self
            .last_yaw
            .map_or(0.0, |y| -wrap(self.yaw - y).to_radians());
        self.last_yaw = Some(self.yaw);

        // Smoothed over a few ticks: a stop settles, a start leans.
        let speed = ease(self.speed[1], moved, 0.4);
        let accel = ease(self.accel[1], speed - self.speed[1], 0.3);
        let step = self.step[1] + TAU * moved / stride(speed);
        // Not told, on the ground while the feet keep their height.
        let ground = if self.on_ground.unwrap_or(dy == 0.0) {
            0.0
        } else {
            1.0
        };
        push(&mut self.accel, accel);
        push(&mut self.speed, speed);
        let turn = ease(self.turn[1], turned, 0.3);
        let rise = ease(self.rise[1], dy, 0.5);
        self.air_aim = ease(self.air_aim, ground, 0.5);
        let air = ease(self.air[1], self.air_aim, 0.5);
        push(&mut self.turn, turn);
        push(&mut self.step, step);
        push(&mut self.rise, rise);
        push(&mut self.air, air);
        // Kept small for the float's sake, both ticks alike.
        if self.step[0] > 64.0 * TAU {
            self.step = self.step.map(|s| s - 64.0 * TAU);
        }
    }

    /// Where it's drawn, `partial` of the way from where it stood at the
    /// start of the tick to where it is now.
    pub fn drawn_at(&self, partial: f32) -> Option<[f64; 3]> {
        let here = self.here?;
        let from = self.at.unwrap_or(here);
        Some(std::array::from_fn(|i| {
            from[i] + (here[i] - from[i]) * f64::from(partial)
        }))
    }

    pub fn now(&self, partial: f32) -> Now {
        let at = |v: [f32; 2]| v[0] + (v[1] - v[0]) * partial;
        Now {
            speed: at(self.speed),
            accel: at(self.accel),
            turn: at(self.turn),
            step: at(self.step),
            rise: at(self.rise),
            air: at(self.air),
        }
    }
}

/// How far a player's head turns from the body before the body follows.
const HEAD_FREE: f32 = 50.0;

/// The yaw (degrees) of a player's body a tick on, as the game turns it:
/// toward where they walk (`moved`, blocks along x and z this tick), facing
/// where they look if they walk backwards, three tenths of the way a tick;
/// and never more than `HEAD_FREE` from where they look (`look`). The game
/// tells a client this for the others only, not for its own player.
pub fn body_follows(body: f32, look: f32, moved: [f64; 2]) -> f32 {
    let [dx, dz] = moved;
    let mut aim = body;
    if dx * dx + dz * dz > 0.0025 {
        aim = (dz.atan2(dx).to_degrees() - 90.0) as f32;
        let back = wrap(look - aim).abs();
        if back > 95.0 && back < 265.0 {
            aim -= 180.0;
        }
    }
    let mut body = body + wrap(aim - body) * 0.3;
    let head = wrap(look - body);
    if head.abs() > HEAD_FREE {
        body += head - HEAD_FREE.copysign(head);
    }
    body
}

fn push(v: &mut [f32; 2], to: f32) {
    *v = [v[1], to];
}

fn ease(from: f32, to: f32, by: f32) -> f32 {
    from + (to - from) * by
}

/// An angle in degrees, between -180 and 180.
pub fn wrap(degrees: f32) -> f32 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walking_takes_a_step_a_stride_and_stopping_settles() {
        let mut m = Motion::new();
        for i in 0..200 {
            m.tick(Some([0.0, 64.0, i as f64 * 0.216]));
        }
        let now = m.now(1.0);
        assert!((now.speed - 0.216).abs() < 1e-3, "{now:?}");
        // One cycle every stride: phase per tick = TAU * 0.216 / stride.
        let per_tick = m.step[1] - m.step[0];
        assert!((per_tick - TAU * 0.216 / stride(0.216)).abs() < 1e-3);
        m.tick(Some([0.0, 64.0, 199.0 * 0.216]));
        let stopping = m.now(1.0);
        assert!(stopping.speed > 0.1 && stopping.accel < 0.0, "{stopping:?}");
    }

    #[test]
    fn the_body_follows_the_look_and_the_way_walked() {
        // Looking 80 degrees away, standing: the body comes within 50.
        let body = body_follows(0.0, 80.0, [0.0, 0.0]);
        assert!((body - 30.0).abs() < 1e-4, "{body}");
        // Walking south (+z, yaw 0) while looking south-west: the body
        // turns to where it walks.
        let mut body = 40.0;
        for _ in 0..20 {
            body = body_follows(body, 40.0, [0.0, 0.2]);
        }
        assert!(body.abs() < 0.1, "{body}");
        // Walking backwards (north, looking south): it keeps facing south.
        let body = body_follows(0.0, 0.0, [0.0, -0.2]);
        assert!(body.abs() < 1e-4, "{body}");
    }

    #[test]
    fn untold_it_walks_on_the_ground_and_jumps_in_the_air() {
        // The game's own player: its render state never says it is on the
        // ground.
        let mut m = Motion::new();
        m.on_ground = None;
        for i in 0..40 {
            m.tick(Some([0.0, 64.0, i as f64 * 0.216]));
        }
        assert_eq!(m.now(1.0).air, 0.0);
        for (i, y) in [64.42, 64.75, 65.0].into_iter().enumerate() {
            m.tick(Some([0.0, y, (40 + i) as f64 * 0.216]));
        }
        assert!(m.now(1.0).air > 0.5, "{:?}", m.now(1.0));
    }

    #[test]
    fn a_teleport_is_no_step_and_turns_wrap() {
        let mut m = Motion::new();
        m.yaw = 179.0;
        m.tick(Some([0.0; 3]));
        m.yaw = -179.0;
        m.tick(Some([100.0, 0.0, 0.0]));
        assert_eq!(m.now(1.0).speed, 0.0);
        // Two degrees to the right, not 358 to the left.
        assert!(m.turn[1] < 0.0 && m.turn[1] > -0.03, "{:?}", m.turn);
    }
}
