//! What a Jacqueline does, without the game: how the nausea adds up from
//! one drink to the next, how much the view sways for it, and which way a
//! mixer is set down. Pure, so it is tested here.

/// How long one Jacqueline adds to the nausea, in ticks (20 seconds).
pub const DRINK_TICKS: i32 = 400;
/// The nausea never lasts longer than this, in ticks (5 minutes).
pub const MAX_TICKS: i32 = 6000;
/// Its strongest level, from 0 (Nausea X).
pub const MAX_LEVEL: i32 = 9;

/// The nausea after one more Jacqueline, from the one there is (`ticks`
/// left, `level` from 0), if any: one level up and twenty seconds more.
/// An endless one stays endless.
pub fn stacked(now: Option<(i32, i32)>) -> (i32, i32) {
    match now {
        None => (DRINK_TICKS, 0),
        Some((ticks, level)) => {
            let ticks = if ticks < 0 {
                -1
            } else {
                (ticks + DRINK_TICKS).min(MAX_TICKS)
            };
            (ticks, (level + 1).clamp(0, MAX_LEVEL))
        }
    }
}

/// How far the view sways at nausea `level` (from 0), `time` ticks into the
/// game: pitch, yaw and roll in degrees. The first level is the game's own
/// nausea alone; each one after sways it a little more, slowly and never in
/// step, as a drunk walks.
pub fn sway(level: i32, time: f64) -> [f32; 3] {
    let strength = f64::from(level.clamp(0, MAX_LEVEL));
    if strength == 0.0 {
        return [0.0; 3];
    }
    let wave = |period: f64, phase: f64| (std::f64::consts::TAU * time / period + phase).sin();
    let roll = 1.1 * strength * (0.7 * wave(97.0, 0.0) + 0.3 * wave(41.0, 1.3));
    let yaw = 0.8 * strength * (0.6 * wave(131.0, 2.1) + 0.4 * wave(53.0, 0.4));
    let pitch = 0.4 * strength * wave(71.0, 4.0);
    [pitch as f32, yaw as f32, roll as f32]
}

/// The way a mixer set down by someone looking towards `yaw` faces: towards
/// them, its mouth leaning their way.
pub fn facing(yaw: f32) -> &'static str {
    // `Direction.fromYRot`: 0 looks south, 90 west, 180 north, 270 east.
    let quarter = ((f64::from(yaw) / 90.0 + 0.5).floor() as i64).rem_euclid(4);
    ["north", "east", "south", "west"][quarter as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_drink_adds_a_level_and_twenty_seconds() {
        let first = stacked(None);
        assert_eq!(first, (400, 0));
        // Half of it gone, then another.
        assert_eq!(stacked(Some((200, 0))), (600, 1));
        assert_eq!(stacked(Some((600, 1))), (1000, 2));
    }

    #[test]
    fn it_stops_at_five_minutes_and_nausea_ten() {
        let mut now = None;
        for _ in 0..40 {
            now = Some(stacked(now));
        }
        assert_eq!(now, Some((MAX_TICKS, MAX_LEVEL)));
        assert_eq!(
            stacked(Some((-1, 3))),
            (-1, 4),
            "an endless one stays endless"
        );
    }

    #[test]
    fn the_first_level_is_the_games_own_and_more_sways_more() {
        assert_eq!(sway(0, 123.0), [0.0; 3]);
        let widest = |level| {
            (0..2000)
                .map(|t| sway(level, f64::from(t))[2].abs())
                .fold(0.0_f32, f32::max)
        };
        assert!(widest(1) > 0.5);
        assert!(widest(4) > widest(1) * 3.0);
        assert!(widest(20) <= widest(MAX_LEVEL) + 1e-3, "it stops growing");
        assert!(widest(MAX_LEVEL) < 12.0, "and stays bearable");
    }

    #[test]
    fn a_mixer_faces_whoever_sets_it_down() {
        assert_eq!(facing(0.0), "north", "looking south");
        assert_eq!(facing(90.0), "east", "looking west");
        assert_eq!(facing(180.0), "south");
        assert_eq!(facing(-90.0), "west", "looking east");
        assert_eq!(facing(44.0), "north");
        assert_eq!(facing(46.0), "east");
        assert_eq!(facing(-720.0), "north");
    }
}
