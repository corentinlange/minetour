//! Test cards, made here rather than loaded: what `/cadres test <card>`
//! shows on the display looked at, to try a projector without a link. Each
//! tells the picture's way up and its left from its right.

use crate::picture::Image;

/// What a display's link says to show a test card: `test:grille`.
pub const SCHEME: &str = "test:";

/// The cards, by name.
pub const CARDS: [&str; 3] = ["grille", "barres", "blanc"];

const WIDTH: u32 = 512;
const HEIGHT: u32 = 288;

const RED: [u8; 3] = [220, 40, 40];
const GREEN: [u8; 3] = [40, 190, 70];
const BLUE: [u8; 3] = [40, 80, 220];
const YELLOW: [u8; 3] = [240, 210, 40];
const BLACK: [u8; 3] = [20, 20, 20];
const WHITE: [u8; 3] = [245, 245, 240];

struct Card(Image);

impl Card {
    fn new(colour: [u8; 3]) -> Card {
        let mut image = Image::blank(WIDTH, HEIGHT);
        for px in image.rgba.as_chunks_mut::<4>().0 {
            *px = [colour[0], colour[1], colour[2], 255];
        }
        Card(image)
    }

    /// A rectangle, from its top left `x`, `y`, `w` wide and `h` high.
    fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, colour: [u8; 3]) {
        for row in y..(y + h).min(HEIGHT) {
            for col in x..(x + w).min(WIDTH) {
                let i = ((row * WIDTH + col) * 4) as usize;
                self.0.rgba[i..i + 3].copy_from_slice(&colour);
            }
        }
    }

    /// A big F at `x`, `y`: an F mirrored or upside down shows at once.
    fn letter_f(&mut self, x: u32, y: u32, unit: u32, colour: [u8; 3]) {
        self.rect(x, y, unit, 5 * unit, colour);
        self.rect(x, y, 3 * unit, unit, colour);
        self.rect(x, y + 2 * unit, 2 * unit, unit, colour);
    }

    /// A coloured square in each corner: red at the top left, green at the
    /// top right, blue at the bottom left, yellow at the bottom right.
    fn corners(&mut self, side: u32) {
        self.rect(0, 0, side, side, RED);
        self.rect(WIDTH - side, 0, side, side, GREEN);
        self.rect(0, HEIGHT - side, side, side, BLUE);
        self.rect(WIDTH - side, HEIGHT - side, side, side, YELLOW);
    }
}

/// The test card `name`; None for no such card.
pub fn card(name: &str) -> Option<Image> {
    let mut card = match name {
        "grille" => {
            let mut card = Card::new(WHITE);
            for i in 0..=16 {
                let x = (i * WIDTH / 16).min(WIDTH - 2);
                card.rect(x, 0, 2, HEIGHT, BLACK);
            }
            for i in 0..=9 {
                let y = (i * HEIGHT / 9).min(HEIGHT - 2);
                card.rect(0, y, WIDTH, 2, BLACK);
            }
            card.corners(32);
            card.letter_f(WIDTH / 2 - 24, HEIGHT / 2 - 50, 20, BLACK);
            card
        }
        "barres" => {
            let mut card = Card::new(BLACK);
            let bars = [
                WHITE,
                YELLOW,
                [40, 200, 210],
                GREEN,
                [200, 50, 200],
                RED,
                BLUE,
            ];
            let w = WIDTH / bars.len() as u32 + 1;
            for (i, colour) in bars.into_iter().enumerate() {
                card.rect(i as u32 * WIDTH / 7, 0, w, HEIGHT * 3 / 4, colour);
            }
            card.letter_f(24, HEIGHT * 3 / 4 + 12, 9, WHITE);
            card
        }
        "blanc" => {
            let mut card = Card::new(WHITE);
            card.corners(16);
            card
        }
        _ => return None,
    };
    card.0.rgba.shrink_to_fit();
    Some(card.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(image: &Image, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * image.width + x) * 4) as usize;
        [image.rgba[i], image.rgba[i + 1], image.rgba[i + 2]]
    }

    #[test]
    fn every_card_is_made_and_says_which_way_is_up() {
        for name in CARDS {
            let image = card(name).unwrap();
            assert_eq!((image.width, image.height), (WIDTH, HEIGHT));
            assert_eq!(image.rgba.len(), (WIDTH * HEIGHT * 4) as usize);
        }
        let grid = card("grille").unwrap();
        assert_eq!(pixel(&grid, 4, 4), RED);
        assert_eq!(pixel(&grid, WIDTH - 4, 4), GREEN);
        assert_eq!(pixel(&grid, 4, HEIGHT - 4), BLUE);
        assert_eq!(pixel(&grid, WIDTH - 4, HEIGHT - 4), YELLOW);
        assert!(card("mire").is_none());
    }
}
