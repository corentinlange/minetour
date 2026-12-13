//! A photo's caption, as on Snapchat: a line of white text on a dark band
//! across the picture, written into its pixels before it is sent, so
//! whoever sees the photo sees it. The letters are a small pixel font of
//! the mod's own (5 x 7, French accents included).
use crate::field;
use crate::png::Image;

/// The longest caption, in characters.
pub const MAX_CAPTION: usize = 80;
/// Where the band starts: its middle, from the top of the photo (0) to
/// the bottom (1).
pub const START: f32 = 0.7;

/// `image` with `text` on a band whose middle is at `at` of its height
/// (kept inside the picture). An empty text leaves it as it was.
pub fn burn(image: &Image, text: &str, at: f32) -> Image {
    let mut out = image.clone();
    let text = text.trim();
    if text.is_empty() {
        return out;
    }
    let (w, h) = (image.width as usize, image.height as usize);
    // Pixels a font pixel takes: 2 on a photo 640 x 360.
    let k = (w.min(h) / 180).max(1);
    let room = (w.saturating_sub(8 * k) / (6 * k)).max(1);
    let glyphs: Vec<[u8; 5]> = text.chars().flat_map(glyphs).collect();
    // Cut where the text has spaces, a glyph for each character spelled.
    let cut: Vec<(usize, usize)> = field::lines(&spaced(text), room)
        .into_iter()
        .map(|(start, end)| {
            // Spaces at the end of a line don't count for centring.
            let mut end = end;
            while end > start && glyphs[end - 1] == [0; 5] {
                end -= 1;
            }
            (start, end)
        })
        .collect();
    let line_h = 10 * k;
    let band_h = (cut.len() * line_h + 4 * k).min(h);
    let middle = (at.clamp(0.0, 1.0) * h as f32) as usize;
    let top = middle.saturating_sub(band_h / 2).min(h - band_h);
    for y in top..top + band_h {
        for x in 0..w {
            let p = (y * w + x) * 4;
            for c in &mut out.rgba[p..p + 3] {
                *c = (u16::from(*c) * 2 / 5) as u8;
            }
        }
    }
    for (row, &(start, end)) in cut.iter().enumerate() {
        let width = (end - start) * 6 * k;
        let left = w.saturating_sub(width) / 2 + k / 2;
        let y0 = top + 2 * k + row * line_h;
        for (i, glyph) in glyphs[start..end].iter().enumerate() {
            let x0 = left + i * 6 * k;
            for (col, bits) in glyph.iter().enumerate() {
                for bit in 0..8 {
                    if bits & (1 << bit) == 0 {
                        continue;
                    }
                    for dy in 0..k {
                        for dx in 0..k {
                            let (x, y) = (x0 + col * k + dx, y0 + bit * k + dy);
                            if x < w && y < h {
                                let p = (y * w + x) * 4;
                                out.rgba[p..p + 3].copy_from_slice(&[255, 255, 255]);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// `text` with one character for each glyph it is drawn with (œ is two),
/// to cut it in lines.
fn spaced(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            let n = glyphs(c).len();
            std::iter::repeat_n(if c == ' ' { ' ' } else { 'x' }, n)
        })
        .collect()
}

/// The glyphs `c` is drawn with: its own, a letter with its accent, or a
/// question mark for what the font doesn't have.
fn glyphs(c: char) -> Vec<[u8; 5]> {
    const ACUTE: [u8; 5] = [0, 0, 2, 1, 0];
    const GRAVE: [u8; 5] = [0, 1, 2, 0, 0];
    const CIRCUMFLEX: [u8; 5] = [0, 2, 1, 2, 0];
    const DIAERESIS: [u8; 5] = [0, 1, 0, 1, 0];
    const CEDILLA: [u8; 5] = [0, 0x80, 0x80, 0, 0];
    let with = |base: char, accent: [u8; 5]| {
        // The dot of an i makes way for the accent.
        let mut glyph = if base == 'i' {
            [0x00, 0x44, 0x7c, 0x40, 0x00]
        } else {
            ascii(base)
        };
        for (g, a) in glyph.iter_mut().zip(accent) {
            *g |= a;
        }
        vec![glyph]
    };
    match c {
        'á' => with('a', ACUTE),
        'à' => with('a', GRAVE),
        'â' => with('a', CIRCUMFLEX),
        'ä' => with('a', DIAERESIS),
        'é' => with('e', ACUTE),
        'è' => with('e', GRAVE),
        'ê' => with('e', CIRCUMFLEX),
        'ë' => with('e', DIAERESIS),
        'í' => with('i', ACUTE),
        'ì' => with('i', GRAVE),
        'î' => with('i', CIRCUMFLEX),
        'ï' => with('i', DIAERESIS),
        'ó' => with('o', ACUTE),
        'ò' => with('o', GRAVE),
        'ô' => with('o', CIRCUMFLEX),
        'ö' => with('o', DIAERESIS),
        'ú' => with('u', ACUTE),
        'ù' => with('u', GRAVE),
        'û' => with('u', CIRCUMFLEX),
        'ü' => with('u', DIAERESIS),
        'ÿ' => with('y', DIAERESIS),
        'ç' => with('c', CEDILLA),
        'Ç' => with('C', CEDILLA),
        'ñ' => vec![ascii('n')],
        'œ' => vec![ascii('o'), ascii('e')],
        'Œ' => vec![ascii('O'), ascii('E')],
        'æ' => vec![ascii('a'), ascii('e')],
        'Æ' => vec![ascii('A'), ascii('E')],
        '’' | '‘' => vec![ascii('\'')],
        '“' | '”' | '«' | '»' => vec![ascii('"')],
        '…' => vec![ascii('.'); 3],
        '€' => vec![ascii('E')],
        '\u{a0}' | '\u{202f}' => vec![ascii(' ')],
        _ if c.is_ascii() && !c.is_ascii_control() => vec![ascii(c)],
        // Capitals keep their letter without the accent: there is no
        // room above them.
        _ => match capital(c) {
            Some(base) => vec![ascii(base)],
            None => vec![ascii('?')],
        },
    }
}

/// The plain capital under an accented one.
fn capital(c: char) -> Option<char> {
    Some(match c {
        'À' | 'Á' | 'Â' | 'Ä' => 'A',
        'È' | 'É' | 'Ê' | 'Ë' => 'E',
        'Ì' | 'Í' | 'Î' | 'Ï' => 'I',
        'Ò' | 'Ó' | 'Ô' | 'Ö' => 'O',
        'Ù' | 'Ú' | 'Û' | 'Ü' => 'U',
        'Ÿ' => 'Y',
        'Ñ' => 'N',
        _ => return None,
    })
}

/// A printable ASCII character's glyph: five columns, the top row in the
/// lowest bit.
fn ascii(c: char) -> [u8; 5] {
    let i = (c as usize).wrapping_sub(0x20);
    FONT.get(i).copied().unwrap_or(FONT[('?' as usize) - 0x20])
}

#[rustfmt::skip]
const FONT: [[u8; 5]; 95] = [
    [0x00, 0x00, 0x00, 0x00, 0x00], [0x00, 0x00, 0x5f, 0x00, 0x00], // space !
    [0x00, 0x07, 0x00, 0x07, 0x00], [0x14, 0x7f, 0x14, 0x7f, 0x14], // " #
    [0x24, 0x2a, 0x7f, 0x2a, 0x12], [0x23, 0x13, 0x08, 0x64, 0x62], // $ %
    [0x36, 0x49, 0x56, 0x20, 0x50], [0x00, 0x05, 0x03, 0x00, 0x00], // & '
    [0x00, 0x1c, 0x22, 0x41, 0x00], [0x00, 0x41, 0x22, 0x1c, 0x00], // ( )
    [0x14, 0x08, 0x3e, 0x08, 0x14], [0x08, 0x08, 0x3e, 0x08, 0x08], // * +
    [0x00, 0x50, 0x30, 0x00, 0x00], [0x08, 0x08, 0x08, 0x08, 0x08], // , -
    [0x00, 0x60, 0x60, 0x00, 0x00], [0x20, 0x10, 0x08, 0x04, 0x02], // . /
    [0x3e, 0x51, 0x49, 0x45, 0x3e], [0x00, 0x42, 0x7f, 0x40, 0x00], // 0 1
    [0x42, 0x61, 0x51, 0x49, 0x46], [0x21, 0x41, 0x45, 0x4b, 0x31], // 2 3
    [0x18, 0x14, 0x12, 0x7f, 0x10], [0x27, 0x45, 0x45, 0x45, 0x39], // 4 5
    [0x3c, 0x4a, 0x49, 0x49, 0x30], [0x01, 0x71, 0x09, 0x05, 0x03], // 6 7
    [0x36, 0x49, 0x49, 0x49, 0x36], [0x06, 0x49, 0x49, 0x29, 0x1e], // 8 9
    [0x00, 0x36, 0x36, 0x00, 0x00], [0x00, 0x56, 0x36, 0x00, 0x00], // : ;
    [0x08, 0x14, 0x22, 0x41, 0x00], [0x14, 0x14, 0x14, 0x14, 0x14], // < =
    [0x00, 0x41, 0x22, 0x14, 0x08], [0x02, 0x01, 0x51, 0x09, 0x06], // > ?
    [0x32, 0x49, 0x79, 0x41, 0x3e], [0x7e, 0x11, 0x11, 0x11, 0x7e], // @ A
    [0x7f, 0x49, 0x49, 0x49, 0x36], [0x3e, 0x41, 0x41, 0x41, 0x22], // B C
    [0x7f, 0x41, 0x41, 0x22, 0x1c], [0x7f, 0x49, 0x49, 0x49, 0x41], // D E
    [0x7f, 0x09, 0x09, 0x09, 0x01], [0x3e, 0x41, 0x49, 0x49, 0x7a], // F G
    [0x7f, 0x08, 0x08, 0x08, 0x7f], [0x00, 0x41, 0x7f, 0x41, 0x00], // H I
    [0x20, 0x40, 0x41, 0x3f, 0x01], [0x7f, 0x08, 0x14, 0x22, 0x41], // J K
    [0x7f, 0x40, 0x40, 0x40, 0x40], [0x7f, 0x02, 0x0c, 0x02, 0x7f], // L M
    [0x7f, 0x04, 0x08, 0x10, 0x7f], [0x3e, 0x41, 0x41, 0x41, 0x3e], // N O
    [0x7f, 0x09, 0x09, 0x09, 0x06], [0x3e, 0x41, 0x51, 0x21, 0x5e], // P Q
    [0x7f, 0x09, 0x19, 0x29, 0x46], [0x46, 0x49, 0x49, 0x49, 0x31], // R S
    [0x01, 0x01, 0x7f, 0x01, 0x01], [0x3f, 0x40, 0x40, 0x40, 0x3f], // T U
    [0x1f, 0x20, 0x40, 0x20, 0x1f], [0x3f, 0x40, 0x38, 0x40, 0x3f], // V W
    [0x63, 0x14, 0x08, 0x14, 0x63], [0x07, 0x08, 0x70, 0x08, 0x07], // X Y
    [0x61, 0x51, 0x49, 0x45, 0x43], [0x00, 0x7f, 0x41, 0x41, 0x00], // Z [
    [0x02, 0x04, 0x08, 0x10, 0x20], [0x00, 0x41, 0x41, 0x7f, 0x00], // \ ]
    [0x04, 0x02, 0x01, 0x02, 0x04], [0x40, 0x40, 0x40, 0x40, 0x40], // ^ _
    [0x00, 0x01, 0x02, 0x04, 0x00], [0x20, 0x54, 0x54, 0x54, 0x78], // ` a
    [0x7f, 0x48, 0x44, 0x44, 0x38], [0x38, 0x44, 0x44, 0x44, 0x20], // b c
    [0x38, 0x44, 0x44, 0x48, 0x7f], [0x38, 0x54, 0x54, 0x54, 0x18], // d e
    [0x08, 0x7e, 0x09, 0x01, 0x02], [0x0c, 0x52, 0x52, 0x52, 0x3e], // f g
    [0x7f, 0x08, 0x04, 0x04, 0x78], [0x00, 0x44, 0x7d, 0x40, 0x00], // h i
    [0x20, 0x40, 0x44, 0x3d, 0x00], [0x7f, 0x10, 0x28, 0x44, 0x00], // j k
    [0x00, 0x41, 0x7f, 0x40, 0x00], [0x7c, 0x04, 0x18, 0x04, 0x78], // l m
    [0x7c, 0x08, 0x04, 0x04, 0x78], [0x38, 0x44, 0x44, 0x44, 0x38], // n o
    [0x7c, 0x14, 0x14, 0x14, 0x08], [0x08, 0x14, 0x14, 0x18, 0x7c], // p q
    [0x7c, 0x08, 0x04, 0x04, 0x08], [0x48, 0x54, 0x54, 0x54, 0x20], // r s
    [0x04, 0x3f, 0x44, 0x40, 0x20], [0x3c, 0x40, 0x40, 0x20, 0x7c], // t u
    [0x1c, 0x20, 0x40, 0x20, 0x1c], [0x3c, 0x40, 0x30, 0x40, 0x3c], // v w
    [0x44, 0x28, 0x10, 0x28, 0x44], [0x0c, 0x50, 0x50, 0x50, 0x3c], // x y
    [0x44, 0x64, 0x54, 0x4c, 0x44], [0x00, 0x08, 0x36, 0x41, 0x00], // z {
    [0x00, 0x00, 0x7f, 0x00, 0x00], [0x00, 0x41, 0x36, 0x08, 0x00], // | }
    [0x08, 0x04, 0x08, 0x10, 0x08],                                 // ~
];

#[cfg(test)]
mod tests {
    use super::*;

    fn grey(width: u32, height: u32) -> Image {
        Image {
            width,
            height,
            rgba: [128, 128, 128, 255].repeat((width * height) as usize),
        }
    }

    fn row(image: &Image, y: u32) -> &[u8] {
        let w = image.width as usize * 4;
        &image.rgba[y as usize * w..(y as usize + 1) * w]
    }

    #[test]
    fn no_caption_leaves_the_photo_alone() {
        let photo = grey(640, 360);
        assert_eq!(burn(&photo, "  ", 0.5), photo);
    }

    #[test]
    fn the_band_is_dark_with_white_letters_where_it_is_put() {
        let photo = grey(640, 360);
        let shot = burn(&photo, "Salut à tous !", 0.25);
        // Above and below the band, the photo as it was.
        assert_eq!(row(&shot, 10), row(&photo, 10));
        assert_eq!(row(&shot, 300), row(&photo, 300));
        // Across its middle, darker, with white letters in the middle only.
        let middle = row(&shot, 90);
        assert_eq!(&middle[..4], &[51, 51, 51, 255]);
        let lit: Vec<usize> = (0..640).filter(|x| middle[x * 4] == 255).collect();
        assert!(!lit.is_empty());
        assert!(lit[0] > 200 && *lit.last().unwrap() < 440, "{lit:?}");
    }

    #[test]
    fn a_long_caption_takes_more_lines_and_stays_inside() {
        let photo = grey(360, 640);
        let text = "un très long message qui ne tient pas sur une seule ligne du tout";
        let shot = burn(&photo, text, 1.0);
        // At the very bottom, the band is still whole: its last row is dark.
        assert_eq!(&row(&shot, 639)[..4], &[51, 51, 51, 255]);
        let dark = (0..640).filter(|&y| row(&shot, y)[0] == 51).count();
        assert!(dark >= 3 * 20, "{dark}");
    }

    #[test]
    fn accents_sit_above_lowercase_letters() {
        let e = glyphs('é')[0];
        assert_eq!(e[2] & 3, 2);
        assert_eq!(e[3] & 3, 1);
        assert_eq!(glyphs('É'), vec![ascii('E')]);
        assert_eq!(glyphs('œ').len(), 2);
        assert_eq!(glyphs('😀'), vec![ascii('?')]);
        assert_eq!(spaced("bœuf à"), "xxxxx x");
        // Every lowercase letter an accent goes on leaves the top two rows free.
        for c in "aceiounyx".chars() {
            let glyph = if c == 'i' {
                [0x00, 0x44, 0x7c, 0x40, 0x00]
            } else {
                ascii(c)
            };
            assert!(glyph.iter().all(|b| b & 3 == 0), "{c}");
        }
    }
}
