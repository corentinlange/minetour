//! The selfie camera's wide angle, drawn over the game's picture while the
//! camera is out, so the viewfinder shows the photo it will take.
//!
//! The game draws the world wider as the wheel turns (`Client::fov`); the
//! lens then bends it, a little at first and more towards the end, so the
//! middle swells as in a fisheye. The photo's corners stay where the game
//! drew them: every pixel of the photo reads the frame inside it, and no
//! black edge ever shows.
//!
//! The lens is radial: how far out a pixel reads the frame, and how dark
//! it gets, depend only on its distance from the middle. [`Lens::new`]
//! works that out once per setting, as a table of [`STEPS`] distances;
//! the GPU pass (`src/mixins/lens.rs`, [`SHADER`]) and [`Lens::apply`],
//! for a frame the pass didn't draw, both read the same table.
use crate::png::Image;
use std::any::Any;
use std::sync::{Mutex, MutexGuard};

/// Distances in the table, from the middle to the frame's corners.
pub const STEPS: usize = 256;
/// How bent the lens is at full strength: 1 is no bend (the game's
/// picture), 0.5 a stereographic fisheye, 0 an equidistant one.
const MOST_BENT: f64 = 0.35;
/// The light lost in the photo's corners at full strength.
const VIGNETTE: f64 = 0.15;

/// The lens at one setting, for a frame of one size.
#[derive(Clone, Debug, PartialEq)]
pub struct Lens {
    /// The frame's size, in pixels.
    pub size: [f32; 2],
    /// Pixels between two distances of the table.
    pub step: f32,
    /// For each distance: how many times further out the frame is read,
    /// and how much light is left.
    pub table: Vec<[f32; 2]>,
}

impl Lens {
    /// The lens for a frame of `size` pixels, drawn with a vertical field
    /// of view whose half has the tangent `tan_half_fov`, at `strength` 0
    /// (none) to 1. The photo is the middle of the frame with the shape
    /// `photo`.
    ///
    /// A point at the angle `a` from the view's axis lands at a distance
    /// from the middle that grows as `tan(b a) / b`: the game's own picture
    /// for `b` 1, a fisheye as `b` goes down, [`MOST_BENT`] at full
    /// strength. The distances are scaled so the photo's corners stay
    /// where the game drew them; inside, the lens reads nearer the middle,
    /// never past the photo.
    pub fn new(size: [u32; 2], tan_half_fov: f64, strength: f32, photo: [u32; 2]) -> Lens {
        let strength = f64::from(strength.clamp(0.0, 1.0));
        let (w, h) = (f64::from(size[0].max(1)), f64::from(size[1].max(1)));
        let (half_w, half_h) = crop([w, h], photo);
        // The frame's focal length in pixels, and the angle the photo's
        // corners see.
        let focal = h / 2.0 / tan_half_fov.clamp(0.01, 100.0);
        let corner = half_w.hypot(half_h);
        let corner_angle = (corner / focal).atan();
        // Bent little at first: the wheel's first steps mostly widen.
        let bend = 1.0 - (1.0 - MOST_BENT) * strength * strength;
        let reach = corner / ((bend * corner_angle).tan() / bend);
        let step = (w / 2.0).hypot(h / 2.0) / (STEPS - 1) as f64;
        let table = (0..STEPS)
            .map(|i| {
                let rho = (i as f64 * step).max(1e-6);
                let angle = (bend * rho / reach).atan() / bend;
                // Past the photo's corners, short of a right angle.
                let scale = focal * angle.min(1.55).tan() / rho;
                let shade = 1.0 - VIGNETTE * strength * (rho / corner).min(1.0).powi(4);
                [scale as f32, shade as f32]
            })
            .collect();
        Lens {
            size: [w as f32, h as f32],
            step: step as f32,
            table,
        }
    }

    /// The table at `rho` pixels from the middle, between its two nearest
    /// distances.
    fn at(&self, rho: f32) -> [f32; 2] {
        let i = (rho / self.step).clamp(0.0, (STEPS - 1) as f32);
        let k = (i as usize).min(STEPS - 2);
        let f = i - k as f32;
        let (a, b) = (self.table[k], self.table[k + 1]);
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
    }

    /// The lens over `image`, a frame of the lens's size, as the GPU pass
    /// draws it.
    pub fn apply(&self, image: &Image) -> Image {
        let (w, h) = (image.width as f32, image.height as f32);
        let mut rgba = Vec::with_capacity(image.rgba.len());
        for y in 0..image.height {
            for x in 0..image.width {
                let (dx, dy) = (x as f32 + 0.5 - w / 2.0, y as f32 + 0.5 - h / 2.0);
                let [scale, shade] = self.at(f64::from(dx).hypot(f64::from(dy)) as f32);
                // Outside the photo (dimmed in the viewfinder) it may read
                // past the frame: its edge, stretched.
                let (sx, sy) = (w / 2.0 + dx * scale - 0.5, h / 2.0 + dy * scale - 0.5);
                let p = sample(image, sx, sy);
                for c in &p[..3] {
                    rgba.push((c * shade).round().clamp(0.0, 255.0) as u8);
                }
                rgba.push(255);
            }
        }
        Image {
            width: image.width,
            height: image.height,
            rgba,
        }
    }

    /// What the GPU pass reads, as its uniform: the step, then the table.
    pub fn uniform(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(16 * (STEPS + 1));
        for v in [self.step, 0.0, 0.0, 0.0] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        for [scale, shade] in &self.table {
            for v in [*scale, *shade, 0.0, 0.0] {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        bytes
    }
}

/// Half the width and height of the middle of a frame of `size` with the
/// shape of `photo`: what the photo keeps.
pub fn crop(size: [f64; 2], photo: [u32; 2]) -> (f64, f64) {
    let [w, h] = size;
    let (pw, ph) = (f64::from(photo[0].max(1)), f64::from(photo[1].max(1)));
    if w * ph > h * pw {
        (h * pw / ph / 2.0, h / 2.0)
    } else {
        (w / 2.0, w * ph / pw / 2.0)
    }
}

/// The colour at `(x, y)`, between the four nearest pixels.
fn sample(image: &Image, x: f32, y: f32) -> [f32; 4] {
    let max_x = image.width as f32 - 1.0;
    let max_y = image.height as f32 - 1.0;
    let (x, y) = (x.clamp(0.0, max_x), y.clamp(0.0, max_y));
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |px: f32, py: f32| {
        let p = (py.min(max_y) as usize * image.width as usize + px.min(max_x) as usize) * 4;
        &image.rgba[p..p + 4]
    };
    let (a, b, c, d) = (
        at(x0, y0),
        at(x0 + 1.0, y0),
        at(x0, y0 + 1.0),
        at(x0 + 1.0, y0 + 1.0),
    );
    let mut out = [0.0; 4];
    for i in 0..4 {
        let top = f32::from(a[i]) * (1.0 - fx) + f32::from(b[i]) * fx;
        let bottom = f32::from(c[i]) * (1.0 - fx) + f32::from(d[i]) * fx;
        out[i] = top * (1.0 - fy) + bottom * fy;
    }
    out
}

/// The pass, a triangle over the whole frame: each pixel reads the copy of
/// the frame where the table says, as [`Lens::apply`] does.
pub const SHADER: &str = r"
struct Lens {
    step: vec4<f32>,
    table: array<vec4<f32>, 256>,
}

@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var<uniform> lens: Lens;

@vertex
fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn pixel(at: vec2<f32>, size: vec2<f32>) -> vec4<f32> {
    let p = vec2<i32>(clamp(at, vec2<f32>(0.0), size - 1.0));
    return textureLoad(frame, p, 0);
}

@fragment
fn fragment(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(frame));
    let d = at.xy - size / 2.0;
    let i = clamp(length(d) / lens.step.x, 0.0, 255.0);
    let k = min(u32(i), 254u);
    let t = mix(lens.table[k].xy, lens.table[k + 1u].xy, i - f32(k));
    let s = size / 2.0 + d * t.x - 0.5;
    let light = t.y;
    let c = clamp(s, vec2<f32>(0.0), size - 1.0);
    let f = c - floor(c);
    let top = mix(pixel(floor(c), size), pixel(floor(c) + vec2<f32>(1.0, 0.0), size), f.x);
    let bottom = mix(pixel(floor(c) + vec2<f32>(0.0, 1.0), size), pixel(floor(c) + 1.0, size), f.x);
    return vec4<f32>(mix(top, bottom, f.y).rgb * light, 1.0);
}
";

// ---- Between the client and the pass ----

#[derive(Clone, Copy, PartialEq)]
struct Setting {
    strength: f32,
    photo: [u32; 2],
}

struct State {
    setting: Option<Setting>,
    /// The last lens made, kept while the setting and frame stay.
    made: Option<Made>,
    /// The pass drew the lens on the last frame that wanted it.
    drawn: bool,
}

struct Made {
    setting: Setting,
    size: [u32; 2],
    tan: f64,
    uniform: Vec<u8>,
}

static STATE: Mutex<State> = Mutex::new(State {
    setting: None,
    made: None,
    drawn: false,
});
static GPU: Mutex<Option<Box<dyn Any + Send>>> = Mutex::new(None);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The lens to draw over the game from now on, of `strength` 0 to 1 for a
/// photo of the shape `photo`; 0 for none.
pub fn set(strength: f32, photo: [u32; 2]) {
    state().setting = (strength > 0.0).then_some(Setting { strength, photo });
}

/// Whether the pass drew the lens on the last frame that wanted it.
pub fn drawn() -> bool {
    state().drawn
}

// ---- What the mixin calls ----

/// The uniform for a frame of `size` drawn with that field of view, None
/// when no lens is wanted. Until [`done`], the frame counts as not drawn.
pub fn frame(size: [u32; 2], tan_half_fov: f64) -> Option<Vec<u8>> {
    let mut state = state();
    let setting = state.setting?;
    state.drawn = false;
    let fresh = |m: &Made| m.setting == setting && m.size == size && m.tan == tan_half_fov;
    if !state.made.as_ref().is_some_and(fresh) {
        let lens = Lens::new(size, tan_half_fov, setting.strength, setting.photo);
        state.made = Some(Made {
            setting,
            size,
            tan: tan_half_fov,
            uniform: lens.uniform(),
        });
    }
    state.made.as_ref().map(|m| m.uniform.clone())
}

/// The pass is recorded into this frame.
pub fn done() {
    state().drawn = true;
}

/// Where the mixin keeps its pipeline and textures between frames.
pub fn gpu() -> MutexGuard<'static, Option<Box<dyn Any + Send>>> {
    GPU.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(width: u32, height: u32, rgb: [u8; 3]) -> Image {
        let pixel = [rgb[0], rgb[1], rgb[2], 255];
        Image {
            width,
            height,
            rgba: pixel.repeat((width * height) as usize),
        }
    }

    const TAN_45: f64 = 1.0;

    #[test]
    fn no_strength_leaves_the_frame_alone() {
        let lens = Lens::new([64, 36], TAN_45, 0.0, [4, 3]);
        assert!(
            lens.table
                .iter()
                .all(|[s, l]| (s - 1.0).abs() < 1e-4 && *l == 1.0)
        );
        let mut image = plain(64, 36, [0, 0, 0]);
        for (i, p) in image.rgba.chunks_mut(4).enumerate() {
            p[0] = (i * 7 % 256) as u8;
        }
        assert_eq!(lens.apply(&image), image);
    }

    #[test]
    fn swells_the_middle_and_keeps_the_corners_lit() {
        // A white bar down the middle, on grey: through the lens it gets wider.
        let (w, h) = (64u32, 48u32);
        let mut image = plain(w, h, [128, 128, 128]);
        for y in 0..h {
            for x in 30..34 {
                let p = ((y * w + x) * 4) as usize;
                image.rgba[p..p + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
        let width = |img: &Image| {
            let row = (h / 2 * w * 4) as usize;
            (0..w as usize)
                .filter(|x| img.rgba[row + x * 4] > 200)
                .count()
        };
        let lens = Lens::new([w, h], TAN_45, 1.0, [4, 3]).apply(&image);
        assert!(width(&lens) > width(&image));
        // The corners keep the picture, a little darker at most.
        assert!(lens.rgba[0] >= 100, "{}", lens.rgba[0]);
        assert_eq!((lens.width, lens.height), (w, h));
    }

    #[test]
    fn the_photo_never_reads_past_the_frame() {
        let frames = [[1920, 1080], [1600, 1000], [2560, 1080], [1000, 1000]];
        let photos = [[4, 3], [3, 4], [1, 1]];
        for size in frames {
            for photo in photos {
                for tan in [0.5, 1.0, 1.43] {
                    for strength in [0.1, 0.5, 1.0] {
                        let lens = Lens::new(size, tan, strength, photo);
                        let (half_w, half_h) =
                            crop([f64::from(size[0]), f64::from(size[1])], photo);
                        let corner = half_w.hypot(half_h) as f32;
                        // Inside the photo it reads nearer the middle...
                        let mut rho = 0.0;
                        while rho < corner {
                            assert!(lens.at(rho)[0] <= 1.0 + 1e-3, "{size:?} {photo:?} {rho}");
                            rho += 7.0;
                        }
                        // ...and its corners where they were, barely darker.
                        let [scale, shade] = lens.at(corner);
                        assert!((scale - 1.0).abs() < 1e-2, "{scale}");
                        assert!(shade >= 1.0 - VIGNETTE as f32 - 1e-4);
                    }
                }
            }
        }
    }

    #[test]
    fn a_little_strength_bends_a_little() {
        // The middle swells more as the wheel turns.
        let middle = |strength| Lens::new([1600, 900], 1.0, strength, [4, 3]).at(1.0)[0];
        let (weak, half, full) = (middle(0.2), middle(0.5), middle(1.0));
        assert!(weak > 0.95, "{weak}");
        assert!(weak > half && half > full, "{weak} {half} {full}");
    }

    #[test]
    fn a_portrait_photo_has_its_own_corners() {
        let (half_w, half_h) = crop([1600.0, 900.0], [3, 4]);
        assert!((half_w - 337.5).abs() < 1e-9 && half_h == 450.0);
        let lens = Lens::new([1600, 900], 1.0, 1.0, [3, 4]);
        assert!((lens.at(562.5)[0] - 1.0).abs() < 1e-2);
    }

    #[test]
    fn the_shader_reads_the_whole_table() {
        assert!(SHADER.contains(&format!("array<vec4<f32>, {STEPS}>")));
        assert!(SHADER.contains(&format!("0.0, {}.0)", STEPS - 1)));
        assert!(SHADER.contains(&format!("min(u32(i), {}u)", STEPS - 2)));
        let lens = Lens::new([8, 8], TAN_45, 0.5, [4, 3]);
        assert_eq!(lens.uniform().len(), 16 * (STEPS + 1));
    }
}
