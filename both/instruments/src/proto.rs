//! The messages between the clients and the server, little-endian.
use crate::instrument::{Instrument, Quality, Sound};
use crate::session::{Member, Session};

/// Client to server: a note of free play starts or stops.
/// `seq: u32, sound: u8, on: u8`.
pub const NOTE: &str = "instruments:note";
/// Client to server: play a tune (`tune: u8, toggle: u8`).
pub const ASK: &str = "instruments:ask";
/// Client to server: the instrument a new player picked (`instrument: u8`).
pub const CHOOSE: &str = "instruments:choose";
/// Server to client: someone's note of free play, to hear where they are.
pub const HEARD: &str = "instruments:heard";
/// Server to client: a session as it is now; no players means it ended.
pub const SESSION: &str = "instruments:session";
/// Server to client: pick your first instrument.
pub const STARTER: &str = "instruments:starter";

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
    if bytes.len() != 15 {
        return None;
    }
    let entity = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    let instrument = Instrument::from_index(bytes[4])?;
    let quality = Quality::read(&bytes[5..9])?;
    let (seq, sound, on) = read_note(&bytes[9..])?;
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
    out.push(session.tune as u8);
    out.extend_from_slice(&session.start.to_le_bytes());
    out.push(session.members.len().min(255) as u8);
    for member in session.members.iter().take(255) {
        out.extend_from_slice(&member.entity.to_le_bytes());
        out.push(member.instrument.index());
        member.quality.write(&mut out);
        out.extend_from_slice(&member.joined.to_le_bytes());
    }
    out
}

/// A session that ended: no players.
pub fn write_ended(id: u32) -> Vec<u8> {
    write_session(&Session {
        id,
        tune: 0,
        start: 0,
        members: Vec::new(),
    })
}

pub fn read_session(bytes: &[u8]) -> Option<Session> {
    let id = u32::from_le_bytes(bytes.get(0..4)?.try_into().ok()?);
    let tune = usize::from(*bytes.get(4)?);
    let start = i64::from_le_bytes(bytes.get(5..13)?.try_into().ok()?);
    let count = usize::from(*bytes.get(13)?);
    let rest = bytes.get(14..)?;
    if rest.len() != count * 17 || tune >= crate::tunes::TUNES.len() {
        return None;
    }
    let members = rest
        .as_chunks::<17>()
        .0
        .iter()
        .map(|m| {
            Some(Member {
                entity: u32::from_le_bytes(m[0..4].try_into().ok()?),
                instrument: Instrument::from_index(m[4])?,
                quality: Quality::read(&m[5..9])?,
                joined: i64::from_le_bytes(m[9..17].try_into().ok()?),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Session {
        id,
        tune,
        start,
        members,
    })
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
        let session = Session {
            id: 5,
            tune: 3,
            start: -20,
            members: vec![Member {
                entity: 8,
                instrument: Instrument::Sousaphone,
                quality: Quality::best(),
                joined: 44,
            }],
        };
        assert_eq!(read_session(&write_session(&session)), Some(session));
        assert_eq!(read_session(&write_ended(9)).unwrap().members.len(), 0);
        assert_eq!(read_session(&[1, 2, 3]), None);
    }
}
