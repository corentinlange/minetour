//! Where the band's notes are heard from, in the soft spatialisation (the
//! default, « douce » in Options > Mods).
//!
//! The game pans a sound as OpenAL Soft does: front directions stretched by
//! 1.5, so a note 60° off the view is in one ear only, and a note behind is
//! quieter than one ahead (0.40 against 0.60 in each ear). Turn the head
//! and a whole band goes to one ear; turn away and it drops. So another
//! player's note (or a mob's) is played as far away as it is, but ahead of
//! the camera and at most `WIDTH` to the side it is really on: in both ears
//! whatever the head does, a little more in the ear on its side.
//!
//! The note is played relative to the listener (an offset in its own axes:
//! x to the right, y up, -z ahead), so a fast turn between two ticks moves
//! nothing; each tick a held note's offset follows the musician and the head.

/// The farthest to one side a note is put, in degrees off the view: a
/// note right beside the listener. OpenAL stretches it to 27°: 0.81 of it in
/// that ear and 0.36 in the other (at most 39 % of it to one side), against
/// 0.60 in each for a note straight ahead.
pub const WIDTH: f64 = 18.0;

/// The offset from the listener to play a note at `at` from, for a listener
/// at `ear` looking `yaw` and `pitch` (degrees, as the camera's): as far
/// away, level with the view and ahead of it, turned to the note's side by
/// `WIDTH` times the share of its distance that is to that side. None when
/// the note is at the listener's own place.
pub fn soft(at: [f64; 3], ear: [f64; 3], yaw: f32, pitch: f32) -> Option<[f64; 3]> {
    let d = [at[0] - ear[0], at[1] - ear[1], at[2] - ear[2]];
    let distance = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if distance < 1e-6 {
        return None;
    }
    let right = right_of(yaw, pitch);
    let side = (d[0] * right[0] + d[1] * right[1] + d[2] * right[2]) / distance;
    let (sin, cos) = (WIDTH.to_radians() * side.clamp(-1.0, 1.0)).sin_cos();
    Some([distance * sin, 0.0, -distance * cos])
}

/// The camera's right in the world, as the game's sound takes it: its
/// forward (`Camera.forwardVector`) times its up.
fn right_of(yaw: f32, pitch: f32) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let (yaw_sin, yaw_cos) = yaw.sin_cos();
    let (pitch_sin, pitch_cos) = pitch.sin_cos();
    let forward = [-yaw_sin * pitch_cos, -pitch_sin, yaw_cos * pitch_cos];
    let up = [-yaw_sin * pitch_sin, pitch_cos, yaw_cos * pitch_sin];
    [
        forward[1] * up[2] - forward[2] * up[1],
        forward[2] * up[0] - forward[0] * up[2],
        forward[0] * up[1] - forward[1] * up[0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's gains `[left, right]` for a direction in the listener's
    /// axes (right, up, forward): Horizon's `stereo_gains` (7ec3f5b), OpenAL
    /// Soft's stereo panning.
    fn gains(right: f64, up: f64, forward: f64) -> [f64; 2] {
        let length = (right * right + up * up + forward * forward).sqrt();
        if length <= 1e-9 {
            return gains(0.0, 0.0, 1.0);
        }
        let u = (up / length).clamp(-1.0, 1.0);
        let cos_elev = (1.0 - u * u).max(0.0).sqrt();
        let mut azimuth = right.atan2(forward);
        if azimuth.abs() < std::f64::consts::FRAC_PI_2 {
            azimuth = (azimuth.abs() * 1.5)
                .min(std::f64::consts::FRAC_PI_2)
                .copysign(azimuth);
        }
        let side = azimuth.sin() * cos_elev;
        let front = azimuth.cos() * cos_elev * 0.095_660_8;
        [0.5 - 0.5 * side + front, 0.5 + 0.5 * side + front]
    }

    /// The gains of a note played at `offset` (relative to the listener).
    fn heard(offset: [f64; 3]) -> [f64; 2] {
        gains(offset[0], offset[1], -offset[2])
    }

    /// The gains of a note at `at` played where it is, as the game does.
    fn real(at: [f64; 3], yaw: f32, pitch: f32) -> [f64; 2] {
        let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
        let forward = [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()];
        let up = [-y.sin() * p.sin(), p.cos(), y.cos() * p.sin()];
        let right = right_of(yaw, pitch);
        let dot = |a: [f64; 3]| a[0] * at[0] + a[1] * at[1] + a[2] * at[2];
        gains(dot(right), dot(up), dot(forward))
    }

    fn db(level: f64) -> f64 {
        20.0 * level.log10()
    }

    /// Notes all around a listener at the origin, near and far, above and below.
    fn around() -> Vec<[f64; 3]> {
        let mut notes = Vec::new();
        for a in 0..24 {
            let a = f64::from(a) * 15f64.to_radians();
            for (r, h) in [(1.0, 0.0), (6.0, -1.5), (20.0, 3.0), (3.0, 8.0)] {
                notes.push([r * a.cos(), h, r * a.sin()]);
            }
        }
        notes
    }

    fn views() -> Vec<(f32, f32)> {
        let mut views = Vec::new();
        for yaw in (-180..180).step_by(20) {
            for pitch in [-80, -30, 0, 45, 90] {
                views.push((yaw as f32, pitch as f32));
            }
        }
        views
    }

    #[test]
    fn the_distance_stays_and_the_note_stays_level_ahead() {
        for (yaw, pitch) in views() {
            for at in around() {
                let offset = soft(at, [0.0; 3], yaw, pitch).unwrap();
                let distance = (at[0] * at[0] + at[1] * at[1] + at[2] * at[2]).sqrt();
                let moved = (offset[0] * offset[0] + offset[2] * offset[2]).sqrt();
                assert!((moved - distance).abs() < 1e-9);
                assert_eq!(offset[1], 0.0);
                assert!(offset[2] < 0.0, "ahead");
            }
        }
        assert_eq!(soft([1.0, 2.0, 3.0], [1.0, 2.0, 3.0], 10.0, 0.0), None);
    }

    #[test]
    fn a_note_is_never_in_one_ear_only() {
        let centre = heard([0.0, 0.0, -1.0]);
        assert!((centre[0] - 0.596).abs() < 1e-3 && centre[0] == centre[1]);
        let mut widest: f64 = 0.0;
        for (yaw, pitch) in views() {
            for at in around() {
                let [l, r] = heard(soft(at, [0.0; 3], yaw, pitch).unwrap());
                let pan = (r - l).abs() / (r + l);
                widest = widest.max(pan);
                assert!(l.min(r) > 0.35, "{yaw} {pitch} {at:?}: {l} {r}");
                // As loud as a note ahead, within 0.2 dB: behind doesn't drop.
                assert!(db((l + r) / (centre[0] + centre[1])) > -0.2);
            }
        }
        assert!((0.35..0.4).contains(&widest), "{widest}");
        // What the game alone does: one ear only beside, 3.4 dB less behind.
        assert!(real([5.0, 0.0, 0.0], 0.0, 0.0)[1] < 1e-6);
        let behind = real([0.0, 0.0, -5.0], 0.0, 0.0);
        assert!(db((behind[0] + behind[1]) / (centre[0] + centre[1])) < -3.0);
    }

    #[test]
    fn left_stays_left() {
        // Looking south (+z), east (+x) is on the left; looking west, south is.
        for (yaw, left) in [(0.0, [5.0, 0.0, 0.0]), (90.0, [0.0, 1.0, 4.0])] {
            for pitch in [-60.0, 0.0, 30.0] {
                let [l, r] = heard(soft(left, [0.0; 3], yaw, pitch).unwrap());
                assert!(l > r + 0.2, "{yaw} {pitch}");
                let right = [-left[0], left[1], -left[2]];
                let [l, r] = heard(soft(right, [0.0; 3], yaw, pitch).unwrap());
                assert!(r > l + 0.2, "{yaw} {pitch}");
            }
        }
        // Ahead or behind: in the middle.
        let [l, r] = heard(soft([0.0, 0.0, -7.0], [0.0; 3], 0.0, 0.0).unwrap());
        assert!((l - r).abs() < 1e-9);
        // Wherever the head turns, the band keeps its order from left to right.
        let band: Vec<[f64; 3]> = (0..17)
            .map(|n| {
                let a = (f64::from(n) * 10.0 - 80.0).to_radians();
                [8.0 * a.sin(), 0.0, 8.0 * a.cos()]
            })
            .collect();
        for (yaw, pitch) in views() {
            let pans: Vec<f64> = band
                .iter()
                .map(|&at| {
                    let [l, r] = heard(soft(at, [0.0; 3], yaw, pitch).unwrap());
                    r - l
                })
                .collect();
            let real_pans: Vec<f64> = band
                .iter()
                .map(|&at| {
                    let [l, r] = real(at, yaw, pitch);
                    r - l
                })
                .collect();
            for n in 0..band.len() {
                assert!(pans[n] * real_pans[n] >= -1e-9, "{yaw} {pitch} {n}");
            }
        }
    }
}
