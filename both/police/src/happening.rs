//! A band passing through a town (`passing`), or let out of a Fanfareball:
//! who is in it and where each stands, in an arc in front of a place or of
//! the ball's owner. It plays one of the instruments mod's tunes on that
//! mod's instruments, a musician for each part of the tune. The instruments
//! mod plays the tune (`start_band`): everyone around hears it as a players'
//! band, and players nearby may join in. Without that mod, or without the
//! tune, nobody comes.
//!
//! One entity type per instrument (`police:happening_trumpet`...): the
//! client draws each with its instrument, in one of the outfits, the jacket
//! in the band's colour.
use crate::visit::towards;
use mod_api::ServerHost;

/// The jackets of a band that has no colour of its own.
pub const RED: u32 = 0xCC1824;

/// Where a musician stands: in the front row, or behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Front,
    Back,
}

/// The instruments, as the instruments mod names them, their musicians'
/// entity types and their row, in the order they stand: left to right as
/// the caller sees them. The high winds and the marimba in front, the low
/// brass and the drums behind, the drums and the sousaphone in the middle.
pub const PARTS: [(&str, &str, Row); 18] = [
    ("flute", "police:happening_flute", Row::Front),
    ("clarinet", "police:happening_clarinet", Row::Front),
    ("trumpet", "police:happening_trumpet", Row::Front),
    ("mellophone", "police:happening_mellophone", Row::Front),
    ("marimba", "police:happening_marimba", Row::Front),
    ("alto_sax", "police:happening_alto_sax", Row::Front),
    ("tenor_sax", "police:happening_tenor_sax", Row::Front),
    ("tambourine", "police:happening_tambourine", Row::Back),
    ("maracas", "police:happening_maracas", Row::Back),
    ("snare_drum", "police:happening_snare_drum", Row::Back),
    ("sousaphone", "police:happening_sousaphone", Row::Back),
    ("bass_drum", "police:happening_bass_drum", Row::Back),
    ("euphonium", "police:happening_euphonium", Row::Back),
    ("trombone", "police:happening_trombone", Row::Back),
    ("baritone_sax", "police:happening_baritone_sax", Row::Back),
    ("triangle", "police:happening_triangle", Row::Back),
    ("claves", "police:happening_claves", Row::Back),
    ("guiro", "police:happening_guiro", Row::Back),
];
/// Who comes first in a band smaller than its tune's parts; then the others.
const FIRST: [&str; 8] = [
    "trumpet",
    "sousaphone",
    "snare_drum",
    "trombone",
    "alto_sax",
    "bass_drum",
    "euphonium",
    "tenor_sax",
];
/// Up to this many musicians stand in one arc; more make two rows.
const ONE_ROW: usize = 8;
/// How far from the caller the arc (the front row) stands, and the back row.
const RADIUS: f64 = 4.5;
const BACK_RADIUS: f64 = 6.5;
/// How far apart the musicians stand along a row, at most.
const SPACING: f64 = 1.6;
/// The widest a row gets, in radians: past it, they stand closer.
const WIDEST: f64 = 2.6;

/// The instrument a part plays: `trumpet` for `trumpet` and `trumpet_2`.
fn instrument_of(part: &str) -> &str {
    match part.rsplit_once('_') {
        Some((instrument, n)) if n.parse::<u8>().is_ok() => instrument,
        _ => part,
    }
}

/// Where `part`'s instrument is in `PARTS`.
fn order(part: &str) -> Option<usize> {
    let instrument = instrument_of(part);
    PARTS.iter().position(|(p, _, _)| *p == instrument)
}

/// The entity type of the musician who plays `part` (`trumpet_2` too).
pub fn kind(part: &str) -> Option<&'static str> {
    order(part).map(|n| PARTS[n].1)
}

/// Whether `kind` is one of these bands' musicians.
pub fn is_kind(kind: &str) -> bool {
    PARTS.iter().any(|(_, k, _)| *k == kind)
}

/// The band for a tune with `parts` (as the instruments mod names them:
/// `trumpet`, `trumpet_2`…): one musician per part, in the order they stand,
/// the front row first. Parts of instruments it doesn't know stay out.
pub fn lineup(parts: &[String]) -> Vec<String> {
    let mut known: Vec<(usize, &String)> =
        parts.iter().filter_map(|p| Some((order(p)?, p))).collect();
    // By instrument, each one's parts in their order (`trumpet` first).
    known.sort_by_key(|(n, p)| (*n, p.len(), p.as_str()));
    let two_rows = known.len() > ONE_ROW;
    let (front, back): (Vec<_>, Vec<_>) = known
        .into_iter()
        .partition(|(n, _)| !two_rows || PARTS[*n].2 == Row::Front);
    front
        .into_iter()
        .chain(back)
        .map(|(_, p)| p.clone())
        .collect()
}

/// At most `most` of `parts`, in the order they stand: a musician of each
/// instrument before the second ones, the most needed first.
pub fn few(parts: &[String], most: usize) -> Vec<String> {
    let mut parts = parts.to_vec();
    parts.sort_by_key(|part| {
        let instrument = instrument_of(part);
        let first = FIRST.iter().position(|f| *f == instrument);
        let second = part.len() > instrument.len();
        (second, first.unwrap_or(FIRST.len()), part.clone())
    });
    parts.truncate(most);
    lineup(&parts)
}

/// Where the musician at `place` in `parts` (a lineup) stands, facing
/// `caller`: in one arc `RADIUS` blocks around them, or two rows for a big
/// band, on the side of `from` (where the band comes from), the first on
/// the caller's left.
pub fn spot(caller: [f64; 3], from: [f64; 3], parts: &[String], place: usize) -> [f64; 3] {
    let two_rows = parts.len() > ONE_ROW;
    let front = |p: &String| !two_rows || order(p).is_some_and(|n| PARTS[n].2 == Row::Front);
    let in_front = parts.iter().filter(|p| front(p)).count();
    let row_front = parts.get(place).is_none_or(front);
    let (index, count, radius) = if row_front {
        (place, in_front, RADIUS)
    } else {
        (place - in_front, parts.len() - in_front, BACK_RADIUS)
    };
    arc(caller, from, index, count, radius)
}

/// Where musician `index` of `count` stands, facing `caller`: on an arc
/// `radius` blocks around them, on the side of `from`, `SPACING` blocks apart
/// (closer when the arc would be too wide), the first on the caller's left.
fn arc(caller: [f64; 3], from: [f64; 3], index: usize, count: usize, radius: f64) -> [f64; 3] {
    let (dx, dz) = towards(caller, from);
    let gaps = (count.max(1) - 1) as f64;
    let step = (SPACING / radius).min(WIDEST / gaps.max(1.0));
    let turn = (index as f64 - gaps / 2.0) * step;
    let (sin, cos) = turn.sin_cos();
    // Turned toward the caller's right as `turn` grows: they face `from`.
    let (x, z) = (dx * cos - dz * sin, dx * sin + dz * cos);
    [caller[0] + x * radius, caller[1], caller[2] + z * radius]
}

/// The parts of the server's tune `tune` the band plays, in the order they
/// stand; None without the instruments mod or such a tune.
#[cfg_attr(not(feature = "instruments"), allow(unused_variables))]
pub fn band_for(host: &dyn ServerHost, tune: &str) -> Option<Vec<String>> {
    #[allow(unused_mut)]
    let mut parts: Option<Vec<String>> = None;
    mod_api::if_installed!(host, instruments, {
        parts = instruments::tune_part_names(tune);
    });
    parts.map(|p| lineup(&p))
}

/// The name the players see of the server's tune `tune`; None without the
/// instruments mod or such a tune.
#[cfg_attr(not(feature = "instruments"), allow(unused_variables))]
pub fn tune_name(host: &dyn ServerHost, tune: &str) -> Option<String> {
    #[allow(unused_mut)]
    let mut name: Option<String> = None;
    mod_api::if_installed!(host, instruments, {
        name = instruments::tune_name(tune);
    });
    name
}

/// The musicians (entity ids, and the part each plays) start the tune
/// `tune` together, a little after now: the band's id.
#[cfg_attr(not(feature = "instruments"), allow(unused_variables))]
pub fn start(host: &mut dyn ServerHost, tune: &str, musicians: &[(u32, &str)]) -> Option<u32> {
    #[allow(unused_mut)]
    let mut band: Result<u32, String> = Err("no instruments mod".into());
    mod_api::if_installed!(host, instruments, {
        band = instruments::start_band(host, tune, musicians);
    });
    band.map_err(|e| log::warn!("police: the band can't play {tune}: {e}"))
        .ok()
}

/// Band `id` stops at once, for everyone: no note of it left to play.
#[cfg_attr(not(feature = "instruments"), allow(unused_variables))]
pub fn stop(host: &mut dyn ServerHost, id: u32) {
    mod_api::if_installed!(host, instruments, {
        instruments::stop_band(host, id);
    });
}

/// Whether band `id` still plays its tune.
#[cfg_attr(not(feature = "instruments"), allow(unused_variables))]
pub fn playing(host: &dyn ServerHost, id: u32) -> bool {
    #[allow(unused_mut)]
    let mut playing = false;
    mod_api::if_installed!(host, instruments, {
        playing = instruments::band_playing(id);
    });
    playing
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patrol::flat_distance;

    fn names(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn one_musician_per_part_in_their_order() {
        let parts = names(&[
            "bass_drum",
            "trumpet_2",
            "kazoo",
            "trumpet",
            "trombone",
            "guiro",
        ]);
        assert_eq!(
            lineup(&parts),
            ["trumpet", "trumpet_2", "bass_drum", "trombone", "guiro"]
        );
        assert!(lineup(&[]).is_empty());
        for (part, kind_of, _) in PARTS {
            assert_eq!(kind(part), Some(kind_of));
            assert!(kind_of.ends_with(part) && is_kind(kind_of));
        }
        assert_eq!(kind("trumpet_2"), Some("police:happening_trumpet"));
        assert_eq!(kind("snare_drum_3"), Some("police:happening_snare_drum"));
        assert_eq!(kind("kazoo"), None);
        assert!(!is_kind("police:musician_1"));
        // A big band: the front row first, then the one behind.
        let all: Vec<String> = PARTS.iter().map(|(p, _, _)| p.to_string()).collect();
        let big = lineup(&all);
        let first_back = big
            .iter()
            .position(|p| PARTS[order(p).unwrap()].2 == Row::Back)
            .unwrap();
        assert_eq!(first_back, 7);
        assert!(
            big[first_back..]
                .iter()
                .all(|p| kind(p).is_some() && PARTS[order(p).unwrap()].2 == Row::Back)
        );
    }

    #[test]
    fn a_small_band_keeps_a_bit_of_everything() {
        let parts = names(&[
            "trumpet",
            "trumpet_2",
            "trumpet_3",
            "flute",
            "sousaphone",
            "snare_drum",
            "trombone",
            "trombone_2",
        ]);
        assert_eq!(few(&parts, 3), ["trumpet", "snare_drum", "sousaphone"]);
        let six = few(&parts, 6);
        assert!(six.contains(&"flute".to_owned()) && six.contains(&"trumpet_2".to_owned()));
        assert_eq!(few(&parts, 32), lineup(&parts));
    }

    #[test]
    fn they_stand_in_an_arc_facing_the_caller_from_left_to_right() {
        let caller = [0.0, 64.0, 0.0];
        // Coming from the south (+z): the caller faces south, their left
        // is the east (+x).
        let from = [0.0, 64.0, 30.0];
        let band = lineup(&names(&[
            "trumpet",
            "alto_sax",
            "snare_drum",
            "sousaphone",
            "bass_drum",
            "euphonium",
            "trombone",
        ]));
        let spots: Vec<_> = (0..7).map(|i| spot(caller, from, &band, i)).collect();
        for s in &spots {
            assert!((flat_distance(*s, caller) - RADIUS).abs() < 1e-9, "{s:?}");
            assert!(s[2] > 2.0 && s[1] == 64.0, "{s:?}");
        }
        assert!(spots[0][0] > 2.0 && spots[6][0] < -2.0);
        assert!(spots[3][0].abs() < 1e-9 && (spots[3][2] - RADIUS).abs() < 1e-9);
        // Nobody stands on anybody.
        for a in 0..7 {
            for b in a + 1..7 {
                assert!(flat_distance(spots[a], spots[b]) >= 1.5, "{a} {b}");
            }
        }
        // Alone, right in front.
        let alone = names(&["trumpet"]);
        assert_eq!(spot(caller, from, &alone, 0), [0.0, 64.0, RADIUS]);
    }

    #[test]
    fn a_big_band_stands_in_two_rows_and_nobody_on_anybody() {
        let caller = [0.0, 64.0, 0.0];
        let from = [0.0, 64.0, 30.0];
        let band = lineup(&names(&[
            "flute",
            "clarinet",
            "trumpet",
            "trumpet_2",
            "mellophone",
            "marimba",
            "alto_sax",
            "tenor_sax",
            "trombone",
            "trombone_2",
            "euphonium",
            "baritone_sax",
            "sousaphone",
            "snare_drum",
            "snare_drum_2",
            "bass_drum",
        ]));
        assert_eq!(band.len(), 16);
        let spots: Vec<_> = (0..16).map(|i| spot(caller, from, &band, i)).collect();
        for (part, s) in band.iter().zip(&spots) {
            let row = PARTS[order(part).unwrap()].2;
            let radius = if row == Row::Front {
                RADIUS
            } else {
                BACK_RADIUS
            };
            assert!((flat_distance(*s, caller) - radius).abs() < 1e-9, "{part}");
            // All on the band's side of the caller.
            assert!(s[2] > 1.0, "{part} {s:?}");
        }
        for a in 0..16 {
            for b in a + 1..16 {
                assert!(flat_distance(spots[a], spots[b]) >= 1.1, "{a} {b}");
            }
        }
    }
}
