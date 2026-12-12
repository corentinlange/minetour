//! What the brass band plays: "When the Saints Go Marching In" (traditional,
//! public domain), in C, for note block sounds. Time is counted in eighth
//! notes, from the start of the tune; it loops.

/// Server ticks per eighth note: 120 beats a minute.
pub const TICKS_PER_EIGHTH: u64 = 5;
/// The tune's length, in eighth notes: sixteen bars of four beats.
pub const LENGTH: u32 = 128;

/// One part of the band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    /// The tune, on trumpets.
    Melody,
    /// The tune an octave up, on the flute.
    High,
    /// The chords on the off beats.
    Pah,
    /// Root and fifth on the beats.
    Bass,
    /// The root, low, once a bar.
    Low,
    /// Snare on beats two and four, the hi-hat between.
    Snare,
    /// Bass drum on beats one and three.
    Drum,
}

/// Who plays what, by place in the band (the first row, then the second).
pub const BAND: [Voice; 8] = [
    Voice::Melody,
    Voice::Melody,
    Voice::High,
    Voice::Snare,
    Voice::Pah,
    Voice::Bass,
    Voice::Low,
    Voice::Drum,
];

/// One sound to play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// When, in eighth notes from the start.
    pub at: u32,
    pub sound: &'static str,
    pub pitch: f32,
    /// The player moves their arm with it.
    pub swing: bool,
}

const C: i32 = 60;
const D: i32 = 62;
const E: i32 = 64;
const F: i32 = 65;
const G: i32 = 67;

/// The tune: (eighth note, MIDI key). Bar 0 is the pick-up "Oh when the".
const MELODY: [(u32, i32); 36] = [
    (2, C),
    (4, E),
    (6, F),
    (8, G),
    (18, C),
    (20, E),
    (22, F),
    (24, G),
    (34, C),
    (36, E),
    (38, F),
    (40, G),
    (44, E),
    (48, C),
    (52, E),
    (56, D),
    (66, E),
    (68, E),
    (70, D),
    (72, C),
    (78, C),
    (80, E),
    (84, G),
    (88, G),
    (90, F),
    (100, E),
    (102, F),
    (104, G),
    (108, E),
    (112, C),
    (116, D),
    (120, C),
    // Held notes ring again on their third beat.
    (12, G),
    (28, G),
    (60, D),
    (124, C),
];

/// Each bar's chord, by the semitones of its root above C.
const CHORDS: [i32; 16] = [0, 0, 0, 0, 0, 0, 0, 7, 7, 0, 0, 5, 5, 0, 7, 0];

const TRUMPET: &str = "minecraft:block.note_block.trumpet";
const FLUTE: &str = "minecraft:block.note_block.flute";
const GUITAR: &str = "minecraft:block.note_block.guitar";
const BASS: &str = "minecraft:block.note_block.bass";
const DIDGERIDOO: &str = "minecraft:block.note_block.didgeridoo";
const SNARE: &str = "minecraft:block.note_block.snare";
const HAT: &str = "minecraft:block.note_block.hat";
const BASEDRUM: &str = "minecraft:block.note_block.basedrum";

/// The pitch at which a note block sound whose lowest note is MIDI `low`
/// plays MIDI `key`: a note block's `2^((note - 12) / 12)`, note 0 to 24.
fn pitch(key: i32, low: i32) -> f32 {
    // In f64: the server build links against an older C library.
    2f64.powf(f64::from(key - low - 12) / 12.0) as f32
}

/// The notes of `voice`, in order.
pub fn score(voice: Voice) -> Vec<Hit> {
    let note = |at, instrument: &'static str, key, low, swing| Hit {
        at,
        sound: instrument,
        pitch: pitch(key, low),
        swing,
    };
    // The lowest note of each sound (F#1, F#2, F#3, F#4).
    let (bass, guitar, trumpet, flute) = (30, 42, 54, 66);
    let mut hits = Vec::new();
    match voice {
        Voice::Melody | Voice::High => {
            for &(at, key) in &MELODY {
                hits.push(if voice == Voice::Melody {
                    note(at, TRUMPET, key, trumpet, true)
                } else {
                    note(at, FLUTE, key + 12, flute, true)
                });
            }
        }
        _ => {
            for (bar, &root) in CHORDS.iter().enumerate() {
                let start = bar as u32 * 8;
                match voice {
                    Voice::Pah => {
                        // The (major) chord's third and fifth, below middle C.
                        for beat in [2, 6] {
                            hits.push(note(start + beat, GUITAR, 52 + root, guitar, true));
                            hits.push(note(start + beat, GUITAR, 55 + root, guitar, false));
                        }
                    }
                    Voice::Bass => {
                        hits.push(note(start, BASS, 36 + root, bass, true));
                        hits.push(note(start + 4, BASS, 43 + root, bass, true));
                    }
                    Voice::Low => hits.push(note(start, DIDGERIDOO, 36 + root, bass, true)),
                    Voice::Snare => {
                        for eighth in 0..8 {
                            let roll = bar == 15;
                            if roll || eighth == 2 || eighth == 6 {
                                hits.push(Hit {
                                    at: start + eighth,
                                    sound: SNARE,
                                    pitch: 1.0,
                                    swing: true,
                                });
                            } else if eighth % 2 == 1 {
                                hits.push(Hit {
                                    at: start + eighth,
                                    sound: HAT,
                                    pitch: 1.4,
                                    swing: false,
                                });
                            }
                        }
                    }
                    Voice::Drum => {
                        for beat in [0, 4] {
                            hits.push(Hit {
                                at: start + beat,
                                sound: BASEDRUM,
                                pitch: 0.7,
                                swing: true,
                            });
                        }
                    }
                    Voice::Melody | Voice::High => {}
                }
            }
        }
    }
    hits.sort_by_key(|h| h.at);
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    const VOICES: [Voice; 7] = [
        Voice::Melody,
        Voice::High,
        Voice::Pah,
        Voice::Bass,
        Voice::Low,
        Voice::Snare,
        Voice::Drum,
    ];

    #[test]
    fn every_note_is_in_the_tune_and_in_a_note_blocks_range() {
        for voice in VOICES {
            let hits = score(voice);
            assert!(!hits.is_empty(), "{voice:?}");
            assert!(hits.windows(2).all(|w| w[0].at <= w[1].at));
            for hit in &hits {
                assert!(hit.at < LENGTH, "{voice:?} {hit:?}");
                assert!((0.5..=2.0).contains(&hit.pitch), "{voice:?} {hit:?}");
                assert!(hit.sound.starts_with("minecraft:block.note_block."));
            }
        }
    }

    #[test]
    fn the_tune_opens_as_the_saints_do() {
        let melody = score(Voice::Melody);
        // C E F G: up four, then one, then two semitones.
        let steps: Vec<f32> = melody[..4].iter().map(|h| h.pitch).collect();
        let semitones = |a: f32, b: f32| (12.0 * f64::from(b / a).log2()).round() as i32;
        assert_eq!(semitones(steps[0], steps[1]), 4);
        assert_eq!(semitones(steps[1], steps[2]), 1);
        assert_eq!(semitones(steps[2], steps[3]), 2);
        // Middle C on a trumpet note block: note 6.
        assert!((melody[0].pitch - 2f32.powf(-0.5)).abs() < 1e-6);
        // The flute plays the same tune an octave up, on its own range.
        assert_eq!(score(Voice::High).len(), melody.len());
    }

    #[test]
    fn the_drums_keep_time_and_every_place_has_a_part() {
        let drum = score(Voice::Drum);
        assert_eq!(drum.len(), 32);
        assert!(drum.iter().all(|h| h.at % 4 == 0));
        let snare = score(Voice::Snare);
        assert!(snare.iter().filter(|h| h.swing).count() > 30);
        assert_eq!(BAND.len(), 8);
        assert!(BAND.contains(&Voice::Melody) && BAND.contains(&Voice::Drum));
    }
}
