//! What one note sounds like: which sample, at which pitch, and whether it
//! goes wrong. Every client works it out alone from the same numbers (who
//! plays, the note's number, the instrument's quality), so all of them hear
//! the same wrong notes without the server sending each one.
use crate::instrument::{ACCESSORY_HITS, Hit, Instrument, Quality, Sound};

/// A sample to play.
#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    /// The sound event, `instruments:trumpet.g4.67`.
    pub event: String,
    /// Minecraft's pitch: the sample's speed, 0.5 to 2.
    pub pitch: f32,
    pub volume: f32,
    /// Ticks after the note's own time (a flam's second stroke).
    pub delay: u32,
    /// A note that is held, faded out when it ends; a hit rings out (and
    /// so does the marimba's note).
    pub held: bool,
}

/// How long a held note's sample holds its note, in ticks at pitch 1: its
/// 2 s less the fade at its end (`scripts/sons-instruments.py`).
const SAMPLE_HELD: f32 = 33.0;
/// Ticks two copies of a held sample overlap when it starts again.
pub const RENEW_OVERLAP: u32 = 8;
/// The volume a sample started again begins at, a share of its own: low
/// enough to hide its attack as it fades in.
pub const RENEW_FROM: f32 = 0.05;

/// Ticks after which a held sample played at `pitch` starts again, fading
/// in over `RENEW_OVERLAP` ticks while the one playing fades out: a note
/// lasts as long as it is held, longer than its sample.
pub fn renew_after(pitch: f32) -> i64 {
    let held = (SAMPLE_HELD / pitch.clamp(0.5, 2.0)) as i64;
    (held - i64::from(RENEW_OVERLAP)).max(i64::from(RENEW_OVERLAP))
}

/// Ticks between two strokes of a marimba's roll.
pub const ROLL_GAP: i64 = 2;
/// A marimba's note held this many ticks starts rolling.
pub const ROLL_AFTER: i64 = 6;

/// A number from the parts, the same everywhere (splitmix64).
pub fn seed(parts: &[u64]) -> u64 {
    let mut h = 0x9e37_79b9_7f4a_7c15u64;
    for part in parts {
        h = mix(h ^ part);
    }
    h
}

fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The `n`th number between 0 and 1 drawn from `seed`.
fn unit(seed: u64, n: u64) -> f64 {
    (mix(seed ^ n.wrapping_mul(0x632b_e59b_d9b4_e019)) >> 11) as f64 / (1u64 << 53) as f64
}

/// Whether the note drawn from `seed` goes wrong.
pub fn goes_wrong(quality: Quality, seed: u64) -> bool {
    unit(seed, 0) < quality.wrong
}

/// What `instrument` sounds like playing `sound`, with the quality of
/// `quality` and the luck of `seed`. A roll is played one stroke at a time
/// by the caller (`Hit::Stroke` and `Hit::Ghost`).
pub fn voices(instrument: Instrument, quality: Quality, sound: Sound, seed: u64) -> Vec<Voice> {
    let wrong = goes_wrong(quality, seed);
    let cents = (unit(seed, 3) * 2.0 - 1.0) * quality.detune;
    match sound {
        Sound::Note(key) => {
            if !instrument.plays(sound) {
                return Vec::new();
            }
            if wrong && unit(seed, 1) >= 0.55 {
                // A "canard": the note cracks (a dead stroke on the marimba).
                let pitch =
                    semitones(f64::from(key) - f64::from(instrument.crack_root()) + cents / 100.0);
                return vec![Voice {
                    event: format!("instruments:{}.crack", instrument.id()),
                    pitch,
                    volume: 0.9,
                    delay: 0,
                    held: false,
                }];
            }
            let key = if wrong {
                // A neighbouring note instead.
                let (low, high) = instrument.range();
                let side = if unit(seed, 2) < 0.5 { -1 } else { 1 };
                (i32::from(key) + side).clamp(i32::from(low), i32::from(high)) as u8
            } else {
                key
            };
            let root = nearest_root(instrument, key);
            vec![Voice {
                event: format!("instruments:{}.g{}.{root}", instrument.id(), quality.tier),
                pitch: semitones(f64::from(key) - f64::from(root) + cents / 100.0),
                volume: 1.0,
                delay: 0,
                held: !instrument.is_struck(),
            }]
        }
        Sound::Hit(hit) => {
            if !instrument.plays(sound) && !matches!(hit, Hit::Stroke | Hit::Ghost) {
                return Vec::new();
            }
            let hit = if wrong {
                // A miss: hardly touched, or on the rim.
                match (instrument, unit(seed, 1) < 0.5) {
                    (Instrument::BassDrum, true) => Hit::Piano,
                    (Instrument::BassDrum, false) => Hit::Muted,
                    (Instrument::SnareDrum, true) => Hit::Ghost,
                    (Instrument::SnareDrum, false) => Hit::Click,
                    _ => crate::percussion::missed(instrument),
                }
            } else {
                hit
            };
            let pitch = semitones(cents / 200.0);
            let drum = |name: &str, volume, delay| Voice {
                event: format!("instruments:{}.g{}.{name}", instrument.id(), quality.tier),
                pitch,
                volume,
                delay,
                held: false,
            };
            match hit {
                Hit::Crash => vec![drum("forte", 1.0, 0), drum("cymbal", 0.9, 0)],
                Hit::Flam => vec![drum("ghost", 0.8, 0), drum("hit", 1.0, 1)],
                Hit::Roll => vec![drum("hit", 0.8, 0)],
                _ => vec![drum(hit.sample(), 1.0, 0)],
            }
        }
        // An accessory, only on a drum that carries it (`quality.accessories`,
        // the same for every client). A miss is a glancing hit, soft and a
        // tick late.
        Sound::Extra(n) => {
            let Some(id) = ACCESSORY_HITS.get(usize::from(n)) else {
                return Vec::new();
            };
            if !instrument.plays(sound) || !quality.sounds(sound) {
                return Vec::new();
            }
            let (volume, delay) = if wrong { (0.35, 1) } else { (1.0, 0) };
            vec![Voice {
                event: format!("instruments:kit.g{}.{id}", quality.tier),
                pitch: semitones(cents / 200.0),
                volume,
                delay,
                held: false,
            }]
        }
    }
}

/// The stroke of a roll at its `n`th tick: strong and soft in turn.
pub fn roll_stroke(n: u32) -> Hit {
    if n.is_multiple_of(2) {
        Hit::Stroke
    } else {
        Hit::Ghost
    }
}

/// The sample nearest `key`.
pub fn nearest_root(instrument: Instrument, key: u8) -> u8 {
    instrument
        .roots()
        .iter()
        .copied()
        .min_by_key(|root| (i32::from(*root) - i32::from(key)).abs())
        .unwrap_or(key)
}

/// Minecraft's pitch that moves a sample by `n` semitones, within what it
/// allows.
fn semitones(n: f64) -> f32 {
    2f64.powf(n / 12.0).clamp(0.5, 2.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::{Rarity, Wear};

    #[test]
    fn a_legendary_instrument_never_misses_and_plays_in_tune() {
        let best = Quality::best();
        for n in 0..2000 {
            let voices = voices(Instrument::Trumpet, best, Sound::Note(65), seed(&[7, n]));
            assert_eq!(voices.len(), 1);
            let root = nearest_root(Instrument::Trumpet, 65);
            assert_eq!(voices[0].event, format!("instruments:trumpet.g4.{root}"));
            let shift = ((65.0 - f64::from(root)) / 12.0).exp2() as f32;
            assert!((voices[0].pitch - shift).abs() < 1e-6);
        }
    }

    #[test]
    fn a_normal_one_misses_about_as_often_as_it_should() {
        let normal = Quality::of(Rarity::Normal, 0, 0, Wear::Fine);
        let n = 20_000;
        let wrong = (0..n)
            .filter(|i| goes_wrong(normal, seed(&[1, *i])))
            .count();
        let rate = wrong as f64 / n as f64;
        assert!((rate - 0.12).abs() < 0.01, "{rate}");
        // Off by no more than its detuning, or a semitone when it misses.
        for i in 0..2000 {
            let v = &voices(
                Instrument::Sousaphone,
                normal,
                Sound::Note(46),
                seed(&[2, i]),
            )[0];
            if v.event.ends_with(".crack") {
                continue;
            }
            let root: f64 = v.event.rsplit('.').next().unwrap().parse().unwrap();
            let played = root + 12.0 * f64::from(v.pitch).log2();
            assert!((played - 46.0).abs() <= 1.0 + 0.25 + 1e-9, "{played}");
            assert!(v.event.starts_with("instruments:sousaphone.g0."));
        }
    }

    #[test]
    fn winds_hold_their_notes_and_the_marimba_rings() {
        let best = Quality::best();
        let flute = voices(Instrument::Flute, best, Sound::Note(72), 1);
        assert!(flute[0].held);
        let marimba = voices(Instrument::Marimba, best, Sound::Note(72), 1);
        assert!(!marimba[0].held);
        // A held sample starts again before it runs out, sooner when sped up.
        assert!(renew_after(1.0) > renew_after(1.5));
        assert!(renew_after(1.0) + i64::from(RENEW_OVERLAP) <= 33);
        assert!(renew_after(2.0) >= i64::from(RENEW_OVERLAP));
    }

    #[test]
    fn everyone_hears_the_same_thing() {
        let q = Quality::of(Rarity::Uncommon, 1, 0, Wear::Dented);
        for i in 0..500 {
            let s = seed(&[42, 9, i]);
            assert_eq!(
                voices(Instrument::AltoSax, q, Sound::Note(60), s),
                voices(Instrument::AltoSax, q, Sound::Note(60), s)
            );
        }
        assert_ne!(seed(&[1, 2]), seed(&[2, 1]));
    }

    #[test]
    fn drums_hit_and_pitches_stay_in_minecrafts_range() {
        let best = Quality::best();
        let crash = voices(Instrument::BassDrum, best, Sound::Hit(Hit::Crash), 1);
        assert_eq!(crash.len(), 2);
        assert_eq!(crash[1].event, "instruments:bass_drum.g4.cymbal");
        let flam = voices(Instrument::SnareDrum, best, Sound::Hit(Hit::Flam), 1);
        assert_eq!(flam[1].delay, 1);
        assert!(voices(Instrument::BassDrum, best, Sound::Hit(Hit::Rimshot), 1).is_empty());
        // The accessories, on the drums that carry them only.
        let kit = Quality {
            accessories: 1,
            ..best
        };
        let cowbell = voices(Instrument::SnareDrum, kit, Sound::Extra(0), 1);
        assert_eq!(cowbell[0].event, "instruments:kit.g4.cloche");
        assert!(voices(Instrument::SnareDrum, best, Sound::Extra(0), 1).is_empty());
        assert!(voices(Instrument::SnareDrum, kit, Sound::Extra(1), 1).is_empty());
        assert!(voices(Instrument::Trumpet, kit, Sound::Extra(0), 1).is_empty());
        assert!(voices(Instrument::Maracas, kit, Sound::Extra(0), 1).is_empty());
        let worst = Quality::of(Rarity::Normal, 0, 0, Wear::VeryDented);
        for instrument in Instrument::ALL {
            let (low, high) = instrument.range();
            for key in low..=high {
                for i in 0..20 {
                    for v in voices(
                        instrument,
                        worst,
                        Sound::Note(key),
                        seed(&[u64::from(key), i]),
                    ) {
                        assert!((0.5..=2.0).contains(&v.pitch));
                    }
                }
            }
        }
    }

    /// Every sound the mod can ask for is in `assets/instruments/sounds.json`.
    #[test]
    fn every_sound_played_exists() {
        let file = include_str!("../assets/instruments/sounds.json");
        let mut tried = 0;
        for instrument in Instrument::ALL {
            for tier in 0..5 {
                let quality = Quality {
                    tier,
                    detune: 0.0,
                    wrong: 0.5,
                    octave: 0,
                    accessories: u16::MAX,
                };
                let (low, high) = instrument.range();
                let sounds: Vec<Sound> = if instrument.is_drum() {
                    let hits = Hit::ALL.into_iter().map(Sound::Hit);
                    let extras = (0..ACCESSORY_HITS.len() as u8).map(Sound::Extra);
                    hits.chain(extras)
                        .filter(|s| instrument.plays(*s))
                        .collect()
                } else {
                    (low..=high).map(Sound::Note).collect()
                };
                for sound in sounds {
                    for n in 0..8 {
                        for voice in voices(instrument, quality, sound, seed(&[n, u64::from(tier)]))
                        {
                            let name = voice.event.strip_prefix("instruments:").unwrap();
                            assert!(file.contains(&format!("\"{name}\"")), "{name} is missing");
                            assert!(
                                (0.5..=2.0).contains(&voice.pitch),
                                "{name} at {}",
                                voice.pitch
                            );
                            tried += 1;
                        }
                    }
                }
            }
        }
        assert!(tried > 1000);
    }
}
