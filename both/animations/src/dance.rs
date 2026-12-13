//! The dances: clips of `assets/animations/player_animations/danses.json`,
//! written at 120 beats a minute (a beat every half second), so that a dance
//! keeps time with any music by counting its beats; and the dances an
//! operator starts on the people around.

/// The dances, each a loop of eight beats. New ones come at the end, so
/// that an index into it keeps its dance.
pub const DANCES: [&str; 17] = [
    "animations:balancement",
    "animations:claquements",
    "animations:sauts",
    "animations:chasses",
    "animations:disco",
    "animations:robot",
    "animations:vagues",
    "animations:fanfare",
    "animations:moulinets",
    "animations:nouille",
    "animations:guitare",
    "animations:twerk",
    "animations:gabber",
    "animations:shuffle",
    "animations:six_seven",
    "animations:floss",
    "animations:canards",
];

/// The dances' names to show, in `DANCES`' order.
const TITLES: [&str; 17] = [
    "Balancement",
    "Claquements",
    "Sauts",
    "Pas chassés",
    "Disco",
    "Robot",
    "Vagues",
    "Fanfare",
    "Moulinets",
    "Nouille",
    "Guitare imaginaire",
    "Twerk",
    "Gabber",
    "Shuffle",
    "Six seven",
    "Floss",
    "Danse des canards",
];

/// The name to show of dance `name` (one of `DANCES`, with its namespace
/// or not): `animations:six_seven` is « Six seven ».
pub fn dance_title(name: &str) -> Option<&'static str> {
    let i = DANCES
        .iter()
        .position(|d| *d == name || d.strip_prefix("animations:") == Some(name))?;
    Some(TITLES[i])
}

/// How `entity` dances the `round`-th eight beats of a dance: the dance's
/// second take (`<name>_bis`, if it has one) or not, and the other way
/// round or not. The same for everyone around, and a little different from
/// one round to the next.
pub fn take(entity: u32, round: i64) -> (bool, bool) {
    let h = (u64::from(entity) ^ (round as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_mul(0xD6E8_FEB8_6659_FD93);
    let h = h ^ (h >> 29);
    (h & 2 != 0, h & 1 != 0)
}

/// A beat of the dances, in seconds of the clip.
pub const DANCE_BEAT: f32 = 0.5;

pub const DANCE: &str = "animations:dance";
/// What `/animer moi` makes a player dance when standing still: a `Forced`
/// on that player alone.
pub const OWN: &str = "animations:own";

/// The dance a person does when left to choose, a little behind or ahead
/// of the beat (up to a tenth of one), maybe the other way round: from its
/// id, so everyone around sees the same.
pub fn own_dance(entity: u32) -> (&'static str, f32, bool) {
    let h = entity.wrapping_mul(2_654_435_761);
    let dance = DANCES[(h >> 24) as usize % DANCES.len()];
    let lag = ((h >> 8) & 0xFF) as f32 / 255.0 * 0.2 - 0.1;
    (dance, lag, h & 1 == 1)
}

/// What an operator made the people around dance: `name` for all, `*` for
/// each their own, empty to stop; from game tick `start`, at `bpm`.
#[derive(Clone, Debug, PartialEq)]
pub struct Forced {
    pub name: String,
    pub start: i64,
    pub bpm: u16,
    pub entities: Vec<u32>,
}

pub fn write(f: &Forced) -> Vec<u8> {
    let name = &f.name.as_bytes()[..f.name.len().min(255)];
    let mut out = f.start.to_le_bytes().to_vec();
    out.extend(f.bpm.to_le_bytes());
    out.push(name.len() as u8);
    out.extend(name);
    for id in &f.entities {
        out.extend(id.to_le_bytes());
    }
    out
}

pub fn read(bytes: &[u8]) -> Option<Forced> {
    let (head, rest) = bytes.split_first_chunk::<11>()?;
    let len = usize::from(head[10]);
    let name = String::from_utf8(rest.get(..len)?.to_vec()).ok()?;
    let (ids, left) = rest[len..].as_chunks::<4>();
    if !left.is_empty() {
        return None;
    }
    Some(Forced {
        name,
        start: i64::from_le_bytes(head[0..8].try_into().ok()?),
        bpm: u16::from_le_bytes([head[8], head[9]]),
        entities: ids.iter().map(|id| u32::from_le_bytes(*id)).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forced_dance_goes_and_comes_back() {
        let f = Forced {
            name: "animations:disco".into(),
            start: -5,
            bpm: 128,
            entities: vec![3, 70_000],
        };
        assert_eq!(read(&write(&f)), Some(f.clone()));
        assert_eq!(read(&write(&f)[..12]), None);
    }

    #[test]
    fn rounds_vary_but_everyone_sees_the_same() {
        let takes: std::collections::HashSet<_> = (0..16).map(|r| take(7, r)).collect();
        assert_eq!(takes.len(), 4);
        assert_eq!(take(7, 3), take(7, 3));
        assert_eq!(dance_title("six_seven"), Some("Six seven"));
        assert_eq!(dance_title("animations:chasses"), Some("Pas chassés"));
        assert_eq!(dance_title("valse"), None);
    }

    #[test]
    fn people_pick_different_dances_slightly_off_the_beat() {
        let picked: std::collections::HashSet<_> = (0..40).map(|id| own_dance(id).0).collect();
        assert!(picked.len() >= 6, "{picked:?}");
        for id in 0..40 {
            assert!(own_dance(id).1.abs() <= 0.1);
        }
    }
}
