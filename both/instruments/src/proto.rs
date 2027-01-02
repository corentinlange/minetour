//! The messages between the clients and the server, little-endian.
use crate::instrument::{Instrument, Quality, Sound};
use crate::session::{Member, Session};
use crate::teuf;
use crate::tunes::{self, Dynamic, Tune, Tunes};

/// Client to server: a note of free play starts or stops.
/// `seq: u32, sound: u8, on: u8`.
pub const NOTE: &str = "instruments:note";
/// Client to server: play a tune (`tune: u16, toggle: u8`).
pub const ASK: &str = "instruments:ask";
/// Client to server: write the score of a tune known on the instrument
/// held, on a blank score (`tune: u16`).
pub const WRITE: &str = "instruments:write";
/// Client to server: the scale of the instrument held (`tonic: u8, mode: u8`).
pub const SCALE: &str = "instruments:scale";
/// Client to server: the instrument's panel opened; the stats are wanted.
pub const PANEL: &str = "instruments:panel";
/// Client to server: the instrument a new player picked (`instrument: u8`).
pub const CHOOSE: &str = "instruments:choose";
/// Server to client: someone's note of free play, to hear where they are.
pub const HEARD: &str = "instruments:heard";
/// Server to client: a session as it is now; no players means it ended.
pub const SESSION: &str = "instruments:session";
/// Server to client: pick your first instrument.
pub const STARTER: &str = "instruments:starter";
/// Server to client: one of the server's own tunes, compiled
/// (`number: u16`, then the tune).
pub const TUNE: &str = "instruments:tune";
/// Server to client: the tunes the player knows on each instrument.
pub const KNOWN: &str = "instruments:known";
/// Server to client: the player's stats, for the panel.
pub const MINE: &str = "instruments:mine";

/// A note of free play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    /// The player's entity id (from the server).
    pub entity: u32,
    pub instrument: Instrument,
    pub quality: Quality,
    /// The player's count of notes: with the entity, the note's luck.
    pub seq: u32,
    pub sound: Sound,
    pub on: bool,
}

pub fn write_note(seq: u32, sound: Sound, on: bool) -> Vec<u8> {
    let mut out = seq.to_le_bytes().to_vec();
    out.push(sound.code());
    out.push(u8::from(on));
    out
}

pub fn read_note(bytes: &[u8]) -> Option<(u32, Sound, bool)> {
    let [a, b, c, d, code, on] = *<&[u8; 6]>::try_from(bytes).ok()?;
    Some((
        u32::from_le_bytes([a, b, c, d]),
        Sound::from_code(code)?,
        on != 0,
    ))
}

pub fn write_heard(note: &Note) -> Vec<u8> {
    let mut out = note.entity.to_le_bytes().to_vec();
    out.push(note.instrument.index());
    note.quality.write(&mut out);
    out.extend_from_slice(&write_note(note.seq, note.sound, note.on));
    out
}

pub fn read_heard(bytes: &[u8]) -> Option<Note> {
    if bytes.len() != 11 + Quality::BYTES {
        return None;
    }
    let entity = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    let instrument = Instrument::from_index(bytes[4])?;
    let quality = Quality::read(&bytes[5..])?;
    let (seq, sound, on) = read_note(&bytes[5 + Quality::BYTES..])?;
    Some(Note {
        entity,
        instrument,
        quality,
        seq,
        sound,
        on,
    })
}

pub fn write_session(session: &Session) -> Vec<u8> {
    let mut out = session.id.to_le_bytes().to_vec();
    out.extend_from_slice(&(session.tune as u16).to_le_bytes());
    out.extend_from_slice(&session.start.to_le_bytes());
    out.extend_from_slice(&teuf::whole(session.teuf).to_le_bytes());
    out.push(session.members.len().min(255) as u8);
    for member in session.members.iter().take(255) {
        out.extend_from_slice(&member.entity.to_le_bytes());
        out.push(member.instrument.index());
        out.push(member.voice);
        member.quality.write(&mut out);
        out.extend_from_slice(&member.joined.to_le_bytes());
        out.push(member.reading.unwrap_or(KNOWN_BYTE));
    }
    out
}

/// A session that ended: no players.
pub fn write_ended(id: u32) -> Vec<u8> {
    let mut out = id.to_le_bytes().to_vec();
    out.extend_from_slice(&[0; 15]);
    out
}

const MEMBER: usize = 15 + Quality::BYTES;

/// A session, its tune found in `tunes`; one that ended has no players.
pub fn read_session(bytes: &[u8], tunes: &Tunes) -> Option<Session> {
    let id = u32::from_le_bytes(bytes.get(0..4)?.try_into().ok()?);
    let tune = usize::from(u16::from_le_bytes(bytes.get(4..6)?.try_into().ok()?));
    let start = i64::from_le_bytes(bytes.get(6..14)?.try_into().ok()?);
    let teuf = f64::from(u32::from_le_bytes(bytes.get(14..18)?.try_into().ok()?));
    let count = usize::from(*bytes.get(18)?);
    let rest = bytes.get(19..)?;
    if rest.len() != count * MEMBER {
        return None;
    }
    let members = rest
        .as_chunks::<MEMBER>()
        .0
        .iter()
        .map(|m| {
            Some(Member {
                entity: u32::from_le_bytes(m[0..4].try_into().ok()?),
                instrument: Instrument::from_index(m[4])?,
                voice: m[5],
                quality: Quality::read(&m[6..])?,
                joined: i64::from_le_bytes(
                    m[6 + Quality::BYTES..14 + Quality::BYTES].try_into().ok()?,
                ),
                reading: Some(m[14 + Quality::BYTES]).filter(|r| *r != KNOWN_BYTE),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let music = match tunes.get(tune) {
        Some(music) => music.clone(),
        None if members.is_empty() => tunes.get(0)?.clone(),
        None => return None,
    };
    Some(Session {
        id,
        tune,
        music,
        start,
        members,
        teuf,
        earned: teuf,
        held: 0,
    })
}

/// Just the id of a session message, for one whose tune isn't known.
pub fn session_id(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(0..4)?.try_into().ok()?))
}

// ---- The server's tunes ----

fn varint(out: &mut Vec<u8>, mut n: u32) {
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn text(out: &mut Vec<u8>, s: &str) {
    let bytes = &s.as_bytes()[..s.len().min(255)];
    out.push(bytes.len() as u8);
    out.extend_from_slice(bytes);
}

/// Tune number `n`, compiled: the clients never read the notation.
pub fn write_tune(n: usize, tune: &Tune) -> Vec<u8> {
    let mut out = (n as u16).to_le_bytes().to_vec();
    text(&mut out, &tune.id);
    text(&mut out, &tune.name);
    out.push(u8::from(tune.looping));
    varint(&mut out, tune.beat);
    varint(&mut out, tune.bars.len() as u32);
    let mut last = 0;
    for bar in &tune.bars {
        varint(&mut out, bar - last);
        last = *bar;
    }
    // Each instrument's number of parts, then each part's notes.
    for voices in &tune.parts {
        varint(&mut out, voices.len() as u32);
        for part in voices {
            varint(&mut out, part.len() as u32);
            let mut last = 0;
            for note in part {
                varint(&mut out, note.at - last);
                varint(&mut out, note.length);
                out.push(note.sound.code());
                out.push(note.dynamic.index());
                last = note.at;
            }
        }
    }
    out
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let b = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(b)
    }

    fn varint(&mut self) -> Option<u32> {
        let mut n = 0u32;
        for shift in (0..35).step_by(7) {
            let b = self.byte()?;
            n |= u32::from(b & 0x7f).checked_shl(shift)?;
            if b & 0x80 == 0 {
                return Some(n);
            }
        }
        None
    }

    fn text(&mut self) -> Option<String> {
        let length = usize::from(self.byte()?);
        let s = self.bytes.get(self.at..self.at + length)?;
        self.at += length;
        String::from_utf8(s.to_vec()).ok()
    }
}

pub fn read_tune(bytes: &[u8]) -> Option<(usize, Tune)> {
    let n = usize::from(u16::from_le_bytes(bytes.get(0..2)?.try_into().ok()?));
    let mut r = Reader { bytes, at: 2 };
    let id = r.text()?;
    let name = r.text()?;
    let looping = r.byte()? != 0;
    let beat = r.varint()?.max(1);
    let count = r.varint()? as usize;
    if count < 2 || count > tunes::MAX_BARS as usize + 1 {
        return None;
    }
    let mut bars = Vec::with_capacity(count);
    let mut at = 0u32;
    for _ in 0..count {
        at = at.checked_add(r.varint()?)?;
        bars.push(at);
    }
    let mut parts: [Vec<Vec<tunes::Note>>; Instrument::COUNT] = Default::default();
    for (voices, instrument) in parts.iter_mut().zip(Instrument::ALL) {
        let count = r.varint()? as usize;
        if count > tunes::MAX_VOICES {
            return None;
        }
        for _ in 0..count {
            voices.push(read_part(&mut r, instrument)?);
        }
    }
    (r.at == bytes.len()).then_some((
        n,
        Tune {
            id,
            name,
            looping,
            bars,
            beat,
            parts,
        },
    ))
}

fn read_part(r: &mut Reader, instrument: Instrument) -> Option<Vec<tunes::Note>> {
    let count = r.varint()? as usize;
    if count > tunes::MAX_NOTES {
        return None;
    }
    let mut part = Vec::with_capacity(count);
    let mut at = 0u32;
    for _ in 0..count {
        at = at.checked_add(r.varint()?)?;
        let length = r.varint()?.max(1);
        let sound = Sound::from_code(r.byte()?).filter(|s| instrument.plays(*s))?;
        let dynamic = Dynamic::from_index(r.byte()?)?;
        part.push(tunes::Note {
            at,
            length,
            sound,
            dynamic,
        });
    }
    Some(part)
}

// ---- What the player knows ----

/// A byte for a tune on an instrument: known, or how much of it is learned,
/// in percent.
pub const KNOWN_BYTE: u8 = 255;

/// `[reading allowed]`, then for each tune a byte per
/// instrument, `Instrument::ALL`'s order.
pub fn write_known(reading: bool, tunes: &[[u8; Instrument::COUNT]]) -> Vec<u8> {
    let mut out = vec![u8::from(reading)];
    for t in tunes {
        out.extend_from_slice(t);
    }
    out
}

pub fn read_known(bytes: &[u8]) -> Option<(bool, Vec<[u8; Instrument::COUNT]>)> {
    let [reading, rest @ ..] = bytes else {
        return None;
    };
    let (chunks, left) = rest.as_chunks::<{ Instrument::COUNT }>();
    left.is_empty().then(|| (*reading != 0, chunks.to_vec()))
}

// ---- The panel's stats ----

/// One instrument's stats for its player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mine {
    pub seconds: u32,
    pub notes: u32,
    pub best_teuf: u32,
}

/// The server's teuf record on the tune a player's band plays: the teuf, and
/// who played it.
pub type TuneRecord = (u32, Vec<String>);

/// Each instrument's stats, then the record of the tune played, if any.
pub fn write_mine(all: &[Mine; Instrument::COUNT], record: Option<&TuneRecord>) -> Vec<u8> {
    let mut out = Vec::new();
    for m in all {
        out.extend_from_slice(&m.seconds.to_le_bytes());
        out.extend_from_slice(&m.notes.to_le_bytes());
        out.extend_from_slice(&m.best_teuf.to_le_bytes());
    }
    if let Some((teuf, players)) = record {
        out.extend_from_slice(&teuf.to_le_bytes());
        out.extend_from_slice(players.join("\n").as_bytes());
    }
    out
}

pub fn read_mine(bytes: &[u8]) -> Option<([Mine; Instrument::COUNT], Option<TuneRecord>)> {
    let (stats, record) = bytes.split_at_checked(12 * Instrument::COUNT)?;
    let record = match record.split_first_chunk::<4>() {
        Some((teuf, names)) => {
            let names = std::str::from_utf8(names).ok()?;
            let players = names.split('\n').filter(|n| !n.is_empty());
            Some((
                u32::from_le_bytes(*teuf),
                players.map(str::to_owned).collect(),
            ))
        }
        None if record.is_empty() => None,
        None => return None,
    };
    let mut all = [Mine::default(); Instrument::COUNT];
    for (m, c) in all.iter_mut().zip(stats.as_chunks::<12>().0) {
        *m = Mine {
            seconds: u32::from_le_bytes(c[0..4].try_into().ok()?),
            notes: u32::from_le_bytes(c[4..8].try_into().ok()?),
            best_teuf: u32::from_le_bytes(c[8..12].try_into().ok()?),
        };
    }
    Some((all, record))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::{Hit, Rarity, Wear};

    #[test]
    fn messages_read_back() {
        let note = Note {
            entity: 1234,
            instrument: Instrument::SnareDrum,
            quality: Quality::of(Rarity::Rare, 1, 2, Wear::Dented),
            seq: 99,
            sound: Sound::Hit(Hit::Roll),
            on: true,
        };
        let back = read_heard(&write_heard(&note)).unwrap();
        assert_eq!(
            (back.entity, back.seq, back.sound, back.on),
            (1234, 99, note.sound, true)
        );
        assert_eq!(
            read_note(&write_note(7, Sound::Note(60), false)),
            Some((7, Sound::Note(60), false))
        );
        let tunes = Tunes::default();
        let mut quality = Quality::best();
        quality.octave = 2;
        let session = Session {
            id: 5,
            tune: 3,
            music: tunes.get(3).unwrap().clone(),
            start: -20,
            members: vec![Member {
                entity: 8,
                instrument: Instrument::Sousaphone,
                voice: 1,
                quality,
                joined: 44,
                reading: Some(45),
            }],
            teuf: 342.0,
            earned: 342.0,
            held: 0,
        };
        assert_eq!(
            read_session(&write_session(&session), &tunes),
            Some(session)
        );
        assert_eq!(
            read_session(&write_ended(9), &tunes).unwrap().members.len(),
            0
        );
        assert_eq!(read_session(&[1, 2, 3], &tunes), None);
        let mine = [Mine {
            seconds: 70,
            notes: 400,
            best_teuf: 381,
        }; Instrument::COUNT];
        assert_eq!(read_mine(&write_mine(&mine, None)), Some((mine, None)));
        let record = (272, vec!["Kero".to_owned(), "JackMacGaloche".to_owned()]);
        assert_eq!(
            read_mine(&write_mine(&mine, Some(&record))),
            Some((mine, Some(record)))
        );
        assert_eq!(read_mine(&[0; 10]), None);
        let mut tune = [0; Instrument::COUNT];
        tune[..4].copy_from_slice(&[255, 0, 1, 2]);
        let known = write_known(true, &[tune]);
        assert_eq!(read_known(&known), Some((true, vec![tune])));
    }

    #[test]
    fn a_compiled_tune_crosses_whole() {
        let text = include_str!("../../../scripts/morceaux/au_clair_de_la_lune.toml");
        let tune = crate::tunefile::read(text).unwrap();
        let bytes = write_tune(7, &tune);
        assert_eq!(read_tune(&bytes), Some((7, tune)));
        assert!(read_tune(&bytes[..bytes.len() - 1]).is_none());
        // Several parts for an instrument, the new instruments, chords.
        let text = "format = 1\nid = \"duo\"\nname = \"Duo\"\nlooping = false\n\
                    tempo = [[1, 100]]\nmeter = [[1, 24]]\ngrid = 6\n[parts]\n\
                    flute = \"| C6:24 |\"\nflute_3 = \"| E5:12 G5 |\"\n\
                    marimba_2 = \"| [C4 E4 G4]:6 D4 [E4 G4 C5 E5] F4 |\"\n";
        let tune = crate::tunefile::read(text).unwrap();
        assert_eq!(read_tune(&write_tune(8, &tune)), Some((8, tune)));
        // The built-in tunes are small on the wire.
        for tune in Tunes::default().iter() {
            assert!(write_tune(0, tune).len() < 2000, "{}", tune.name);
        }
    }
}
