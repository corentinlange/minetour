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
/// Server to client: who the player sees on the map, and who sees them ([`Locate`]).
pub const LOCATE: &str = "smartphone:locate";
/// Server to client: the music app's state ([`Music`]).
pub const MUSIC: &str = "smartphone:music";
/// Client to server: a frame of the phone's camera ([`write_frame`]).
pub const FRAME: &str = "smartphone:frame";
/// Server to client: a frame to show: a call's or the player's video ([`write_video`]).
pub const VIDEO: &str = "smartphone:video";
/// Server to client: a video message's poster, a frame of it ([`write_poster`]).
pub const POSTER: &str = "smartphone:poster";
/// Server to client: how a number dialed that isn't a player's went ([`Dialed`]).
pub const DIALED: &str = "smartphone:dialed";
/// leboncoin's offers and the player's caps ([`Shop`]).
pub const SHOP: &str = "smartphone:shop";
/// Server to client: how other players hold their phones (`pose::write`).
pub const POSE: &str = "smartphone:pose";
/// Server to client: what the phones of the players the player looks at
/// show ([`write_glances`]).
pub const GLANCE: &str = "smartphone:glance";
/// Server to client: whether the player's main hand is the left one (one
/// byte, 1 for the left), as their game told the server: the phone in the
/// hand is drawn on that side.
pub const HAND: &str = "smartphone:hand";
/// Server to client: a voice message's file ([`write_memo`]).
pub const MEMO: &str = "smartphone:memo";
/// Server to client: the voice message being recorded, as it goes
/// ([`MemoLevel`]).
pub const MEMO_LEVEL: &str = "smartphone:memo_level";
/// Server to client: the world the player is in, and their points on its
/// map ([`Points`]).
pub const POINTS: &str = "smartphone:points";

/// Who a message to every player of the server is to: no player's UUID.
pub const GENERAL: u128 = 1;

/// Vanilla's limit for what a client sends on a channel is 32,767 bytes.
pub const CHUNK: usize = 30_000;
/// The largest photo a client may send.
pub const MAX_UPLOAD: usize = 2 << 20;
/// The largest video frame a client may send.
pub const MAX_FRAME: usize = 30_000;

/// What a frame from the phone's camera is for.
pub const FOR_CALL: u8 = 0;
pub const FOR_RECORDING: u8 = 1;
/// Whose a frame to show is.
pub const OF_CALL: u8 = 0;
pub const OF_PLAYER: u8 = 1;
/// A frame of the YouTube video the player plays: `from` is its number,
/// from 0, as it is shown [`crate::video::TUBE_DELAY`] after it comes.
pub const OF_TUBE: u8 = 2;

/// A frame of the phone's camera, for a call or a recording.
pub fn write_frame(purpose: u8, frame: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(frame.len() + 1);
    bytes.push(purpose);
    bytes.extend_from_slice(frame);
    bytes
}

pub fn read_frame(bytes: &[u8]) -> Option<(u8, &[u8])> {
    let (&purpose, frame) = bytes.split_first()?;
    (!frame.is_empty()).then_some((purpose, frame))
}

/// A frame to show: `from`'s in a call ([`OF_CALL`]), or the video the
/// player plays ([`OF_PLAYER`], `from` 0).
pub fn write_video(kind: u8, from: u128, frame: &[u8]) -> Vec<u8> {
    let mut w = Writer::default();
    w.u8(kind);
    w.u128(from);
    w.0.extend_from_slice(frame);
    w.0
}

pub fn read_video(bytes: &[u8]) -> Option<(u8, u128, &[u8])> {
    let mut r = Reader(bytes);
    Some((r.u8()?, r.u128()?, r.0))
}

pub fn write_poster(clip: u32, frame: &[u8]) -> Vec<u8> {
    let mut w = Writer::default();
    w.u32(clip);
    w.0.extend_from_slice(frame);
    w.0
}

pub fn read_poster(bytes: &[u8]) -> Option<(u32, &[u8])> {
    let mut r = Reader(bytes);
    Some((r.u32()?, r.0))
}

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
    /// The gallery, again.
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
    /// Ask this player to share their position.
    Locate(u128),
    /// Share the position with the player who asked, or not.
    LocateAnswer {
        from: u128,
        accept: bool,
    },
    /// Stop seeing this player (`sharing` false), or stop showing them
    /// where the player is (`sharing` true).
    StopLocate {
        who: u128,
        sharing: bool,
    },
    /// Look for music on YouTube.
    MusicSearch(String),
    /// Play a link, or the first track found for a search.
    MusicPlay(String),
    MusicStop,
    /// The same with its video.
    MusicPlayVideo(String),
    /// Pause what plays (true), or play on.
    MusicPause(bool),
    /// 0 to 100.
    MusicVolume(u8),
    /// The player's camera goes to their call (true), or stops.
    CallVideo(bool),
    /// Start a video message to this player: the server records the voice.
    RecordStart(u128),
    /// Stop it, and send it (true) or throw it away.
    RecordStop(bool),
    /// Play the video message with this id.
    PlayClip(u32),
    /// Call the number typed: a player's, or a service's. The server
    /// decides which.
    Dial(String),
    /// The poster of the video message with this id.
    Poster(u32),
    /// leboncoin's offers.
    Shop,
    /// Buy the offer with this id.
    Buy(u32),
    /// Haggle over the offer with this id.
    Haggle(u32),
    /// How the player holds the phone now, for the others to see.
    Pose(crate::pose::Hold),
    /// Start a voice message to this player: the server records the voice.
    MemoStart(u128),
    /// Stop it, and send it (true) or throw it away.
    MemoStop(bool),
    /// The voice message with this id.
    Memo(u32),
    /// Print this photo, `width` x `height` blocks.
    Print {
        photo: u32,
        width: u8,
        height: u8,
    },
    /// What the phone shows now, for the players who look at it.
    Screen(Glance),
    /// Put a point on the player's map: one they set, or one sent to them.
    AddPoint(Place),
    EditPoint {
        id: u32,
        name: String,
        colour: u8,
    },
    RemovePoint(u32),
    /// Send one of the player's points to a player, or to everyone.
    SharePoint {
        id: u32,
        to: u128,
    },
}

/// What a phone held shows, as the players around may see it: the app,
/// and only what anyone near could hear or see anyway.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Glance {
    pub app: u8,
    /// The app's name; the music's title; who is on the call.
    pub title: String,
    /// How far the music or the call is, and how long the music is.
    pub secs: u32,
    pub total: u32,
    pub paused: bool,
}

impl Glance {
    /// The lock screen: the phone put away, or nothing to see.
    pub const LOCKED: u8 = 0;
    pub const HOME: u8 = 1;
    pub const MUSIC: u8 = 2;
    pub const CAMERA: u8 = 3;
    pub const CALL: u8 = 4;
    pub const RINGING: u8 = 5;
    /// An app whose content is the player's own: only its name shows.
    pub const PRIVATE: u8 = 6;

    fn put(&self, w: &mut Writer) {
        w.u8(self.app);
        w.string(&self.title);
        w.u32(self.secs);
        w.u32(self.total);
        w.u8(u8::from(self.paused));
    }

    fn take(r: &mut Reader<'_>) -> Option<Glance> {
        Some(Glance {
            app: r.u8()?,
            title: r.string()?,
            secs: r.u32()?,
            total: r.u32()?,
            paused: r.u8()? != 0,
        })
    }
}

/// The phones a player looks at: each player's entity and what it shows.
pub fn write_glances(glances: &[(u32, Glance)]) -> Vec<u8> {
    let mut w = Writer::default();
    w.u16(glances.len() as u16);
    for (entity, glance) in glances {
        w.u32(*entity);
        glance.put(&mut w);
    }
    w.0
}

pub fn read_glances(bytes: &[u8]) -> Option<Vec<(u32, Glance)>> {
    let mut r = Reader(bytes);
    let count = r.u16()?;
    let mut glances = Vec::new();
    for _ in 0..count {
        glances.push((r.u32()?, Glance::take(&mut r)?));
    }
    r.0.is_empty().then_some(glances)
}

/// The longest number the keypad types.
pub const MAX_DIAL: usize = 4;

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
            Ask::Locate(who) => {
                w.u8(13);
                w.u128(*who);
            }
            Ask::LocateAnswer { from, accept } => {
                w.u8(14);
                w.u128(*from);
                w.u8(u8::from(*accept));
            }
            Ask::StopLocate { who, sharing } => {
                w.u8(15);
                w.u128(*who);
                w.u8(u8::from(*sharing));
            }
            Ask::MusicSearch(query) => {
                w.u8(16);
                w.string(query);
            }
            Ask::MusicPlay(query) => {
                w.u8(17);
                w.string(query);
            }
            Ask::MusicStop => w.u8(18),
            Ask::MusicPlayVideo(query) => {
                w.u8(19);
                w.string(query);
            }
            Ask::MusicPause(paused) => {
                w.u8(20);
                w.u8(u8::from(*paused));
            }
            Ask::MusicVolume(volume) => {
                w.u8(21);
                w.u8(*volume);
            }
            Ask::CallVideo(on) => {
                w.u8(22);
                w.u8(u8::from(*on));
            }
            Ask::RecordStart(to) => {
                w.u8(23);
                w.u128(*to);
            }
            Ask::RecordStop(send) => {
                w.u8(24);
                w.u8(u8::from(*send));
            }
            Ask::PlayClip(id) => {
                w.u8(25);
                w.u32(*id);
            }
            Ask::Dial(number) => {
                w.u8(26);
                w.string(number);
            }
            Ask::Poster(clip) => {
                w.u8(27);
                w.u32(*clip);
            }
            Ask::Shop => w.u8(28),
            Ask::Buy(id) => {
                w.u8(29);
                w.u32(*id);
            }
            Ask::Haggle(id) => {
                w.u8(30);
                w.u32(*id);
            }
            Ask::Pose(hold) => {
                w.u8(31);
                w.u8(hold.byte());
            }
            Ask::MemoStart(to) => {
                w.u8(32);
                w.u128(*to);
            }
            Ask::MemoStop(send) => {
                w.u8(33);
                w.u8(u8::from(*send));
            }
            Ask::Memo(id) => {
                w.u8(34);
                w.u32(*id);
            }
            Ask::Print {
                photo,
                width,
                height,
            } => {
                w.u8(35);
                w.u32(*photo);
                w.u8(*width);
                w.u8(*height);
            }
            Ask::Screen(glance) => {
                w.u8(36);
                glance.put(&mut w);
            }
            Ask::AddPoint(place) => {
                w.u8(37);
                place.put(&mut w);
            }
            Ask::EditPoint { id, name, colour } => {
                w.u8(38);
                w.u32(*id);
                w.string(name);
                w.u8(*colour);
            }
            Ask::RemovePoint(id) => {
                w.u8(39);
                w.u32(*id);
            }
            Ask::SharePoint { id, to } => {
                w.u8(40);
                w.u32(*id);
                w.u128(*to);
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
            13 => Ask::Locate(r.u128()?),
            14 => Ask::LocateAnswer {
                from: r.u128()?,
                accept: r.u8()? != 0,
            },
            15 => Ask::StopLocate {
                who: r.u128()?,
                sharing: r.u8()? != 0,
            },
            16 => Ask::MusicSearch(r.string()?),
            17 => Ask::MusicPlay(r.string()?),
            18 => Ask::MusicStop,
            19 => Ask::MusicPlayVideo(r.string()?),
            20 => Ask::MusicPause(r.u8()? != 0),
            21 => Ask::MusicVolume(r.u8()?.min(100)),
            22 => Ask::CallVideo(r.u8()? != 0),
            23 => Ask::RecordStart(r.u128()?),
            24 => Ask::RecordStop(r.u8()? != 0),
            25 => Ask::PlayClip(r.u32()?),
            26 => {
                let number = r.string()?;
                let digits = number.chars().all(|c| c.is_ascii_digit());
                if number.is_empty() || number.len() > MAX_DIAL || !digits {
                    return None;
                }
                Ask::Dial(number)
            }
            27 => Ask::Poster(r.u32()?),
            28 => Ask::Shop,
            29 => Ask::Buy(r.u32()?),
            30 => Ask::Haggle(r.u32()?),
            31 => Ask::Pose(crate::pose::Hold::from_byte(r.u8()?)?),
            32 => Ask::MemoStart(r.u128()?),
            33 => Ask::MemoStop(r.u8()? != 0),
            34 => Ask::Memo(r.u32()?),
            35 => Ask::Print {
                photo: r.u32()?,
                width: r.u8()?,
                height: r.u8()?,
            },
            36 => Ask::Screen(Glance::take(&mut r)?),
            37 => Ask::AddPoint(Place::take(&mut r)?),
            38 => Ask::EditPoint {
                id: r.u32()?,
                name: r.string()?,
                colour: r.u8()?,
            },
            39 => Ask::RemovePoint(r.u32()?),
            40 => Ask::SharePoint {
                id: r.u32()?,
                to: r.u128()?,
            },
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

/// The player's gallery, newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Album {
    pub photos: Vec<Entry>,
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
        r.0.is_empty().then_some(album)
    }

    pub fn new_photos(&self) -> usize {
        self.photos.iter().filter(|p| p.new).count()
    }
}

/// Voice message `id`, its whole file (`memo::Memo::write`): under
/// vanilla's 1 MiB limit for what a server sends (`memo::MAX_BYTES`).
pub fn write_memo(id: u32, file: &[u8]) -> Vec<u8> {
    let mut w = Writer::default();
    w.u32(id);
    w.0.extend(file);
    w.0
}

pub fn read_memo(bytes: &[u8]) -> Option<(u32, &[u8])> {
    let mut r = Reader(bytes);
    Some((r.u32()?, r.0))
}

/// The voice message being recorded: whether it still is, and how loud the
/// voice came since last time (`memo::loudness`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoLevel {
    pub recording: bool,
    pub level: u8,
}

impl MemoLevel {
    pub const STOPPED: MemoLevel = MemoLevel {
        recording: false,
        level: 0,
    };

    pub fn write(self) -> Vec<u8> {
        vec![u8::from(self.recording), self.level]
    }

    pub fn read(bytes: &[u8]) -> Option<MemoLevel> {
        match bytes {
            [recording, level] => Some(MemoLevel {
                recording: *recording != 0,
                level: *level,
            }),
            _ => None,
        }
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
    /// When they were last on the server, Unix time; 0 when not known,
    /// and always for someone not in the player's contacts.
    pub last_seen: i64,
    /// Not in the contacts, they wrote or were on a call with the player
    /// lately: when last (0 for neither), and whether it was a call.
    pub reached: i64,
    pub called: bool,
}

/// The player's number and the people their phone knows: contacts first,
/// then the others they exchanged messages or calls with; conversations are
/// ordered by `last_sent`. The chat with everyone is one of them, under
/// [`GENERAL`].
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
            w.u8(u8::from(p.online) | u8::from(p.contact) << 1 | u8::from(p.called) << 2);
            w.u16(p.unread);
            w.string(&p.last);
            w.i64(p.last_sent);
            w.i64(p.last_seen);
            w.i64(p.reached);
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
                last_seen: r.i64()?,
                reached: r.i64()?,
                called: flags & 4 != 0,
            });
        }
        r.0.is_empty().then_some(Directory { number, people })
    }

    pub fn unread(&self) -> usize {
        self.people.iter().map(|p| usize::from(p.unread)).sum()
    }

    /// Those to add to the contacts, the latest to call or write first.
    pub fn strangers(&self) -> Vec<&Person> {
        let strangers = self.people.iter().filter(|p| !p.contact && p.reached != 0);
        let mut strangers: Vec<_> = strangers.collect();
        strangers.sort_by_key(|p| std::cmp::Reverse(p.reached));
        strangers
    }

    pub fn person(&self, uuid: u128) -> Option<&Person> {
        self.people.iter().find(|p| p.uuid == uuid)
    }
}

/// A place on the map: only where it is, nothing of the land around.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    /// One of the colours of `ui::POINT_COLOURS`.
    pub colour: u8,
    /// `minecraft:overworld`, ...
    pub dimension: String,
    /// The block: x and z.
    pub at: [i32; 2],
}

impl Place {
    fn put(&self, w: &mut Writer) {
        w.string(&self.name);
        w.u8(self.colour);
        w.string(&self.dimension);
        w.i32(self.at[0]);
        w.i32(self.at[1]);
    }

    fn take(r: &mut Reader<'_>) -> Option<Place> {
        Some(Place {
            name: r.string()?,
            colour: r.u8()?,
            dimension: r.string()?,
            at: [r.i32()?, r.i32()?],
        })
    }
}

/// A point on a player's map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub id: u32,
    pub place: Place,
}

/// The world the player is in, which their phone keeps its map under, and
/// their points in it, in the order they were added.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Points {
    pub world: u128,
    pub points: Vec<Point>,
}

impl Points {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u128(self.world);
        w.u16(self.points.len() as u16);
        for point in &self.points {
            w.u32(point.id);
            point.place.put(&mut w);
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Points> {
        let mut r = Reader(bytes);
        let world = r.u128()?;
        let mut points = Vec::new();
        for _ in 0..r.u16()? {
            points.push(Point {
                id: r.u32()?,
                place: Place::take(&mut r)?,
            });
        }
        r.0.is_empty().then_some(Points { world, points })
    }
}

/// A message in a conversation: a text, a photo, a video or a point.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// Sent by the player, not to them.
    pub mine: bool,
    /// Who sent it, among the messages to everyone; empty elsewhere.
    pub author: String,
    pub sent: i64,
    pub text: String,
    /// The photo sent, 0 for none.
    pub photo: u32,
    /// The video message sent, 0 for none, and how long it lasts (a
    /// voice message's too).
    pub clip: u32,
    pub seconds: u16,
    /// The voice message sent, 0 for none, and its waveform.
    pub memo: u32,
    pub wave: Vec<u8>,
    /// The point sent.
    pub point: Option<Place>,
}

/// The last messages with `with`, or to everyone ([`GENERAL`]), oldest
/// first.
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
            w.string(&line.author);
            w.i64(line.sent);
            w.string(&line.text);
            w.u32(line.photo);
            w.u32(line.clip);
            w.u16(line.seconds);
            w.u32(line.memo);
            w.u8(line.wave.len().min(255) as u8);
            w.0.extend(line.wave.iter().take(255));
            w.u8(u8::from(line.point.is_some()));
            if let Some(place) = &line.point {
                place.put(&mut w);
            }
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
                    author: r.string()?,
                    sent: r.i64()?,
                    text: r.string()?,
                    photo: r.u32()?,
                    clip: r.u32()?,
                    seconds: r.u16()?,
                    memo: r.u32()?,
                    wave: {
                        let len = usize::from(r.u8()?);
                        let wave = r.0.get(..len)?.to_vec();
                        r.0 = &r.0[len..];
                        wave
                    },
                    point: match r.u8()? {
                        0 => None,
                        _ => Some(Place::take(&mut r)?),
                    },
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

/// How a call to a number that isn't a player's went: the service coming,
/// or why not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialed {
    pub number: String,
    /// Who answered ("Police"), or empty: nobody has the number.
    pub name: String,
    pub ok: bool,
    pub text: String,
}

impl Dialed {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.string(&self.number);
        w.string(&self.name);
        w.u8(u8::from(self.ok));
        w.string(&self.text);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Dialed> {
        let mut r = Reader(bytes);
        let dialed = Dialed {
            number: r.string()?,
            name: r.string()?,
            ok: r.u8()? != 0,
            text: r.string()?,
        };
        r.0.is_empty().then_some(dialed)
    }
}

/// One of leboncoin's offers, as the phone shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub id: u32,
    pub name: String,
    /// 0 (Normal) to 4 (Légendaire).
    pub rarity: u8,
    /// 0 (neuf) to 2 (très poqué).
    pub wear: u8,
    pub seller: String,
    pub text: String,
    /// What it costs the player, haggled or not, and its price before.
    pub price: u32,
    pub base: u32,
    /// What the seller said to the player's last haggle.
    pub reply: String,
    pub sold: bool,
    /// The instrument's id for the instruments mod (`trumpet`): its icon.
    pub kind: String,
}

/// leboncoin, for one player.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shop {
    /// The instruments mod is there: things can be bought.
    pub open: bool,
    /// The caps the player has.
    pub caps: u32,
    /// Seconds before new offers.
    pub left: u32,
    pub offers: Vec<Listing>,
}

impl Shop {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u8(u8::from(self.open));
        w.u32(self.caps);
        w.u32(self.left);
        w.u16(self.offers.len() as u16);
        for o in &self.offers {
            w.u32(o.id);
            w.string(&o.name);
            w.u8(o.rarity);
            w.u8(o.wear);
            w.string(&o.seller);
            w.string(&o.text);
            w.u32(o.price);
            w.u32(o.base);
            w.string(&o.reply);
            w.u8(u8::from(o.sold));
            w.string(&o.kind);
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Shop> {
        let mut r = Reader(bytes);
        let mut shop = Shop {
            open: r.u8()? != 0,
            caps: r.u32()?,
            left: r.u32()?,
            offers: Vec::new(),
        };
        for _ in 0..r.u16()? {
            shop.offers.push(Listing {
                id: r.u32()?,
                name: r.string()?,
                rarity: r.u8()?.min(4),
                wear: r.u8()?.min(2),
                seller: r.string()?,
                text: r.string()?,
                price: r.u32()?,
                base: r.u32()?,
                reply: r.string()?,
                sold: r.u8()? != 0,
                kind: r.string()?,
            });
        }
        r.0.is_empty().then_some(shop)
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
    /// Someone asks to see where the player is.
    Locate,
    /// About the music the player plays.
    Music,
    /// A video message.
    Video,
}

/// A notification, with a sound unless it's [`NoticeKind::Info`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    /// Who it's from; 0 for nobody.
    pub from: u128,
    pub title: String,
    pub text: String,
    /// The photo it is about, 0 for none.
    pub photo: u32,
}

impl Notice {
    pub fn info(text: &str) -> Notice {
        Notice {
            kind: NoticeKind::Info,
            from: 0,
            title: "Téléphone".into(),
            text: text.into(),
            photo: 0,
        }
    }

    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u8(self.kind as u8);
        w.u128(self.from);
        w.string(&self.title);
        w.string(&self.text);
        w.u32(self.photo);
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Notice> {
        let mut r = Reader(bytes);
        let kind = match r.u8()? {
            0 => NoticeKind::Text,
            1 => NoticeKind::Photo,
            2 => NoticeKind::MissedCall,
            3 => NoticeKind::Info,
            4 => NoticeKind::Locate,
            5 => NoticeKind::Music,
            6 => NoticeKind::Video,
            _ => return None,
        };
        let notice = Notice {
            kind,
            from: r.u128()?,
            title: r.string()?,
            text: r.string()?,
            photo: r.u32()?,
        };
        r.0.is_empty().then_some(notice)
    }
}

/// Someone else on the player's call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub uuid: u128,
    pub name: String,
    /// Their phone rings: they haven't picked up yet.
    pub ringing: bool,
}

/// The player's call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Call {
    #[default]
    Idle,
    /// `from` is calling the player; `others` are already on that call.
    Ringing {
        from: u128,
        name: String,
        others: Vec<String>,
    },
    /// On a call with `people`, live for `secs` seconds; `secs` is None
    /// while nobody has picked up yet.
    On {
        people: Vec<Peer>,
        secs: Option<u32>,
    },
}

impl Call {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        match self {
            Call::Idle => w.u8(0),
            Call::Ringing { from, name, others } => {
                w.u8(1);
                w.u128(*from);
                w.string(name);
                w.u16(others.len() as u16);
                for other in others {
                    w.string(other);
                }
            }
            Call::On { people, secs } => {
                w.u8(2);
                w.u16(people.len() as u16);
                for peer in people {
                    w.u128(peer.uuid);
                    w.string(&peer.name);
                    w.u8(u8::from(peer.ringing));
                }
                w.u32(secs.map_or(u32::MAX, |s| s.min(u32::MAX - 1)));
            }
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Call> {
        let mut r = Reader(bytes);
        let call = match r.u8()? {
            0 => Call::Idle,
            1 => Call::Ringing {
                from: r.u128()?,
                name: r.string()?,
                others: (0..r.u16()?).map(|_| r.string()).collect::<Option<_>>()?,
            },
            2 => {
                let people = (0..r.u16()?)
                    .map(|_| {
                        Some(Peer {
                            uuid: r.u128()?,
                            name: r.string()?,
                            ringing: r.u8()? != 0,
                        })
                    })
                    .collect::<Option<_>>()?;
                let secs = r.u32()?;
                Call::On {
                    people,
                    secs: (secs != u32::MAX).then_some(secs),
                }
            }
            _ => return None,
        };
        r.0.is_empty().then_some(call)
    }
}

/// Where a player the player follows is.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub uuid: u128,
    pub name: String,
    /// `minecraft:overworld`, ...
    pub dimension: String,
    pub pos: [f64; 3],
}

/// The player's side of the map: who they see, who sees them, and the
/// requests both ways.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Locate {
    pub seeing: Vec<Spot>,
    pub shown_to: Vec<(u128, String)>,
    /// Asked by them to share the player's position.
    pub asked_by: Vec<(u128, String)>,
    /// Asked by the player to share theirs.
    pub asking: Vec<(u128, String)>,
}

impl Locate {
    pub fn is_empty(&self) -> bool {
        self.seeing.is_empty()
            && self.shown_to.is_empty()
            && self.asked_by.is_empty()
            && self.asking.is_empty()
    }

    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.u16(self.seeing.len() as u16);
        for spot in &self.seeing {
            w.u128(spot.uuid);
            w.string(&spot.name);
            w.string(&spot.dimension);
            for v in spot.pos {
                w.f64(v);
            }
        }
        for list in [&self.shown_to, &self.asked_by, &self.asking] {
            w.u16(list.len() as u16);
            for (uuid, name) in list {
                w.u128(*uuid);
                w.string(name);
            }
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Locate> {
        let mut r = Reader(bytes);
        let mut locate = Locate::default();
        for _ in 0..r.u16()? {
            locate.seeing.push(Spot {
                uuid: r.u128()?,
                name: r.string()?,
                dimension: r.string()?,
                pos: [r.f64()?, r.f64()?, r.f64()?],
            });
        }
        for list in [
            &mut locate.shown_to,
            &mut locate.asked_by,
            &mut locate.asking,
        ] {
            for _ in 0..r.u16()? {
                list.push((r.u128()?, r.string()?));
            }
        }
        r.0.is_empty().then_some(locate)
    }
}

/// A track YouTube found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub url: String,
    pub seconds: u32,
}

/// The music app: the last results, what plays, and what the server is
/// doing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Music {
    /// The server can play music (the `voice_server` mod is there).
    pub available: bool,
    /// A search or a track is on its way.
    pub busy: bool,
    /// What went wrong last; empty for nothing.
    pub error: String,
    pub results: Vec<Track>,
    pub playing: Option<Track>,
    pub paused: bool,
    /// What plays has a video, shown in the player.
    pub video: bool,
    /// 0 to 100.
    pub volume: u8,
    /// How far it played when this was sent, in seconds.
    pub elapsed: u32,
}

impl Music {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        let flags = [self.available, self.busy, self.paused, self.video];
        w.u8(flags.iter().rev().fold(0, |f, &on| f << 1 | u8::from(on)));
        w.u8(self.volume);
        w.u32(self.elapsed);
        w.string(&self.error);
        w.u16(self.results.len() as u16);
        for track in self.results.iter().chain(&self.playing) {
            w.string(&track.title);
            w.string(&track.url);
            w.u32(track.seconds);
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Option<Music> {
        let mut r = Reader(bytes);
        let flags = r.u8()?;
        let volume = r.u8()?;
        let elapsed = r.u32()?;
        let error = r.string()?;
        let track = |r: &mut Reader| {
            Some(Track {
                title: r.string()?,
                url: r.string()?,
                seconds: r.u32()?,
            })
        };
        let results = (0..r.u16()?)
            .map(|_| track(&mut r))
            .collect::<Option<_>>()?;
        let playing = if r.0.is_empty() {
            None
        } else {
            Some(track(&mut r)?)
        };
        r.0.is_empty().then_some(Music {
            available: flags & 1 != 0,
            busy: flags & 2 != 0,
            paused: flags & 4 != 0,
            video: flags & 8 != 0,
            volume,
            elapsed,
            error,
            results,
            playing,
        })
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
    fn i32(&mut self, v: i32) {
        self.0.extend(v.to_be_bytes());
    }
    fn i64(&mut self, v: i64) {
        self.0.extend(v.to_be_bytes());
    }
    fn u128(&mut self, v: u128) {
        self.0.extend(v.to_be_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend(v.to_bits().to_be_bytes());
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
    fn i32(&mut self) -> Option<i32> {
        self.take().map(i32::from_be_bytes)
    }
    fn i64(&mut self) -> Option<i64> {
        self.take().map(i64::from_be_bytes)
    }
    fn u128(&mut self) -> Option<u128> {
        self.take().map(u128::from_be_bytes)
    }
    fn f64(&mut self) -> Option<f64> {
        self.take().map(|b| f64::from_bits(u64::from_be_bytes(b)))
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

    fn place() -> Place {
        Place {
            name: "La buvette".into(),
            colour: 2,
            dimension: "minecraft:overworld".into(),
            at: [-1204, 88],
        }
    }

    #[test]
    fn points_round_trip() {
        let points = Points {
            world: 1 << 100,
            points: vec![Point {
                id: 4,
                place: place(),
            }],
        };
        let bytes = points.write();
        assert_eq!(Points::read(&bytes), Some(points));
        assert_eq!(Points::read(&bytes[..bytes.len() - 1]), None);
    }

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
            Ask::Locate(9),
            Ask::LocateAnswer {
                from: 10,
                accept: true,
            },
            Ask::StopLocate {
                who: 11,
                sharing: false,
            },
            Ask::MusicSearch("daft punk".into()),
            Ask::MusicPlay("https://youtu.be/xyz".into()),
            Ask::MusicStop,
            Ask::MusicPlayVideo("chat drôle".into()),
            Ask::MusicPause(true),
            Ask::MusicVolume(70),
            Ask::CallVideo(true),
            Ask::RecordStart(12),
            Ask::RecordStop(false),
            Ask::PlayClip(13),
            Ask::Dial("55".into()),
            Ask::Dial("0420".into()),
            Ask::Poster(14),
            Ask::Shop,
            Ask::Buy(15),
            Ask::Haggle(16),
            Ask::Pose(crate::pose::Hold::Selfie),
            Ask::Pose(crate::pose::Hold::None),
            Ask::MemoStart(17),
            Ask::MemoStop(true),
            Ask::Memo(18),
            Ask::Print {
                photo: 19,
                width: 4,
                height: 3,
            },
            Ask::Screen(Glance {
                app: Glance::MUSIC,
                title: "Ma chanson".into(),
                secs: 20,
                total: 180,
                paused: true,
            }),
            Ask::AddPoint(place()),
            Ask::EditPoint {
                id: 20,
                name: "Chez Mémé".into(),
                colour: 3,
            },
            Ask::RemovePoint(21),
            Ask::SharePoint {
                id: 22,
                to: GENERAL,
            },
        ] {
            assert_eq!(Ask::read(&ask.write()), Some(ask));
        }
        assert_eq!(Ask::read(&[9]), None);
        let glances = vec![
            (5, Glance::default()),
            (
                9,
                Glance {
                    app: Glance::PRIVATE,
                    title: "Messages".into(),
                    ..Glance::default()
                },
            ),
        ];
        assert_eq!(read_glances(&write_glances(&glances)), Some(glances));
        let level = MemoLevel {
            recording: true,
            level: 200,
        };
        assert_eq!(MemoLevel::read(&level.write()), Some(level));
        assert_eq!(read_memo(&write_memo(5, b"abc")), Some((5, &b"abc"[..])));
        assert_eq!(Ask::read(&Ask::Dial("12345".into()).write()), None);
        assert_eq!(Ask::read(&Ask::Dial("1a".into()).write()), None);
        assert_eq!(Ask::read(&Ask::Dial(String::new()).write()), None);
        assert_eq!(Ask::read(&[1, 0, 0]), None);
        assert_eq!(Ask::read(&[0, 0]), None);
    }

    #[test]
    fn shops_round_trip() {
        let shop = Shop {
            open: true,
            caps: 42,
            left: 462,
            offers: vec![Listing {
                id: 3,
                name: "Trompette".into(),
                rarity: 2,
                wear: 1,
                seller: "Mamie Josette".into(),
                text: "Trompette de mon oncle, quelques bosses, sonne encore".into(),
                price: 49,
                base: 54,
                reply: "Allez, parce que c'est toi… −10 %".into(),
                sold: true,
                kind: "trumpet".into(),
            }],
        };
        assert_eq!(Shop::read(&shop.write()), Some(shop));
        assert_eq!(Shop::read(&[1, 0]), None);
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
                    last_seen: 1_797_000_000,
                    ..Person::default()
                },
                Person {
                    uuid: 2,
                    name: "Bob".into(),
                    reached: 1_797_000_100,
                    called: true,
                    ..Person::default()
                },
            ],
        };
        assert_eq!(Directory::read(&directory.write()), Some(directory.clone()));
        let dialed = Dialed {
            number: "55".into(),
            name: "Police".into(),
            ok: true,
            text: "Une patrouille arrive".into(),
        };
        assert_eq!(Dialed::read(&dialed.write()), Some(dialed));
        assert_eq!(directory.unread(), 2);
        let thread = Thread {
            with: 3,
            lines: vec![
                Line {
                    mine: true,
                    sent: 5,
                    text: "ok".into(),
                    ..Line::default()
                },
                Line {
                    mine: false,
                    author: "Léa".into(),
                    sent: 6,
                    photo: 12,
                    ..Line::default()
                },
                Line {
                    sent: 7,
                    clip: 3,
                    seconds: 9,
                    ..Line::default()
                },
                Line {
                    sent: 8,
                    seconds: 12,
                    memo: 4,
                    wave: vec![0, 90, 255],
                    ..Line::default()
                },
                Line {
                    sent: 9,
                    point: Some(place()),
                    ..Line::default()
                },
            ],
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
            kind: NoticeKind::Photo,
            from: 9,
            title: "Alice".into(),
            text: "t'a envoyé une photo".into(),
            photo: 4,
        };
        assert_eq!(Notice::read(&notice.write()), Some(notice));
        assert_eq!(
            Notice::read(&Notice::info("x").write()),
            Some(Notice::info("x"))
        );
        for call in [
            Call::Idle,
            Call::Ringing {
                from: 2,
                name: "B".into(),
                others: vec!["C".into(), "D".into()],
            },
            Call::On {
                people: vec![
                    Peer {
                        uuid: 3,
                        name: "C".into(),
                        ringing: false,
                    },
                    Peer {
                        uuid: 4,
                        name: "D".into(),
                        ringing: true,
                    },
                ],
                secs: Some(61),
            },
            Call::On {
                people: vec![],
                secs: None,
            },
        ] {
            assert_eq!(Call::read(&call.write()), Some(call));
        }
    }

    #[test]
    fn positions_and_music_round_trip() {
        let locate = Locate {
            seeing: vec![Spot {
                uuid: 1,
                name: "Musos".into(),
                dimension: "minecraft:the_nether".into(),
                pos: [-12.5, 64.0, 1e6],
            }],
            shown_to: vec![(2, "Kéro".into())],
            asked_by: vec![(3, "Bob".into())],
            asking: vec![],
        };
        assert_eq!(Locate::read(&locate.write()), Some(locate));
        assert!(Locate::default().is_empty());
        let track = Track {
            title: "Titre".into(),
            url: "https://youtu.be/a".into(),
            seconds: 215,
        };
        for music in [
            Music::default(),
            Music {
                available: true,
                busy: true,
                error: "rien".into(),
                results: vec![track.clone(), track.clone()],
                playing: Some(track),
                paused: true,
                video: true,
                volume: 40,
                elapsed: 75,
            },
        ] {
            assert_eq!(Music::read(&music.write()), Some(music));
        }
    }

    #[test]
    fn frames_round_trip() {
        assert_eq!(
            read_frame(&write_frame(FOR_RECORDING, b"abc")),
            Some((FOR_RECORDING, &b"abc"[..]))
        );
        assert_eq!(read_frame(&[FOR_CALL]), None);
        assert_eq!(
            read_video(&write_video(OF_CALL, 7, b"xy")),
            Some((OF_CALL, 7, &b"xy"[..]))
        );
        assert_eq!(
            read_poster(&write_poster(3, b"frame")),
            Some((3, &b"frame"[..]))
        );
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
