//! Pictures of the world taken from a camera of the phone's own: the
//! camera's photos with their fisheye, the video of video calls and of
//! video messages.
//!
//! The game draws the world again from that camera (a world view) when
//! two mixins ask for it (`src/mixins/`, see `horizon-mod.toml`): one says
//! which view to draw, the other copies its picture into a buffer and
//! hands the pixels back here once the GPU is done. The game leaves the
//! mods' own textures (televisions, projectors) out of a world view: a
//! third mixin gathers them from the frame, and the second draws them into
//! the view before it copies it. This module only keeps plain values; the
//! wgpu objects stay in the mixins, behind [`gpu`] and [`set_extras`].
use crate::png::Image;
use std::any::Any;
use std::sync::{Mutex, MutexGuard};

/// The id of the phone's view, among the views of every mod.
pub const VIEW_ID: u64 = 0x534d_4152_5450_484f;

/// The camera the phone wants a picture from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub camera: [f64; 3],
    /// Degrees, as the game counts them.
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
    pub size: [u32; 2],
}

/// The pixels of a view, as the GPU had them.
pub struct Still {
    pub size: [u32; 2],
    pub format: u8,
    pub bytes: Vec<u8>,
}

/// Pixel formats, as the mixin names them.
pub const RGBA16_FLOAT: u8 = 1;
pub const RGBA8: u8 = 2;
pub const RGBA8_SRGB: u8 = 3;
pub const BGRA8: u8 = 4;
pub const BGRA8_SRGB: u8 = 5;

#[derive(Default)]
struct State {
    aim: Option<Aim>,
    /// A copy is wanted at the next frame the view is drawn.
    wanted: bool,
    still: Option<Still>,
}

static STATE: Mutex<State> = Mutex::new(State {
    aim: None,
    wanted: false,
    still: None,
});
static GPU: Mutex<Option<Box<dyn Any + Send>>> = Mutex::new(None);
static EXTRAS: Mutex<Option<Box<dyn Any + Send>>> = Mutex::new(None);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The view to draw from now on, None for none.
pub fn aim(aim: Option<Aim>) {
    state().aim = aim;
}

/// Asks for a picture of the view; [`take`] has it a frame or two later.
pub fn request() {
    state().wanted = true;
}

/// Whether a picture is on its way or waiting.
pub fn pending() -> bool {
    let state = state();
    state.wanted || state.still.is_some()
}

/// The latest picture, if one came.
pub fn take() -> Option<Still> {
    state().still.take()
}

// ---- What the mixins call ----

/// The view to draw this frame.
pub fn view() -> Option<Aim> {
    state().aim
}

/// Whether the view will be copied this frame: what it lacks is worth
/// gathering.
pub fn wanted() -> bool {
    let state = state();
    state.wanted && state.aim.is_some()
}

/// Whether the view drawn now should be copied: true once per request.
pub fn copy_now(id: u64) -> bool {
    let mut state = state();
    id == VIEW_ID && state.aim.is_some() && std::mem::take(&mut state.wanted)
}

/// A picture copied off the GPU.
pub fn give(size: [u32; 2], format: u8, bytes: Vec<u8>) {
    state().still = Some(Still {
        size,
        format,
        bytes,
    });
}

/// Where the mixin keeps its buffer between frames.
pub fn gpu() -> MutexGuard<'static, Option<Box<dyn Any + Send>>> {
    GPU.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the game leaves out of the view this frame, ready to draw.
pub fn set_extras(extras: Option<Box<dyn Any + Send>>) {
    *EXTRAS.lock().unwrap_or_else(|e| e.into_inner()) = extras;
}

pub fn take_extras() -> Option<Box<dyn Any + Send>> {
    EXTRAS.lock().unwrap_or_else(|e| e.into_inner()).take()
}

// ---- Pixels ----

/// The picture as 8-bit RGBA, in the screen's colours. None for a format
/// this doesn't read.
pub(crate) fn to_image(still: &Still) -> Option<Image> {
    let [width, height] = still.size;
    let pixels = width as usize * height as usize;
    let size = if still.format == RGBA16_FLOAT { 8 } else { 4 };
    if still.bytes.len() < pixels * size {
        return None;
    }
    let mut rgba = Vec::with_capacity(pixels * 4);
    match still.format {
        RGBA16_FLOAT => {
            let table = srgb_table();
            for p in still.bytes.as_chunks::<8>().0.iter().take(pixels) {
                for c in 0..3 {
                    let light = half(u16::from_le_bytes([p[c * 2], p[c * 2 + 1]]));
                    rgba.push(table[(light.clamp(0.0, 1.0) * 4095.0) as usize]);
                }
                rgba.push(255);
            }
        }
        RGBA8 | RGBA8_SRGB => {
            for p in still.bytes.as_chunks::<4>().0.iter().take(pixels) {
                rgba.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }
        }
        BGRA8 | BGRA8_SRGB => {
            for p in still.bytes.as_chunks::<4>().0.iter().take(pixels) {
                rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
            }
        }
        _ => return None,
    }
    Some(Image {
        width,
        height,
        rgba,
    })
}

/// Linear light, 0 to 1 in 4096 steps, to the screen's 8-bit sRGB.
fn srgb_table() -> &'static [u8; 4096] {
    static TABLE: std::sync::OnceLock<[u8; 4096]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u8; 4096];
        for (i, out) in table.iter_mut().enumerate() {
            let light = i as f64 / 4095.0;
            let srgb = if light <= 0.003_130_8 {
                light * 12.92
            } else {
                1.055 * light.powf(1.0 / 2.4) - 0.055
            };
            *out = (srgb * 255.0).round() as u8;
        }
        table
    })
}

/// A 16-bit float.
fn half(bits: u16) -> f32 {
    let exponent = i32::from((bits >> 10) & 0x1f);
    let fraction = f32::from(bits & 0x3ff);
    let value = match exponent {
        0 => fraction / 1024.0 / 16384.0,
        31 => f32::MAX,
        _ => (1.0 + fraction / 1024.0) * f32::from(2u16).powi(exponent - 15),
    };
    if bits & 0x8000 != 0 { -value } else { value }
}

/// Which way the game's camera looks, as a unit vector.
pub fn forward(yaw: f32, pitch: f32) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [
        -yaw.sin() * pitch.cos(),
        -pitch.sin(),
        yaw.cos() * pitch.cos(),
    ]
}

/// The arm holding the phone out, in blocks: its shoulder from the eyes
/// (to the side, down) and its length to the hand, as the player model
/// draws it.
const SHOULDER: [f64; 2] = [0.34, 0.33];
const ARM: f64 = 0.59;
/// Where the hand reaches for, from the eyes as the player looks: ahead,
/// a little to the side of the hand, and down. The arm points there from
/// the shoulder, so it follows the eyes.
const REACH: [f64; 3] = [0.55, 0.22, 0.3];
/// Where the phone's camera is from the hand: on along the arm, and up
/// from it, clear of the arm. The arm comes into the picture from below.
const PAST_HAND: f64 = 0.18;
const ABOVE_HAND: f64 = 0.17;

/// A selfie: where the camera is, its yaw and pitch, and the angles of the
/// arm holding it, for the player model (pitch and yaw from the body, in
/// radians).
#[derive(Clone, Copy, Debug)]
pub struct Selfie {
    pub at: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub arm: [f32; 2],
}

/// The selfie of a player whose eyes are at `eye`, looking `yaw` and
/// `pitch`, the body turned `body_yaw`, the phone in their left hand or
/// right: the camera at the phone held out, turned to their face.
pub fn selfie(eye: [f64; 3], yaw: f32, pitch: f32, body_yaw: f32, left: bool) -> Selfie {
    let side = if left { -1.0 } else { 1.0 };
    let ahead = forward(yaw, pitch);
    let look = f64::from(yaw).to_radians();
    let body = f64::from(body_yaw).to_radians();
    // Right, level: west when facing south (for the right hand).
    let right = |turn: f64| [-turn.cos() * side, 0.0, -turn.sin() * side];
    let [a, r, d] = REACH;
    let reach = [
        ahead[0] * a + right(look)[0] * r,
        ahead[1] * a - d,
        ahead[2] * a + right(look)[2] * r,
    ];
    let shoulder = [
        right(body)[0] * SHOULDER[0],
        -SHOULDER[1],
        right(body)[2] * SHOULDER[0],
    ];
    let to_hand = [
        reach[0] - shoulder[0],
        reach[1] - shoulder[1],
        reach[2] - shoulder[2],
    ];
    let (arm_yaw, arm_pitch) = facing(to_hand);
    let along = forward(arm_yaw, arm_pitch);
    let up = forward(arm_yaw, arm_pitch - 90.0);
    // The arm can't be shorter: with the head turned, the camera may stay
    // a little out past the hand.
    let length =
        (to_hand[0] * to_hand[0] + to_hand[1] * to_hand[1] + to_hand[2] * to_hand[2]).sqrt();
    let out = length.max(ARM) + PAST_HAND;
    let at = [
        eye[0] + shoulder[0] + along[0] * out + up[0] * ABOVE_HAND,
        eye[1] + shoulder[1] + along[1] * out + up[1] * ABOVE_HAND,
        eye[2] + shoulder[2] + along[2] * out + up[2] * ABOVE_HAND,
    ];
    let (yaw, pitch) = facing([eye[0] - at[0], eye[1] - at[1], eye[2] - at[2]]);
    let turn = (arm_yaw - body_yaw + 180.0).rem_euclid(360.0) - 180.0;
    Selfie {
        at,
        yaw,
        pitch,
        arm: [
            arm_pitch.to_radians() - std::f32::consts::FRAC_PI_2,
            turn.to_radians(),
        ],
    }
}

/// The yaw and pitch looking along `to`.
pub fn facing(to: [f64; 3]) -> (f32, f32) {
    let length = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2])
        .sqrt()
        .max(1e-6);
    let yaw = (-to[0]).atan2(to[2]).to_degrees() as f32;
    let pitch = (-to[1] / length).asin().to_degrees() as f32;
    (yaw, pitch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selfie_camera_is_in_the_hand_and_looks_at_the_face() {
        let eye = [10.0, 65.0, -3.0];
        let looks = [
            (0.0, 0.0, 0.0),
            (90.0, 20.0, 60.0),
            (-135.0, -40.0, 170.0),
            (30.0, 70.0, 0.0),
            (0.0, -80.0, 0.0),
            (45.0, 0.0, 0.0),
        ];
        for (yaw, pitch, body) in looks {
            for left in [false, true] {
                let shot = selfie(eye, yaw, pitch, body, left);
                let at = shot.at;
                let away = ((at[0] - eye[0]).powi(2)
                    + (at[1] - eye[1]).powi(2)
                    + (at[2] - eye[2]).powi(2))
                .sqrt();
                assert!((0.5..1.25).contains(&away), "{yaw} {pitch} {body}: {away}");
                // Looking from there, the face is straight ahead.
                let look = forward(shot.yaw, shot.pitch);
                for i in 0..3 {
                    assert!(
                        (at[i] + look[i] * away - eye[i]).abs() < 1e-3,
                        "{yaw} {pitch}"
                    );
                }
            }
        }
        // Facing south, the phone is in front (south), to the west in the
        // right hand, to the east in the left, and a little under the eyes.
        let at = selfie([0.0; 3], 0.0, 0.0, 0.0, false).at;
        assert!(at[2] > 0.6 && at[0] < -0.15 && at[1] < 0.0, "{at:?}");
        let at = selfie([0.0; 3], 0.0, 0.0, 0.0, true).at;
        assert!(at[0] > 0.15, "{at:?}");
    }

    #[test]
    fn the_arm_holds_the_selfie_camera_from_below() {
        // However the player looks, the arm (as the model poses it) passes
        // just under the camera, and the hand isn't in front of it.
        let looks = [
            (0.0, 0.0, 0.0),
            (40.0, 50.0, 0.0),
            (-30.0, -60.0, 10.0),
            (0.0, -80.0, 0.0),
            (45.0, 0.0, 0.0),
            (-45.0, 0.0, 0.0),
        ];
        for (yaw, pitch, body) in looks {
            for left in [false, true] {
                let shot = selfie([0.0; 3], yaw, pitch, body, left);
                let [x, y] = shot.arm;
                let along = forward(
                    body + y.to_degrees(),
                    (x + std::f32::consts::FRAC_PI_2).to_degrees(),
                );
                let side = if left { -SHOULDER[0] } else { SHOULDER[0] };
                let b = f64::from(body).to_radians();
                let hand = [
                    -b.cos() * side + along[0] * ARM,
                    -SHOULDER[1] + along[1] * ARM,
                    -b.sin() * side + along[2] * ARM,
                ];
                let at = shot.at;
                // From the shoulder to the camera, across the arm.
                let rel = [
                    at[0] + b.cos() * side,
                    at[1] + SHOULDER[1],
                    at[2] + b.sin() * side,
                ];
                let on: f64 = (0..3).map(|i| rel[i] * along[i]).sum();
                let across = (0..3)
                    .map(|i| (rel[i] - along[i] * on).powi(2))
                    .sum::<f64>()
                    .sqrt();
                assert!((across - ABOVE_HAND).abs() < 1e-3, "{across}");
                // Seen from the camera, the hand is well off the face.
                let to_hand = [hand[0] - at[0], hand[1] - at[1], hand[2] - at[2]];
                let to_face = [-at[0], -at[1], -at[2]];
                let dot: f64 = (0..3).map(|i| to_hand[i] * to_face[i]).sum();
                let norm = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                let angle = (dot / norm(to_hand) / norm(to_face)).acos().to_degrees();
                assert!(angle > 20.0, "{yaw} {pitch}: {angle}");
            }
        }
        // Looking down, the arm goes down; straight ahead, it's about level.
        let ahead = selfie([0.0; 3], 0.0, 0.0, 0.0, false).arm;
        assert!((ahead[0] + std::f32::consts::FRAC_PI_2).abs() < 0.2);
        assert!(selfie([0.0; 3], 0.0, 40.0, 0.0, false).arm[0] > ahead[0]);
        // The head turned right, the arm follows.
        assert!(selfie([0.0; 3], 30.0, 0.0, 0.0, false).arm[1] > ahead[1]);
    }

    #[test]
    fn halves_read_as_floats() {
        assert_eq!(half(0x3c00), 1.0);
        assert_eq!(half(0x3800), 0.5);
        assert_eq!(half(0xc000), -2.0);
        assert_eq!(half(0), 0.0);
    }

    #[test]
    fn float_pictures_become_srgb() {
        let one = 0x3c00u16.to_le_bytes();
        let quarter = 0x3400u16.to_le_bytes();
        let mut bytes = Vec::new();
        bytes.extend([one, quarter, [0, 0], one].concat());
        let still = Still {
            size: [1, 1],
            format: RGBA16_FLOAT,
            bytes,
        };
        let image = to_image(&still).unwrap();
        // 0.25 of the light is about half as bright on screen.
        assert_eq!(image.rgba, [255, 137, 0, 255]);
        let bgra = Still {
            size: [1, 1],
            format: BGRA8,
            bytes: vec![1, 2, 3, 4],
        };
        assert_eq!(to_image(&bgra).unwrap().rgba, [3, 2, 1, 255]);
    }

    #[test]
    fn the_camera_looks_south_at_yaw_zero() {
        let [x, y, z] = forward(0.0, 0.0);
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9 && (z - 1.0).abs() < 1e-9);
        let [_, up, _] = forward(0.0, -90.0);
        assert!((up - 1.0).abs() < 1e-9);
    }
}
