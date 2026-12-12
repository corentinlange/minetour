//! Photos as PNG files, 8-bit RGB. Writing picks a filter per row, as most
//! encoders do; reading takes 8-bit RGB or RGBA with any filter, which covers
//! what this mod writes and what a client could reasonably send.
use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The largest side read: photos are much smaller.
pub const MAX_SIDE: u32 = 1024;

/// An RGBA picture, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// `image` as an RGB PNG (its alpha is dropped).
pub fn write(image: &Image) -> Vec<u8> {
    let (width, height) = (image.width as usize, image.height as usize);
    let stride = width * 3;
    let rgb: Vec<u8> = image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[r, g, b, _]| [*r, *g, *b])
        .collect();

    let mut rows = Vec::with_capacity(height * (stride + 1));
    let zero = vec![0; stride];
    let mut candidate = vec![0; stride];
    let mut best = vec![0; stride];
    for y in 0..height {
        let row = &rgb[y * stride..][..stride];
        let up = if y == 0 {
            &zero[..]
        } else {
            &rgb[(y - 1) * stride..][..stride]
        };
        // The filter whose bytes are smallest, read as signed: a good guess
        // of what compresses best.
        let mut best_kind = 0;
        let mut best_cost = u64::MAX;
        for kind in 0..5 {
            filter(kind, row, up, &mut candidate);
            let cost = candidate
                .iter()
                .map(|&b| u64::from((b as i8).unsigned_abs()))
                .sum();
            if cost < best_cost {
                best_cost = cost;
                best_kind = kind;
                best.copy_from_slice(&candidate);
            }
        }
        rows.push(best_kind);
        rows.extend_from_slice(&best);
    }

    let mut header = Vec::with_capacity(13);
    header.extend(image.width.to_be_bytes());
    header.extend(image.height.to_be_bytes());
    // 8 bits a channel, RGB, no interlacing.
    header.extend([8, 2, 0, 0, 0]);

    let mut out = SIGNATURE.to_vec();
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &compress_to_vec_zlib(&rows, 6));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// The picture in a PNG file. None for anything else, a PNG of another
/// kind (palette, 16 bits, interlaced) or larger than `MAX_SIDE`.
pub fn read(file: &[u8]) -> Option<Image> {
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
    let (width_px, height_px) = (width as usize, height as usize);
    let stride = width_px * channels;
    let size = height_px * (stride + 1);
    let rows = decompress_to_vec_zlib_with_limit(&data, size).ok()?;
    if rows.len() != size {
        return None;
    }

    let mut pixels = vec![0; height_px * stride];
    for y in 0..height_px {
        let line = &rows[y * (stride + 1)..][..stride + 1];
        let (done, todo) = pixels.split_at_mut(y * stride);
        let up = if y == 0 {
            None
        } else {
            Some(&done[(y - 1) * stride..])
        };
        unfilter(line[0], &line[1..], up, channels, &mut todo[..stride])?;
    }
    let rgba = if channels == 4 {
        pixels
    } else {
        pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|[r, g, b]| [*r, *g, *b, 255])
            .collect()
    };
    Some(Image {
        width,
        height,
        rgba,
    })
}

/// Filters one RGB row: `kind` 0 none, 1 sub, 2 up, 3 average, 4 Paeth.
fn filter(kind: u8, row: &[u8], up: &[u8], out: &mut [u8]) {
    for i in 0..row.len() {
        let left = if i >= 3 { row[i - 3] } else { 0 };
        let corner = if i >= 3 { up[i - 3] } else { 0 };
        let predicted = match kind {
            0 => 0,
            1 => left,
            2 => up[i],
            3 => ((u16::from(left) + u16::from(up[i])) / 2) as u8,
            _ => paeth(left, up[i], corner),
        };
        out[i] = row[i].wrapping_sub(predicted);
    }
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

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend((body.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(body);
    let crc = crc32(&out[start..]);
    out.extend(crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: u32, height: u32) -> Image {
        let mut rgba = Vec::new();
        for y in 0..height {
            for x in 0..width {
                rgba.extend([(x * 3) as u8, (y * 5) as u8, ((x ^ y) * 7) as u8, 255]);
            }
        }
        Image {
            width,
            height,
            rgba,
        }
    }

    #[test]
    fn round_trip() {
        let image = gradient(37, 21);
        let file = write(&image);
        assert_eq!(read(&file), Some(image));
    }

    #[test]
    fn photos_compress() {
        let image = gradient(640, 360);
        assert!(write(&image).len() < image.rgba.len() / 4);
    }

    #[test]
    fn crc_of_a_known_string() {
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        assert_eq!(read(b"not a png"), None);
        let mut file = write(&gradient(4, 4));
        // A palette image: colour type 3.
        file[8 + 8 + 9] = 3;
        assert_eq!(read(&file), None);
        let big = Image {
            width: MAX_SIDE + 1,
            height: 1,
            rgba: vec![0; (MAX_SIDE as usize + 1) * 4],
        };
        assert_eq!(read(&write(&big)), None);
    }
}
