//! The band's tunes, a part for each instrument, and the little notation
//! they are written in.
//!
//! A part is a list of `what:length` separated by spaces, bars between `|`.
//! Lengths are in steps (sixteenth notes); a missing length repeats the last
//! one. `what` is a note (`Bb4`, `F#3`, `C5`; middle C is `C4`), `-` for a
//! rest, or a drum hit: on the bass drum `B` (forte), `b` (piano), `m`
//! (muted), `c` (cymbal), `X` (forte and cymbal); on the snare drum `S`
//! (stroke), `A` (accent), `g` (ghost), `R` (rimshot), `k` (rim click), `f`
//! (flam), `z` (roll). A note ending in `~` is tied to the next one, of the
//! same pitch: it carries on without being played again.
use crate::instrument::{Hit, Instrument, Sound};
use std::sync::LazyLock;

/// One note of a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    /// When, in steps from the start of the tune.
    pub at: u32,
    /// How long, in steps.
    pub length: u32,
    pub sound: Sound,
}

/// A tune for the whole band.
pub struct Tune {
    /// Its name, in French.
    pub name: &'static str,
    /// Game ticks per step: 2 is a quarter note at 150 a minute, 3 at 100.
    pub ticks_per_step: u32,
    /// Steps in a bar.
    pub bar: u32,
    pub bars: u32,
    /// It starts over at the end, until the players stop.
    pub looping: bool,
    /// The parts, in `Instrument::ALL`'s order.
    parts: [&'static str; 7],
}

impl Tune {
    /// Its length in steps.
    pub fn steps(&self) -> u32 {
        self.bar * self.bars
    }

    /// Its length in ticks, one time through.
    pub fn ticks(&self) -> u32 {
        self.steps() * self.ticks_per_step
    }

    /// Ticks in a bar: players join on a bar's first beat.
    pub fn bar_ticks(&self) -> u32 {
        self.bar * self.ticks_per_step
    }

    fn source(&self, instrument: Instrument) -> &'static str {
        self.parts[usize::from(instrument.index())]
    }
}

pub const TUNES: [Tune; 5] = [
    Tune {
        name: "Appel",
        ticks_per_step: 2,
        bar: 16,
        bars: 3,
        looping: false,
        parts: [
            // Trumpet
            "F4:2 F4 Bb4:4 D5 F5 | D5:2 Bb4 D5 F5 D5:4 F5 | Bb5:12 -:4",
            // Trombone
            "Bb2:2 Bb2 F3:4 Bb3 D4 | F3:2 D3 F3 Bb3 F3:4 Bb3 | D4:12 -:4",
            // Euphonium
            "F3:2 F3 Bb3:4 D4 F4 | Bb3:2 F3 Bb3 D4 Bb3:4 D4 | Bb3:12 -:4",
            // Sousaphone
            "Bb1:4 -:4 F2:4 Bb1:4 | Bb1:4 F1 Bb1 F2 | Bb1:12 -:4",
            // Alto sax
            "D4:2 D4 F4:4 Bb4 D5 | Bb4:2 F4 Bb4 D5 Bb4:4 D5 | F5:12 -:4",
            // Snare drum
            "z:12 A:4 | S:2 S A:4 S:2 S A:4 | z:10 A:2 -:4",
            // Bass drum
            "B:4 -:4 B:4 -:4 | B:4 -:4 B:4 B:4 | X:4 -:12",
        ],
    },
    Tune {
        // The cavalry's "Charge", a traditional bugle call.
        name: "Charge",
        ticks_per_step: 2,
        bar: 16,
        bars: 2,
        looping: false,
        parts: [
            "F4:2 Bb4 D5 F5:4 -:2 D5 F5~ | F5:12 -:4",
            "Bb2:2 D3 F3 Bb3:4 -:2 F3 Bb3~ | Bb3:12 -:4",
            "F3:2 F3 Bb3 D4:4 -:2 Bb3 D4~ | D4:12 -:4",
            "Bb1:2 -:4 Bb1:4 -:2 F1 Bb1~ | Bb1:12 -:4",
            "D4:2 F4 Bb4 D5:4 -:2 Bb4 D5~ | D5:12 -:4",
            "S:2 S S A:4 g:2 S A | z:12 A:4",
            "B:2 -:4 B:4 -:2 B B | X:4 -:8 B:4",
        ],
    },
    Tune {
        // An original march, in B flat.
        name: "La Marche",
        ticks_per_step: 2,
        bar: 16,
        bars: 8,
        looping: true,
        parts: [
            "D5:4 Bb4:2 D5 F5:4 D5 | Eb5:4 C5:2 Eb5 A4:4 C5 | D5:2 Eb5 F5:4 G5 F5 | \
             Eb5:4 G5 F5 A4 | Bb4:4 D5:2 F5 Bb5:4 F5 | G5:6 F5:2 Eb5:4 C5 | \
             Eb5:4 D5:2 C5 A4:4 F4 | Bb4:8 F4:2 G4 A4 C5",
            "F3:8 D3 | Eb3:8 C3 | F3:8 Bb3 | G3:8 F3 | D3:8 F3 | Eb3:8 G3 | A3:8 Eb3 | D3:8 F3",
            "-:4 D3:2 -:2 -:4 F3:2 -:2 | -:4 C3:2 -:2 -:4 Eb3:2 -:2 | \
             -:4 D3:2 -:2 -:4 F3:2 -:2 | -:4 G3:2 -:2 -:4 A3:2 -:2 | \
             -:4 D3:2 -:2 -:4 F3:2 -:2 | -:4 Eb3:2 -:2 -:4 G3:2 -:2 | \
             -:4 C3:2 -:2 -:4 Eb3:2 -:2 | -:4 D3:2 -:2 -:4 F3:2 -:2",
            "Bb1:4 -:4 F1:4 -:4 | F1:4 -:4 C2:4 -:4 | Bb1:4 -:4 F1:4 -:4 | \
             Eb2:4 -:4 F1:4 -:4 | Bb1:4 -:4 F1:4 -:4 | Eb2:4 -:4 Bb1:4 -:4 | \
             F1:4 -:4 C2:4 -:4 | Bb1:4 -:4 C2:4 D2:4",
            "Bb4:4 F4:2 Bb4 D5:4 Bb4 | C5:4 A4:2 C5 F4:4 A4 | Bb4:2 C5 D5:4 Eb5 D5 | \
             Bb4:4 Eb5 C5 F4 | F4:4 Bb4:2 D5 F5:4 D5 | Eb5:6 D5:2 Bb4:4 G4 | \
             C5:4 Bb4:2 A4 F4:4 Eb4 | F4:8 D4:2 Eb4 F4 A4",
            "A:2 g S g A S S g | A:2 g S g A S S g | A:2 g S g A S S g | \
             A:2 g S S z:4 A:4 | A:2 g S g A S S g | A:2 g S g A S S g | \
             A:2 g S g A S S g | A:2 g S S z:4 A:4",
            "X:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | B:4 -:4 B:4 B:4 | \
             B:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | B:4 -:4 B:2 B B:4",
        ],
    },
    Tune {
        // "When the Saints Go Marching In", traditional.
        name: "Les Saints",
        ticks_per_step: 3,
        bar: 16,
        bars: 16,
        looping: true,
        parts: [
            "-:4 Bb4 D5 Eb5 | F5:16 | -:4 Bb4 D5 Eb5 | F5:16 | -:4 Bb4 D5 Eb5 | F5:8 D5 | \
             Bb4:8 D5 | C5:16 | -:4 D5 D5 C5 | Bb4:12 Bb4:4 | D5:8 F5 | F5:4 Eb5:12 | \
             -:8 D5:4 Eb5 | F5:8 D5 | Bb4:8 C5 | Bb4:16",
            "-:16 | D3:8 F3 | D3:8 F3 | D3:8 F3 | D3:8 F3 | D3:8 F3 | D3:8 F3 | C3:8 A2 | \
             C3:8 A2 | D3:8 F3 | D3:8 F3 | Eb3:8 G3 | Eb3:8 G3 | D3:8 F3 | C3:8 Eb3 | D3:16",
            "-:16 | -:4 F3:2 -:2 -:4 Bb3:2 -:2 | -:4 F3:2 -:2 -:4 Bb3:2 -:2 | \
             -:4 F3:2 -:2 -:4 Bb3:2 -:2 | -:4 F3:2 -:2 -:4 Bb3:2 -:2 | \
             -:4 F3:2 -:2 -:4 Bb3:2 -:2 | -:4 F3:2 -:2 -:4 Bb3:2 -:2 | \
             -:4 A3:2 -:2 -:4 C4:2 -:2 | -:4 A3:2 -:2 -:4 C4:2 -:2 | \
             -:4 F3:2 -:2 -:4 Bb3:2 -:2 | -:4 F3:2 -:2 -:4 Bb3:2 -:2 | \
             -:4 G3:2 -:2 -:4 Bb3:2 -:2 | -:4 G3:2 -:2 -:4 Bb3:2 -:2 | \
             -:4 F3:2 -:2 -:4 Bb3:2 -:2 | -:4 A3:2 -:2 -:4 C4:2 -:2 | -:4 F3:2 -:2 Bb2:8",
            "Bb1:4 -:4 F1:4 -:4 | Bb1:4 -:4 F2:4 -:4 | Bb1:4 -:4 F2:4 -:4 | Bb1:4 -:4 F2:4 -:4 | \
             Bb1:4 -:4 F2:4 -:4 | Bb1:4 -:4 F2:4 -:4 | Bb1:4 -:4 F2:4 -:4 | F1:4 -:4 C2:4 -:4 | \
             F1:4 -:4 C2:4 -:4 | Bb1:4 -:4 F2:4 -:4 | Bb1:4 -:4 F2:4 -:4 | Eb2:4 -:4 Bb1:4 -:4 | \
             Eb2:4 -:4 Bb1:4 -:4 | Bb1:4 -:4 F2:4 -:4 | F1:4 -:4 C2:4 -:4 | Bb1:4 -:4 F1:4 -:4",
            "-:4 F4 Bb4 C5 | D5:16 | -:4 F4 Bb4 C5 | D5:16 | -:4 F4 Bb4 C5 | D5:8 Bb4 | \
             F4:8 Bb4 | A4:16 | -:4 A4 A4 A4 | F4:12 F4:4 | Bb4:8 D5 | Bb4:4 G4:12 | \
             -:8 Bb4:4 Bb4 | D5:8 Bb4 | F4:8 A4 | F4:16",
            "-:12 z:4 | g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 g S g | \
             g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 g S g | \
             g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 g S g | \
             g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 g S g | \
             g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 g S g | z:12 A:4",
            "-:16 | X:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | \
             B:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | \
             X:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | \
             B:4 -:4 b:4 -:4 | B:4 -:4 b:4 -:4 | B:4 -:4 B:4 B:4",
        ],
    },
    Tune {
        // An original second-line riff, in B flat.
        name: "Le Riff",
        ticks_per_step: 3,
        bar: 16,
        bars: 4,
        looping: true,
        parts: [
            "Bb4:2 -:2 Bb4 Db5 D5:4 F5:2 -:2 | -:4 Ab4:2 Bb4 -:2 F4 Bb4:4 | \
             Bb4:2 -:2 Bb4 Db5 Eb5:4 G5:2 -:2 | A4:2 C5 Eb5 F5:6 -:4",
            "Bb2:6 -:2 Ab2:4 -:4 | -:8 F3:2 G3 Ab3:4 | G3:6 -:2 Db3:4 -:4 | A3:4 -:4 Eb3:4 -:4",
            "-:4 D3:2 -:2 -:4 Ab3:2 -:2 | -:4 D3:2 -:2 -:4 Ab3:2 -:2 | \
             -:4 G3:2 -:2 -:4 Db4:2 -:2 | -:4 A3:2 -:2 -:4 Eb4:2 -:2",
            "Bb1:3 -:1 Bb1:2 D2 F2:4 Ab2:2 -:2 | Bb1:3 -:1 Bb1:2 Ab1 F1:4 Ab1:2 A1 | \
             Eb2:3 -:1 Eb2:2 G2 Bb2:4 Db2:2 E2 | F1:3 -:1 F1:2 A1 C2:4 Eb2:2 A1",
            "G4:2 -:2 G4 Bb4 Bb4:4 D5:2 -:2 | -:4 F4:2 G4 -:2 D4 F4:4 | \
             G4:2 -:2 G4 Bb4 Bb4:4 Db5:2 -:2 | F4:2 A4 C5 Eb5:6 -:4",
            "g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 g S g | g:2 g S:4 g:2 S A A",
            "B:3 -:1 B:2 -:2 b:4 B:2 -:2 | B:3 -:1 B:2 -:2 b:4 B:2 -:2 | \
             B:3 -:1 B:2 -:2 b:4 B:2 -:2 | B:4 B B X",
        ],
    },
];

/// Every tune's parts, read once.
static SCORES: LazyLock<Vec<Vec<Vec<Note>>>> = LazyLock::new(|| {
    TUNES
        .iter()
        .map(|tune| {
            Instrument::ALL
                .iter()
                .map(|instrument| {
                    parse(tune.source(*instrument), *instrument, tune.bar).unwrap_or_else(|e| {
                        log::error!("instruments: {} ({instrument:?}): {e}", tune.name);
                        Vec::new()
                    })
                })
                .collect()
        })
        .collect()
});

/// The notes `instrument` plays in tune number `tune`, in order.
pub fn part(tune: usize, instrument: Instrument) -> &'static [Note] {
    SCORES
        .get(tune)
        .and_then(|parts| parts.get(usize::from(instrument.index())))
        .map_or(&[], Vec::as_slice)
}

/// Reads a part; Err names the first thing wrong with it, a bar of the
/// wrong length included.
pub fn parse(source: &str, instrument: Instrument, bar: u32) -> Result<Vec<Note>, String> {
    let mut notes: Vec<Note> = Vec::new();
    let mut at = 0;
    let mut bar_start = 0;
    let mut length = 4;
    let mut tied = false;
    for token in source.split_whitespace() {
        if token == "|" {
            if at - bar_start != bar {
                return Err(format!(
                    "bar ending at step {at} has {} steps",
                    at - bar_start
                ));
            }
            bar_start = at;
            continue;
        }
        let (what, given) = match token.split_once(':') {
            Some((what, n)) => (what, Some(n)),
            None => (token, None),
        };
        if let Some(n) = given {
            let n = n.trim_end_matches('~');
            length = n.parse().map_err(|_| format!("bad length in {token}"))?;
            if length == 0 {
                return Err(format!("empty note {token}"));
            }
        }
        let ties = token.ends_with('~');
        let what = what.trim_end_matches('~');
        if what != "-" {
            let sound = read_sound(what, instrument).ok_or_else(|| format!("bad note {token}"))?;
            if !instrument.plays(sound) {
                return Err(format!("{token}: not in the {instrument:?}'s range"));
            }
            match notes.last_mut() {
                Some(last) if tied => {
                    if last.sound != sound {
                        return Err(format!("{token}: tied to another note"));
                    }
                    last.length += length;
                }
                _ => notes.push(Note { at, length, sound }),
            }
        } else if tied {
            return Err(format!("{token}: a rest after a tie"));
        }
        tied = ties;
        at += length;
    }
    if at - bar_start != bar {
        return Err(format!("last bar has {} steps", at - bar_start));
    }
    Ok(notes)
}

fn read_sound(what: &str, instrument: Instrument) -> Option<Sound> {
    if instrument.is_drum() {
        let hit = match (instrument, what) {
            (Instrument::BassDrum, "B") => Hit::Forte,
            (Instrument::BassDrum, "b") => Hit::Piano,
            (Instrument::BassDrum, "m") => Hit::Muted,
            (Instrument::BassDrum, "c") => Hit::Cymbal,
            (Instrument::BassDrum, "X") => Hit::Crash,
            (Instrument::SnareDrum, "S") => Hit::Stroke,
            (Instrument::SnareDrum, "A") => Hit::Accent,
            (Instrument::SnareDrum, "g") => Hit::Ghost,
            (Instrument::SnareDrum, "R") => Hit::Rimshot,
            (Instrument::SnareDrum, "k") => Hit::Click,
            (Instrument::SnareDrum, "f") => Hit::Flam,
            (Instrument::SnareDrum, "z") => Hit::Roll,
            _ => return None,
        };
        return Some(Sound::Hit(hit));
    }
    let mut chars = what.chars();
    let class = match chars.next()? {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (shift, octave) = if let Some(o) = rest.strip_prefix('b') {
        (-1, o)
    } else if let Some(o) = rest.strip_prefix('#') {
        (1, o)
    } else {
        (0, rest)
    };
    let octave: i32 = octave.parse().ok()?;
    let key = 12 * (octave + 1) + class + shift;
    u8::try_from(key).ok().filter(|k| *k < 128).map(Sound::Note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_reads_and_fills_its_tune() {
        for tune in &TUNES {
            assert_eq!(60 % tune.ticks_per_step, 0, "{}", tune.name);
            for instrument in Instrument::ALL {
                let notes = parse(tune.source(instrument), instrument, tune.bar)
                    .unwrap_or_else(|e| panic!("{} ({instrument:?}): {e}", tune.name));
                assert!(!notes.is_empty(), "{} {instrument:?}", tune.name);
                assert!(notes.windows(2).all(|w| w[0].at + w[0].length <= w[1].at));
                let last = notes.last().unwrap();
                assert!(last.at + last.length <= tune.steps(), "{}", tune.name);
                assert_eq!(
                    part(
                        TUNES.iter().position(|t| t.name == tune.name).unwrap(),
                        instrument
                    ),
                    notes
                );
            }
        }
    }

    #[test]
    fn the_notation_reads_notes_hits_ties_and_bars() {
        let high = parse("C4:4 Bb3 F#5:8 | -:2 E2~ E2:12", Instrument::Trombone, 16);
        assert!(high.unwrap_err().contains("range"));
        let notes = parse("C4:4 Bb3 A3:8 | -:2 E2:2~ E2:12", Instrument::Trombone, 16).unwrap();
        let keys: Vec<_> = notes.iter().map(|n| (n.at, n.length, n.sound)).collect();
        assert_eq!(
            keys,
            [
                (0, 4, Sound::Note(60)),
                (4, 4, Sound::Note(58)),
                (8, 8, Sound::Note(57)),
                (18, 14, Sound::Note(40)),
            ]
        );
        assert!(parse("C4:4 C4 C4 | C4:4", Instrument::Trumpet, 16).is_err());
        assert!(parse("C9:16", Instrument::Trumpet, 16).is_err());
        assert!(parse("S:8 z:8", Instrument::BassDrum, 16).is_err());
        let snare = parse("S:8 z:8", Instrument::SnareDrum, 16).unwrap();
        assert_eq!(snare[1].sound, Sound::Hit(Hit::Roll));
    }
}
