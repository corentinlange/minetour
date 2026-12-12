//! What the phone and the server say to each other, on the mod's own
//! channels. Numbers are big-endian, strings a u16 length then UTF-8.

/// Client to server: a piece of a new photo's PNG.
pub const UPLOAD: &str = "smartphone:upload";
/// Client to server: everything else the phone asks ([`Ask`]).
pub const ASK: &str = "smartphone:ask";
/// Server to client: the player's gallery and who is online ([`Album`]).
pub const ALBUM: &str = "smartphone:album";
/// Server to client: one photo's PNG ([`write_photo`]).
pub const PHOTO: &str = "smartphone:photo";
/// Server to client: the id a new photo was kept under ([`Saved`]).
pub const SAVED: &str = "smartphone:saved";
/// Server to client: the player's number, contacts and conversations ([`Directory`]).
pub const DIRECTORY: &str = "smartphone:directory";
/// Server to client: one conversation ([`Thread`]).
pub const THREAD: &str = "smartphone:thread";
/// Server to client: whose a number is ([`Lookup`]).
pub const LOOKUP: &str = "smartphone:lookup";
/// Server to client: something to tell the player now ([`Notice`]).
pub const NOTICE: &str = "smartphone:notice";
/// Server to client: the player's call, as it is now ([`Call`]).
pub const CALL: &str = "smartphone:call";

/// Vanilla's limit for what a client sends on a channel is 32,767 bytes.
pub const CHUNK: usize = 30_000;
/// The largest photo a client may send.
pub const MAX_UPLOAD: usize = 2 << 20;

/// A piece of photo `shot`, `total` bytes long, from `offset`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upload {
    pub shot: u32,
    pub total: u32,
    pub offset: u32,
    pub bytes: Vec<u8>,
}

impl Upload {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u32(self.shot);
        w.u32(self.total);
        w.u32(self.offset);
        w.0.extend(&self.bytes);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Upload> {
        let mut r = Reader(bytes);
        Some(Upload {
            shot: r.u32()?,
            total: r.u32()?,
            offset: r.u32()?,
            bytes: r.0.to_vec(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The gallery and the players online, again.
    Album,
    /// A photo's PNG.
    Photo(u32),
    /// The player looked at this photo: it's no longer new.
    Seen(u32),
    /// Send a photo to a player.
    Send {
        photo: u32,
        to: u128,
    },
    /// Take a photo out of the player's gallery.
    Delete(u32),
    /// Whose this number is.
    Lookup(u16),
    /// Add the owner of this number to the contacts.
    AddContact(u16),
    RemoveContact(u128),
    /// A text message.
    Text {
        to: u128,
        text: String,
    },
    /// The conversation with this player, which the player now reads.
    Thread(u128),
    /// Call this player.
    Call(u128),
    /// Pick up the ringing call, or turn it down.
    Answer(bool),
    /// End the call, or stop calling.
    HangUp,
}

impl Ask {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        match self {
            Ask::Album => w.u8(0),
            Ask::Photo(id) => {
                w.u8(1);
                w.u32(*id);
            }
            Ask::Seen(id) => {
                w.u8(2);
                w.u32(*id);
            }
            Ask::Send { photo, to } => {
                w.u8(3);
                w.u32(*photo);
                w.u128(*to);
            }
            Ask::Delete(id) => {
                w.u8(4);
                w.u32(*id);
            }
            Ask::Lookup(number) => {
                w.u8(5);
                w.u16(*number);
            }
            Ask::AddContact(number) => {
                w.u8(6);
                w.u16(*number);
            }
            Ask::RemoveContact(who) => {
                w.u8(7);
                w.u128(*who);
            }
            Ask::Text { to, text } => {
                w.u8(8);
                w.u128(*to);
                w.string(text);
            }
            Ask::Thread(with) => {
                w.u8(9);
                w.u128(*with);
            }
            Ask::Call(who) => {
                w.u8(10);
                w.u128(*who);
            }
            Ask::Answer(yes) => {
                w.u8(11);
                w.u8(u8::from(*yes));
            }
            Ask::HangUp => w.u8(12),
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Ask> {
        let mut r = Reader(bytes);
        let ask = match r.u8()? {
            0 => Ask::Album,
            1 => Ask::Photo(r.u32()?),
            2 => Ask::Seen(r.u32()?),
            3 => Ask::Send {
                photo: r.u32()?,
                to: r.u128()?,
            },
            4 => Ask::Delete(r.u32()?),
            5 => Ask::Lookup(r.u16()?),
            6 => Ask::AddContact(r.u16()?),
            7 => Ask::RemoveContact(r.u128()?),
            8 => Ask::Text {
                to: r.u128()?,
                text: r.string()?,
            },
            9 => Ask::Thread(r.u128()?),
            10 => Ask::Call(r.u128()?),
            11 => Ask::Answer(r.u8()? != 0),
            12 => Ask::HangUp,
            _ => return None,
        };
        r.0.is_empty().then_some(ask)
    }
}

/// A photo in a player's gallery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u32,
    /// Unix time.
    pub taken: i64,
    pub author: String,
    /// Received and not looked at yet.
    pub new: bool,
    /// Who it was sent to, for the player's own photos.
    pub sent_to: Vec<String>,
}

/// The player's gallery, newest first, and the other players online.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Album {
    pub photos: Vec<Entry>,
    pub players: Vec<(u128, String)>,
}

impl Album {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u16(self.photos.len() as u16);
        for photo in &self.photos {
            w.u32(photo.id);
            w.i64(photo.taken);
            w.string(&photo.author);
            w.u8(u8::from(photo.new));
            w.u16(photo.sent_to.len() as u16);
            for name in &photo.sent_to {
                w.string(name);
            }
        }
        w.u16(self.players.len() as u16);
        for (uuid, name) in &self.players {
            w.u128(*uuid);
            w.string(name);
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Album> {
        let mut r = Reader(bytes);
        let mut album = Album::default();
        for _ in 0..r.u16()? {
            let id = r.u32()?;
            let taken = r.i64()?;
            let author = r.string()?;
            let new = r.u8()? != 0;
            let sent_to = (0..r.u16()?)
                .map(|_| r.string())
                .collect::<Option<Vec<_>>>()?;
            album.photos.push(Entry {
                id,
                taken,
                author,
                new,
                sent_to,
            });
        }
        for _ in 0..r.u16()? {
            album.players.push((r.u128()?, r.string()?));
        }
        r.0.is_empty().then_some(album)
    }

    pub fn new_photos(&self) -> usize {
        self.photos.iter().filter(|p| p.new).count()
    }
}

/// Photo `id`, a whole PNG: under vanilla's 1 MiB limit for what a server
/// sends, since photos are 640 x 360.
pub fn write_photo(id: u32, png: &[u8]) -> Vec<u8> {
    let mut w = Writer::default();
    w.u32(id);
    w.0.extend(png);
    w.0
}

pub fn read_photo(bytes: &[u8]) -> Option<(u32, &[u8])> {
    let mut r = Reader(bytes);
    Some((r.u32()?, r.0))
}

/// Photo `shot` of the client is kept as `id`; 0 when it was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saved {
    pub shot: u32,
    pub id: u32,
}

impl Saved {
    pub fn write(self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u32(self.shot);
        w.u32(self.id);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Saved> {
        let mut r = Reader(bytes);
        let saved = Saved {
            shot: r.u32()?,
            id: r.u32()?,
        };
        r.0.is_empty().then_some(saved)
    }
}

/// Someone the player knows, or exchanged messages with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub uuid: u128,
    pub name: String,
    pub number: u16,
    pub online: bool,
    /// In the player's contacts.
    pub contact: bool,
    /// Messages from them not read yet.
    pub unread: u16,
    /// The last message between them, and when (Unix time); empty for none.
    pub last: String,
    pub last_sent: i64,
}

/// The player's number and the people their phone knows: contacts first,
/// then the others they exchanged messages with; conversations are
/// ordered by `last_sent`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Directory {
    pub number: u16,
    pub people: Vec<Person>,
}

impl Directory {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u16(self.number);
        w.u16(self.people.len() as u16);
        for p in &self.people {
            w.u128(p.uuid);
            w.string(&p.name);
            w.u16(p.number);
            w.u8(u8::from(p.online) | u8::from(p.contact) << 1);
            w.u16(p.unread);
            w.string(&p.last);
            w.i64(p.last_sent);
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Directory> {
        let mut r = Reader(bytes);
        let number = r.u16()?;
        let mut people = Vec::new();
        for _ in 0..r.u16()? {
            let uuid = r.u128()?;
            let name = r.string()?;
            let number = r.u16()?;
            let flags = r.u8()?;
            people.push(Person {
                uuid,
                name,
                number,
                online: flags & 1 != 0,
                contact: flags & 2 != 0,
                unread: r.u16()?,
                last: r.string()?,
                last_sent: r.i64()?,
            });
        }
        r.0.is_empty().then_some(Directory { number, people })
    }

    pub fn unread(&self) -> usize {
        self.people.iter().map(|p| usize::from(p.unread)).sum()
    }

    pub fn person(&self, uuid: u128) -> Option<&Person> {
        self.people.iter().find(|p| p.uuid == uuid)
    }
}

/// A message in a conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Sent by the player, not to them.
    pub mine: bool,
    pub sent: i64,
    pub text: String,
}

/// The last messages with `with`, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Thread {
    pub with: u128,
    pub lines: Vec<Line>,
}

impl Thread {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u128(self.with);
        w.u16(self.lines.len() as u16);
        for line in &self.lines {
            w.u8(u8::from(line.mine));
            w.i64(line.sent);
            w.string(&line.text);
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Thread> {
        let mut r = Reader(bytes);
        let with = r.u128()?;
        let lines = (0..r.u16()?)
            .map(|_| {
                Some(Line {
                    mine: r.u8()? != 0,
                    sent: r.i64()?,
                    text: r.string()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        r.0.is_empty().then_some(Thread { with, lines })
    }
}

/// Whose `number` is: none when nobody has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lookup {
    pub number: u16,
    pub found: Option<(u128, String)>,
}

impl Lookup {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u16(self.number);
        if let Some((uuid, name)) = &self.found {
            w.u128(*uuid);
            w.string(name);
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Lookup> {
        let mut r = Reader(bytes);
        let number = r.u16()?;
        let found = if r.0.is_empty() {
            None
        } else {
            Some((r.u128()?, r.string()?))
        };
        r.0.is_empty().then_some(Lookup { number, found })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Text,
    Photo,
    /// A call that wasn't picked up.
    MissedCall,
    /// Anything else: the answer to something the player did.
    Info,
}

/// A banner, with a sound unless it's [`NoticeKind::Info`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    /// Who it's from; 0 for nobody.
    pub from: u128,
    pub title: String,
    pub text: String,
}

impl Notice {
    pub fn info(text: &str) -> Notice {
        Notice {
            kind: NoticeKind::Info,
            from: 0,
            title: "Téléphone".into(),
            text: text.into(),
        }
    }

    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u8(self.kind as u8);
        w.u128(self.from);
        w.string(&self.title);
        w.string(&self.text);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Notice> {
        let mut r = Reader(bytes);
        let kind = match r.u8()? {
            0 => NoticeKind::Text,
            1 => NoticeKind::Photo,
            2 => NoticeKind::MissedCall,
            3 => NoticeKind::Info,
            _ => return None,
        };
        let notice = Notice {
            kind,
            from: r.u128()?,
            title: r.string()?,
            text: r.string()?,
        };
        r.0.is_empty().then_some(notice)
    }
}

/// The player's call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Call {
    #[default]
    Idle,
    /// The player is calling `with`, whose phone rings.
    Calling { with: u128, name: String },
    /// `with` is calling the player.
    Ringing { with: u128, name: String },
    /// On the phone for `secs` seconds.
    Active { with: u128, name: String, secs: u32 },
}

impl Call {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        match self {
            Call::Idle => w.u8(0),
            Call::Calling { with, name } | Call::Ringing { with, name } => {
                w.u8(if matches!(self, Call::Calling { .. }) {
                    1
                } else {
                    2
                });
                w.u128(*with);
                w.string(name);
            }
            Call::Active { with, name, secs } => {
                w.u8(3);
                w.u128(*with);
                w.string(name);
                w.u32(*secs);
            }
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Call> {
        let mut r = Reader(bytes);
        let call = match r.u8()? {
            0 => Call::Idle,
            1 => Call::Calling {
                with: r.u128()?,
                name: r.string()?,
            },
            2 => Call::Ringing {
                with: r.u128()?,
                name: r.string()?,
            },
            3 => Call::Active {
                with: r.u128()?,
                name: r.string()?,
                secs: r.u32()?,
            },
            _ => return None,
        };
        r.0.is_empty().then_some(call)
    }
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend(v.to_be_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend(v.to_be_bytes());
    }
    fn i64(&mut self, v: i64) {
        self.0.extend(v.to_be_bytes());
    }
    fn u128(&mut self, v: u128) {
        self.0.extend(v.to_be_bytes());
    }
    /// At most 1,024 bytes, cut between two characters.
    fn string(&mut self, s: &str) {
        let mut end = s.len().min(1024);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        self.u16(end as u16);
        self.0.extend(&s.as_bytes()[..end]);
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take::<1>()?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_be_bytes)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_be_bytes)
    }
    fn i64(&mut self) -> Option<i64> {
        self.take().map(i64::from_be_bytes)
    }
    fn u128(&mut self) -> Option<u128> {
        self.take().map(u128::from_be_bytes)
    }
    fn string(&mut self) -> Option<String> {
        let len = usize::from(self.u16()?);
        let bytes = self.0.get(..len)?;
        self.0 = &self.0[len..];
        Some(String::from_utf8_lossy(bytes).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_round_trip() {
        for ask in [
            Ask::Album,
            Ask::Photo(7),
            Ask::Seen(8),
            Ask::Send {
                photo: 9,
                to: u128::MAX - 3,
            },
            Ask::Delete(10),
            Ask::Lookup(1234),
            Ask::AddContact(42),
            Ask::RemoveContact(5),
            Ask::Text {
                to: 6,
                text: "Salut ! Ça va ?".into(),
            },
            Ask::Thread(7),
            Ask::Call(8),
            Ask::Answer(true),
            Ask::Answer(false),
            Ask::HangUp,
        ] {
            assert_eq!(Ask::read(&ask.write()), Some(ask));
        }
        assert_eq!(Ask::read(&[9]), None);
        assert_eq!(Ask::read(&[1, 0, 0]), None);
        assert_eq!(Ask::read(&[0, 0]), None);
    }

    #[test]
    fn albums_round_trip() {
        let album = Album {
            photos: vec![
                Entry {
                    id: 3,
                    taken: 1_797_105_840,
                    author: "Kéro".into(),
                    new: true,
                    sent_to: vec![],
                },
                Entry {
                    id: 1,
                    taken: -5,
                    author: "Bob".into(),
                    new: false,
                    sent_to: vec!["Alice".into(), "Kéro".into()],
                },
            ],
            players: vec![(42, "Alice".into())],
        };
        assert_eq!(Album::read(&album.write()), Some(album.clone()));
        assert_eq!(album.new_photos(), 1);
        let mut bytes = album.write();
        bytes.pop();
        assert_eq!(Album::read(&bytes), None);
    }

    #[test]
    fn uploads_and_photos_round_trip() {
        let upload = Upload {
            shot: 1,
            total: 5,
            offset: 2,
            bytes: vec![1, 2, 3],
        };
        assert_eq!(Upload::read(&upload.write()), Some(upload));
        assert_eq!(read_photo(&write_photo(4, b"png")), Some((4, &b"png"[..])));
        let saved = Saved { shot: 2, id: 9 };
        assert_eq!(Saved::read(&saved.write()), Some(saved));
    }

    #[test]
    fn directories_threads_and_lookups_round_trip() {
        let directory = Directory {
            number: 4321,
            people: vec![
                Person {
                    uuid: 1,
                    name: "Alice".into(),
                    number: 7,
                    online: true,
                    contact: true,
                    unread: 2,
                    last: "à toute".into(),
                    last_sent: 99,
                },
                Person {
                    uuid: 2,
                    name: "Bob".into(),
                    ..Person::default()
                },
            ],
        };
        assert_eq!(Directory::read(&directory.write()), Some(directory.clone()));
        assert_eq!(directory.unread(), 2);
        let thread = Thread {
            with: 3,
            lines: vec![Line {
                mine: true,
                sent: 5,
                text: "ok".into(),
            }],
        };
        assert_eq!(Thread::read(&thread.write()), Some(thread));
        for lookup in [
            Lookup {
                number: 12,
                found: None,
            },
            Lookup {
                number: 9999,
                found: Some((4, "Kéro".into())),
            },
        ] {
            assert_eq!(Lookup::read(&lookup.write()), Some(lookup));
        }
    }

    #[test]
    fn notices_and_calls_round_trip() {
        let notice = Notice {
            kind: NoticeKind::MissedCall,
            from: 9,
            title: "Alice".into(),
            text: "Appel manqué".into(),
        };
        assert_eq!(Notice::read(&notice.write()), Some(notice));
        assert_eq!(
            Notice::read(&Notice::info("x").write()),
            Some(Notice::info("x"))
        );
        for call in [
            Call::Idle,
            Call::Calling {
                with: 1,
                name: "A".into(),
            },
            Call::Ringing {
                with: 2,
                name: "B".into(),
            },
            Call::Active {
                with: 3,
                name: "C".into(),
                secs: 61,
            },
        ] {
            assert_eq!(Call::read(&call.write()), Some(call));
        }
    }

    #[test]
    fn long_strings_are_cut_between_characters() {
        let text = "é".repeat(600);
        let ask = Ask::Text { to: 1, text };
        let Some(Ask::Text { text, .. }) = Ask::read(&ask.write()) else {
            panic!("unreadable");
        };
        assert_eq!(text.len(), 1024);
        assert!(text.chars().all(|c| c == 'é'));
    }

    #[test]
    fn a_chunk_fits_vanillas_limit() {
        let upload = Upload {
            shot: u32::MAX,
            total: u32::MAX,
            offset: u32::MAX,
            bytes: vec![0; CHUNK],
        };
        assert!(upload.write().len() <= 32_767);
    }
}
