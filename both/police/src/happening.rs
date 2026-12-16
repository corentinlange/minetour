//! The happening: a brass band in red that comes when its number is dialed,
//! stands in an arc in front of the caller and plays one of the instruments
//! mod's tunes on that mod's instruments, each musician their part, then
//! walks off. The instruments mod plays the tune (`start_band`): everyone
//! around hears it as a players' band, and players nearby may join in.
//! Without that mod, or without the tune, nobody comes.
//!
//! One entity type per instrument (`police:happening_trumpet`...): the
//! client draws each with its instrument, in one of the red outfits.
use crate::visit::towards;
use mod_api::ServerHost;

/// The band's instruments, as the instruments mod names them, and their
/// musicians' entity types, in the order they stand: left to right as the
/// caller sees them, the drums and the sousaphone in the middle.
pub const PARTS: [(&str, &str); 7] = [
    ("trumpet", "police:happening_trumpet"),
    ("alto_sax", "police:happening_alto_sax"),
    ("snare_drum", "police:happening_snare_drum"),
    ("sousaphone", "police:happening_sousaphone"),
    ("bass_drum", "police:happening_bass_drum"),
    ("euphonium", "police:happening_euphonium"),
    ("trombone", "police:happening_trombone"),
];
/// How far from the caller the arc stands.
const RADIUS: f64 = 4.5;
/// How far apart the musicians stand along it.
const SPACING: f64 = 1.6;

/// The entity type of the musician who plays `part`.
pub fn kind(part: &str) -> Option<&'static str> {
    PARTS.iter().find(|(p, _)| *p == part).map(|(_, k)| *k)
}

/// Whether `kind` is one of the happening's musicians.
pub fn is_kind(kind: &str) -> bool {
    PARTS.iter().any(|(_, k)| *k == kind)
}

/// The band for a tune with a part for each of `parts`: one musician per
/// instrument of the band the tune has a part for, in the order they stand.
/// Hand percussions and instruments the band doesn't have stay out.
pub fn lineup(parts: &[&str]) -> Vec<&'static str> {
    PARTS
        .iter()
        .map(|(p, _)| *p)
        .filter(|p| parts.contains(p))
        .collect()
}

/// Where musician `index` of `count` stands, facing `caller`: on an arc
/// `RADIUS` blocks around them, on the side of `from` (where the band comes
/// from), `SPACING` blocks apart, the first on the caller's left.
pub fn arc(caller: [f64; 3], from: [f64; 3], index: usize, count: usize) -> [f64; 3] {
    let (dx, dz) = towards(caller, from);
    let turn = (index as f64 - (count.max(1) - 1) as f64 / 2.0) * SPACING / RADIUS;
    let (sin, cos) = turn.sin_cos();
    // Turned toward the caller's right as `turn` grows: they face `from`.
    let (x, z) = (dx * cos - dz * sin, dx * sin + dz * cos);
    [caller[0] + x * RADIUS, caller[1], caller[2] + z * RADIUS]
}

/// The parts of the server's tune `tune` the band plays, in the order they
/// stand; None without the instruments mod or such a tune.
#[cfg_attr(not(feature = "instruments"), allow(unused_variables))]
pub fn band_for(host: &dyn ServerHost, tune: &str) -> Option<Vec<&'static str>> {
    #[allow(unused_mut)]
    let mut parts: Option<Vec<&'static str>> = None;
    mod_api::if_installed!(host, instruments, {
        parts = instruments::tune_parts(tune);
    });
    parts.map(|p| lineup(&p))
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
    band.map_err(|e| log::warn!("police: the happening can't play {tune}: {e}"))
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

    #[test]
    fn one_musician_per_part_of_the_band_in_their_order() {
        let parts = ["bass_drum", "tambourine", "trumpet", "trombone", "guiro"];
        assert_eq!(lineup(&parts), ["trumpet", "bass_drum", "trombone"]);
        assert!(lineup(&[]).is_empty());
        let all: Vec<&str> = PARTS.iter().map(|(p, _)| *p).collect();
        assert_eq!(lineup(&all), all);
        for (part, kind_of) in PARTS {
            assert_eq!(kind(part), Some(kind_of));
            assert!(kind_of.ends_with(part) && is_kind(kind_of));
        }
        assert_eq!(kind("tambourine"), None);
        assert!(!is_kind("police:musician_1"));
    }

    #[test]
    fn they_stand_in_an_arc_facing_the_caller_from_left_to_right() {
        let caller = [0.0, 64.0, 0.0];
        // Coming from the south (+z): the caller faces south, their left
        // is the east (+x).
        let from = [0.0, 64.0, 30.0];
        let spots: Vec<_> = (0..7).map(|i| arc(caller, from, i, 7)).collect();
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
        assert_eq!(arc(caller, from, 0, 1), [0.0, 64.0, RADIUS]);
    }
}
