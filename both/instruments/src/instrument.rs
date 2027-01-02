//! The instruments (the band's thirteen and five hand percussions), their
//! five qualities and their wear: ranges, samples, item ids and what a
//! played note sounds like.

/// An instrument of the band.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Instrument {
    Trumpet,
    Trombone,
    BassDrum,
    SnareDrum,
    Euphonium,
    Sousaphone,
    AltoSax,
    // The hand percussions, anyone's: they play hits, as the drums.
    Tambourine,
    Maracas,
    Triangle,
    Claves,
    Guiro,
    // Added after the others, so that the first ones keep their numbers.
    TenorSax,
    BaritoneSax,
    Mellophone,
    Flute,
    Clarinet,
    /// Struck: its notes ring out and die away, never held.
    Marimba,
}

/// What a drum can play: the keys 1 to 7 hold them in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hit {
    /// Bass drum: a full stroke.
    Forte,
    /// Bass drum: a soft stroke.
    Piano,
    /// Bass drum: a stroke with the hand on the skin.
    Muted,
    /// Bass drum: the cymbal on top.
    Cymbal,
    /// Bass drum: stroke and cymbal together.
    Crash,
    /// Snare drum: a plain stroke.
    Stroke,
    /// Snare drum: a loud stroke.
    Accent,
    /// Snare drum: a very soft stroke.
    Ghost,
    /// Snare drum: stick on the skin and the rim at once.
    Rimshot,
    /// Snare drum: stick on the rim only.
    Click,
    /// Snare drum: a soft grace stroke just before a stroke.
    Flam,
    /// Snare drum: strokes every tick for as long as it lasts.
    Roll,
    // The hand percussions' hits, in their keys' order.
    TambourineStrike,
    TambourineTap,
    TambourineShake,
    TambourineRoll,
    MaracasDown,
    MaracasUp,
    MaracasDouble,
    MaracasRoll,
    TriangleOpen,
    TriangleSoft,
    TriangleMuted,
    TriangleRoll,
    ClavesStrike,
    ClavesSoft,
    ClavesHigh,
    GuiroLong,
    GuiroShort,
    GuiroFast,
    GuiroScratch,
}

impl Hit {
    /// In French, for the instrument's panel.
    pub fn name(self) -> &'static str {
        match self {
            Hit::Forte => "coup fort",
            Hit::Piano => "coup doux",
            Hit::Muted => "coup étouffé",
            Hit::Cymbal => "cymbale",
            Hit::Crash => "coup et cymbale",
            Hit::Stroke => "coup",
            Hit::Accent => "accent",
            Hit::Ghost => "note fantôme",
            Hit::Rimshot => "rimshot",
            Hit::Click => "sur le cercle",
            Hit::Flam => "fla",
            Hit::Roll => "roulement",
            Hit::TambourineStrike | Hit::ClavesStrike => "frappe",
            Hit::TambourineTap => "effleuré",
            Hit::TambourineShake => "secoué",
            Hit::TambourineRoll | Hit::MaracasRoll | Hit::TriangleRoll => "roulement",
            Hit::MaracasDown => "bas",
            Hit::MaracasUp => "haut",
            Hit::MaracasDouble => "double",
            Hit::TriangleOpen => "ouvert",
            Hit::TriangleSoft => "doux",
            Hit::TriangleMuted => "étouffé",
            Hit::ClavesSoft => "douce",
            Hit::ClavesHigh => "aiguë",
            Hit::GuiroLong => "long",
            Hit::GuiroShort => "court",
            Hit::GuiroFast => "rapide",
            Hit::GuiroScratch => "gratté",
        }
    }

    pub const ALL: [Hit; 31] = [
        Hit::Forte,
        Hit::Piano,
        Hit::Muted,
        Hit::Cymbal,
        Hit::Crash,
        Hit::Stroke,
        Hit::Accent,
        Hit::Ghost,
        Hit::Rimshot,
        Hit::Click,
        Hit::Flam,
        Hit::Roll,
        Hit::TambourineStrike,
        Hit::TambourineTap,
        Hit::TambourineShake,
        Hit::TambourineRoll,
        Hit::MaracasDown,
        Hit::MaracasUp,
        Hit::MaracasDouble,
        Hit::MaracasRoll,
        Hit::TriangleOpen,
        Hit::TriangleSoft,
        Hit::TriangleMuted,
        Hit::TriangleRoll,
        Hit::ClavesStrike,
        Hit::ClavesSoft,
        Hit::ClavesHigh,
        Hit::GuiroLong,
        Hit::GuiroShort,
        Hit::GuiroFast,
        Hit::GuiroScratch,
    ];

    pub fn index(self) -> u8 {
        Hit::ALL.iter().position(|h| *h == self).unwrap_or(0) as u8
    }

    pub fn from_index(index: u8) -> Option<Hit> {
        Hit::ALL.get(usize::from(index)).copied()
    }

    /// The sample this hit plays (`instruments:<drum>.g<k>.<name>`); a
    /// crash, a flam and a roll are made of other hits.
    pub fn sample(self) -> &'static str {
        match self {
            Hit::Forte | Hit::Crash => "forte",
            Hit::Piano => "piano",
            Hit::Muted => "muted",
            Hit::Cymbal => "cymbal",
            Hit::Stroke | Hit::Flam | Hit::Roll => "hit",
            Hit::Accent => "accent",
            Hit::Ghost => "ghost",
            Hit::Rimshot => "rimshot",
            Hit::Click => "click",
            Hit::TambourineStrike | Hit::ClavesStrike => "hit",
            Hit::TambourineTap | Hit::TriangleSoft | Hit::ClavesSoft => "soft",
            Hit::TambourineShake => "shake",
            Hit::TambourineRoll | Hit::MaracasRoll | Hit::TriangleRoll => "roll",
            Hit::MaracasDown => "down",
            Hit::MaracasUp => "up",
            Hit::MaracasDouble => "double",
            Hit::TriangleOpen => "open",
            Hit::TriangleMuted => "muted",
            Hit::ClavesHigh => "high",
            Hit::GuiroLong => "long",
            Hit::GuiroShort => "short",
            Hit::GuiroFast => "fast",
            Hit::GuiroScratch => "scratch",
        }
    }
}

/// A sound an instrument makes: a note (MIDI key, concert pitch, middle C
/// 60) or a drum hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
    Note(u8),
    Hit(Hit),
    /// A hit on an accessory mounted on a drum: its number in
    /// `ACCESSORY_HITS`.
    Extra(u8),
}

/// The hits of the accessories a drum can carry, as a tune writes them
/// (`+cloche:2`). A player whose drum lacks the accessory doesn't play it.
pub const ACCESSORY_HITS: [&str; 9] = [
    "cloche",
    "crash",
    "ride",
    "charleston",
    "charleston_ouvert",
    "splash",
    "woodblock",
    "tambourin",
    "agogo",
];

impl Sound {
    /// One byte on the wire: a MIDI key below 128, a hit from 128.
    pub fn code(self) -> u8 {
        match self {
            Sound::Note(key) => key.min(127),
            Sound::Hit(hit) => 128 + hit.index(),
            Sound::Extra(n) => 192 + n.min(63),
        }
    }

    pub fn from_code(code: u8) -> Option<Sound> {
        if code < 128 {
            Some(Sound::Note(code))
        } else if code < 192 {
            Hit::from_index(code - 128).map(Sound::Hit)
        } else {
            let n = code - 192;
            (usize::from(n) < ACCESSORY_HITS.len()).then_some(Sound::Extra(n))
        }
    }
}

impl Instrument {
    pub const ALL: [Instrument; 18] = [
        Instrument::Trumpet,
        Instrument::Trombone,
        Instrument::Euphonium,
        Instrument::Sousaphone,
        Instrument::AltoSax,
        Instrument::SnareDrum,
        Instrument::BassDrum,
        Instrument::Tambourine,
        Instrument::Maracas,
        Instrument::Triangle,
        Instrument::Claves,
        Instrument::Guiro,
        Instrument::TenorSax,
        Instrument::BaritoneSax,
        Instrument::Mellophone,
        Instrument::Flute,
        Instrument::Clarinet,
        Instrument::Marimba,
    ];

    /// How many instruments there are, the band's and the hand percussions.
    pub const COUNT: usize = Instrument::ALL.len();

    /// One of the five hand percussions, anyone's: not the band's.
    pub fn is_hand(self) -> bool {
        matches!(
            self,
            Instrument::Tambourine
                | Instrument::Maracas
                | Instrument::Triangle
                | Instrument::Claves
                | Instrument::Guiro
        )
    }

    /// One of the band's first seven, which a new player picks from.
    pub fn starter(self) -> bool {
        self.index() < 7
    }

    /// Its id, in item ids, sound events and textures.
    pub fn id(self) -> &'static str {
        match self {
            Instrument::Trumpet => "trumpet",
            Instrument::Trombone => "trombone",
            Instrument::BassDrum => "bass_drum",
            Instrument::SnareDrum => "snare_drum",
            Instrument::Euphonium => "euphonium",
            Instrument::Sousaphone => "sousaphone",
            Instrument::AltoSax => "alto_sax",
            Instrument::Tambourine => "tambourine",
            Instrument::Maracas => "maracas",
            Instrument::Triangle => "triangle",
            Instrument::Claves => "claves",
            Instrument::Guiro => "guiro",
            Instrument::TenorSax => "tenor_sax",
            Instrument::BaritoneSax => "baritone_sax",
            Instrument::Mellophone => "mellophone",
            Instrument::Flute => "flute",
            Instrument::Clarinet => "clarinet",
            Instrument::Marimba => "marimba",
        }
    }

    pub fn from_id(id: &str) -> Option<Instrument> {
        Instrument::ALL.into_iter().find(|i| i.id() == id)
    }

    pub fn index(self) -> u8 {
        Instrument::ALL.iter().position(|i| *i == self).unwrap_or(0) as u8
    }

    pub fn from_index(index: u8) -> Option<Instrument> {
        Instrument::ALL.get(usize::from(index)).copied()
    }

    /// Its name, in French.
    pub fn name(self) -> &'static str {
        match self {
            Instrument::Trumpet => "Trompette",
            Instrument::Trombone => "Trombone",
            Instrument::BassDrum => "Grosse caisse",
            Instrument::SnareDrum => "Caisse claire",
            Instrument::Euphonium => "Euphonium",
            Instrument::Sousaphone => "Soubassophone",
            Instrument::AltoSax => "Saxophone alto",
            Instrument::Tambourine => "Tambourin",
            Instrument::Maracas => "Maracas",
            Instrument::Triangle => "Triangle",
            Instrument::Claves => "Claves",
            Instrument::Guiro => "Guiro",
            Instrument::TenorSax => "Saxophone ténor",
            Instrument::BaritoneSax => "Saxophone baryton",
            Instrument::Mellophone => "Mellophone",
            Instrument::Flute => "Flûte",
            Instrument::Clarinet => "Clarinette",
            Instrument::Marimba => "Marimba",
        }
    }

    /// "à la trompette", "au trombone", "aux maracas": playing it.
    pub fn on_it(self) -> String {
        let name = self.name().to_lowercase();
        if self == Instrument::Euphonium {
            format!("à l'{name}")
        } else if self.pronoun() == "les" {
            format!("aux {name}")
        } else if self.feminine() {
            format!("à la {name}")
        } else {
            format!("au {name}")
        }
    }

    /// Whether its French name is feminine (la trompette, le trombone).
    pub fn feminine(self) -> bool {
        matches!(
            self,
            Instrument::Trumpet
                | Instrument::BassDrum
                | Instrument::SnareDrum
                | Instrument::Maracas
                | Instrument::Claves
                | Instrument::Flute
                | Instrument::Clarinet
        )
    }

    /// "le" or "la", "les" for the maracas and the claves.
    pub fn pronoun(self) -> &'static str {
        match self {
            Instrument::Maracas | Instrument::Claves => "les",
            _ if self.feminine() => "la",
            _ => "le",
        }
    }

    /// How it plays and how it hits, in one line, in French.
    pub fn blurb(self) -> &'static str {
        match self {
            Instrument::Trumpet => {
                "La mélodie, brillante. Frappe vite, et sa sonnerie peut aveugler."
            }
            Instrument::Trombone => "Contre-chant et glissés. Frappe de plus loin que les autres.",
            Instrument::Euphonium => "Le chant doux du milieu. Équilibré pour se battre.",
            Instrument::Sousaphone => "La basse qui fait marcher. Lourd, lent, frappe très fort.",
            Instrument::AltoSax => "Mélodie et riffs. Rapide, ses coups critiques font plus mal.",
            Instrument::SnareDrum => "Le rythme serré, roulements. Petits coups très rapides.",
            Instrument::BassDrum => "Les temps forts et la cymbale. Coup lent qui envoie valser.",
            Instrument::Tambourine => "Frappé, secoué, roulé. Léger au combat.",
            Instrument::Maracas => "Le grain du rythme. Deux petits coups secs.",
            Instrument::Triangle => "Un tintement qui perce la fanfare. Pique vite.",
            Instrument::Claves => "Deux bâtons qui claquent le rythme. Rapides.",
            Instrument::Guiro => "Le râpé des rythmes latins. Coup sec.",
            Instrument::TenorSax => "Le grain chaud des riffs, sous l'alto. Frappe vite.",
            Instrument::BaritoneSax => "Le grave qui gronde sous les riffs. Lourd, frappe fort.",
            Instrument::Mellophone => "Le cor de la fanfare, rond et puissant. Équilibré.",
            Instrument::Flute => "Les traits aigus par-dessus tout. Légère, pique vite.",
            Instrument::Clarinet => "Souple, du grave boisé à l'aigu. Rapide.",
            Instrument::Marimba => {
                "Des lames de bois frappées, deux baguettes. Lourd à porter, cogne fort."
            }
        }
    }

    /// A percussion: it plays hits, not notes. The snare drum, the bass drum
    /// and the hand percussions.
    pub fn is_drum(self) -> bool {
        matches!(self, Instrument::SnareDrum | Instrument::BassDrum) || self.is_hand()
    }

    /// Played with sticks or mallets: the drums, the hand percussions and
    /// the marimba, whose notes ring out instead of being held.
    pub fn is_struck(self) -> bool {
        self.is_drum() || self == Instrument::Marimba
    }

    /// The snare drum and the bass drum, which carry accessories (`percussion`).
    pub fn takes_accessories(self) -> bool {
        matches!(self, Instrument::BassDrum | Instrument::SnareDrum)
    }

    /// The marimba, whose four mallets play chords in a tune (`[F4 A4 C5]`).
    pub fn takes_chords(self) -> bool {
        self == Instrument::Marimba
    }

    /// Its range, lowest and highest MIDI key, concert pitch.
    pub fn range(self) -> (u8, u8) {
        match self {
            Instrument::Trumpet => (46, 95),     // Bb2 to B6
            Instrument::Trombone => (34, 83),    // Bb1 to B5
            Instrument::Euphonium => (34, 83),   // Bb1 to B5
            Instrument::Sousaphone => (22, 71),  // Bb0 to B4
            Instrument::AltoSax => (46, 95),     // Bb2 to B6
            Instrument::TenorSax => (34, 83),    // Bb1 to B5
            Instrument::BaritoneSax => (34, 83), // Bb1 to B5
            Instrument::Mellophone => (46, 95),  // Bb2 to B6
            Instrument::Flute => (58, 107),      // Bb3 to B7
            Instrument::Clarinet => (46, 95),    // Bb2 to B6
            Instrument::Marimba => (46, 95),     // Bb2 to B6
            _ => (0, 0),
        }
    }

    /// The keys its samples were recorded at: a note plays the nearest one,
    /// pitched (`assets/instruments/sounds/<id>/g<k>/<key>.ogg`).
    pub fn roots(self) -> &'static [u8] {
        match self {
            Instrument::Trumpet => &[53, 57, 60, 63, 67, 70, 74, 77, 81, 84],
            Instrument::Trombone => &[39, 41, 46, 50, 53, 60, 63, 65, 74, 77],
            Instrument::Euphonium => &[34, 39, 41, 46, 50, 53, 57, 60, 63, 65, 74, 77],
            Instrument::Sousaphone => &[29, 34, 39, 41, 46, 50, 53, 58, 62],
            Instrument::AltoSax => &[46, 50, 54, 58, 62, 66, 70, 74, 78, 88],
            Instrument::TenorSax => &[44, 48, 52, 56, 60, 64, 68, 72, 76, 80],
            Instrument::BaritoneSax => &[37, 41, 45, 49, 53, 57, 61, 65, 69, 73],
            Instrument::Mellophone => &[50, 53, 57, 60, 63, 67, 70, 74, 77, 84],
            Instrument::Flute => &[60, 64, 69, 72, 76, 81, 84, 88, 96],
            Instrument::Clarinet => &[50, 58, 62, 65, 70, 74, 77, 82, 86, 89],
            Instrument::Marimba => &[48, 55, 59, 65, 72, 79, 83, 89, 96],
            _ => &[],
        }
    }

    /// The key its "canard" sample sounds at.
    pub fn crack_root(self) -> u8 {
        match self {
            Instrument::Trumpet => 67,
            Instrument::Trombone => 53,
            Instrument::Euphonium => 53,
            Instrument::Sousaphone => 41,
            Instrument::AltoSax => 62,
            Instrument::TenorSax => 56,
            Instrument::BaritoneSax => 49,
            Instrument::Mellophone => 60,
            Instrument::Flute => 72,
            Instrument::Clarinet | Instrument::Marimba => 65,
            _ => 60,
        }
    }

    /// The scale the keys 1 to 8 play without an arrow: a major scale from
    /// this B flat (the brass band's key), where the instrument sounds best.
    pub fn tonic(self) -> u8 {
        match self {
            Instrument::Trumpet
            | Instrument::AltoSax
            | Instrument::Mellophone
            | Instrument::Clarinet
            | Instrument::Marimba => 58, // Bb3
            Instrument::Trombone
            | Instrument::Euphonium
            | Instrument::Sousaphone
            | Instrument::TenorSax
            | Instrument::BaritoneSax => 46, // Bb2
            Instrument::Flute => 70, // Bb4
            _ => 0,
        }
    }

    /// Octave III, the instrument's farthest (Shift): two octaves up for
    /// the high ones, two down for the low ones; 0 for the drums.
    pub fn extreme(self) -> i8 {
        match self {
            Instrument::Sousaphone => -2,
            _ if self.is_drum() => 0,
            _ => 2,
        }
    }

    /// The level of the Octave enchantment `octave` (from the tonic's)
    /// needs: none for the tonic's, I for the next one on the instrument's
    /// side, II for the one on the other side, III for its extreme.
    pub fn octave_level(self, octave: i8) -> Option<u8> {
        let side = self.extreme().signum();
        match octave {
            0 => Some(0),
            _ if side == 0 => None,
            o if o == side => Some(1),
            o if o == -side => Some(2),
            o if o == self.extreme() => Some(3),
            _ => None,
        }
    }

    /// The octave the keys play when `wanted` is asked with the
    /// enchantment at `level`: the nearest one it unlocks.
    pub fn octave_within(self, wanted: i8, level: u8) -> i8 {
        (-2..=2)
            .filter(|o| self.octave_level(*o).is_some_and(|needs| needs <= level))
            .min_by_key(|o| ((o - wanted).abs(), o.abs()))
            .unwrap_or(0)
    }

    /// Where a tune's note `key` plays with the Octave enchantment at
    /// `level`: in an octave it unlocks, the nearest one. The octaves are
    /// counted from the tonic, the octave's top note (the 8 key) with them.
    pub fn in_unlocked_octave(self, key: u8, level: u8) -> u8 {
        if self.is_drum() {
            return key;
        }
        let open: Vec<i8> = (-2..=2)
            .filter(|o| self.octave_level(*o).is_some_and(|needs| needs <= level))
            .collect();
        let tonic = i32::from(self.tonic());
        let low = tonic + 12 * i32::from(open.iter().min().copied().unwrap_or(0));
        let high = tonic + 12 * (i32::from(open.iter().max().copied().unwrap_or(0)) + 1);
        let mut key = i32::from(key);
        while key > high {
            key -= 12;
        }
        while key < low {
            key += 12;
        }
        key.clamp(0, 127) as u8
    }

    /// The hits keys 1 to 7 play on a percussion; the use key plays the first.
    pub fn hits(self) -> &'static [Hit] {
        match self {
            Instrument::BassDrum => &[Hit::Forte, Hit::Piano, Hit::Muted, Hit::Cymbal, Hit::Crash],
            Instrument::SnareDrum => &[
                Hit::Stroke,
                Hit::Accent,
                Hit::Ghost,
                Hit::Rimshot,
                Hit::Click,
                Hit::Flam,
                Hit::Roll,
            ],
            Instrument::Tambourine => &[
                Hit::TambourineStrike,
                Hit::TambourineTap,
                Hit::TambourineShake,
                Hit::TambourineRoll,
            ],
            Instrument::Maracas => &[
                Hit::MaracasDown,
                Hit::MaracasUp,
                Hit::MaracasDouble,
                Hit::MaracasRoll,
            ],
            Instrument::Triangle => &[
                Hit::TriangleOpen,
                Hit::TriangleSoft,
                Hit::TriangleMuted,
                Hit::TriangleRoll,
            ],
            Instrument::Claves => &[Hit::ClavesStrike, Hit::ClavesSoft, Hit::ClavesHigh],
            Instrument::Guiro => &[
                Hit::GuiroLong,
                Hit::GuiroShort,
                Hit::GuiroFast,
                Hit::GuiroScratch,
            ],
            _ => &[],
        }
    }

    /// Whether it can make `sound`.
    pub fn plays(self, sound: Sound) -> bool {
        match sound {
            Sound::Note(key) => {
                let (low, high) = self.range();
                !self.is_drum() && (low..=high).contains(&key)
            }
            Sound::Hit(hit) => self.hits().contains(&hit),
            Sound::Extra(n) => self.takes_accessories() && usize::from(n) < ACCESSORY_HITS.len(),
        }
    }

    /// The note the key `degree` (0 to 7, the keys 1 to 8) plays in
    /// `scale`, `octave` octaves from its tonic, a semitone up when
    /// `sharp`: folded into the instrument's range by whole octaves. The
    /// scale's tonic is the one closest to the instrument's own.
    pub fn scale_note(self, scale: Scale, degree: u8, octave: i8, sharp: bool) -> Option<u8> {
        if self.is_drum() {
            return None;
        }
        let step = *scale.mode.steps().get(usize::from(degree))?;
        let tonic = i32::from(self.tonic());
        let base = tonic + (i32::from(scale.tonic) - tonic + 5).rem_euclid(12) - 5;
        let mut key = base + 12 * i32::from(octave) + step + i32::from(sharp);
        let (low, high) = self.range();
        while key > i32::from(high) {
            key -= 12;
        }
        while key < i32::from(low) {
            key += 12;
        }
        u8::try_from(key).ok()
    }

    /// Semitones from the sound to what its players read: a B flat
    /// trumpet reads a tone higher, an E flat alto sax a major sixth, a
    /// tenor sax a ninth, a baritone sax an octave and a sixth, an F
    /// mellophone a fifth.
    pub fn transposition(self) -> u8 {
        match self {
            Instrument::Trumpet | Instrument::Clarinet => 2,
            Instrument::AltoSax => 9,
            Instrument::TenorSax => 14,
            Instrument::BaritoneSax => 21,
            Instrument::Mellophone => 7,
            _ => 0,
        }
    }

    /// "trompette en si♭": the instrument and the key it is written in.
    pub fn in_key(self) -> String {
        let key = match self.transposition() % 12 {
            2 => "si♭",
            7 => "fa",
            9 => "mi♭",
            _ => "ut",
        };
        let name = match self {
            Instrument::AltoSax => "sax alto",
            Instrument::TenorSax => "sax ténor",
            Instrument::BaritoneSax => "sax baryton",
            other => other.name(),
        };
        format!("{} en {key}", name.to_lowercase())
    }
}

/// The scales the keys 1 to 8 can play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Major,
    Minor,
    HarmonicMinor,
    MajorPentatonic,
    MinorPentatonic,
    Blues,
}

impl Mode {
    pub const ALL: [Mode; 6] = [
        Mode::Major,
        Mode::Minor,
        Mode::HarmonicMinor,
        Mode::MajorPentatonic,
        Mode::MinorPentatonic,
        Mode::Blues,
    ];

    /// The keys' semitones from the tonic.
    pub fn steps(self) -> [i32; 8] {
        match self {
            Mode::Major => [0, 2, 4, 5, 7, 9, 11, 12],
            Mode::Minor => [0, 2, 3, 5, 7, 8, 10, 12],
            Mode::HarmonicMinor => [0, 2, 3, 5, 7, 8, 11, 12],
            Mode::MajorPentatonic => [0, 2, 4, 7, 9, 12, 14, 16],
            Mode::MinorPentatonic => [0, 3, 5, 7, 10, 12, 15, 17],
            Mode::Blues => [0, 3, 5, 6, 7, 10, 12, 15],
        }
    }

    /// In French, after the tonic: "Si♭ majeur".
    pub fn name(self) -> &'static str {
        match self {
            Mode::Major => "majeur",
            Mode::Minor => "mineur",
            Mode::HarmonicMinor => "mineur harmonique",
            Mode::MajorPentatonic => "pentatonique majeure",
            Mode::MinorPentatonic => "pentatonique mineure",
            Mode::Blues => "blues",
        }
    }

    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn from_index(n: u8) -> Option<Mode> {
        Mode::ALL.get(usize::from(n)).copied()
    }
}

/// The scale an instrument's keys play: kept on the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale {
    /// The tonic as it sounds, 0 (C) to 11 (B).
    pub tonic: u8,
    pub mode: Mode,
}

impl Default for Scale {
    /// B flat major, the band's.
    fn default() -> Self {
        Scale {
            tonic: 10,
            mode: Mode::Major,
        }
    }
}

/// The notes' names, the French way.
pub const NOTE_NAMES: [&str; 12] = [
    "Do", "Ré♭", "Ré", "Mi♭", "Mi", "Fa", "Fa♯", "Sol", "La♭", "La", "Si♭", "Si",
];

impl Scale {
    pub fn new(tonic: u8, mode: Mode) -> Option<Scale> {
        (tonic < 12).then_some(Scale { tonic, mode })
    }

    /// "Si♭ majeur" as it sounds, or as a player of an instrument that
    /// reads `transposition` semitones higher sees it.
    pub fn name(self, transposition: u8) -> String {
        let tonic = (self.tonic + transposition) % 12;
        format!("{} {}", NOTE_NAMES[usize::from(tonic)], self.mode.name())
    }
}

/// How much more often a note goes wrong for someone who starts reading a
/// tune: this share of the notes that would have been right.
pub const READING_WRONG: f64 = 0.3;

/// An item's quality: the colour of its name, how good it sounds and how
/// often it misses a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rarity {
    Normal,
    Uncommon,
    Rare,
    Epic,
    Legendary,
}

impl Rarity {
    pub const ALL: [Rarity; 5] = [
        Rarity::Normal,
        Rarity::Uncommon,
        Rarity::Rare,
        Rarity::Epic,
        Rarity::Legendary,
    ];

    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn from_index(index: u8) -> Option<Rarity> {
        Rarity::ALL.get(usize::from(index)).copied()
    }

    /// The end of its item id: `trumpet`, `trumpet_uncommon`...
    pub fn suffix(self) -> &'static str {
        match self {
            Rarity::Normal => "",
            Rarity::Uncommon => "_uncommon",
            Rarity::Rare => "_rare",
            Rarity::Epic => "_epic",
            Rarity::Legendary => "_legendary",
        }
    }

    /// Its name, in French (the item's name doesn't say it: its colour does).
    pub fn name(self) -> &'static str {
        match self {
            Rarity::Normal => "Normal",
            Rarity::Uncommon => "Peu commun",
            Rarity::Rare => "Rare",
            Rarity::Epic => "Épique",
            Rarity::Legendary => "Légendaire",
        }
    }

    /// The colour of its name: vanilla's rarities', but green for Uncommon
    /// (its yellow reads as gold) and gold for the last.
    pub fn color(self) -> &'static str {
        match self {
            Rarity::Normal => "white",
            Rarity::Uncommon => "green",
            Rarity::Rare => "aqua",
            Rarity::Epic => "light_purple",
            Rarity::Legendary => "gold",
        }
    }

    /// How many blows it takes before it is out of order (its item's
    /// `minecraft:max_damage`).
    pub fn durability(self) -> u32 {
        [250, 400, 700, 1100, 1700][self as usize]
    }

    /// Chance that a note goes wrong.
    fn wrong(self) -> f64 {
        [0.12, 0.07, 0.03, 0.01, 0.0][self as usize]
    }

    /// How far off a note can be, in cents.
    fn detune(self) -> f64 {
        [25.0, 12.0, 6.0, 2.0, 0.0][self as usize]
    }
}

/// The item id of `instrument` at `rarity`, without its namespace.
pub fn item_path(instrument: Instrument, rarity: Rarity) -> String {
    format!("{}{}", instrument.id(), rarity.suffix())
}

/// The instrument and rarity of an item id (`instruments:trumpet_rare`).
#[cfg(test)]
pub fn parse_item(id: &str) -> Option<(Instrument, Rarity)> {
    let path = id.strip_prefix("instruments:")?;
    Instrument::ALL.into_iter().find_map(|instrument| {
        let rest = path.strip_prefix(instrument.id())?;
        let rarity = Rarity::ALL.into_iter().find(|r| r.suffix() == rest)?;
        Some((instrument, rarity))
    })
}

/// How worn an instrument is: dented ("poqué") it sounds worse and misses
/// more; out of order it neither plays nor hits until mended at an anvil.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Wear {
    Fine,
    Dented,
    VeryDented,
    Broken,
}

impl Wear {
    /// From the item's damage and maximum damage. It never breaks: its
    /// wear stops one point short of the end, which is "out of order".
    pub fn of(damage: u32, max: u32) -> Wear {
        if max == 0 {
            return Wear::Fine;
        }
        let used = f64::from(damage) / f64::from(max);
        if damage + 1 >= max {
            Wear::Broken
        } else if used >= 0.8 {
            Wear::VeryDented
        } else if used >= 0.5 {
            Wear::Dented
        } else {
            Wear::Fine
        }
    }

    /// The tooltip's line, in French.
    pub fn label(self) -> Option<&'static str> {
        match self {
            Wear::Fine => None,
            Wear::Dented => Some("Poqué"),
            Wear::VeryDented => Some("Très poqué"),
            Wear::Broken => Some("Hors d'usage"),
        }
    }
}

/// How a player's instrument sounds: which set of samples, how far off its
/// notes can be and how often one goes wrong. The server works it out from
/// the held item and tells the players around.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// The sample set, 0 (Normal's) to 4 (Legendary's).
    pub tier: u8,
    /// Each note is off by up to this many cents.
    pub detune: f64,
    /// Chance that a note goes wrong, 0 to 1.
    pub wrong: f64,
    /// The level of the Octave enchantment, 0 to 3.
    pub octave: u8,
    /// The accessories on a drum, a bit for each of `ACCESSORY_HITS`.
    pub accessories: u16,
}

impl Quality {
    /// `rarity` with Lustré (`shine`, 0 to 3: better tone) and Justesse
    /// (`accuracy`, 0 to 3: fewer wrong notes), and the wear.
    pub fn of(rarity: Rarity, shine: u8, accuracy: u8, wear: Wear) -> Quality {
        let next = Rarity::from_index(rarity.index() + 1).unwrap_or(rarity);
        let shine = shine.min(3);
        // Lustré I and II tune it a third and two thirds of the way to the
        // next quality; Lustré III gives it the next quality's tone.
        let mut tier = rarity.index();
        let mut detune =
            rarity.detune() + (next.detune() - rarity.detune()) * f64::from(shine) / 3.0;
        if shine == 3 {
            tier = next.index();
        }
        let mut wrong = rarity.wrong();
        let dents = match wear {
            Wear::Fine => 0,
            Wear::Dented => 1,
            Wear::VeryDented | Wear::Broken => 2,
        };
        tier = tier.saturating_sub(dents);
        detune += 10.0 * f64::from(dents);
        wrong = wrong * (1.0 + 0.5 * f64::from(dents)) + 0.025 * f64::from(dents);
        wrong *= 1.0 - 0.25 * f64::from(accuracy.min(3));
        Quality {
            tier,
            detune,
            wrong: wrong.clamp(0.0, 1.0),
            octave: 0,
            accessories: 0,
        }
    }

    /// Whether it sounds `sound`: an accessory's hit only from a drum that
    /// carries the accessory.
    pub fn sounds(self, sound: Sound) -> bool {
        match sound {
            Sound::Extra(n) => n < 16 && self.accessories & (1 << n) != 0,
            _ => true,
        }
    }

    /// With `extra` more chance of a wrong note (a beer too many).
    pub fn tipsy(self, extra: f64) -> Quality {
        Quality {
            wrong: self.wrong + (1.0 - self.wrong) * extra,
            ..self
        }
    }

    /// The same instrument, played by someone who is `percent` of the way
    /// through learning the tune: many more wrong notes, then fewer and fewer.
    pub fn reading(self, percent: u8) -> Quality {
        self.tipsy(READING_WRONG * (1.0 - f64::from(percent.min(100)) / 100.0))
    }

    /// The perfect player.
    #[cfg(test)]
    pub fn best() -> Quality {
        Quality::of(Rarity::Legendary, 0, 0, Wear::Fine)
    }

    /// Seven bytes on the wire: tier, cents, wrong notes per ten thousand,
    /// Octave, accessories.
    pub fn write(self, out: &mut Vec<u8>) {
        out.push(self.tier);
        out.push(self.detune.round().clamp(0.0, 255.0) as u8);
        out.extend_from_slice(&((self.wrong * 10_000.0).round() as u16).to_le_bytes());
        out.push(self.octave);
        out.extend_from_slice(&self.accessories.to_le_bytes());
    }

    pub const BYTES: usize = 7;

    pub fn read(bytes: &[u8]) -> Option<Quality> {
        let [tier, detune, a, b, octave, c, d] = *bytes.first_chunk::<7>()?;
        Some(Quality {
            tier: tier.min(4),
            detune: f64::from(detune),
            wrong: (f64::from(u16::from_le_bytes([a, b])) / 10_000.0).min(1.0),
            octave: octave.min(3),
            accessories: u16::from_le_bytes([c, d]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_note_of_the_range_has_a_sample_close_by() {
        for instrument in Instrument::ALL {
            if instrument.is_drum() {
                assert!(instrument.roots().is_empty());
                continue;
            }
            let (low, high) = instrument.range();
            for key in low..=high {
                let nearest = instrument
                    .roots()
                    .iter()
                    .map(|r| (i32::from(key) - i32::from(*r)).abs())
                    .min()
                    .unwrap();
                // Within Minecraft's pitch (an octave), detuned too.
                assert!(nearest <= 11, "{instrument:?} {key}: {nearest} semitones");
            }
        }
    }

    #[test]
    fn a_tune_plays_in_the_nearest_unlocked_octave() {
        use Instrument::*;
        // The trumpet's tonic is B flat 3 (58): without Octave, 58 to 70.
        assert_eq!(Trumpet.in_unlocked_octave(74, 0), 62);
        assert_eq!(Trumpet.in_unlocked_octave(70, 0), 70);
        assert_eq!(Trumpet.in_unlocked_octave(74, 1), 74);
        assert_eq!(Trumpet.in_unlocked_octave(94, 1), 82);
        assert_eq!(Trumpet.in_unlocked_octave(94, 3), 94);
        assert_eq!(Trumpet.in_unlocked_octave(50, 1), 62);
        assert_eq!(Trumpet.in_unlocked_octave(50, 2), 50);
        // The sousaphone's first octave is down: B flat 1 needs Octave I.
        assert_eq!(Sousaphone.in_unlocked_octave(34, 0), 46);
        assert_eq!(Sousaphone.in_unlocked_octave(34, 1), 34);
        assert_eq!(Sousaphone.in_unlocked_octave(22, 2), 34);
        assert_eq!(Sousaphone.in_unlocked_octave(22, 3), 22);
        for instrument in Instrument::ALL.into_iter().filter(|i| !i.is_drum()) {
            let (low, high) = instrument.range();
            for level in 0..=3 {
                for key in low..=high {
                    let played = instrument.in_unlocked_octave(key, level);
                    assert!(
                        instrument.plays(Sound::Note(played)),
                        "{instrument:?} {key}"
                    );
                    assert_eq!((i32::from(played) - i32::from(key)) % 12, 0);
                }
            }
        }
        assert_eq!(SnareDrum.in_unlocked_octave(5, 0), 5);
    }

    #[test]
    fn the_octaves_and_their_enchantment() {
        use Instrument::*;
        let levels = |i: Instrument| [-2, -1, 1, 2].map(|o| i.octave_level(o));
        assert_eq!(levels(Trumpet), [None, Some(2), Some(1), Some(3)]);
        assert_eq!(levels(Sousaphone), [Some(3), Some(1), Some(2), None]);
        assert_eq!(levels(SnareDrum), [None; 4]);
        // Without the enchantment, the tonic's octave whatever is asked.
        assert_eq!(Trumpet.octave_within(2, 0), 0);
        // Octave I: up, so Shift plays an octave up.
        assert_eq!(Trumpet.octave_within(2, 1), 1);
        assert_eq!(Trumpet.octave_within(-1, 1), 0);
        assert_eq!(Trumpet.octave_within(-1, 2), -1);
        assert_eq!(Trumpet.octave_within(2, 3), 2);
        assert_eq!(Sousaphone.octave_within(-2, 1), -1);
        assert_eq!(Sousaphone.octave_within(1, 1), 0);
        assert_eq!(levels(Euphonium), levels(Trombone));
    }

    #[test]
    fn the_scale_keys_stay_in_range() {
        for instrument in Instrument::ALL {
            if instrument.is_drum() {
                assert_eq!(instrument.scale_note(Scale::default(), 0, 0, false), None);
                continue;
            }
            let (low, high) = instrument.range();
            // Every octave the enchantment unlocks plays its scale whole.
            for octave in -2..=2 {
                if instrument.octave_level(octave).is_none() {
                    continue;
                }
                for degree in 0..8 {
                    for sharp in [false, true] {
                        let key = instrument
                            .scale_note(Scale::default(), degree, octave, sharp)
                            .unwrap();
                        let unfolded = i32::from(instrument.tonic())
                            + 12 * i32::from(octave)
                            + [0, 2, 4, 5, 7, 9, 11, 12][usize::from(degree)]
                            + i32::from(sharp);
                        assert_eq!(i32::from(key), unfolded, "{instrument:?}");
                        assert!((low..=high).contains(&key), "{instrument:?} {key}");
                    }
                }
            }
        }
        // The trumpet's keys play B flat major from B flat 3.
        let trumpet: Vec<u8> = (0..8)
            .map(|d| {
                Instrument::Trumpet
                    .scale_note(Scale::default(), d, 0, false)
                    .unwrap()
            })
            .collect();
        assert_eq!(trumpet, [58, 60, 62, 63, 65, 67, 69, 70]);
    }

    #[test]
    fn other_scales_and_their_written_names() {
        let e_minor = Scale::new(4, Mode::Minor).unwrap();
        let keys: Vec<u8> = (0..8)
            .map(|d| {
                Instrument::Trumpet
                    .scale_note(e_minor, d, 0, false)
                    .unwrap()
            })
            .collect();
        // E4 is closer to the trumpet's B flat 3 than E3.
        assert_eq!(keys, [64, 66, 67, 69, 71, 72, 74, 76]);
        let blues = Scale::new(10, Mode::Blues).unwrap();
        for instrument in Instrument::ALL.into_iter().filter(|i| !i.is_drum()) {
            for octave in [-2, 0, 2] {
                for degree in 0..8 {
                    let key = instrument.scale_note(blues, degree, octave, true).unwrap();
                    assert!(instrument.plays(Sound::Note(key)), "{instrument:?} {key}");
                }
            }
        }
        let b_flat = Scale::default();
        assert_eq!(b_flat.name(0), "Si♭ majeur");
        assert_eq!(
            b_flat.name(Instrument::Trumpet.transposition()),
            "Do majeur"
        );
        assert_eq!(
            b_flat.name(Instrument::AltoSax.transposition()),
            "Sol majeur"
        );
        assert_eq!(Instrument::Trumpet.in_key(), "trompette en si♭");
        assert_eq!(Instrument::AltoSax.in_key(), "sax alto en mi♭");
        assert_eq!(Instrument::Sousaphone.in_key(), "soubassophone en ut");
        assert!(Scale::new(12, Mode::Major).is_none());
    }

    #[test]
    fn brewing_makes_no_caps() {
        // A beer drunk leaves a cap: its recipe takes one for each.
        let recipe = include_str!("../data/instruments/recipe/beer.json");
        assert!(recipe.contains("\"count\": 3"));
        assert_eq!(recipe.matches("\"instruments:bottle_cap\"").count(), 3);
    }

    #[test]
    fn ids_and_codes_go_both_ways() {
        for instrument in Instrument::ALL {
            assert_eq!(Instrument::from_id(instrument.id()), Some(instrument));
            assert_eq!(Instrument::from_index(instrument.index()), Some(instrument));
            for rarity in Rarity::ALL {
                let id = format!("instruments:{}", item_path(instrument, rarity));
                assert_eq!(parse_item(&id), Some((instrument, rarity)));
            }
            for hit in instrument.hits() {
                assert!(instrument.plays(Sound::Hit(*hit)));
            }
        }
        assert_eq!(parse_item("instruments:bottle_cap"), None);
        assert_eq!(parse_item("minecraft:trumpet"), None);
        for code in 0..=255u8 {
            if let Some(sound) = Sound::from_code(code) {
                assert_eq!(sound.code(), code);
            }
        }
    }

    #[test]
    fn better_items_sound_better_and_wear_makes_it_worse() {
        let mut last = Quality::of(Rarity::Normal, 0, 0, Wear::Fine);
        for rarity in &Rarity::ALL[1..] {
            let q = Quality::of(*rarity, 0, 0, Wear::Fine);
            assert!(q.tier > last.tier && q.detune < last.detune && q.wrong < last.wrong);
            last = q;
        }
        assert_eq!(Quality::best().wrong, 0.0);
        assert_eq!(Quality::best().detune, 0.0);
        // Lustré III: the next quality's tone, but not its accuracy.
        let shiny = Quality::of(Rarity::Rare, 3, 0, Wear::Fine);
        assert_eq!(shiny.tier, 3);
        assert_eq!(shiny.wrong, Rarity::Rare.wrong());
        assert_eq!(Quality::of(Rarity::Legendary, 3, 0, Wear::Fine).tier, 4);
        // Justesse III takes away three quarters of the wrong notes.
        let accurate = Quality::of(Rarity::Normal, 0, 3, Wear::Fine);
        assert!((accurate.wrong - 0.03).abs() < 1e-9);
        // Dented, worse; very dented, worse still.
        let dented = Quality::of(Rarity::Epic, 0, 0, Wear::Dented);
        let very = Quality::of(Rarity::Epic, 0, 0, Wear::VeryDented);
        assert!(dented.tier < 3 && very.tier < dented.tier && very.wrong > dented.wrong);
        let bytes = &mut Vec::new();
        very.write(bytes);
        let back = Quality::read(bytes).unwrap();
        assert_eq!(back.tier, very.tier);
        assert!((back.wrong - very.wrong).abs() < 1e-4);
    }

    #[test]
    fn wear_steps() {
        assert_eq!(Wear::of(0, 250), Wear::Fine);
        assert_eq!(Wear::of(125, 250), Wear::Dented);
        assert_eq!(Wear::of(200, 250), Wear::VeryDented);
        assert_eq!(Wear::of(249, 250), Wear::Broken);
        assert_eq!(Wear::of(0, 0), Wear::Fine);
    }
}
