//! What the clients and the server tell each other, little-endian.

/// To the server: what to do (`Ask`).
pub const ASK: &str = "emotes:ask";
/// To the server: a dance seen (its number, u8) and who danced it (u32).
pub const SEEN: &str = "emotes:seen";
/// To a player: the dances they know, a bit each (u32), and the one just
/// learned (u8, 255 for none).
pub const KNOWN: &str = "emotes:known";
/// To the players around: the choreographies going on (`Group`s).
pub const GROUPS: &str = "emotes:groups";

pub const NONE: u8 = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Gesture(u8),
    Dance(u8),
    /// Into the choreography close by.
    Join,
    Stop,
}

impl Ask {
    pub fn write(self) -> Vec<u8> {
        match self {
            Ask::Gesture(n) => vec![0, n],
            Ask::Dance(n) => vec![1, n],
            Ask::Join => vec![2, 0],
            Ask::Stop => vec![3, 0],
        }
    }

    pub fn read(bytes: &[u8]) -> Option<Self> {
        match *bytes {
            [0, n] => Some(Ask::Gesture(n)),
            [1, n] => Some(Ask::Dance(n)),
            [2, _] => Some(Ask::Join),
            [3, _] => Some(Ask::Stop),
            _ => None,
        }
    }
}

pub fn write_seen(dance: u8, dancer: u32) -> Vec<u8> {
    let mut out = vec![dance];
    out.extend(dancer.to_le_bytes());
    out
}

pub fn read_seen(bytes: &[u8]) -> Option<(u8, u32)> {
    let (dance, dancer) = bytes.split_first()?;
    Some((*dance, u32::from_le_bytes(dancer.try_into().ok()?)))
}

pub fn write_known(known: u32, new: u8) -> Vec<u8> {
    let mut out = known.to_le_bytes().to_vec();
    out.push(new);
    out
}

pub fn read_known(bytes: &[u8]) -> Option<(u32, u8)> {
    let (new, known) = bytes.split_last()?;
    Some((u32::from_le_bytes(known.try_into().ok()?), *new))
}

/// Players dancing the same dance together.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub dance: u8,
    /// The entity whose takes they all dance.
    pub leader: u32,
    /// The game tick of the first beat, and a beat's length in ticks.
    pub start: i64,
    pub beat: u16,
    pub members: Vec<u32>,
}

pub fn write_groups(groups: &[&Group]) -> Vec<u8> {
    let mut out = Vec::new();
    for g in groups {
        out.push(g.dance);
        out.extend(g.leader.to_le_bytes());
        out.extend(g.start.to_le_bytes());
        out.extend(g.beat.to_le_bytes());
        out.push(g.members.len().min(255) as u8);
        for m in g.members.iter().take(255) {
            out.extend(m.to_le_bytes());
        }
    }
    out
}

pub fn read_groups(mut bytes: &[u8]) -> Option<Vec<Group>> {
    let mut groups = Vec::new();
    while !bytes.is_empty() {
        let (head, rest) = bytes.split_first_chunk::<16>()?;
        let count = usize::from(head[15]) * 4;
        let (members, _) = rest.get(..count)?.as_chunks::<4>();
        groups.push(Group {
            dance: head[0],
            leader: u32::from_le_bytes(head[1..5].try_into().ok()?),
            start: i64::from_le_bytes(head[5..13].try_into().ok()?),
            beat: u16::from_le_bytes([head[13], head[14]]).max(1),
            members: members.iter().map(|m| u32::from_le_bytes(*m)).collect(),
        });
        bytes = &rest[count..];
    }
    Some(groups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read() {
        for ask in [Ask::Gesture(3), Ask::Dance(16), Ask::Join, Ask::Stop] {
            assert_eq!(Ask::read(&ask.write()), Some(ask));
        }
        assert_eq!(Ask::read(&[9, 0]), None);
        assert_eq!(read_seen(&write_seen(4, 70_000)), Some((4, 70_000)));
        assert_eq!(read_seen(&[4, 1]), None);
        assert_eq!(read_known(&write_known(0b101, 2)), Some((0b101, 2)));
        let group = |members: &[u32]| Group {
            dance: 4,
            leader: 12,
            start: -7,
            beat: 11,
            members: members.to_vec(),
        };
        let (a, b) = (group(&[12, 13]), group(&[]));
        let bytes = write_groups(&[&a, &b]);
        assert_eq!(read_groups(&bytes), Some(vec![a, b]));
        assert_eq!(read_groups(&bytes[..20]), None);
        assert_eq!(read_groups(&[]), Some(Vec::new()));
    }
}
