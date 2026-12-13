//! What the server and players' games say to each other. Numbers are
//! big-endian, strings a u16 length then UTF-8. A message that doesn't
//! read whole is dropped: failing would end the player's session.

use crate::display::{Kind, MAX_URL, Settings};

/// Server to client: open a display's menu, or its remote's ([`Open`]).
pub const OPEN: &str = "frames:open";
/// Server to client: where the video of the menu open is ([`State`]).
pub const STATE: &str = "frames:state";
/// Server to client: a piece of a still picture ([`Piece`]).
pub const PIECE: &str = "frames:piece";
/// Server to client: a video's frame ([`Frame`]).
pub const FRAME: &str = "frames:frame";
/// Client to server: the settings chosen in a menu ([`Save`]).
pub const SAVE: &str = "frames:save";
/// Client to server: a button of the menu or the remote ([`Control`]).
pub const CONTROL: &str = "frames:control";
/// Client to server: send the picture of a display ([`Want`]).
pub const WANT: &str = "frames:want";
/// Client to server: the videos it shows, and in which size ([`Watch`]).
pub const WATCH: &str = "frames:watch";
/// Client to server: look for videos on YouTube ([`Search`]).
pub const SEARCH: &str = "frames:search";
/// Server to client: the videos found ([`Found`]).
pub const FOUND: &str = "frames:found";

/// The displays a client says it shows, at most.
pub const MAX_WATCHED: usize = 16;
/// The longest search, in characters.
pub const MAX_WORDS: usize = 200;
/// The most videos a search answers with.
pub const MAX_FOUND: usize = 10;

/// Where a display's video is, and what it says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub pos: [i32; 3],
    pub paused: bool,
    /// Milliseconds.
    pub position: u64,
    pub duration: u64,
    pub status: String,
}

/// The menu of the display at `pos`, or the remote's for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    pub kind: Kind,
    pub remote: bool,
    pub settings: Settings,
    pub state: State,
}

/// New settings for the display at `pos`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    pub pos: [i32; 3],
    pub settings: Settings,
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Plays or pauses.
    Toggle,
    /// From the start.
    Restart,
    /// This many seconds on or back.
    Seek(i16),
    /// The volume up or down this much.
    Volume(i8),
    /// The link fetched again.
    Reload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Control {
    pub pos: [i32; 3],
    pub action: Action,
}

/// Send the picture `media` of the display at `pos`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Want {
    pub pos: [i32; 3],
    pub media: u64,
}

/// The displays with a video a client shows now, each with the size it
/// shows it in (0 the larger, 1 the smaller).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Watch {
    pub displays: Vec<([i32; 3], u8)>,
}

/// Words to look for on YouTube.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    pub words: String,
}

/// A video found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub url: String,
    pub seconds: u64,
}

/// The answer to a search: the videos found for `words`, or why there are
/// none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub words: String,
    pub tracks: Vec<Track>,
    pub error: String,
}

/// A piece of the still picture `media`, packed ([`crate::picture::pack`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub media: u64,
    pub index: u16,
    pub count: u16,
    pub bytes: Vec<u8>,
}

/// A frame of the video of the display at `pos`, in size `level`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub pos: [i32; 3],
    pub level: u8,
    pub bytes: Vec<u8>,
}

impl State {
    fn put(&self, w: &mut Writer) {
        w.pos(self.pos);
        w.bool(self.paused);
        w.u64(self.position);
        w.u64(self.duration);
        w.str(&self.status);
    }

    fn take(r: &mut Reader) -> Option<State> {
        Some(State {
            pos: r.pos()?,
            paused: r.bool()?,
            position: r.u64()?,
            duration: r.u64()?,
            status: r.str()?,
        })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        self.put(&mut w);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<State> {
        let mut r = Reader(bytes);
        let state = State::take(&mut r)?;
        r.end(state)
    }
}

impl Open {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.str(self.kind.id());
        w.bool(self.remote);
        w.settings(&self.settings);
        self.state.put(&mut w);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Open> {
        let mut r = Reader(bytes);
        let kind = Kind::parse(&r.str()?)?;
        let remote = r.bool()?;
        let settings = r.settings()?;
        let state = State::take(&mut r)?;
        r.end(Open {
            kind,
            remote,
            settings,
            state,
        })
    }
}

impl Save {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.pos(self.pos);
        w.settings(&self.settings);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Save> {
        let mut r = Reader(bytes);
        let pos = r.pos()?;
        let settings = r.settings()?;
        r.end(Save { pos, settings })
    }
}

impl Control {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.pos(self.pos);
        match self.action {
            Action::Toggle => w.0.push(0),
            Action::Restart => w.0.push(1),
            Action::Seek(s) => {
                w.0.push(2);
                w.0.extend_from_slice(&s.to_be_bytes());
            }
            Action::Volume(v) => {
                w.0.push(3);
                w.0.push(v as u8);
            }
            Action::Reload => w.0.push(4),
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Control> {
        let mut r = Reader(bytes);
        let pos = r.pos()?;
        let action = match r.u8()? {
            0 => Action::Toggle,
            1 => Action::Restart,
            2 => Action::Seek(i16::from_be_bytes(r.take(2)?.try_into().ok()?)),
            3 => Action::Volume(r.u8()? as i8),
            4 => Action::Reload,
            _ => return None,
        };
        r.end(Control { pos, action })
    }
}

impl Want {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.pos(self.pos);
        w.u64(self.media);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Want> {
        let mut r = Reader(bytes);
        let pos = r.pos()?;
        let media = r.u64()?;
        r.end(Want { pos, media })
    }
}

impl Watch {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        let list = &self.displays[..self.displays.len().min(MAX_WATCHED)];
        w.0.push(list.len() as u8);
        for (pos, level) in list {
            w.pos(*pos);
            w.0.push(*level);
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Watch> {
        let mut r = Reader(bytes);
        let count = usize::from(r.u8()?);
        if count > MAX_WATCHED {
            return None;
        }
        let mut displays = Vec::with_capacity(count);
        for _ in 0..count {
            displays.push((r.pos()?, r.u8()?));
        }
        r.end(Watch { displays })
    }
}

impl Search {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.str(&self.words);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Search> {
        let mut r = Reader(bytes);
        let words = r.str()?;
        if words.chars().count() > MAX_WORDS {
            return None;
        }
        r.end(Search { words })
    }
}

impl Found {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.str(&self.words);
        w.str(&self.error);
        let list = &self.tracks[..self.tracks.len().min(MAX_FOUND)];
        w.0.push(list.len() as u8);
        for track in list {
            w.str(&track.title);
            w.str(&track.url);
            w.u64(track.seconds);
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Found> {
        let mut r = Reader(bytes);
        let words = r.str()?;
        let error = r.str()?;
        let count = usize::from(r.u8()?);
        if count > MAX_FOUND {
            return None;
        }
        let mut tracks = Vec::with_capacity(count);
        for _ in 0..count {
            tracks.push(Track {
                title: r.str()?,
                url: r.str()?,
                seconds: r.u64()?,
            });
        }
        r.end(Found {
            words,
            tracks,
            error,
        })
    }
}

impl Piece {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u64(self.media);
        w.u16(self.index);
        w.u16(self.count);
        w.0.extend_from_slice(&self.bytes);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Piece> {
        let mut r = Reader(bytes);
        let media = r.u64()?;
        let index = r.u16()?;
        let count = r.u16()?;
        (index < count).then(|| Piece {
            media,
            index,
            count,
            bytes: r.0.to_vec(),
        })
    }
}

impl Frame {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.pos(self.pos);
        w.0.push(self.level);
        w.0.extend_from_slice(&self.bytes);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Frame> {
        let mut r = Reader(bytes);
        let pos = r.pos()?;
        let level = r.u8()?;
        Some(Frame {
            pos,
            level,
            bytes: r.0.to_vec(),
        })
    }
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn bool(&mut self, b: bool) {
        self.0.push(u8::from(b));
    }

    fn u16(&mut self, n: u16) {
        self.0.extend_from_slice(&n.to_be_bytes());
    }

    fn u64(&mut self, n: u64) {
        self.0.extend_from_slice(&n.to_be_bytes());
    }

    fn i16(&mut self, n: i16) {
        self.0.extend_from_slice(&n.to_be_bytes());
    }

    fn pos(&mut self, pos: [i32; 3]) {
        for n in pos {
            self.0.extend_from_slice(&n.to_be_bytes());
        }
    }

    fn str(&mut self, s: &str) {
        // Far more than any string here holds, and under u16::MAX bytes.
        let s: String = s.chars().take(4000).collect();
        self.u16(s.len() as u16);
        self.0.extend_from_slice(s.as_bytes());
    }

    fn settings(&mut self, s: &Settings) {
        self.str(&s.url);
        self.u16(s.size);
        for o in s.offset {
            self.i16(o);
        }
        self.0.extend_from_slice(&[
            s.rotation,
            u8::from(s.mirror),
            s.volume,
            s.range,
            u8::from(s.looped),
            s.brightness,
            u8::from(s.lit),
            s.distance,
        ]);
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.0.len() < n {
            return None;
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn bool(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }

    fn i16(&mut self) -> Option<i16> {
        Some(i16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_be_bytes(self.take(8)?.try_into().ok()?))
    }

    fn pos(&mut self) -> Option<[i32; 3]> {
        let mut pos = [0; 3];
        for n in &mut pos {
            *n = i32::from_be_bytes(self.take(4)?.try_into().ok()?);
        }
        Some(pos)
    }

    fn str(&mut self) -> Option<String> {
        let n = self.u16()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }

    fn settings(&mut self) -> Option<Settings> {
        let url = self.str()?;
        if url.chars().count() > MAX_URL {
            return None;
        }
        Some(Settings {
            url,
            size: self.u16()?,
            offset: [self.i16()?, self.i16()?, self.i16()?],
            rotation: self.u8()?,
            mirror: self.bool()?,
            volume: self.u8()?,
            range: self.u8()?,
            looped: self.bool()?,
            brightness: self.u8()?,
            lit: self.bool()?,
            distance: self.u8()?,
        })
    }

    /// `value` when everything was read, none when bytes are left.
    fn end<T>(self, value: T) -> Option<T> {
        self.0.is_empty().then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            url: "https://example.com/é.png".into(),
            offset: [-3, 400, 0],
            mirror: true,
            ..Kind::Projector.defaults()
        }
    }

    #[test]
    fn every_message_reads_back() {
        let state = State {
            pos: [-5, 64, 1_000_000],
            paused: true,
            position: 61_500,
            duration: 3_600_000,
            status: "Chargement…".into(),
        };
        assert_eq!(State::read(&state.write()), Some(state.clone()));
        let open = Open {
            kind: Kind::Tv,
            remote: true,
            settings: settings(),
            state,
        };
        assert_eq!(Open::read(&open.write()), Some(open));
        let save = Save {
            pos: [1, -2, 3],
            settings: settings(),
        };
        assert_eq!(Save::read(&save.write()), Some(save));
        for action in [
            Action::Toggle,
            Action::Restart,
            Action::Seek(-10),
            Action::Seek(300),
            Action::Volume(-10),
            Action::Reload,
        ] {
            let control = Control {
                pos: [7, 8, 9],
                action,
            };
            assert_eq!(Control::read(&control.write()), Some(control));
        }
        let want = Want {
            pos: [0, 0, 0],
            media: u64::MAX,
        };
        assert_eq!(Want::read(&want.write()), Some(want));
        let watch = Watch {
            displays: vec![([1, 2, 3], 0), ([4, 5, 6], 1)],
        };
        assert_eq!(Watch::read(&watch.write()), Some(watch));
        let piece = Piece {
            media: 42,
            index: 1,
            count: 3,
            bytes: vec![9; 10],
        };
        assert_eq!(Piece::read(&piece.write()), Some(piece));
        let frame = Frame {
            pos: [3, 2, 1],
            level: 1,
            bytes: vec![1, 2, 3],
        };
        assert_eq!(Frame::read(&frame.write()), Some(frame));
        let search = Search {
            words: "never gonna give you up".into(),
        };
        assert_eq!(Search::read(&search.write()), Some(search));
        let found = Found {
            words: "lofi".into(),
            tracks: vec![Track {
                title: "Lofi · 1 h".into(),
                url: "https://www.youtube.com/watch?v=abc".into(),
                seconds: 3600,
            }],
            error: String::new(),
        };
        assert_eq!(Found::read(&found.write()), Some(found));
    }

    #[test]
    fn junk_is_refused() {
        let save = Save {
            pos: [1, 2, 3],
            settings: settings(),
        }
        .write();
        assert_eq!(Save::read(&save[..save.len() - 1]), None);
        let mut longer = save.clone();
        longer.push(0);
        assert_eq!(Save::read(&longer), None);
        assert_eq!(Save::read(&[]), None);
        assert_eq!(
            Control::read(&[0; 13]).map(|c| c.action),
            Some(Action::Toggle)
        );
        assert_eq!(Control::read(&[[0; 12].as_slice(), &[9]].concat()), None);
        assert_eq!(Watch::read(&[17]), None, "too many");
        let long = Search {
            words: "a".repeat(MAX_WORDS + 1),
        };
        assert_eq!(Search::read(&long.write()), None);
        let piece = Piece {
            media: 1,
            index: 3,
            count: 3,
            bytes: vec![],
        };
        assert_eq!(Piece::read(&piece.write()), None, "a piece past the count");
        // A link longer than a display keeps.
        let long = Save {
            pos: [0; 3],
            settings: Settings {
                url: "a".repeat(MAX_URL + 1),
                ..settings()
            },
        };
        assert_eq!(Save::read(&long.write()), None);
        // A boolean is 0 or 1.
        let mut bad = State::default().write();
        bad[12] = 2;
        assert_eq!(State::read(&bad), None);
    }
}
