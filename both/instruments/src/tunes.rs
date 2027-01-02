//! The band's tunes: a part for each instrument, written in a little
//! notation, compiled into notes on game ticks.
//!
//! A part is a list of `what:length` separated by spaces or new lines, each
//! bar between `|`. Lengths are in steps (sixteenth notes, or the tune's
//! `grid`: steps a quarter note); a missing length repeats the last one. `what` is a note (`Bb4`, `F#3`, `C5`;
//! middle C is `C4`), `-` for a rest, or a drum hit: on the bass drum `B`
//! (forte), `b` (piano), `m` (muted), `c` (cymbal), `X` (forte and cymbal);
//! on the snare drum `S` (stroke), `A` (accent), `g` (ghost), `R` (rimshot),
//! `k` (rim click), `f` (flam), `z` (roll); the hand percussions' letters
//! are `percussion::HAND_TOKENS`. A note ending in `~` is tied to the next
//! one, of the same pitch: it carries on without being played again. On
//! the snare and the bass drum, `+cloche` and the other `ACCESSORY_HITS`
//! are hits on an accessory, played by the drums that have it. `@pp`, `@p`,
//! `@mp`, `@mf`, `@f` and `@ff` set how loud the notes after them are
//! written (`@mf` until one says otherwise). On the marimba, `[F4 A4 C5]:4`
//! is a chord: up to `MAX_CHORD` notes struck together, compiled into notes
//! on the same tick, the highest first; a tie carries on the same chord.
//!
//! An instrument may have several parts (`trumpet`, `trumpet_2`…): players
//! of the same instrument take them in turn (`session`).
//!
//! The tunes built in are below; a server adds its own (`tunefile`). Only
//! the server compiles: the clients get the notes on their ticks, so that
//! every one of them plays the same thing.
use crate::instrument::{ACCESSORY_HITS, Hit, Instrument, Sound};
use std::sync::{Arc, LazyLock};

/// The most notes in one part, each of a chord's counted.
pub const MAX_NOTES: usize = 20_000;
/// The most notes in a chord (the marimba's four mallets).
pub const MAX_CHORD: usize = 4;
/// The most bars in a tune.
pub const MAX_BARS: u32 = 2_000;
/// Tempos, in quarter notes a minute.
pub const TEMPOS: std::ops::RangeInclusive<u32> = 40..=300;
/// Steps a quarter note may be cut into (`grid`); 4 (sixteenths) unless said.
pub const GRIDS: [u32; 6] = [4, 6, 8, 12, 16, 24];
/// Quarter notes a bar at most: its steps are 1 to this many times the grid.
pub const BAR_QUARTERS: u32 = 16;
/// The most parts one instrument has (`trumpet` to `trumpet_8`).
pub const MAX_VOICES: usize = 8;
/// The longest name shown to the players.
pub const MAX_NAME: usize = 40;

/// How loud a note is written. The sound doesn't use it yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dynamic {
    Pp,
    P,
    Mp,
    #[default]
    Mf,
    F,
    Ff,
}

impl Dynamic {
    const ALL: [Dynamic; 6] = [
        Dynamic::Pp,
        Dynamic::P,
        Dynamic::Mp,
        Dynamic::Mf,
        Dynamic::F,
        Dynamic::Ff,
    ];
    const NAMES: [&str; 6] = ["pp", "p", "mp", "mf", "f", "ff"];

    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn from_index(n: u8) -> Option<Dynamic> {
        Self::ALL.get(usize::from(n)).copied()
    }

    fn read(name: &str) -> Option<Dynamic> {
        Self::NAMES
            .iter()
            .position(|n| *n == name)
            .map(|i| Self::ALL[i])
    }
}

/// One note of a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    /// When, in ticks from the start of the tune.
    pub at: u32,
    /// How long, in ticks: at least one.
    pub length: u32,
    pub sound: Sound,
    pub dynamic: Dynamic,
}

/// A tune for the whole band, compiled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tune {
    /// `[a-z0-9_]`, unique: what the players' knowledge and the scores keep.
    pub id: String,
    /// Shown to the players.
    pub name: String,
    /// It starts over at the end, until the players stop.
    pub looping: bool,
    /// The tick each bar starts on, from the tune's start, and its end last.
    pub bars: Vec<u32>,
    /// The first beat's length in ticks, for the dancers.
    pub beat: u32,
    /// Each instrument's parts, in `Instrument::ALL`'s order: its part 1,
    /// 2…, none for one that rests (a part that rests in between is empty).
    pub parts: [Vec<Vec<Note>>; Instrument::COUNT],
}

impl Tune {
    /// Its length in ticks, one time through.
    pub fn ticks(&self) -> u32 {
        self.bars.last().copied().unwrap_or(0)
    }

    pub fn bar_count(&self) -> u32 {
        self.bars.len().saturating_sub(1) as u32
    }

    /// The notes of `instrument`'s part `voice` (0 for its first), in
    /// order; empty when it rests.
    pub fn part(&self, instrument: Instrument, voice: u8) -> &[Note] {
        self.parts[usize::from(instrument.index())]
            .get(usize::from(voice))
            .map_or(&[], |p| p.as_slice())
    }

    /// How many parts `instrument` has: 0 when it rests.
    pub fn voices(&self, instrument: Instrument) -> u8 {
        self.parts[usize::from(instrument.index())].len() as u8
    }

    /// Whether `instrument` has anything to play.
    pub fn has_part(&self, instrument: Instrument) -> bool {
        self.parts[usize::from(instrument.index())]
            .iter()
            .any(|p| !p.is_empty())
    }

    /// The parts that play, as a tune file names them: `trumpet`,
    /// `trumpet_2`…
    pub fn part_names(&self) -> Vec<String> {
        Instrument::ALL
            .into_iter()
            .flat_map(|i| {
                (0..self.voices(i))
                    .filter(move |v| !self.part(i, *v).is_empty())
                    .map(move |v| part_name(i, v))
            })
            .collect()
    }
}

/// A part's name in a tune file: `trumpet` for the first, `trumpet_2`…
pub fn part_name(instrument: Instrument, voice: u8) -> String {
    match voice {
        0 => instrument.id().to_owned(),
        v => format!("{}_{}", instrument.id(), v + 1),
    }
}

/// The instrument and the part a name says: `trumpet` (no number: the first,
/// or any), `trumpet_1` to `trumpet_8` (0 to 7).
pub fn read_part_name(name: &str) -> Option<(Instrument, Option<u8>)> {
    if let Some(instrument) = Instrument::from_id(name) {
        return Some((instrument, None));
    }
    let (id, n) = name.rsplit_once('_')?;
    let n: usize = n.parse().ok().filter(|n| (1..=MAX_VOICES).contains(n))?;
    Some((Instrument::from_id(id)?, Some(n as u8 - 1)))
}

/// A part for the players, in French: "Trompette", or "Trompette 2" when
/// the tune has several.
pub fn part_label(instrument: Instrument, voice: u8, voices: u8) -> String {
    if voices > 1 {
        format!("{} {}", instrument.name(), voice + 1)
    } else {
        instrument.name().to_owned()
    }
}

/// A tune as written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub looping: bool,
    /// From which bar (the first is 1), how many quarter notes a minute.
    pub tempo: Vec<(u32, u32)>,
    /// From which bar, how many steps in a bar.
    pub meter: Vec<(u32, u32)>,
    /// Steps in a quarter note, one of `GRIDS`: 4 makes them sixteenths.
    pub grid: u32,
    /// Each instrument's parts, in `Instrument::ALL`'s order: its part 1,
    /// 2…; none or empty for one that rests, as the hand percussions do in
    /// the tunes built in.
    pub parts: [Vec<String>; Instrument::COUNT],
}

/// A tune built in, in the older way: one tempo, one meter, and the bars
/// only between the bars.
struct BuiltIn {
    id: &'static str,
    name: &'static str,
    tempo: u32,
    bar: u32,
    looping: bool,
    /// The band's seven parts; the hand percussions rest.
    parts: [&'static str; 7],
}

const BUILT_IN: [BuiltIn; 5] = [
    BuiltIn {
        id: "appel",
        name: "Appel",
        tempo: 150,
        bar: 16,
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
    BuiltIn {
        // The cavalry's "Charge", a traditional bugle call.
        id: "charge",
        name: "Charge",
        tempo: 150,
        bar: 16,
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
    BuiltIn {
        // An original march, in B flat.
        id: "marche",
        name: "La Marche",
        tempo: 150,
        bar: 16,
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
    BuiltIn {
        // "When the Saints Go Marching In", traditional.
        id: "saints",
        name: "Les Saints",
        tempo: 100,
        bar: 16,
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
    BuiltIn {
        // An original second-line riff, in B flat.
        id: "riff",
        name: "Le Riff",
        tempo: 100,
        bar: 16,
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

/// The tunes built in, compiled once.
static BUILT: LazyLock<Vec<Arc<Tune>>> = LazyLock::new(|| {
    BUILT_IN
        .iter()
        .filter_map(|b| {
            let source = Source {
                id: b.id.to_owned(),
                name: b.name.to_owned(),
                looping: b.looping,
                tempo: vec![(1, b.tempo)],
                meter: vec![(1, b.bar)],
                grid: 4,
                parts: std::array::from_fn(|n| {
                    b.parts
                        .get(n)
                        .map(|p| format!("| {p} |"))
                        .into_iter()
                        .collect()
                }),
            };
            compile(&source)
                .map_err(|e| log::error!("instruments: {}: {e}", b.name))
                .ok()
                .map(Arc::new)
        })
        .collect()
});

/// The ids of the tunes built in.
pub fn built_in_ids() -> Vec<&'static str> {
    BUILT_IN.iter().map(|b| b.id).collect()
}

/// The tunes a side knows of: the built-in ones, then the server's own,
/// numbered in that order on both sides.
#[derive(Clone, Debug)]
pub struct Tunes {
    list: Vec<Arc<Tune>>,
}

impl Default for Tunes {
    fn default() -> Self {
        Tunes {
            list: BUILT.clone(),
        }
    }
}

impl Tunes {
    pub fn get(&self, n: usize) -> Option<&Arc<Tune>> {
        self.list.get(n)
    }

    /// The tune `id` and its number.
    pub fn find(&self, id: &str) -> Option<(usize, &Arc<Tune>)> {
        self.list.iter().enumerate().find(|(_, t)| t.id == id)
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<Tune>> {
        self.list.iter()
    }

    /// The server's own tunes, after the built-in ones.
    pub fn extra(&self) -> &[Arc<Tune>] {
        &self.list[BUILT.len().min(self.list.len())..]
    }

    /// All of them, in their order.
    pub fn all(&self) -> &[Arc<Tune>] {
        &self.list
    }

    /// Takes the server's own tunes from `fresh`, read again: each keeps its
    /// number, the new ones come at the end.
    pub fn update(&mut self, fresh: &Tunes) -> Update {
        let mut update = Update::default();
        for tune in fresh.extra() {
            match self.find(&tune.id).map(|(n, old)| (n, old == tune)) {
                Some((_, true)) => {}
                Some((n, false)) => {
                    self.list[n] = tune.clone();
                    update.changed.push(n);
                }
                None => {
                    self.list.push(tune.clone());
                    update.added.push(self.list.len() - 1);
                }
            }
        }
        update.gone = self
            .extra()
            .iter()
            .filter(|t| fresh.find(&t.id).is_none())
            .map(|t| t.id.clone())
            .collect();
        update
    }

    /// Adds a tune at the end; a second one of the same id is refused.
    pub fn add(&mut self, tune: Tune) -> Result<usize, String> {
        if self.find(&tune.id).is_some() {
            return Err(format!("a tune \"{}\" is already there", tune.id));
        }
        self.list.push(Arc::new(tune));
        Ok(self.list.len() - 1)
    }

    /// Puts the server's tune number `n` in its place (on a client).
    pub fn set(&mut self, n: usize, tune: Tune) {
        if n < BUILT.len() || n > self.list.len() {
            return;
        }
        if n == self.list.len() {
            self.list.push(Arc::new(tune));
        } else {
            self.list[n] = Arc::new(tune);
        }
    }
}

/// What reading the tunes again changed: their numbers, and the ids of
/// those whose file is gone.
#[derive(Debug, Default, PartialEq)]
pub struct Update {
    pub changed: Vec<usize>,
    pub added: Vec<usize>,
    pub gone: Vec<String>,
}

/// A note as written: in steps from the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Written {
    at: u64,
    length: u64,
    sound: Sound,
    dynamic: Dynamic,
}

/// Compiles a tune: its notes on ticks, rounded to the nearest tick from
/// exact times, so that they never drift. Err says what is wrong, with the
/// part and the bar.
pub fn compile(source: &Source) -> Result<Tune, String> {
    let id_ok = (1..=32).contains(&source.id.len())
        && source
            .id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
    if !id_ok {
        return Err(format!("id \"{}\": 1 to 32 of a-z, 0-9 and _", source.id));
    }
    let name_length = source.name.chars().count();
    if name_length == 0 || name_length > MAX_NAME || source.name.chars().any(char::is_control) {
        return Err(format!("name: 1 to {MAX_NAME} characters"));
    }
    let grid = source.grid;
    if !GRIDS.contains(&grid) {
        return Err(format!("grid {grid}: one of {GRIDS:?}"));
    }
    check_map("tempo", &source.tempo, TEMPOS)?;
    check_map("meter", &source.meter, 1..=BAR_QUARTERS * grid)?;
    let meter = |bar: u32| at_bar(&source.meter, bar);
    let mut parts: [Vec<Vec<Written>>; Instrument::COUNT] = Default::default();
    let mut bars: Option<(u32, String)> = None;
    for (n, instrument) in Instrument::ALL.into_iter().enumerate() {
        if source.parts[n].len() > MAX_VOICES {
            return Err(format!("{}: at most {MAX_VOICES} parts", instrument.id()));
        }
        for (voice, text) in source.parts[n].iter().enumerate() {
            if text.trim().is_empty() {
                parts[n].push(Vec::new());
                continue;
            }
            let name = part_name(instrument, voice as u8);
            let (notes, count) =
                read_part(text, instrument, &meter).map_err(|e| format!("{name}, {e}"))?;
            match &bars {
                Some((other, by)) if *other != count => {
                    return Err(format!("{name} has {count} bars, {by} {other}"));
                }
                _ => bars = Some((count, name)),
            }
            parts[n].push(notes);
        }
        // Parts that rest at the end are none.
        while parts[n].last().is_some_and(Vec::is_empty) {
            parts[n].pop();
        }
    }
    let Some((count, _)) = bars else {
        return Err("no part".to_owned());
    };
    for (what, map) in [("tempo", &source.tempo), ("meter", &source.meter)] {
        if let Some((bar, _)) = map.iter().find(|(bar, _)| *bar > count) {
            return Err(format!(
                "{what} changes at bar {bar}, past the last one ({count})"
            ));
        }
    }
    // A step lasts 1200 / (tempo × grid) ticks: a quarter note 1200 / tempo.
    let step_ticks = |steps: u64, bar: u32| {
        Ratio::new(
            i128::from(steps) * 1200,
            i128::from(at_bar(&source.tempo, bar)) * i128::from(grid),
        )
    };
    // Each bar's first step and the exact time it starts on, in ticks.
    let mut starts = Vec::with_capacity(count as usize + 1);
    let mut step = 0u64;
    let mut time = Ratio::ZERO;
    for bar in 1..=count {
        starts.push((step, time));
        let length = u64::from(meter(bar));
        time = time
            .add(step_ticks(length, bar))
            .ok_or("too many tempo changes")?;
        step += length;
    }
    starts.push((step, time));
    let tick_of = |step: u64| -> u32 {
        let bar = starts.partition_point(|(s, _)| *s <= step).max(1) - 1;
        let (first, at) = starts[bar];
        let since = step_ticks(step - first, (bar as u32 + 1).min(count));
        at.add(since).map_or(u32::MAX, Ratio::round)
    };
    let compiled = parts.map(|voices| {
        voices
            .iter()
            .map(|part| {
                part.iter()
                    .map(|w| {
                        let at = tick_of(w.at);
                        Note {
                            at,
                            length: tick_of(w.at + w.length).saturating_sub(at).max(1),
                            sound: w.sound,
                            dynamic: w.dynamic,
                        }
                    })
                    .collect()
            })
            .collect()
    });
    let bars: Vec<u32> = starts.iter().map(|(_, t)| t.round()).collect();
    if bars.last().is_some_and(|end| *end > 20 * 3600) {
        return Err("longer than an hour".to_owned());
    }
    Ok(Tune {
        id: source.id.clone(),
        name: source.name.clone(),
        looping: source.looping,
        bars,
        beat: Ratio::new(1200, i128::from(at_bar(&source.tempo, 1)))
            .round()
            .max(1),
        parts: compiled,
    })
}

/// A tempo or meter map: from bar 1, bars going up, values in `range`.
fn check_map(
    what: &str,
    map: &[(u32, u32)],
    range: std::ops::RangeInclusive<u32>,
) -> Result<(), String> {
    if map.first().map(|(bar, _)| *bar) != Some(1) {
        return Err(format!("{what}: the first one is for bar 1"));
    }
    if map.windows(2).any(|w| w[1].0 <= w[0].0) {
        return Err(format!("{what}: the bars must go up"));
    }
    if map.len() > 256 {
        return Err(format!("{what}: at most 256 changes"));
    }
    if let Some((bar, value)) = map.iter().find(|(_, v)| !range.contains(v)) {
        return Err(format!(
            "{what} {value} at bar {bar}: {} to {}",
            range.start(),
            range.end()
        ));
    }
    Ok(())
}

/// The value of a tempo or meter map at `bar` (from 1).
fn at_bar(map: &[(u32, u32)], bar: u32) -> u32 {
    map.iter()
        .take_while(|(from, _)| *from <= bar)
        .last()
        .map_or(1, |(_, v)| *v)
}

/// An exact time, `n / d` ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ratio {
    n: i128,
    d: i128,
}

impl Ratio {
    const ZERO: Ratio = Ratio { n: 0, d: 1 };

    fn new(n: i128, d: i128) -> Ratio {
        let g = gcd(n, d).max(1);
        Ratio { n: n / g, d: d / g }
    }

    fn add(self, other: Ratio) -> Option<Ratio> {
        let g = gcd(self.d, other.d).max(1);
        let d = (self.d / g).checked_mul(other.d)?;
        let n = self
            .n
            .checked_mul(other.d / g)?
            .checked_add(other.n.checked_mul(self.d / g)?)?;
        // Kept small enough that the next sum can't overflow.
        let r = Ratio::new(n, d);
        (r.d < 1 << 60 && r.n < 1 << 90).then_some(r)
    }

    /// The nearest tick, halves up.
    fn round(self) -> u32 {
        (2 * self.n + self.d)
            .div_euclid(2 * self.d)
            .clamp(0, i128::from(u32::MAX)) as u32
    }
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Reads a part, bars between `|`, each as long as the meter says. Answers
/// its notes in steps and its number of bars; Err names the bar.
fn read_part(
    source: &str,
    instrument: Instrument,
    meter: &dyn Fn(u32) -> u32,
) -> Result<(Vec<Written>, u32), String> {
    let mut notes: Vec<Written> = Vec::new();
    let mut tokens = source.split_whitespace().peekable();
    if tokens.next() != Some("|") {
        return Err("the part starts with |".to_owned());
    }
    let mut bar = 1u32;
    let mut at = 0u64;
    let mut bar_start = 0u64;
    let mut length = 4u64;
    let mut tied = false;
    let mut dynamic = Dynamic::Mf;
    // Nothing since the last bar line: `| |` is one bar line.
    let mut empty = true;
    // How many notes the last note or chord has, for a tie.
    let mut last = 0;
    while let Some(first) = tokens.next() {
        // A chord's notes are between brackets, spaces and all (not a bar
        // line): `[F4 A4]:4`.
        let chord;
        let token = if first.starts_with('[') && !first.contains(']') {
            let mut joined = first.to_owned();
            while let Some(more) = tokens.next_if(|t| *t != "|") {
                joined.push(' ');
                joined.push_str(more);
                if more.contains(']') {
                    break;
                }
            }
            chord = joined;
            chord.as_str()
        } else {
            first
        };
        let here = |what: String| format!("bar {bar}: {what}");
        if token == "|" && empty {
            continue;
        }
        empty = token == "|";
        if token == "|" {
            let wanted = u64::from(meter(bar));
            if at - bar_start != wanted {
                return Err(here(format!(
                    "{} steps, the meter says {wanted}",
                    at - bar_start
                )));
            }
            bar += 1;
            if bar > MAX_BARS + 1 {
                return Err(format!("more than {MAX_BARS} bars"));
            }
            bar_start = at;
            continue;
        }
        if let Some(name) = token.strip_prefix('@') {
            dynamic =
                Dynamic::read(name).ok_or_else(|| here(format!("unknown dynamic {token}")))?;
            continue;
        }
        let (what, given) = match token.split_once(':') {
            Some((what, n)) => (what, Some(n)),
            None => (token, None),
        };
        if let Some(n) = given {
            let n = n.trim_end_matches('~');
            length = n
                .parse()
                .map_err(|_| here(format!("bad length in {token}")))?;
            if length == 0 || length > 1024 {
                return Err(here(format!("{token}: 1 to 1024 steps")));
            }
        }
        let ties = token.ends_with('~');
        let what = what.trim_end_matches('~');
        if what != "-" {
            let sounds = match what.strip_prefix('[') {
                Some(inner) => {
                    read_chord(inner, instrument).map_err(|e| here(format!("{token}: {e}")))?
                }
                None => vec![
                    read_sound(what, instrument)
                        .ok_or_else(|| here(format!("bad note {token}")))?,
                ],
            };
            if !sounds.iter().all(|s| instrument.plays(*s)) {
                return Err(here(format!(
                    "{token} is out of the {}'s range",
                    instrument.id()
                )));
            }
            if tied {
                // The same note or chord carries on.
                let from = notes.len() - last;
                if !notes[from..]
                    .iter()
                    .map(|n| n.sound)
                    .eq(sounds.iter().copied())
                {
                    return Err(here(format!("{token}: tied to another note")));
                }
                for note in &mut notes[from..] {
                    note.length += length;
                }
            } else {
                if notes.len() + sounds.len() > MAX_NOTES {
                    return Err(format!("more than {MAX_NOTES} notes"));
                }
                last = sounds.len();
                for sound in sounds {
                    notes.push(Written {
                        at,
                        length,
                        sound,
                        dynamic,
                    });
                }
            }
        } else if tied {
            return Err(here(format!("{token}: a rest after a tie")));
        } else if ties {
            return Err(here(format!("{token}: a tied rest")));
        }
        tied = ties;
        at += length;
    }
    if !empty {
        return Err(format!("bar {bar}: the part ends with |"));
    }
    if tied {
        return Err(format!("bar {}: a tie at the end", bar - 1));
    }
    Ok((notes, bar - 1))
}

/// A chord's notes, from what is after its `[`: the highest first.
fn read_chord(inner: &str, instrument: Instrument) -> Result<Vec<Sound>, String> {
    if !instrument.takes_chords() {
        return Err("only the marimba plays chords".to_owned());
    }
    let inner = inner.strip_suffix(']').ok_or("a chord ends with ]")?;
    let mut keys = Vec::new();
    for what in inner.split_whitespace() {
        match read_sound(what, instrument) {
            Some(Sound::Note(key)) => keys.push(key),
            _ => return Err(format!("bad note {what}")),
        }
    }
    if keys.is_empty() || keys.len() > MAX_CHORD {
        return Err(format!("1 to {MAX_CHORD} notes in a chord"));
    }
    keys.sort_unstable_by(|a, b| b.cmp(a));
    if keys.windows(2).any(|w| w[0] == w[1]) {
        return Err("a note twice in a chord".to_owned());
    }
    Ok(keys.into_iter().map(Sound::Note).collect())
}

fn read_sound(what: &str, instrument: Instrument) -> Option<Sound> {
    if let Some(id) = what.strip_prefix('+') {
        let n = ACCESSORY_HITS.iter().position(|a| *a == id)?;
        return instrument
            .takes_accessories()
            .then_some(Sound::Extra(n as u8));
    }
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
            _ => crate::percussion::hand_hit(instrument, what)?,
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

    fn source(parts: &[(Instrument, &str)]) -> Source {
        let mut s = Source {
            id: "test".into(),
            name: "Test".into(),
            looping: false,
            tempo: vec![(1, 150)],
            meter: vec![(1, 16)],
            grid: 4,
            parts: Default::default(),
        };
        for (i, p) in parts {
            s.parts[usize::from(i.index())] = vec![(*p).to_owned()];
        }
        s
    }

    #[test]
    fn tunes_read_again_keep_their_numbers() {
        let tune = |id: &str, name: &str| Tune {
            id: id.into(),
            name: name.into(),
            ..(**Tunes::default().get(0).unwrap()).clone()
        };
        let of = |list: Vec<Tune>| {
            let mut tunes = Tunes::default();
            for t in list {
                tunes.add(t).unwrap();
            }
            tunes
        };
        let first = Tunes::default().len();
        let mut tunes = of(vec![tune("b", "B"), tune("c", "C")]);
        // "a" comes first in the folder, "b" is written anew, "c" is gone.
        let update = tunes.update(&of(vec![tune("a", "A"), tune("b", "B2")]));
        assert_eq!(update.changed, [first]);
        assert_eq!(update.added, [first + 2]);
        assert_eq!(update.gone, ["c"]);
        assert_eq!(tunes.find("b").unwrap().1.name, "B2");
        assert_eq!(tunes.find("c").unwrap().0, first + 1);
        assert_eq!(tunes.find("a").unwrap().0, first + 2);
        let same = tunes.clone();
        assert_eq!(tunes.update(&same), Update::default());
    }

    #[test]
    fn the_built_in_tunes_compile_on_their_old_steps() {
        let tunes = Tunes::default();
        assert_eq!(tunes.len(), BUILT_IN.len());
        for (tune, old) in tunes.iter().zip(&BUILT_IN) {
            let step = 300 / old.tempo;
            assert_eq!(300 % old.tempo, 0);
            assert_eq!(tune.beat, 4 * step);
            for (n, start) in tune.bars.iter().enumerate() {
                assert_eq!(*start, n as u32 * old.bar * step, "{}", tune.name);
            }
            for instrument in Instrument::ALL {
                let part = tune.part(instrument, 0);
                if !instrument.starter() {
                    assert!(part.is_empty(), "{} {instrument:?}", tune.name);
                    continue;
                }
                assert!(!part.is_empty(), "{} {instrument:?}", tune.name);
                assert!(part.windows(2).all(|w| w[0].at + w[0].length <= w[1].at));
                assert!(
                    part.iter()
                        .all(|n| n.at % step == 0 && n.length % step == 0)
                );
                let last = part.last().unwrap();
                assert!(last.at + last.length <= tune.ticks());
            }
        }
        // La Marche's trumpet: D5 for a quarter, B flat for an eighth.
        let (_, marche) = tunes.find("marche").unwrap();
        let first = &marche.part(Instrument::Trumpet, 0)[..2];
        assert_eq!(
            (first[0].at, first[0].length, first[0].sound),
            (0, 8, Sound::Note(74))
        );
        assert_eq!((first[1].at, first[1].length), (8, 4));
    }

    #[test]
    fn the_notation_reads_notes_hits_ties_dynamics_and_bars() {
        let trombone = |p: &str| compile(&source(&[(Instrument::Trombone, p)]));
        assert!(trombone("| C4:4 Bb3 C6:8 |").unwrap_err().contains("range"));
        let tune = trombone("| C4:4 @f Bb3 A3:8 | -:2 E2:2~ E2:12 |").unwrap();
        let keys: Vec<_> = tune
            .part(Instrument::Trombone, 0)
            .iter()
            .map(|n| (n.at, n.length, n.sound, n.dynamic))
            .collect();
        assert_eq!(
            keys,
            [
                (0, 8, Sound::Note(60), Dynamic::Mf),
                (8, 8, Sound::Note(58), Dynamic::F),
                (16, 16, Sound::Note(57), Dynamic::F),
                (36, 28, Sound::Note(40), Dynamic::F),
            ]
        );
        assert_eq!(tune.bars, [0, 32, 64]);
        let bar_two = trombone("| C4:4 C4 C4 C4 | C4:4 |").unwrap_err();
        assert!(bar_two.contains("trombone, bar 2: 4 steps"), "{bar_two}");
        assert!(trombone("C4:16 |").is_err());
        assert!(trombone("| C4:16").is_err());
        assert!(trombone("| C4:8~ D4:8 |").is_err());
        assert!(trombone("| C4:8 C4:8~ |").is_err());
        assert!(trombone("| C4:8 -:4~ C4:4 |").is_err());
        assert!(trombone("| @fff C4:16 |").is_err());
        // Bar lines one after the other are one.
        let lines = trombone("| C4:16 |\n| C4:16 | |").unwrap();
        assert_eq!(lines.bar_count(), 2);
        let snare = compile(&source(&[(Instrument::SnareDrum, "| S:8 z:8 |")])).unwrap();
        assert_eq!(
            snare.part(Instrument::SnareDrum, 0)[1].sound,
            Sound::Hit(Hit::Roll)
        );
        assert!(compile(&source(&[(Instrument::BassDrum, "| S:16 |")])).is_err());
        let bell = compile(&source(&[(
            Instrument::BassDrum,
            "| B:4 +cloche:4 +crash:8 |",
        )]));
        assert_eq!(
            bell.unwrap().part(Instrument::BassDrum, 0)[1].sound,
            Sound::Extra(0)
        );
        assert!(compile(&source(&[(Instrument::BassDrum, "| +gong:16 |")])).is_err());
        assert!(compile(&source(&[(Instrument::Trumpet, "| +cloche:16 |")])).is_err());
        assert!(compile(&source(&[(Instrument::Maracas, "| +cloche:16 |")])).is_err());
        // The hand percussions' letters, each on its own instrument.
        let guiro = compile(&source(&[(Instrument::Guiro, "| L:8 s:4 F:4 |")])).unwrap();
        assert_eq!(
            guiro.part(Instrument::Guiro, 0)[2].sound,
            Sound::Hit(Hit::GuiroFast)
        );
        assert!(compile(&source(&[(Instrument::Guiro, "| S:16 |")])).is_err());
        assert!(compile(&source(&[(Instrument::Claves, "| r:16 |")])).is_err());
        // Parts of different lengths, none at all.
        let uneven = source(&[
            (Instrument::Trumpet, "| C5:16 |"),
            (Instrument::Trombone, "| C3:16 | C3:16 |"),
        ]);
        assert!(compile(&uneven).unwrap_err().contains("bars"));
        assert!(compile(&source(&[])).is_err());
    }

    #[test]
    fn the_marimba_plays_chords() {
        let marimba = |p: &str| compile(&source(&[(Instrument::Marimba, p)]));
        let tune =
            marimba("| [F4 C5 A4]:4~ [F4 A4 C5] @f C5:2 [F5\nF4]:6~ | [F4 F5]:16 |").unwrap();
        let keys: Vec<_> = tune
            .part(Instrument::Marimba, 0)
            .iter()
            .map(|n| (n.at, n.length, n.sound, n.dynamic))
            .collect();
        let mf = Dynamic::Mf;
        assert_eq!(
            keys,
            [
                // The highest first, a tie carrying the whole chord on.
                (0, 16, Sound::Note(72), mf),
                (0, 16, Sound::Note(69), mf),
                (0, 16, Sound::Note(65), mf),
                (16, 4, Sound::Note(72), Dynamic::F),
                (20, 44, Sound::Note(77), Dynamic::F),
                (20, 44, Sound::Note(65), Dynamic::F),
            ]
        );
        // A chord of one note is the note.
        assert_eq!(
            marimba("| [C5]:16 |").unwrap().part(Instrument::Marimba, 0),
            marimba("| C5:16 |").unwrap().part(Instrument::Marimba, 0)
        );
        for (part, said) in [
            ("| [C5 E5 G5 C6 E6]:16 |", "1 to 4 notes"),
            ("| []:16 |", "1 to 4 notes"),
            ("| [C5 C5]:16 |", "twice"),
            ("| [C5 E5:16 |", "ends with ]"),
            ("| [C5 -]:16 |", "bad note -"),
            ("| [C5 E9]:16 |", "range"),
            ("| [C5 E5]:8~ [C5 G5]:8 |", "tied to another"),
            ("| [C5 E5]:8~ C5:8 |", "tied to another"),
            ("| C5:8~ [C5 E5]:8 |", "tied to another"),
            ("| [C5 E5]:8 [C5 E5]:4 |", "bar 1: 12 steps"),
        ] {
            let e = marimba(part).unwrap_err();
            assert!(e.contains(said), "{part}: {e}");
        }
        // The other instruments play one note at a time.
        let trumpet = compile(&source(&[(Instrument::Trumpet, "| [C5 E5]:16 |")]));
        assert!(
            trumpet
                .unwrap_err()
                .contains("only the marimba plays chords")
        );
        // A chord counts as its notes: 16 a bar here.
        let bar = " [C5 E5 G5 C6]:4 [C5 E5 G5 C6] [C5 E5 G5 C6] [C5 E5 G5 C6] |";
        let full = marimba(&format!("|{}", bar.repeat(MAX_NOTES / 16))).unwrap();
        assert_eq!(full.part(Instrument::Marimba, 0).len(), MAX_NOTES);
        let over = marimba(&format!("|{}", bar.repeat(MAX_NOTES / 16 + 1))).unwrap_err();
        assert!(over.contains("more than"), "{over}");
    }

    #[test]
    fn any_tempo_rounds_to_the_nearest_tick_without_drifting() {
        // 180 to the quarter: a sixteenth is 5/3 of a tick.
        let mut s = source(&[(
            Instrument::Trumpet,
            "| C5:1 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 C5 |",
        )]);
        s.tempo = vec![(1, 180)];
        let tune = compile(&s).unwrap();
        let ats: Vec<u32> = tune
            .part(Instrument::Trumpet, 0)
            .iter()
            .map(|n| n.at)
            .collect();
        assert_eq!(
            ats,
            [0, 2, 3, 5, 7, 8, 10, 12, 13, 15, 17, 18, 20, 22, 23, 25]
        );
        assert_eq!(tune.bars, [0, 27]);
        // Five minutes of it: the last bar starts where exact time says.
        let bars = 225;
        s.parts[0] = vec![format!("|{}", " C5:16 |".repeat(bars))];
        let long = compile(&s).unwrap();
        assert_eq!(long.bar_count(), bars as u32);
        assert_eq!(long.ticks(), 6000);
        // A tempo and a meter change.
        s.parts[0] = vec!["| C5:16 | C5:8 | C5:16 |".into()];
        s.tempo = vec![(1, 150), (3, 100)];
        s.meter = vec![(1, 16), (2, 8), (3, 16)];
        let changes = compile(&s).unwrap();
        assert_eq!(changes.bars, [0, 32, 48, 96]);
        s.tempo = vec![(2, 150)];
        assert!(compile(&s).is_err());
        s.tempo = vec![(1, 30)];
        assert!(compile(&s).is_err());
        s.tempo = vec![(1, 150), (9, 100)];
        assert!(compile(&s).unwrap_err().contains("past the last"));
    }

    #[test]
    fn an_instrument_may_have_several_parts() {
        let mut s = source(&[(Instrument::Trumpet, "| C5:16 |")]);
        s.parts[0].push(String::new());
        s.parts[0].push("| E5:8 G5:8 |".into());
        let tune = compile(&s).unwrap();
        assert_eq!(tune.voices(Instrument::Trumpet), 3);
        assert!(tune.part(Instrument::Trumpet, 1).is_empty());
        assert_eq!(tune.part(Instrument::Trumpet, 2).len(), 2);
        assert!(tune.part(Instrument::Trumpet, 5).is_empty());
        assert!(tune.has_part(Instrument::Trumpet) && !tune.has_part(Instrument::Flute));
        assert_eq!(tune.part_names(), ["trumpet", "trumpet_3"]);
        // A part resting at the end is none; every part has as many bars.
        s.parts[0][2] = String::new();
        assert_eq!(compile(&s).unwrap().voices(Instrument::Trumpet), 1);
        s.parts[0][2] = "| C5:16 | C5:16 |".into();
        let uneven = compile(&s).unwrap_err();
        assert!(uneven.starts_with("trumpet_3 has 2 bars"), "{uneven}");
        s.parts[0] = vec!["| C5:16 |".into(); 9];
        assert!(compile(&s).unwrap_err().contains("at most 8"));
        // Names both ways, and in French.
        assert_eq!(part_name(Instrument::AltoSax, 1), "alto_sax_2");
        assert_eq!(
            read_part_name("alto_sax_2"),
            Some((Instrument::AltoSax, Some(1)))
        );
        assert_eq!(
            read_part_name("snare_drum"),
            Some((Instrument::SnareDrum, None))
        );
        assert_eq!(
            read_part_name("trumpet_1"),
            Some((Instrument::Trumpet, Some(0)))
        );
        for bad in ["trumpet_0", "trumpet_9", "kazoo_2", "trumpet_", "_2"] {
            assert_eq!(read_part_name(bad), None, "{bad}");
        }
        assert_eq!(part_label(Instrument::Trumpet, 1, 2), "Trompette 2");
        assert_eq!(part_label(Instrument::Trumpet, 0, 1), "Trompette");
    }

    #[test]
    fn a_finer_grid_keeps_the_quarter_note_and_the_beat() {
        // Triplet eighths at grid 12 (a quarter is 12 steps), 150 to the
        // quarter: a quarter is 8 ticks, a bar of 4/4 is 48 steps, 32 ticks.
        let mut s = source(&[(Instrument::Trumpet, "| C5:4 C5 C5 C5:12 C5:24 |")]);
        s.grid = 12;
        s.meter = vec![(1, 48)];
        let tune = compile(&s).unwrap();
        let ats: Vec<u32> = tune
            .part(Instrument::Trumpet, 0)
            .iter()
            .map(|n| n.at)
            .collect();
        // Thirds of 8 ticks, rounded: 0, 2.67, 5.33.
        assert_eq!(ats, [0, 3, 5, 8, 16]);
        assert_eq!((tune.bars.clone(), tune.beat), (vec![0, 32], 8));
        // The same bar in sixteenths lasts as long.
        let plain = compile(&source(&[(Instrument::Trumpet, "| C5:16 |")])).unwrap();
        assert_eq!(plain.bars, tune.bars);
        // A bar is at most 16 quarter notes; the grid is one of GRIDS.
        s.meter = vec![(1, 16 * 12 + 1)];
        assert!(compile(&s).unwrap_err().contains("meter"));
        s.meter = vec![(1, 48)];
        s.grid = 5;
        assert!(compile(&s).unwrap_err().contains("grid"));
    }

    #[test]
    fn ids_and_names_are_checked() {
        let mut s = source(&[(Instrument::Trumpet, "| C5:16 |")]);
        s.id = "Test Tune".into();
        assert!(compile(&s).is_err());
        s.id = "test_tune".into();
        s.name = "x".repeat(41);
        assert!(compile(&s).is_err());
        let mut tunes = Tunes::default();
        s.name = "Essai".into();
        let n = tunes.add(compile(&s).unwrap()).unwrap();
        assert_eq!(n, 5);
        assert!(tunes.add(compile(&s).unwrap()).is_err());
        assert_eq!(tunes.extra().len(), 1);
        s.id = "marche".into();
        assert!(tunes.add(compile(&s).unwrap()).is_err());
    }
}
