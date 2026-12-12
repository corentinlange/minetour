//! Making a photo out of a screenshot: the middle of the frame at 16:9,
//! scaled down by averaging the pixels each new pixel covers, and the
//! selfie camera's fisheye.
use crate::png::Image;

/// A photo's size.
pub const PHOTO: (u32, u32) = (640, 360);
/// A gallery thumbnail's size.
pub const THUMB: (u32, u32) = (128, 72);

/// The middle of `image` with the shape of `width` x `height`, scaled to it.
pub fn fit(image: &Image, width: u32, height: u32) -> Image {
    let (w, h) = (u64::from(image.width), u64::from(image.height));
    // The largest crop with the target's shape.
    let (crop_w, crop_h) = if w * u64::from(height) > h * u64::from(width) {
        (h * u64::from(width) / u64::from(height), h)
    } else {
        (w, w * u64::from(height) / u64::from(width))
    };
    let (left, top) = ((w - crop_w) / 2, (h - crop_h) / 2);

    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..u64::from(height) {
        let y0 = top + y * crop_h / u64::from(height);
        let y1 = (top + (y + 1) * crop_h / u64::from(height)).max(y0 + 1);
        for x in 0..u64::from(width) {
            let x0 = left + x * crop_w / u64::from(width);
            let x1 = (left + (x + 1) * crop_w / u64::from(width)).max(x0 + 1);
            let mut sum = [0u64; 3];
            for sy in y0..y1.min(h) {
                let row = (sy * w) as usize * 4;
                for sx in x0..x1.min(w) {
                    let p = row + sx as usize * 4;
                    for (c, s) in sum.iter_mut().enumerate() {
                        *s += u64::from(image.rgba[p + c]);
                    }
                }
            }
            let count = (y1.min(h) - y0) * (x1.min(w) - x0);
            for s in sum {
                rgba.push((s / count.max(1)) as u8);
            }
            rgba.push(255);
        }
    }
    Image {
        width,
        height,
        rgba,
    }
}

/// A fisheye lens over `image`, a picture taken with a vertical field of
/// view of `fov` degrees, of `strength` 0 (none) to 1: what is in the
/// middle comes closer, straight lines bend round it, and the corners go
/// dark past what the picture saw, as through a real fisheye.
///
/// At full strength the picture is an equidistant fisheye whose left and
/// right edges are those of the original: the distance from the middle
/// grows with the angle to the view's axis, not its tangent.
pub fn fisheye(image: &Image, fov: f32, strength: f32) -> Image {
    let strength = f64::from(strength.clamp(0.0, 1.0));
    if strength == 0.0 {
        return image.clone();
    }
    let (w, h) = (f64::from(image.width), f64::from(image.height));
    let (cx, cy) = (w / 2.0, h / 2.0);
    // The picture's focal length in pixels, and the angle its edges see.
    let focal = cy / (f64::from(fov.clamp(10.0, 170.0)) / 2.0).to_radians().tan();
    let edge = (cx / focal).atan();
    let fish = cx / edge;
    let corner = (cx * cx + cy * cy).sqrt();
    let mut rgba = Vec::with_capacity(image.rgba.len());
    for y in 0..image.height {
        for x in 0..image.width {
            let (dx, dy) = (f64::from(x) + 0.5 - cx, f64::from(y) + 0.5 - cy);
            let rho = (dx * dx + dy * dy).sqrt().max(1e-9);
            let angle = (rho / focal).atan() * (1.0 - strength) + rho / fish * strength;
            let shade = 1.0 - 0.3 * strength * (rho / corner).powi(4);
            let pixel = if angle < 1.55 {
                let r = focal * angle.tan() / rho;
                let (sx, sy) = (cx + dx * r - 0.5, cy + dy * r - 0.5);
                // Past the picture's edge: black, through a soft rim.
                let out = (-sx).max(sx - (w - 1.0)).max(-sy).max(sy - (h - 1.0));
                let rim = (1.0 - out / 3.0).clamp(0.0, 1.0);
                let p = sample(image, sx as f32, sy as f32);
                [p[0], p[1], p[2]].map(|c| f64::from(c) * rim * shade)
            } else {
                [0.0; 3]
            };
            for c in pixel {
                rgba.push(c.round().clamp(0.0, 255.0) as u8);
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

/// The colour at `(x, y)`, between the four nearest pixels.
fn sample(image: &Image, x: f32, y: f32) -> [u8; 4] {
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
    let mut out = [0u8; 4];
    for i in 0..4 {
        let top = f32::from(a[i]) * (1.0 - fx) + f32::from(b[i]) * fx;
        let bottom = f32::from(c[i]) * (1.0 - fx) + f32::from(d[i]) * fx;
        out[i] = (top * (1.0 - fy) + bottom * fy).round() as u8;
    }
    out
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

    #[test]
    fn keeps_the_middle_of_a_wide_frame() {
        // 4:1 with red sides: only the blue middle is 16:9.
        let mut image = plain(400, 100, [0, 0, 255]);
        for y in 0..100 {
            for x in (0..100).chain(300..400) {
                let p = (y * 400 + x) * 4;
                image.rgba[p..p + 3].copy_from_slice(&[255, 0, 0]);
            }
        }
        let photo = fit(&image, 16, 9);
        assert_eq!((photo.width, photo.height), (16, 9));
        assert!(photo.rgba.chunks(4).all(|p| p == [0, 0, 255, 255]));
    }

    #[test]
    fn averages_what_it_shrinks() {
        let mut image = plain(32, 18, [0, 0, 0]);
        // Every other column white: grey once halved.
        for y in 0..18 {
            for x in (0..32).step_by(2) {
                let p = (y * 32 + x) * 4;
                image.rgba[p..p + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
        let photo = fit(&image, 16, 9);
        assert!(photo.rgba.chunks(4).all(|p| p[0] == 127));
    }

    #[test]
    fn the_fisheye_swells_the_middle_and_darkens_the_corners() {
        // A white cross on black: through the lens it gets wider.
        let (w, h) = (64u32, 36u32);
        let mut image = plain(w, h, [0, 0, 0]);
        for y in 0..h {
            for x in 30..34 {
                let p = ((y * w + x) * 4) as usize;
                image.rgba[p..p + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
        let width = |img: &Image| {
            let row = (h / 2 * w * 4) as usize;
            (0..w as usize)
                .filter(|x| img.rgba[row + x * 4] > 128)
                .count()
        };
        assert_eq!(fisheye(&image, 90.0, 0.0), image);
        let lens = fisheye(&image, 90.0, 1.0);
        assert!(width(&lens) > width(&image));
        // Past what the picture saw, the corners are black.
        assert_eq!(&lens.rgba[..3], &[0, 0, 0]);
        assert_eq!((lens.width, lens.height), (w, h));
    }

    #[test]
    fn grows_a_small_frame() {
        let photo = fit(&plain(3, 2, [9, 8, 7]), PHOTO.0, PHOTO.1);
        assert_eq!(photo.rgba.len(), (PHOTO.0 * PHOTO.1 * 4) as usize);
        assert_eq!(&photo.rgba[..4], &[9, 8, 7, 255]);
    }
}
