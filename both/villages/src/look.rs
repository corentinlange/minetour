//! How a person looks, from their name: skin, hair, clothes, each a grey
//! drawing of the mod tinted with a colour. Every client works it out from
//! the name the game shows, so everyone sees the same person without a
//! message, and a person looks the same each time they come out.
use crate::rng::Rng;

pub const SKIN: &str = "villages:entity/peau";
pub const SHOES: &str = "villages:entity/chaussures";
pub const UNIFORM: &str = "villages:entity/uniforme";
pub const GEAR: &str = "villages:entity/matraque";
pub const TOPS: [&str; 4] = [
    "villages:entity/haut_0",
    "villages:entity/haut_1",
    "villages:entity/haut_2",
    "villages:entity/haut_3",
];
pub const BOTTOMS: [&str; 3] = [
    "villages:entity/bas_0",
    "villages:entity/bas_1",
    "villages:entity/bas_2",
];
pub const HAIRS: [&str; 5] = [
    "villages:entity/cheveux_0",
    "villages:entity/cheveux_1",
    "villages:entity/cheveux_2",
    "villages:entity/cheveux_3",
    "villages:entity/cheveux_4",
];

const SKINS: [u32; 8] = [
    0xFFE3CF, 0xF6CBA8, 0xE8B48F, 0xD49A6E, 0xB57A50, 0x93603A, 0x6E4528, 0x4E301C,
];
const HAIR_COLOURS: [u32; 8] = [
    0x2A1E16, 0x4A3020, 0x6B4428, 0x9A6A3A, 0xD8B070, 0xA0442A, 0xB8B0A8, 0xEDE8E0,
];
const CLOTHES: [u32; 16] = [
    0xC0392B, 0x2E5E8C, 0x3C8D4F, 0xE0B040, 0x7A4E9A, 0xE07B39, 0x2B2B2B, 0xEDEDE6, 0x8C6A4A,
    0x5A7D9A, 0xB04A72, 0x6E8B3D, 0x9A9A96, 0x3E4C6E, 0xD9A3A0, 0x40807E,
];
const TROUSERS: [u32; 8] = [
    0x2E3A55, 0x3A3A3A, 0x5C4632, 0x6B7A8F, 0x4E5A3A, 0x8A7558, 0x202020, 0x7A2E2E,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub skin: u32,
    pub hair: usize,
    pub hair_colour: u32,
    pub top: usize,
    pub top_colour: u32,
    pub bottom: usize,
    pub bottom_colour: u32,
}

impl Look {
    pub fn of(seed: u64) -> Look {
        let mut rng = Rng::new(seed);
        let tone = rng.below(SKINS.len());
        // Darker skin, darker hair more often; some grey.
        let hair_colour = if rng.chance(0.15) {
            HAIR_COLOURS[6 + rng.below(2)]
        } else if tone >= 4 {
            HAIR_COLOURS[rng.below(3)]
        } else {
            HAIR_COLOURS[rng.below(6)]
        };
        Look {
            skin: SKINS[tone],
            hair: rng.below(HAIRS.len()),
            hair_colour,
            top: rng.below(TOPS.len()),
            top_colour: *rng.pick(&CLOTHES),
            bottom: rng.below(BOTTOMS.len()),
            bottom_colour: *rng.pick(&TROUSERS),
        }
    }

    /// What to draw, in order: each sprite and its tint.
    pub fn layers(&self, officer: bool) -> Vec<(&'static str, u32)> {
        if officer {
            return vec![(SKIN, self.skin), (UNIFORM, 0xFFFFFF)];
        }
        vec![
            (SKIN, self.skin),
            (TOPS[self.top], self.top_colour),
            (BOTTOMS[self.bottom], self.bottom_colour),
            (HAIRS[self.hair], self.hair_colour),
            (SHOES, 0xFFFFFF),
        ]
    }
}

/// A tint made redder, as the game shows someone hurt.
pub fn hurt(tint: u32) -> u32 {
    let r = (tint >> 16) & 0xFF;
    let g = ((tint >> 8) & 0xFF) * 6 / 10;
    let b = (tint & 0xFF) * 6 / 10;
    (r << 16) | (g << 8) | b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::of_text;

    #[test]
    fn a_name_always_looks_the_same_and_names_differ() {
        let a = Look::of(of_text("Margaux Martin"));
        assert_eq!(a, Look::of(of_text("Margaux Martin")));
        let looks: Vec<Look> = (0..50)
            .map(|n| Look::of(of_text(&format!("x{n}"))))
            .collect();
        let mut distinct = looks.clone();
        distinct.dedup();
        assert!(distinct.len() > 45);
        assert!(looks.iter().any(|l| l.skin != looks[0].skin));
    }

    #[test]
    fn officers_wear_the_uniform() {
        let l = Look::of(1);
        assert_eq!(l.layers(true)[1].0, UNIFORM);
        assert_eq!(l.layers(false).len(), 5);
        assert_eq!(hurt(0xFFFFFF), 0xFF9999);
    }
}
