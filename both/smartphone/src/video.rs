//! Video frames as they travel: small pictures in 16-bit colour (5 bits of
//! red, 6 of green, 5 of blue), compressed with zlib. A frame starts with
//! its width and height, two big-endian u16.
use crate::png::Image;
use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

/// The camera's frames in calls and video messages.
pub const CAMERA: (u32, u32) = (192, 108);
/// Frames a second from the camera.
pub const CAMERA_FPS: u32 = 8;
/// The frames of a video from YouTube.
pub const TUBE: (u32, u32) = (256, 144);
pub const TUBE_FPS: u32 = 10;
/// How late players show a YouTube video's frames after they come, to
/// play them evenly however the network brings them; its sound starts that
/// much after its picture.
pub const TUBE_DELAY: std::time::Duration = std::time::Duration::from_millis(700);
/// The largest frame the server sends.
pub const MAX_SENT: usize = 200_000;
/// The largest side of a frame.
const MAX_SIDE: u32 = 512;

/// `image` as a frame of at most `limit` bytes, in coarser colours if it
/// must; None when even those don't fit.
pub fn encode(image: &Image, limit: usize) -> Option<Vec<u8>> {
    for mask in [0xffff, 0xe79c] {
        let mut colours = Vec::with_capacity(image.rgba.len() / 2);
        for [r, g, b, _] in image.rgba.as_chunks::<4>().0 {
            let c = (u16::from(*r) >> 3) << 11 | (u16::from(*g) >> 2) << 5 | u16::from(*b) >> 3;
            colours.extend_from_slice(&(c & mask).to_le_bytes());
        }
        let mut frame = Vec::with_capacity(colours.len() / 2);
        frame.extend_from_slice(&(image.width as u16).to_be_bytes());
        frame.extend_from_slice(&(image.height as u16).to_be_bytes());
        frame.extend(compress_to_vec_zlib(&colours, 3));
        if frame.len() <= limit {
            return Some(frame);
        }
    }
    None
}

pub fn decode(frame: &[u8]) -> Option<Image> {
    let width = u32::from(u16::from_be_bytes([*frame.first()?, *frame.get(1)?]));
    let height = u32::from(u16::from_be_bytes([*frame.get(2)?, *frame.get(3)?]));
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    let pixels = (width * height) as usize;
    let colours = decompress_to_vec_zlib_with_limit(&frame[4..], pixels * 2).ok()?;
    if colours.len() != pixels * 2 {
        return None;
    }
    let mut rgba = Vec::with_capacity(pixels * 4);
    for pair in colours.as_chunks::<2>().0 {
        let c = u16::from_le_bytes(*pair);
        let (r, g, b) = ((c >> 11) & 31, (c >> 5) & 63, c & 31);
        rgba.extend_from_slice(&[
            (r << 3 | r >> 2) as u8,
            (g << 2 | g >> 4) as u8,
            (b << 3 | b >> 2) as u8,
            255,
        ]);
    }
    Some(Image {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::MAX_FRAME;

    #[test]
    fn frames_round_trip_in_16_bit_colour() {
        let image = Image {
            width: 2,
            height: 1,
            rgba: vec![255, 255, 255, 255, 8, 4, 8, 255],
        };
        let frame = encode(&image, MAX_FRAME).unwrap();
        assert_eq!(decode(&frame).unwrap().rgba, image.rgba);
        assert_eq!(decode(&frame[..3]), None);
        let mut bad = frame.clone();
        bad[1] = 3;
        assert_eq!(decode(&bad), None);
    }

    #[test]
    fn a_camera_frame_fits_a_payload() {
        let (w, h) = CAMERA;
        // Noise: the worst there is for zlib.
        let mut seed = 1u32;
        let rgba = (0..w * h * 4)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) as u8
            })
            .collect();
        let image = Image {
            width: w,
            height: h,
            rgba,
        };
        // Never more than a payload takes: coarser, or refused.
        assert!(encode(&image, MAX_FRAME).is_none_or(|f| f.len() <= MAX_FRAME));
        let plain = Image {
            width: w,
            height: h,
            rgba: [10, 200, 30, 255].repeat((w * h) as usize),
        };
        assert!(encode(&plain, MAX_FRAME).unwrap().len() < 1000);
    }
}
