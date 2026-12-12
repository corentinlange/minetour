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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The gallery and the players online, again.
    Album,
    /// A photo's PNG.
    Photo(u32),
    /// The player looked at this photo: it's no longer new.
    Seen(u32),
    /// Send a photo to a player.
    Send { photo: u32, to: u128 },
    /// Take a photo out of the player's gallery.
    Delete(u32),
}

impl Ask {
    pub fn write(self) -> Vec<u8> {
        let mut w = Writer::default();
        match self {
            Ask::Album => w.u8(0),
            Ask::Photo(id) => {
                w.u8(1);
                w.u32(id);
            }
            Ask::Seen(id) => {
                w.u8(2);
                w.u32(id);
            }
            Ask::Send { photo, to } => {
                w.u8(3);
                w.u32(photo);
                w.u128(to);
            }
            Ask::Delete(id) => {
                w.u8(4);
                w.u32(id);
            }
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
    fn string(&mut self, s: &str) {
        let s = &s.as_bytes()[..s.len().min(256)];
        self.u16(s.len() as u16);
        self.0.extend(s);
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
