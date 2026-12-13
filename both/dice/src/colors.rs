//! A die's two colours, each a dye or the plain one, and the dyes' own
//! colours and items.

/// The plain colour of a die's body or of its pips.
pub const PLAIN: u8 = 16;

/// The sixteen dyes, in the game's order: item, colour (`DyeColor`'s texture colour).
pub const DYES: [(&str, u32); 16] = [
    ("minecraft:white_dye", 0xF9FFFE),
    ("minecraft:orange_dye", 0xF9801D),
    ("minecraft:magenta_dye", 0xC74EBD),
    ("minecraft:light_blue_dye", 0x3AB3DA),
    ("minecraft:yellow_dye", 0xFED83D),
    ("minecraft:lime_dye", 0x80C71F),
    ("minecraft:pink_dye", 0xF38BAA),
    ("minecraft:gray_dye", 0x474F52),
    ("minecraft:light_gray_dye", 0x9D9D97),
    ("minecraft:cyan_dye", 0x169C9C),
    ("minecraft:purple_dye", 0x8932B8),
    ("minecraft:blue_dye", 0x3C44AA),
    ("minecraft:brown_dye", 0x835432),
    ("minecraft:green_dye", 0x5E7C16),
    ("minecraft:red_dye", 0xB02E26),
    ("minecraft:black_dye", 0x1D1D21),
];

/// Ivory, a plain die's body.
pub const PLAIN_BODY: u32 = 0xF2EDE0;
/// Ink, a plain die's pips.
pub const PLAIN_PIPS: u32 = 0x1B1B1F;

/// Which dye an item is.
pub fn dye_of(item: &str) -> Option<u8> {
    DYES.iter().position(|(id, _)| *id == item).map(|i| i as u8)
}

/// What a die's body looks like painted `dye` (a dye's index, else plain).
pub fn body_rgb(dye: u8) -> u32 {
    DYES.get(usize::from(dye)).map_or(PLAIN_BODY, |d| d.1)
}

/// What its pips look like painted `dye`.
pub fn pips_rgb(dye: u8) -> u32 {
    DYES.get(usize::from(dye)).map_or(PLAIN_PIPS, |d| d.1)
}

/// A die's colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint {
    pub back: u8,
    pub pips: u8,
}

impl Default for Paint {
    fn default() -> Paint {
        Paint {
            back: PLAIN,
            pips: PLAIN,
        }
    }
}

impl Paint {
    /// Valid colours only: a dye's index or plain.
    pub fn checked(back: u8, pips: u8) -> Paint {
        let ok = |c: u8| if c <= PLAIN { c } else { PLAIN };
        Paint {
            back: ok(back),
            pips: ok(pips),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_dye_is_known_and_the_rest_are_not() {
        for (i, (id, _)) in DYES.iter().enumerate() {
            assert_eq!(dye_of(id), Some(i as u8));
        }
        assert_eq!(dye_of("minecraft:bone_meal"), None);
        assert_eq!(dye_of("minecraft:ink_sac"), None);
    }

    #[test]
    fn plain_and_dyed_colours() {
        assert_eq!(body_rgb(PLAIN), PLAIN_BODY);
        assert_eq!(pips_rgb(PLAIN), PLAIN_PIPS);
        assert_eq!(body_rgb(14), 0xB02E26);
        assert_eq!(pips_rgb(15), 0x1D1D21);
        assert_eq!(
            Paint::checked(99, 3),
            Paint {
                back: PLAIN,
                pips: 3
            }
        );
    }
}
