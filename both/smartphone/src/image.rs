//! Making a photo out of a screenshot: the middle of the frame at 16:9,
//! scaled down by averaging the pixels each new pixel covers.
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
    fn grows_a_small_frame() {
        let photo = fit(&plain(3, 2, [9, 8, 7]), PHOTO.0, PHOTO.1);
        assert_eq!(photo.rgba.len(), (PHOTO.0 * PHOTO.1 * 4) as usize);
        assert_eq!(&photo.rgba[..4], &[9, 8, 7, 255]);
    }
}
