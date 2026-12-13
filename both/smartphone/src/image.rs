//! Making a photo out of a screenshot: the middle of the frame with the
//! photo's shape, scaled down by averaging the pixels each new pixel covers.
use crate::png::Image;

/// A photo's size.
pub const PHOTO: (u32, u32) = (640, 360);
/// The shapes the camera takes photos in, each landscape or upright
/// (the camera turns).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Wide,
    Classic,
    Square,
}

impl Shape {
    /// The shape after this one, as the camera's format key goes round.
    pub fn next(self) -> Shape {
        match self {
            Shape::Wide => Shape::Classic,
            Shape::Classic => Shape::Square,
            Shape::Square => Shape::Wide,
        }
    }

    /// A photo's size in this shape: 16:9, 3:2 or 1:1, upright or not.
    /// About as many pixels each.
    pub fn size(self, upright: bool) -> [u32; 2] {
        let [w, h] = match self {
            Shape::Wide => [PHOTO.0, PHOTO.1],
            Shape::Classic => [600, 400],
            Shape::Square => [480, 480],
        };
        if upright { [h, w] } else { [w, h] }
    }
}

/// `16:9` for a photo of 640 x 360.
pub fn ratio(size: [u32; 2]) -> String {
    let (mut a, mut b) = (size[0].max(1), size[1].max(1));
    while b != 0 {
        (a, b) = (b, a % b);
    }
    format!("{}:{}", size[0] / a, size[1] / a)
}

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

/// All of `image` in a picture of `width` x `height`, with black bands
/// where their shapes differ: a portrait photo in a landscape frame.
pub fn inside(image: &Image, width: u32, height: u32) -> Image {
    let (w, h) = (
        u64::from(image.width.max(1)),
        u64::from(image.height.max(1)),
    );
    let (iw, ih) = if w * u64::from(height) > h * u64::from(width) {
        (u64::from(width), (u64::from(width) * h / w).max(1))
    } else {
        ((u64::from(height) * w / h).max(1), u64::from(height))
    };
    let picture = fit(image, iw as u32, ih as u32);
    let mut rgba = [0, 0, 0, 255].repeat(width as usize * height as usize);
    let (left, top) = (
        (u64::from(width) - iw) as usize / 2,
        (u64::from(height) - ih) as usize / 2,
    );
    let row = iw as usize * 4;
    for y in 0..ih as usize {
        let to = ((top + y) * width as usize + left) * 4;
        rgba[to..to + row].copy_from_slice(&picture.rgba[y * row..(y + 1) * row]);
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
    fn each_shape_has_its_ratio() {
        assert_eq!(ratio(Shape::Wide.size(false)), "16:9");
        assert_eq!(ratio(Shape::Wide.size(true)), "9:16");
        assert_eq!(ratio(Shape::Classic.size(false)), "3:2");
        assert_eq!(ratio(Shape::Classic.size(true)), "2:3");
        assert_eq!(ratio(Shape::Square.size(true)), "1:1");
        let mut shape = Shape::Wide;
        for _ in 0..3 {
            shape = shape.next();
            let [w, h] = shape.size(false);
            assert!(w <= 1024 && h <= 1024);
            assert!(!crate::frame::sizes(w, h).is_empty());
            assert!(!crate::frame::sizes(h, w).is_empty());
        }
        assert_eq!(shape, Shape::Wide);
    }

    #[test]
    fn a_portrait_photo_shows_whole_between_bands() {
        let tall = plain(90, 160, [0, 255, 0]);
        let frame = inside(&tall, 32, 18);
        assert_eq!((frame.width, frame.height), (32, 18));
        let at = |x: usize, y: usize| &frame.rgba[(y * 32 + x) * 4..(y * 32 + x) * 4 + 3];
        // Ten pixels wide in the middle, black on both sides.
        assert_eq!(at(0, 9), &[0, 0, 0]);
        assert_eq!(at(31, 9), &[0, 0, 0]);
        assert_eq!(at(16, 0), &[0, 255, 0]);
        assert_eq!(at(16, 17), &[0, 255, 0]);
        assert_eq!((0..32).filter(|&x| at(x, 9)[1] == 255).count(), 10);
        // A landscape one fills a landscape frame.
        assert_eq!(
            inside(&plain(64, 36, [1, 2, 3]), 32, 18),
            fit(&plain(64, 36, [1, 2, 3]), 32, 18)
        );
    }

    #[test]
    fn grows_a_small_frame() {
        let photo = fit(&plain(3, 2, [9, 8, 7]), PHOTO.0, PHOTO.1);
        assert_eq!(photo.rgba.len(), (PHOTO.0 * PHOTO.1 * 4) as usize);
        assert_eq!(&photo.rgba[..4], &[9, 8, 7, 255]);
    }
}
