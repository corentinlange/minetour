//! Pictures: the RGBA image both sides work with, PNG as `ffmpeg` writes
//! it for the server, how pictures travel to clients, and their sizes.
//!
//! A still picture travels once, its RGBA pixels compressed with zlib, in
//! pieces ([`PIECE`]). A video's frames travel as they play, smaller: 16
//! bits a pixel (5 of red, 6 of green, 5 of blue), compressed.

use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

/// An RGBA picture, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The longest side of a picture the server sends.
pub const PICTURE_SIDE: u32 = 512;
/// The largest side any picture read here may have.
const MAX_SIDE: u32 = 1024;
/// The bytes of a still picture's piece: a message each.
pub const PIECE: usize = 192 * 1024;

impl Image {
    pub fn blank(width: u32, height: u32) -> Image {
        Image {
            width,
            height,
            rgba: vec![0; (width * height * 4) as usize],
        }
    }

    /// From `ffmpeg`'s raw RGB.
    pub fn from_rgb(width: u32, height: u32, rgb: &[u8]) -> Image {
        Image {
            width,
            height,
            rgba: rgb
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|[r, g, b]| [*r, *g, *b, 255])
                .collect(),
        }
    }
}

/// `size` made smaller, if it must, to fit `max` (width, height), its
/// shape kept.
pub fn within(size: [u32; 2], max: [u32; 2]) -> [u32; 2] {
    let [w, h] = size.map(|n| u64::from(n.max(1)));
    let [mw, mh] = max.map(|n| u64::from(n.max(1)));
    if w <= mw && h <= mh {
        return [w as u32, h as u32];
    }
    if w * mh >= h * mw {
        [mw as u32, (mw * h / w).max(1) as u32]
    } else {
        [(mh * w / h).max(1) as u32, mh as u32]
    }
}

/// `image` scaled to `width` x `height`, each new pixel the average of
/// those it covers (its shape is the caller's affair).
pub fn scale(image: &Image, width: u32, height: u32) -> Image {
    if (image.width, image.height) == (width, height) {
        return image.clone();
    }
    let (w, h) = (u64::from(image.width), u64::from(image.height));
    let (tw, th) = (u64::from(width.max(1)), u64::from(height.max(1)));
    let mut rgba = Vec::with_capacity((tw * th * 4) as usize);
    for y in 0..th {
        let y0 = y * h / th;
        let y1 = ((y + 1) * h / th).max(y0 + 1).min(h);
        for x in 0..tw {
            let x0 = x * w / tw;
            let x1 = ((x + 1) * w / tw).max(x0 + 1).min(w);
            let mut sum = [0u64; 4];
            for sy in y0..y1 {
                let row = (sy * w) as usize * 4;
                for sx in x0..x1 {
                    let p = row + sx as usize * 4;
                    for (c, s) in sum.iter_mut().enumerate() {
                        *s += u64::from(image.rgba[p + c]);
                    }
                }
            }
            let count = ((y1 - y0) * (x1 - x0)).max(1);
            rgba.extend(sum.map(|s| (s / count) as u8));
        }
    }
    Image {
        width: tw as u32,
        height: th as u32,
        rgba,
    }
}

/// A still picture as it travels: its size, then its RGBA pixels with zlib.
pub fn pack(image: &Image) -> Vec<u8> {
    let mut out = Vec::with_capacity(image.rgba.len() / 3);
    out.extend_from_slice(&(image.width as u16).to_be_bytes());
    out.extend_from_slice(&(image.height as u16).to_be_bytes());
    out.extend(compress_to_vec_zlib(&image.rgba, 6));
    out
}

pub fn unpack(bytes: &[u8]) -> Option<Image> {
    let (width, height) = size_of(bytes)?;
    let len = (width * height * 4) as usize;
    let rgba = decompress_to_vec_zlib_with_limit(&bytes[4..], len).ok()?;
    (rgba.len() == len).then_some(Image {
        width,
        height,
        rgba,
    })
}

fn size_of(bytes: &[u8]) -> Option<(u32, u32)> {
    let width = u32::from(u16::from_be_bytes([*bytes.first()?, *bytes.get(1)?]));
    let height = u32::from(u16::from_be_bytes([*bytes.get(2)?, *bytes.get(3)?]));
    let fits = (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height);
    fits.then_some((width, height))
}

/// A video frame as it travels, in 16-bit colour; in coarser colours if
/// it must to fit `limit` bytes, None when even those don't.
pub fn encode_frame(image: &Image, limit: usize) -> Option<Vec<u8>> {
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

pub fn decode_frame(frame: &[u8]) -> Option<Image> {
    let (width, height) = size_of(frame)?;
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

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The PNG files one after the other in `bytes`, as `ffmpeg` writes the
/// frames of a picture to a pipe.
pub fn split_pngs(mut bytes: &[u8]) -> Vec<&[u8]> {
    let mut files = Vec::new();
    while bytes.starts_with(SIGNATURE) {
        let mut at = SIGNATURE.len();
        let mut end = None;
        while let Some(head) = bytes.get(at..at + 8) {
            let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
            let next = at + 12 + length;
            if &head[4..8] == b"IEND" {
                end = Some(next);
                break;
            }
            at = next;
        }
        let Some(end) = end.filter(|&e| e <= bytes.len()) else {
            break;
        };
        files.push(&bytes[..end]);
        bytes = &bytes[end..];
    }
    files
}

/// The picture in a PNG of 8-bit RGB or RGBA, as `ffmpeg` writes it.
pub fn read_png(file: &[u8]) -> Option<Image> {
    let mut rest = file.strip_prefix(SIGNATURE)?;
    let mut header = None;
    let mut data = Vec::new();
    while rest.len() >= 12 {
        let length = u32::from_be_bytes(rest[..4].try_into().ok()?) as usize;
        let kind = &rest[4..8];
        let body = rest.get(8..8 + length)?;
        match kind {
            b"IHDR" => header = Some(body.to_vec()),
            b"IDAT" => data.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        rest = rest.get(12 + length..)?;
    }
    let header = header?;
    if header.len() != 13 {
        return None;
    }
    let width = u32::from_be_bytes(header[0..4].try_into().ok()?);
    let height = u32::from_be_bytes(header[4..8].try_into().ok()?);
    let channels = match header[8..13] {
        [8, 2, 0, 0, 0] => 3,
        [8, 6, 0, 0, 0] => 4,
        _ => return None,
    };
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    let stride = w * channels;
    let size = h * (stride + 1);
    let rows = decompress_to_vec_zlib_with_limit(&data, size).ok()?;
    if rows.len() != size {
        return None;
    }
    let mut pixels = vec![0; h * stride];
    for y in 0..h {
        let line = &rows[y * (stride + 1)..][..stride + 1];
        let (done, todo) = pixels.split_at_mut(y * stride);
        let up = (y > 0).then(|| &done[(y - 1) * stride..]);
        unfilter(line[0], &line[1..], up, channels, &mut todo[..stride])?;
    }
    let rgba = if channels == 4 {
        pixels
    } else {
        Image::from_rgb(width, height, &pixels).rgba
    };
    Some(Image {
        width,
        height,
        rgba,
    })
}

fn unfilter(kind: u8, line: &[u8], up: Option<&[u8]>, bpp: usize, out: &mut [u8]) -> Option<()> {
    for i in 0..line.len() {
        let left = if i >= bpp { out[i - bpp] } else { 0 };
        let above = up.map_or(0, |u| u[i]);
        let corner = match up {
            Some(u) if i >= bpp => u[i - bpp],
            _ => 0,
        };
        let predicted = match kind {
            0 => 0,
            1 => left,
            2 => above,
            3 => ((u16::from(left) + u16::from(above)) / 2) as u8,
            4 => paeth(left, above, corner),
            _ => return None,
        };
        out[i] = line[i].wrapping_add(predicted);
    }
    Some(())
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let (pa, pb, pc) = (
        (p - i16::from(a)).abs(),
        (p - i16::from(b)).abs(),
        (p - i16::from(c)).abs(),
    );
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A PNG of `image`, unfiltered, as a test's stand-in for `ffmpeg`'s.
    pub fn png(image: &Image) -> Vec<u8> {
        fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
            out.extend((body.len() as u32).to_be_bytes());
            out.extend(kind);
            out.extend(body);
            out.extend([0; 4]); // The CRC: read nowhere here.
        }
        let mut rows = Vec::new();
        for row in image.rgba.chunks(image.width as usize * 4) {
            rows.push(0);
            rows.extend_from_slice(row);
        }
        let mut header = Vec::new();
        header.extend(image.width.to_be_bytes());
        header.extend(image.height.to_be_bytes());
        header.extend([8, 6, 0, 0, 0]);
        let mut out = SIGNATURE.to_vec();
        chunk(&mut out, b"IHDR", &header);
        chunk(&mut out, b"IDAT", &compress_to_vec_zlib(&rows, 6));
        chunk(&mut out, b"IEND", &[]);
        out
    }

    pub fn plain(width: u32, height: u32, rgba: [u8; 4]) -> Image {
        Image {
            width,
            height,
            rgba: rgba.repeat((width * height) as usize),
        }
    }

    #[test]
    fn sizes_shrink_to_fit_and_keep_their_shape() {
        assert_eq!(within([1920, 1080], [512, 512]), [512, 288]);
        assert_eq!(within([1080, 1920], [512, 512]), [288, 512]);
        assert_eq!(within([300, 200], [512, 512]), [300, 200]);
        assert_eq!(within([1000, 1000], [320, 180]), [180, 180]);
        assert_eq!(within([4000, 10], [512, 512]), [512, 1]);
    }

    #[test]
    fn scaling_averages_what_each_pixel_covers() {
        let mut image = plain(4, 2, [0, 0, 0, 255]);
        // The left half white.
        for y in 0..2 {
            for x in 0..2 {
                let p = (y * 4 + x) * 4;
                image.rgba[p..p + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
        let small = scale(&image, 2, 1);
        assert_eq!(small.rgba, [255, 255, 255, 255, 0, 0, 0, 255]);
        let half = scale(&image, 1, 1);
        assert_eq!(half.rgba, [127, 127, 127, 255]);
        assert_eq!(scale(&image, 4, 2), image);
    }

    #[test]
    fn a_picture_travels_whole() {
        let mut image = plain(3, 2, [10, 20, 30, 255]);
        image.rgba[4..8].copy_from_slice(&[1, 2, 3, 0]);
        assert_eq!(unpack(&pack(&image)), Some(image.clone()));
        let packed = pack(&image);
        assert_eq!(unpack(&packed[..packed.len() - 2]), None);
        assert_eq!(unpack(&[0, 0, 0, 1]), None);
    }

    #[test]
    fn frames_travel_in_16_bit_colour() {
        let image = Image {
            width: 2,
            height: 1,
            rgba: vec![255, 255, 255, 255, 8, 4, 8, 255],
        };
        let frame = encode_frame(&image, 100_000).unwrap();
        assert_eq!(decode_frame(&frame).unwrap().rgba, image.rgba);
        assert_eq!(decode_frame(&frame[..3]), None);
        // Noise, the worst there is: coarser, or refused, never too big.
        let mut seed = 1u32;
        let rgba = (0..384 * 216 * 4)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) as u8
            })
            .collect();
        let noise = Image {
            width: 384,
            height: 216,
            rgba,
        };
        assert!(encode_frame(&noise, 60_000).is_none_or(|f| f.len() <= 60_000));
    }

    #[test]
    fn pngs_one_after_another_are_split_and_read() {
        let red = plain(2, 2, [255, 0, 0, 255]);
        let blue = plain(3, 1, [0, 0, 255, 128]);
        let mut stream = png(&red);
        stream.extend(png(&blue));
        let files = split_pngs(&stream);
        assert_eq!(files.len(), 2);
        assert_eq!(read_png(files[0]), Some(red));
        assert_eq!(read_png(files[1]), Some(blue));
        // A file cut short is left out.
        assert_eq!(split_pngs(&stream[..stream.len() - 3]).len(), 1);
        assert!(split_pngs(b"not a png").is_empty());
    }
}
