//! What the phones keep, in `smartphone/` beside the world:
//! `photos/<id>.png` for each photo, `clips/<id>.clip` for each video
//! message, `voice/<id>.voice` for each voice message, and `index.json` for
//! who took each photo and who has it, the photos printed, every player's
//! number, contacts and points on the map, the messages, and those to
//! everyone.
use crate::clock;
use crate::json::Json;
use crate::proto::{Entry, GENERAL, Place, Point};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Photo {
    pub id: u32,
    pub author: u128,
    /// Unix time.
    pub taken: i64,
    /// The players it was sent to, in order.
    pub to: Vec<u128>,
}

/// A message: a text, a photo or a video sent, to a player or to
/// everyone ([`GENERAL`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub id: u32,
    pub from: u128,
    pub to: u128,
    /// Unix time.
    pub sent: i64,
    pub text: String,
    /// The photo sent, 0 for none.
    pub photo: u32,
    /// The video message, 0 for none, and how long it lasts (a voice
    /// message's too).
    pub clip: u32,
    pub seconds: u16,
    /// The voice message, 0 for none, and its waveform.
    pub memo: u32,
    pub wave: Vec<u8>,
    /// The point sent, and the world it is in.
    pub point: Option<(u128, Place)>,
}

impl Message {
    fn is_media(&self) -> bool {
        self.photo != 0 || self.clip != 0 || self.memo != 0
    }

    /// Whether `who` sent or received it.
    fn is_for(&self, who: u128) -> bool {
        self.from == who || self.to == who || self.to == GENERAL
    }
}

/// The longest text message, in characters.
pub const MAX_TEXT: usize = 200;
/// The longest name of a point, in characters.
pub const MAX_POINT_NAME: usize = 24;
/// The most points on a player's map.
pub const MAX_POINTS: usize = 64;
/// Messages to everyone kept, and those with a photo, a video or a voice
/// among them: the oldest go first.
pub const GENERAL_KEPT: usize = 100;
pub const GENERAL_MEDIA: usize = 30;
/// How long someone who called or wrote is offered as a contact, in seconds.
const STRANGER: i64 = 7 * 86_400;
/// The most calls with strangers kept for a player.
const MAX_CALLS: usize = 20;

#[derive(Default)]
pub struct Store {
    dir: PathBuf,
    next: u32,
    photos: Vec<Photo>,
    names: BTreeMap<u128, String>,
    /// The players who were given their phone.
    phones: BTreeSet<u128>,
    /// Photos players deleted from their album.
    removed: BTreeSet<(u128, u32)>,
    /// Photos players received and haven't looked at yet.
    unseen: BTreeSet<(u128, u32)>,
    /// Every player's phone number, 0 to 9999.
    numbers: BTreeMap<u128, u16>,
    /// When each player was last on the server (Unix time): when they left,
    /// or came.
    seen: BTreeMap<u128, i64>,
    /// Every player's contacts, in the order they were added.
    contacts: BTreeMap<u128, Vec<u128>>,
    /// The latest calls with people not in a player's contacts: who, and
    /// when (Unix time). One per person, the latest last.
    calls: BTreeMap<u128, Vec<(u128, i64)>>,
    messages: Vec<Message>,
    /// The messages to everyone, kept once for all.
    general: Vec<Message>,
    /// The last message to everyone each player read, or that was there
    /// when they first came.
    general_read: BTreeMap<u128, u32>,
    next_message: u32,
    next_clip: u32,
    next_memo: u32,
    /// Messages players received and haven't read yet.
    unread: BTreeSet<(u128, u32)>,
    /// Photos printed and framed: anyone may see them, on a wall.
    printed: BTreeSet<u32>,
    /// The world the players are in, and every player's points, each with
    /// its world: those of another world wait for it to come back.
    world: u128,
    points: BTreeMap<u128, Vec<(u128, Point)>>,
    next_point: u32,
}

impl Store {
    /// The store in `dir`, empty if it has no index yet.
    pub fn open(dir: &Path) -> io::Result<Store> {
        let mut store = Store {
            dir: dir.to_owned(),
            next: 1,
            next_message: 1,
            next_clip: 1,
            next_memo: 1,
            next_point: 1,
            ..Store::default()
        };
        let text = match fs::read_to_string(dir.join("index.json")) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(store),
            Err(e) => return Err(e),
        };
        let index = Json::parse(&text)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "index.json is not JSON"))?;
        store.read(&index);
        Ok(store)
    }

    fn read(&mut self, index: &Json) {
        let uuid = |v: &Json| v.str().and_then(parse_uuid);
        let id = |v: &Json| v.number().map(|n| n as u32);
        for photo in index.get("photos").map_or(&[][..], Json::array) {
            let (Some(photo_id), Some(author)) = (
                photo.get("id").and_then(id),
                photo.get("author_uuid").and_then(uuid),
            ) else {
                continue;
            };
            let to = photo.get("recipients").map_or(&[][..], Json::array);
            self.photos.push(Photo {
                id: photo_id,
                author,
                taken: photo.get("taken").and_then(Json::number).unwrap_or(0.0) as i64,
                to: to
                    .iter()
                    .filter_map(|r| r.get("uuid").and_then(uuid))
                    .collect(),
            });
            self.next = self.next.max(photo_id + 1);
        }
        for player in index.get("players").map_or(&[][..], Json::array) {
            let Some(who) = player.get("uuid").and_then(uuid) else {
                continue;
            };
            if let Some(name) = player.get("name").and_then(Json::str) {
                self.names.insert(who, name.to_owned());
            }
            if player.get("phone") == Some(&Json::Bool(true)) {
                self.phones.insert(who);
            }
            if let Some(read) = player.get("general_read").and_then(id) {
                self.general_read.insert(who, read);
            }
            if let Some(seen) = player.get("seen").and_then(Json::number) {
                self.seen.insert(who, seen as i64);
            }
            let ids = |key| {
                player
                    .get(key)
                    .map_or(&[][..], Json::array)
                    .iter()
                    .filter_map(id)
            };
            self.removed.extend(ids("removed").map(|n| (who, n)));
            self.unseen.extend(ids("unseen").map(|n| (who, n)));
            self.unread.extend(ids("unread").map(|n| (who, n)));
            if let Some(number) = player.get("number").and_then(id)
                && number < 10_000
                && self.owner(number as u16).is_none()
            {
                self.numbers.insert(who, number as u16);
            }
            let contacts: Vec<u128> = player
                .get("contacts")
                .map_or(&[][..], Json::array)
                .iter()
                .filter_map(uuid)
                .collect();
            if !contacts.is_empty() {
                self.contacts.insert(who, contacts);
            }
            let calls: Vec<(u128, i64)> = player
                .get("calls")
                .map_or(&[][..], Json::array)
                .iter()
                .filter_map(|c| {
                    let when = c.get("when").and_then(Json::number)?;
                    Some((c.get("uuid").and_then(uuid)?, when as i64))
                })
                .collect();
            if !calls.is_empty() {
                self.calls.insert(who, calls);
            }
            let points: Vec<(u128, Point)> = player
                .get("points")
                .map_or(&[][..], Json::array)
                .iter()
                .filter_map(|p| {
                    let (world, place) = read_place(p)?;
                    let id = p.get("id").and_then(id)?;
                    Some((world, Point { id, place }))
                })
                .collect();
            if let Some(last) = points.iter().map(|(_, p)| p.id).max() {
                self.next_point = self.next_point.max(last + 1);
                self.points.insert(who, points);
            }
        }
        let messages = |key| index.get(key).map_or(&[][..], Json::array).iter();
        self.messages
            .extend(messages("messages").filter_map(read_message));
        self.general
            .extend(messages("general").filter_map(read_message));
        // Messages to everyone go with time: their ids are kept apart, not
        // to be given again.
        let next = |key| index.get(key).and_then(id).unwrap_or(1);
        let after = |id: fn(&Message) -> u32| self.all().map(id).max().unwrap_or(0) + 1;
        let next_message = after(|m| m.id).max(next("next_message"));
        let next_clip = after(|m| m.clip).max(next("next_clip"));
        let next_memo = after(|m| m.memo).max(next("next_voice"));
        self.next_message = next_message;
        self.next_clip = next_clip;
        self.next_memo = next_memo;
        self.next_point = self.next_point.max(next("next_point"));
        let printed = index.get("printed").map_or(&[][..], Json::array);
        self.printed.extend(printed.iter().filter_map(id));
        if let Some(next) = index.get("next").and_then(id) {
            self.next = self.next.max(next);
        }
    }

    fn index(&self) -> Json {
        let string = |s: &str| Json::String(s.to_owned());
        let named = |who: u128| {
            Json::Object(vec![
                ("uuid".into(), string(&format_uuid(who))),
                ("name".into(), string(self.name(who))),
            ])
        };
        let photos = self.photos.iter().map(|p| {
            Json::Object(vec![
                ("id".into(), Json::Number(f64::from(p.id))),
                ("file".into(), string(&format!("photos/{}.png", p.id))),
                ("author".into(), string(self.name(p.author))),
                ("author_uuid".into(), string(&format_uuid(p.author))),
                ("date".into(), string(&date(p.taken))),
                ("taken".into(), Json::Number(p.taken as f64)),
                (
                    "recipients".into(),
                    Json::Array(p.to.iter().map(|&r| named(r)).collect()),
                ),
            ])
        });
        let everyone: BTreeSet<u128> = self
            .names
            .keys()
            .chain(&self.phones)
            .chain(self.numbers.keys())
            .chain(self.seen.keys())
            .chain(self.contacts.keys())
            .chain(self.calls.keys())
            .chain(self.points.keys())
            .chain(self.general_read.keys())
            .chain(self.unread.iter().map(|(who, _)| who))
            .chain(self.unseen.iter().map(|(who, _)| who))
            .chain(self.removed.iter().map(|(who, _)| who))
            .copied()
            .collect();
        let players = everyone.into_iter().map(|who| {
            let ids = |set: &BTreeSet<(u128, u32)>| {
                let ids = set.range((who, 0)..=(who, u32::MAX));
                Json::Array(ids.map(|&(_, id)| Json::Number(f64::from(id))).collect())
            };
            let number = self
                .number(who)
                .map_or(Json::Null, |n| Json::Number(f64::from(n)));
            let contacts = self.contacts(who).iter();
            let calls = self.calls.get(&who).into_iter().flatten();
            let calls = calls.map(|&(other, when)| {
                Json::Object(vec![
                    ("uuid".into(), string(&format_uuid(other))),
                    ("when".into(), Json::Number(when as f64)),
                ])
            });
            let read = self
                .general_read
                .get(&who)
                .map_or(Json::Null, |&id| Json::Number(f64::from(id)));
            let seen = self
                .last_seen(who)
                .map_or(Json::Null, |t| Json::Number(t as f64));
            let points = self.points.get(&who).into_iter().flatten();
            let points = points.map(|(world, point)| {
                let mut fields = vec![("id".into(), Json::Number(f64::from(point.id)))];
                fields.extend(write_place(*world, &point.place));
                Json::Object(fields)
            });
            Json::Object(vec![
                ("uuid".into(), string(&format_uuid(who))),
                ("name".into(), string(self.name(who))),
                ("phone".into(), Json::Bool(self.phones.contains(&who))),
                ("number".into(), number),
                ("seen".into(), seen),
                (
                    "contacts".into(),
                    Json::Array(contacts.map(|&c| string(&format_uuid(c))).collect()),
                ),
                ("calls".into(), Json::Array(calls.collect())),
                ("removed".into(), ids(&self.removed)),
                ("unseen".into(), ids(&self.unseen)),
                ("unread".into(), ids(&self.unread)),
                ("general_read".into(), read),
                ("points".into(), Json::Array(points.collect())),
            ])
        });
        let number = |n: u32| Json::Number(f64::from(n));
        let messages = |list: &[Message]| Json::Array(list.iter().map(write_message).collect());
        Json::Object(vec![
            ("next".into(), number(self.next)),
            ("next_message".into(), number(self.next_message)),
            ("next_clip".into(), number(self.next_clip)),
            ("next_voice".into(), number(self.next_memo)),
            ("next_point".into(), number(self.next_point)),
            ("photos".into(), Json::Array(photos.collect())),
            ("players".into(), Json::Array(players.collect())),
            ("messages".into(), messages(&self.messages)),
            ("general".into(), messages(&self.general)),
            (
                "printed".into(),
                Json::Array(
                    self.printed
                        .iter()
                        .map(|&id| Json::Number(f64::from(id)))
                        .collect(),
                ),
            ),
        ])
    }

    /// Writes `index.json`, through a temporary file so a crash never
    /// leaves half of it.
    pub fn save(&self) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let temporary = self.dir.join("index.json.tmp");
        fs::write(&temporary, self.index().write())?;
        fs::rename(temporary, self.dir.join("index.json"))
    }

    pub fn name(&self, who: u128) -> &str {
        self.names.get(&who).map_or("?", String::as_str)
    }

    pub fn set_name(&mut self, who: u128, name: &str) {
        self.names.insert(who, name.to_owned());
    }

    /// Whether `who` was already given a phone; marks them as given one.
    pub fn give_phone(&mut self, who: u128) -> bool {
        self.phones.insert(who)
    }

    /// Keeps a new photo by `author`, in their album: `png` is already
    /// checked. Returns its id.
    pub fn add(&mut self, author: u128, taken: i64, png: &[u8]) -> io::Result<u32> {
        let id = self.next;
        let photos = self.dir.join("photos");
        fs::create_dir_all(&photos)?;
        fs::write(photos.join(format!("{id}.png")), png)?;
        self.next += 1;
        self.photos.push(Photo {
            id,
            author,
            taken,
            to: Vec::new(),
        });
        Ok(id)
    }

    pub fn photo(&self, id: u32) -> Option<&Photo> {
        self.photos.iter().find(|p| p.id == id)
    }

    /// The photo's PNG file.
    pub fn png(&self, id: u32) -> Option<Vec<u8>> {
        fs::read(self.dir.join("photos").join(format!("{id}.png"))).ok()
    }

    /// `who`'s album: the photos they took or received, newest first.
    pub fn album(&self, who: u128) -> Vec<u32> {
        let mut ids: Vec<u32> = self
            .photos
            .iter()
            .filter(|p| p.author == who || p.to.contains(&who))
            .map(|p| p.id)
            .filter(|&id| !self.removed.contains(&(who, id)))
            .collect();
        ids.reverse();
        ids
    }

    /// Puts photo `id` in `to`'s album. False when it's already there.
    pub fn send(&mut self, id: u32, to: u128) -> bool {
        let Some(photo) = self.photos.iter_mut().find(|p| p.id == id) else {
            return false;
        };
        let removed = self.removed.remove(&(to, id));
        if photo.author == to || photo.to.contains(&to) {
            return removed;
        }
        photo.to.push(to);
        self.unseen.insert((to, id));
        true
    }

    /// Takes photo `id` out of `who`'s album. The file stays: the photo is
    /// still in the others'.
    pub fn remove(&mut self, who: u128, id: u32) {
        self.removed.insert((who, id));
        self.unseen.remove(&(who, id));
    }

    pub fn see(&mut self, who: u128, id: u32) {
        self.unseen.remove(&(who, id));
    }

    pub fn is_unseen(&self, who: u128, id: u32) -> bool {
        self.unseen.contains(&(who, id))
    }

    // ---- Numbers and contacts ----

    /// `who` is, or was until now, on the server.
    pub fn seen(&mut self, who: u128, now: i64) {
        self.seen.insert(who, now);
    }

    /// When `who` was last on the server, Unix time.
    pub fn last_seen(&self, who: u128) -> Option<i64> {
        self.seen.get(&who).copied()
    }

    /// The players who have `who` in their contacts.
    pub fn contact_of(&self, who: u128) -> Vec<u128> {
        self.contacts
            .iter()
            .filter(|(_, contacts)| contacts.contains(&who))
            .map(|(&owner, _)| owner)
            .collect()
    }

    pub fn number(&self, who: u128) -> Option<u16> {
        self.numbers.get(&who).copied()
    }

    /// Whose number `number` is.
    pub fn owner(&self, number: u16) -> Option<u128> {
        self.numbers
            .iter()
            .find(|(_, n)| **n == number)
            .map(|(who, _)| *who)
    }

    /// `who`'s number, given one the first time: the first free one
    /// `draw` comes up with (it is asked again while the number is taken,
    /// or `reserved`: a service's). A number a service took since it was
    /// given (a new one in the server's settings, `0000`) is given again.
    pub fn number_for(
        &mut self,
        who: u128,
        mut draw: impl FnMut() -> u16,
        reserved: impl Fn(u16) -> bool,
    ) -> u16 {
        if let Some(number) = self.number(who) {
            if !reserved(number) {
                return number;
            }
            self.numbers.remove(&who);
        }
        let taken: BTreeSet<u16> = self.numbers.values().copied().collect();
        let free = |n: &u16| !taken.contains(n) && !reserved(*n);
        let mut number = draw() % 10_000;
        for _ in 0..100 {
            if free(&number) {
                break;
            }
            number = draw() % 10_000;
        }
        // Bad luck a hundred times over: the first free one.
        if !free(&number) {
            number = (0..10_000).find(free).unwrap_or(0);
        }
        self.numbers.insert(who, number);
        number
    }

    pub fn contacts(&self, who: u128) -> &[u128] {
        self.contacts.get(&who).map_or(&[], Vec::as_slice)
    }

    /// Adds `other` to `who`'s contacts. False when already there.
    pub fn add_contact(&mut self, who: u128, other: u128) -> bool {
        let contacts = self.contacts.entry(who).or_default();
        if other == who || contacts.contains(&other) {
            return false;
        }
        contacts.push(other);
        if let Some(calls) = self.calls.get_mut(&who) {
            calls.retain(|&(c, _)| c != other);
        }
        true
    }

    pub fn remove_contact(&mut self, who: u128, other: u128) {
        if let Some(contacts) = self.contacts.get_mut(&who) {
            contacts.retain(|&c| c != other);
        }
    }

    /// Keeps that `other`, not in `who`'s contacts, was on a call with them
    /// at `now`. False when there is nothing new to keep.
    pub fn called(&mut self, who: u128, other: u128, now: i64) -> bool {
        if other == who || self.contacts(who).contains(&other) {
            return false;
        }
        let calls = self.calls.entry(who).or_default();
        if calls.iter().any(|&(c, when)| c == other && now - when < 60) {
            return false;
        }
        calls.retain(|&(c, when)| c != other && now - when < STRANGER);
        calls.push((other, now));
        if calls.len() > MAX_CALLS {
            calls.remove(0);
        }
        true
    }

    /// The people not in `who`'s contacts who wrote to them or were on a
    /// call with them lately: when last, and whether it was a call.
    pub fn strangers(&self, who: u128, now: i64) -> BTreeMap<u128, (i64, bool)> {
        let calls = self.calls.get(&who).into_iter().flatten();
        let calls = calls.map(|&(other, when)| (other, when, true));
        let wrote = self.messages.iter().filter(|m| m.to == who);
        let wrote = wrote.map(|m| (m.from, m.sent, false));
        let mut strangers = BTreeMap::new();
        for (other, when, call) in calls.chain(wrote) {
            if now - when >= STRANGER || self.contacts(who).contains(&other) {
                continue;
            }
            let last = strangers.entry(other).or_insert((when, call));
            if when > last.0 {
                *last = (when, call);
            }
        }
        strangers
    }

    // ---- Points on the map ----

    /// The world the players are in.
    pub fn world(&self) -> u128 {
        self.world
    }

    pub fn set_world(&mut self, world: u128) {
        self.world = world;
    }

    /// `who`'s points in this world.
    pub fn points(&self, who: u128) -> Vec<Point> {
        let points = self.points.get(&who).into_iter().flatten();
        points
            .filter(|(world, _)| *world == self.world)
            .map(|(_, p)| p.clone())
            .collect()
    }

    /// Puts a point, already checked, on `who`'s map. False when it is full.
    pub fn add_point(&mut self, who: u128, place: Place) -> bool {
        if self.points(who).len() >= MAX_POINTS {
            return false;
        }
        let id = self.next_point;
        self.next_point += 1;
        let points = self.points.entry(who).or_default();
        points.push((self.world, Point { id, place }));
        true
    }

    /// Changes one of `who`'s points. False when they don't have it.
    pub fn edit_point(&mut self, who: u128, id: u32, name: &str, colour: u8) -> bool {
        let points = self.points.get_mut(&who).into_iter().flatten();
        let Some((_, point)) = points.into_iter().find(|(_, p)| p.id == id) else {
            return false;
        };
        point.place.name = name.to_owned();
        point.place.colour = colour;
        true
    }

    pub fn remove_point(&mut self, who: u128, id: u32) {
        if let Some(points) = self.points.get_mut(&who) {
            points.retain(|(_, p)| p.id != id);
        }
    }

    /// Keeps `place` as a message from `from` to `to`.
    pub fn share_point(&mut self, from: u128, to: u128, sent: i64, place: Place) -> u32 {
        self.post(Message {
            from,
            to,
            sent,
            point: Some((self.world, place)),
            ..Message::default()
        })
    }

    // ---- Text messages ----

    /// Whether `from` may write to `to`: everyone, or someone else who has
    /// a phone number, a player of this server.
    pub fn may_write(&self, from: u128, to: u128) -> bool {
        to == GENERAL || (to != from && self.number(to).is_some())
    }

    fn all(&self) -> impl Iterator<Item = &Message> {
        self.messages.iter().chain(&self.general)
    }

    /// Keeps a message, unread by whom it is to, under a new id.
    fn post(&mut self, message: Message) -> u32 {
        let id = self.next_message;
        self.next_message += 1;
        let message = Message { id, ..message };
        if message.to == GENERAL {
            self.general.push(message);
            self.trim_general();
        } else {
            self.unread.insert((message.to, id));
            self.messages.push(message);
        }
        id
    }

    /// Lets the oldest messages to everyone go, over [`GENERAL_KEPT`] or
    /// [`GENERAL_MEDIA`], with their files.
    fn trim_general(&mut self) {
        loop {
            let media = self.general.iter().filter(|m| m.is_media()).count();
            let old = if media > GENERAL_MEDIA {
                self.general.iter().position(Message::is_media)
            } else {
                (self.general.len() > GENERAL_KEPT).then_some(0)
            };
            let Some(old) = old else {
                return;
            };
            let gone = self.general.remove(old);
            if gone.clip != 0 {
                self.delete(&format!("clips/{}.clip", gone.clip));
            }
            if gone.memo != 0 {
                self.delete(&format!("voice/{}.voice", gone.memo));
            }
            if gone.photo != 0 {
                self.forget_photo(gone.photo);
            }
        }
    }

    /// Deletes photo `id` if it shows nowhere any more: no gallery, no
    /// conversation, no wall.
    fn forget_photo(&mut self, id: u32) {
        let Some(photo) = self.photo(id) else {
            return;
        };
        let in_gallery = |who: &u128| !self.removed.contains(&(*who, id));
        if in_gallery(&photo.author)
            || photo.to.iter().any(in_gallery)
            || self.printed.contains(&id)
            || self.all().any(|m| m.photo == id)
        {
            return;
        }
        self.photos.retain(|p| p.id != id);
        self.removed.retain(|(_, photo)| *photo != id);
        self.delete(&format!("photos/{id}.png"));
    }

    fn delete(&self, file: &str) {
        if let Err(e) = fs::remove_file(self.dir.join(file)) {
            log::warn!("smartphone: deleting {file}: {e}");
        }
    }

    /// Keeps a text message. Its id.
    pub fn text(&mut self, from: u128, to: u128, sent: i64, text: &str) -> u32 {
        self.post(Message {
            from,
            to,
            sent,
            text: clean_text(text),
            ..Message::default()
        })
    }

    /// Keeps a video message from `from` to `to`: `file` is already
    /// checked. Its clip's id.
    pub fn clip(
        &mut self,
        from: u128,
        to: u128,
        sent: i64,
        seconds: u16,
        file: &[u8],
    ) -> io::Result<u32> {
        let clip = self.next_clip;
        let clips = self.dir.join("clips");
        fs::create_dir_all(&clips)?;
        fs::write(clips.join(format!("{clip}.clip")), file)?;
        self.next_clip += 1;
        self.post(Message {
            from,
            to,
            sent,
            clip,
            seconds,
            ..Message::default()
        });
        Ok(clip)
    }

    /// A video message's file, for `who` if they sent or received it.
    pub fn clip_file(&self, who: u128, clip: u32) -> Option<Vec<u8>> {
        let theirs = self
            .all()
            .any(|m| m.clip == clip && clip != 0 && m.is_for(who));
        if !theirs {
            return None;
        }
        fs::read(self.dir.join("clips").join(format!("{clip}.clip"))).ok()
    }

    /// Keeps a voice message from `from` to `to`: `file` is already
    /// checked. Its id.
    pub fn memo(
        &mut self,
        from: u128,
        to: u128,
        sent: i64,
        seconds: u16,
        wave: Vec<u8>,
        file: &[u8],
    ) -> io::Result<u32> {
        let memo = self.next_memo;
        let dir = self.dir.join("voice");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(format!("{memo}.voice")), file)?;
        self.next_memo += 1;
        self.post(Message {
            from,
            to,
            sent,
            seconds,
            memo,
            wave,
            ..Message::default()
        });
        Ok(memo)
    }

    /// A voice message's file, for `who` if they sent or received it.
    pub fn memo_file(&self, who: u128, memo: u32) -> Option<Vec<u8>> {
        let theirs = self
            .all()
            .any(|m| m.memo == memo && memo != 0 && m.is_for(who));
        if !theirs {
            return None;
        }
        fs::read(self.dir.join("voice").join(format!("{memo}.voice"))).ok()
    }

    /// Photo `id` is printed: anyone may see it from now on.
    pub fn print(&mut self, id: u32) -> bool {
        self.printed.insert(id)
    }

    /// Who sent a video message.
    pub fn clip_author(&self, clip: u32) -> Option<u128> {
        self.all()
            .find(|m| m.clip == clip && clip != 0)
            .map(|m| m.from)
    }

    /// `from` sends their photo to `to`: a message in their conversation,
    /// unread by `to`, and the photo in `to`'s gallery. It counts once, as
    /// a message: not also as a new photo in the gallery. Sent to everyone,
    /// it goes in nobody's gallery.
    pub fn share(&mut self, from: u128, to: u128, sent: i64, photo: u32) -> u32 {
        if to != GENERAL {
            self.send(photo, to);
            self.unseen.remove(&(to, photo));
        }
        self.post(Message {
            from,
            to,
            sent,
            photo,
            ..Message::default()
        })
    }

    /// The last `count` messages between `a` and `b`, or to everyone when
    /// `b` is [`GENERAL`], oldest first.
    pub fn thread(&self, a: u128, b: u128, count: usize) -> Vec<&Message> {
        if b == GENERAL {
            let skipped = self.general.len().saturating_sub(count);
            return self.general[skipped..].iter().collect();
        }
        let mut thread: Vec<&Message> = self
            .messages
            .iter()
            .rev()
            .filter(|m| (m.from == a && m.to == b) || (m.from == b && m.to == a))
            .take(count)
            .collect();
        thread.reverse();
        thread
    }

    /// Who `who` exchanged messages with, the latest conversation first.
    pub fn conversations(&self, who: u128) -> Vec<u128> {
        let mut seen = BTreeSet::new();
        self.messages
            .iter()
            .rev()
            .filter_map(|m| match (m.from == who, m.to == who) {
                (true, _) => Some(m.to),
                (_, true) => Some(m.from),
                _ => None,
            })
            .filter(|&other| seen.insert(other))
            .collect()
    }

    /// Messages from `from` that `who` hasn't read.
    pub fn unread_from(&self, who: u128, from: u128) -> usize {
        if from == GENERAL {
            let read = self.general_read.get(&who).copied().unwrap_or(0);
            let new = |m: &&Message| m.id > read && m.from != who;
            return self.general.iter().filter(new).count();
        }
        self.unread
            .range((who, 0)..=(who, u32::MAX))
            .filter(|(_, id)| self.messages.iter().any(|m| m.id == *id && m.from == from))
            .count()
    }

    /// `who` is on the server: the first time, what everyone said before
    /// isn't unread.
    pub fn meet_general(&mut self, who: u128) {
        let last = self.next_message - 1;
        self.general_read.entry(who).or_insert(last);
    }

    /// `who` read their conversation with `with`, and saw the photos in
    /// it. False when nothing changed.
    pub fn mark_read(&mut self, who: u128, with: u128) -> bool {
        if with == GENERAL {
            let unread = self.unread_from(who, GENERAL) > 0;
            self.general_read.insert(who, self.next_message - 1);
            return unread;
        }
        let ids: Vec<(u32, u32)> = self
            .messages
            .iter()
            .filter(|m| m.from == with && m.to == who)
            .map(|m| (m.id, m.photo))
            .collect();
        let mut changed = false;
        for (id, photo) in ids {
            changed |= self.unread.remove(&(who, id));
            changed |= self.unseen.remove(&(who, photo));
        }
        changed
    }

    /// Whether `who` may see photo `id`: they took it, or it was sent to
    /// them, even if they took it out of their gallery since; or it was
    /// printed, and hangs on a wall for all to see, or sent to everyone.
    pub fn may_see(&self, who: u128, id: u32) -> bool {
        self.photo(id)
            .is_some_and(|p| p.author == who || p.to.contains(&who))
            || (self.printed.contains(&id) && self.photo(id).is_some())
            || (id != 0 && self.general.iter().any(|m| m.photo == id))
    }

    /// `who`'s album as their phone shows it.
    pub fn entries(&self, who: u128) -> Vec<Entry> {
        self.album(who)
            .into_iter()
            .filter_map(|id| self.photo(id))
            .map(|photo| Entry {
                id: photo.id,
                taken: photo.taken,
                author: self.name(photo.author).to_owned(),
                new: self.is_unseen(who, photo.id),
                sent_to: if photo.author == who {
                    photo.to.iter().map(|&p| self.name(p).to_owned()).collect()
                } else {
                    Vec::new()
                },
            })
            .collect()
    }
}

fn read_message(message: &Json) -> Option<Message> {
    let number = |key| message.get(key).and_then(Json::number).unwrap_or(0.0);
    let uuid = |key| message.get(key).and_then(Json::str).and_then(parse_uuid);
    Some(Message {
        id: message.get("id")?.number()? as u32,
        from: uuid("from")?,
        to: uuid("to")?,
        sent: number("sent") as i64,
        text: message.get("text")?.str()?.to_owned(),
        photo: number("photo") as u32,
        clip: number("clip") as u32,
        seconds: number("seconds") as u16,
        memo: number("voice") as u32,
        wave: message
            .get("wave")
            .and_then(Json::str)
            .map(from_hex)
            .unwrap_or_default(),
        point: message.get("point").and_then(read_place),
    })
}

fn read_place(place: &Json) -> Option<(u128, Place)> {
    let number = |key| place.get(key).and_then(Json::number);
    let text = |key| place.get(key).and_then(Json::str);
    let place = Place {
        name: text("name")?.to_owned(),
        colour: number("colour")? as u8,
        dimension: text("dimension")?.to_owned(),
        at: [number("x")? as i32, number("z")? as i32],
    };
    Some((text("world").and_then(parse_uuid)?, place))
}

fn write_place(world: u128, place: &Place) -> Vec<(String, Json)> {
    let string = |s: &str| Json::String(s.to_owned());
    vec![
        ("name".into(), string(&place.name)),
        ("colour".into(), Json::Number(f64::from(place.colour))),
        ("dimension".into(), string(&place.dimension)),
        ("x".into(), Json::Number(f64::from(place.at[0]))),
        ("z".into(), Json::Number(f64::from(place.at[1]))),
        ("world".into(), string(&format_uuid(world))),
    ]
}

fn write_message(m: &Message) -> Json {
    let string = |s: &str| Json::String(s.to_owned());
    let number = |n: u32| Json::Number(f64::from(n));
    let mut fields = vec![
        ("id".into(), number(m.id)),
        ("from".into(), string(&format_uuid(m.from))),
        ("to".into(), string(&format_uuid(m.to))),
        ("sent".into(), Json::Number(m.sent as f64)),
        ("text".into(), string(&m.text)),
    ];
    if m.photo != 0 {
        fields.push(("photo".into(), number(m.photo)));
    }
    if m.clip != 0 {
        fields.push(("clip".into(), number(m.clip)));
        fields.push(("seconds".into(), number(m.seconds.into())));
    }
    if m.memo != 0 {
        fields.push(("voice".into(), number(m.memo)));
        fields.push(("seconds".into(), number(m.seconds.into())));
        fields.push(("wave".into(), string(&to_hex(&m.wave))));
    }
    if let Some((world, place)) = &m.point {
        let place = Json::Object(write_place(*world, place));
        fields.push(("point".into(), place));
    }
    Json::Object(fields)
}

/// Bytes as hexadecimal digits, as a waveform is kept in `index.json`.
fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .filter_map(|i| u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok())
        .collect()
}

/// A message as it is kept: one line, no control characters, at most
/// [`MAX_TEXT`] characters.
pub fn clean_text(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_TEXT)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// A point's name as it is kept: plain text on one line, at most
/// [`MAX_POINT_NAME`] characters.
pub fn clean_point_name(name: &str) -> String {
    let name = name.replace('§', "");
    let name: String = clean_text(&name).chars().take(MAX_POINT_NAME).collect();
    match name.trim() {
        "" => "Coin sans nom".into(),
        name => name.to_owned(),
    }
}

/// `2026-12-12 21:04`, French time.
fn date(secs: i64) -> String {
    let t = clock::local(secs);
    format!(
        "{}-{:02}-{:02} {:02}:{:02}",
        t.year, t.month, t.day, t.hour, t.minute
    )
}

pub fn format_uuid(uuid: u128) -> String {
    let hex = format!("{uuid:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

pub fn parse_uuid(text: &str) -> Option<u128> {
    let hex: String = text.chars().filter(|&c| c != '-').collect();
    if hex.len() != 32 {
        return None;
    }
    u128::from_str_radix(&hex, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("smartphone-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn new_photos(store: &Store, who: u128) -> usize {
        store.entries(who).iter().filter(|e| e.new).count()
    }

    const ALICE: u128 = 0xa11ce;
    const BOB: u128 = 0xb0b;

    #[test]
    fn uuids_round_trip() {
        let uuid = 0x0123_4567_89ab_cdef_0011_2233_4455_6677;
        let text = format_uuid(uuid);
        assert_eq!(text, "01234567-89ab-cdef-0011-223344556677");
        assert_eq!(parse_uuid(&text), Some(uuid));
        assert_eq!(parse_uuid("nope"), None);
    }

    #[test]
    fn albums_follow_photos_sent_and_removed() {
        let dir = scratch("albums");
        let mut store = Store::open(&dir).unwrap();
        store.set_name(ALICE, "Alice");
        let pixels = b"png".to_vec();
        let first = store.add(ALICE, 0, &pixels).unwrap();
        let second = store.add(ALICE, 60, &pixels).unwrap();
        assert_eq!(store.album(ALICE), [second, first]);
        assert!(store.album(BOB).is_empty());

        assert!(store.send(first, BOB));
        assert!(!store.send(first, BOB));
        assert!(!store.send(first, ALICE));
        assert_eq!(store.album(BOB), [first]);
        assert_eq!(new_photos(&store, BOB), 1);
        store.see(BOB, first);
        assert_eq!(new_photos(&store, BOB), 0);

        store.remove(BOB, first);
        assert!(store.album(BOB).is_empty());
        assert_eq!(store.album(ALICE).len(), 2);
        // Sent again, it comes back.
        assert!(store.send(first, BOB));
        assert_eq!(store.album(BOB), [first]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn everything_survives_a_restart() {
        let dir = scratch("restart");
        let mut store = Store::open(&dir).unwrap();
        store.set_name(ALICE, "Alice");
        store.set_name(BOB, "Bob \"B\"");
        assert!(store.give_phone(ALICE));
        assert!(!store.give_phone(ALICE));
        let pixels = b"\x89PNG...".to_vec();
        let id = store.add(ALICE, 1_797_105_840, &pixels).unwrap();
        store.send(id, BOB);
        store.save().unwrap();

        let mut store = Store::open(&dir).unwrap();
        assert_eq!(store.album(BOB), [id]);
        assert_eq!(new_photos(&store, BOB), 1);
        assert!(!store.give_phone(ALICE));
        assert_eq!(store.name(BOB), "Bob \"B\"");
        assert_eq!(store.png(id), Some(pixels));
        let entries = store.entries(ALICE);
        assert_eq!(entries[0].sent_to, ["Bob \"B\""]);
        assert_eq!(store.entries(BOB)[0].author, "Alice");
        assert!(store.entries(BOB)[0].new);
        let index = fs::read_to_string(dir.join("index.json")).unwrap();
        assert!(index.contains("\"file\": \"photos/1.png\""));
        assert!(index.contains("\"date\": \"2026-12-12 21:04\""));

        assert_eq!(store.add(BOB, 0, b"png").unwrap(), id + 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn numbers_are_unique_and_kept() {
        let dir = scratch("numbers");
        let mut store = Store::open(&dir).unwrap();
        let none = |_: u16| false;
        // A die that always says 42: the second player can't have it.
        let first = store.number_for(ALICE, || 42, none);
        assert_eq!(first, 42);
        assert_eq!(store.number_for(ALICE, || 7, none), 42);
        // 6139 is a service's (a fake one here): skipped too.
        let band = |n: u16| n == 6139;
        let mut rolls = [42, 6139, 42, 1234].into_iter();
        let second = store.number_for(BOB, || rolls.next().unwrap_or(5), band);
        assert_eq!(second, 1234);
        // Only taken or reserved numbers drawn: the first free one.
        let third = store.number_for(0xc0ffee, || 6139, |n| n == 0 || n == 6139);
        assert_eq!(third, 1);
        assert_eq!(store.owner(1234), Some(BOB));
        assert_eq!(store.owner(9), None);
        // A service now has Alice's number (0042, as `0000` could be): she
        // gets a new one, and nobody has it any more.
        let now_a_service = |n: u16| n == 42;
        let renumbered = store.number_for(ALICE, || 49, now_a_service);
        assert_eq!(renumbered, 49);
        assert_eq!(store.owner(42), None);
        assert_eq!(store.number_for(ALICE, || 3, now_a_service), 49);
        store.save().unwrap();
        let store = Store::open(&dir).unwrap();
        assert_eq!(
            (store.number(ALICE), store.number(BOB)),
            (Some(49), Some(1234))
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn contacts_and_messages_survive_a_restart() {
        let dir = scratch("messages");
        let mut store = Store::open(&dir).unwrap();
        assert!(store.add_contact(ALICE, BOB));
        assert!(!store.add_contact(ALICE, BOB));
        assert!(!store.add_contact(ALICE, ALICE));
        store.text(ALICE, BOB, 10, "salut\nça va ?");
        store.text(BOB, ALICE, 20, "oui");
        store.text(ALICE, BOB, 30, "cool");
        assert_eq!(store.unread_from(BOB, ALICE), 2);
        assert_eq!(store.unread_from(ALICE, BOB), 1);
        store.seen(BOB, 1_797_000_000);
        store.save().unwrap();

        let mut store = Store::open(&dir).unwrap();
        assert_eq!(store.contacts(ALICE), [BOB]);
        assert_eq!(store.contact_of(BOB), [ALICE]);
        assert!(store.contact_of(ALICE).is_empty());
        assert_eq!(store.last_seen(BOB), Some(1_797_000_000));
        assert_eq!(store.last_seen(ALICE), None);
        assert!(store.contacts(BOB).is_empty());
        let thread: Vec<&str> = store
            .thread(BOB, ALICE, 10)
            .iter()
            .map(|m| m.text.as_str())
            .collect();
        assert_eq!(thread, ["salut ça va ?", "oui", "cool"]);
        assert_eq!(store.thread(ALICE, BOB, 1)[0].text, "cool");
        assert_eq!(store.conversations(BOB), [ALICE]);
        assert!(store.mark_read(BOB, ALICE));
        assert!(!store.mark_read(BOB, ALICE));
        assert_eq!(store.unread_from(BOB, ALICE), 0);
        assert_eq!(store.unread_from(ALICE, BOB), 1);
        store.remove_contact(ALICE, BOB);
        assert!(store.contacts(ALICE).is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn strangers_called_or_wrote_lately() {
        let dir = scratch("strangers");
        let mut store = Store::open(&dir).unwrap();
        store.text(BOB, ALICE, 1000, "salut");
        assert!(store.called(ALICE, BOB, 1100));
        assert!(!store.called(ALICE, BOB, 1130), "the same call");
        assert!(!store.called(ALICE, ALICE, 1130));
        store.save().unwrap();

        let mut store = Store::open(&dir).unwrap();
        assert_eq!(store.strangers(ALICE, 1200)[&BOB], (1100, true));
        store.text(BOB, ALICE, 1300, "tu fais quoi ?");
        assert_eq!(store.strangers(ALICE, 1400)[&BOB], (1300, false));
        // Who wrote is no stranger's business, nor what is old.
        assert!(store.strangers(BOB, 1400).is_empty());
        assert!(store.strangers(ALICE, 1300 + STRANGER).is_empty());
        assert!(store.add_contact(ALICE, BOB));
        assert!(store.strangers(ALICE, 1400).is_empty());
        assert!(!store.called(ALICE, BOB, 5000), "a contact already");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn photos_sent_show_in_the_conversation() {
        let dir = scratch("photo-messages");
        let mut store = Store::open(&dir).unwrap();
        let id = store.add(ALICE, 0, b"png").unwrap();
        store.share(ALICE, BOB, 5, id);
        // An unread message in the conversation, not a new photo in the
        // gallery: counted once.
        assert_eq!(store.unread_from(BOB, ALICE), 1);
        assert!(!store.is_unseen(BOB, id));
        assert!(store.album(BOB).contains(&id));
        store.save().unwrap();

        let mut store = Store::open(&dir).unwrap();
        // In the conversation, for the one who sent it and the one who got it.
        for (me, them) in [(ALICE, BOB), (BOB, ALICE)] {
            let thread = store.thread(me, them, 10);
            assert_eq!(thread.len(), 1);
            assert_eq!((thread[0].from, thread[0].photo), (ALICE, id));
            assert_eq!(store.conversations(me), [them]);
        }
        assert_eq!(store.unread_from(BOB, ALICE), 1);
        // Reading the conversation reads it.
        assert!(store.mark_read(BOB, ALICE));
        assert_eq!(store.unread_from(BOB, ALICE), 0);
        // Taken out of the gallery, it can still be shown in the conversation.
        store.remove(BOB, id);
        assert!(store.may_see(BOB, id));
        assert!(!store.may_see(0xdead, id));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn video_messages_are_kept_for_the_two_of_them() {
        let dir = scratch("clips");
        let mut store = Store::open(&dir).unwrap();
        let clip = store.clip(ALICE, BOB, 10, 7, b"clip").unwrap();
        assert_eq!(store.clip(BOB, ALICE, 11, 2, b"other").unwrap(), clip + 1);
        assert_eq!(store.unread_from(BOB, ALICE), 1);
        store.save().unwrap();

        let mut store = Store::open(&dir).unwrap();
        let line = store.thread(ALICE, BOB, 2)[0].clone();
        assert_eq!((line.clip, line.seconds, line.from), (clip, 7, ALICE));
        assert_eq!(store.clip_file(BOB, clip).as_deref(), Some(&b"clip"[..]));
        assert_eq!(store.clip_file(3, clip), None);
        assert_eq!(store.clip_author(clip), Some(ALICE));
        // Ids go on after a restart.
        assert_eq!(store.clip(ALICE, BOB, 12, 1, b"x").unwrap(), clip + 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn voice_messages_are_kept_for_the_two_of_them() {
        let dir = scratch("voice");
        let mut store = Store::open(&dir).unwrap();
        let memo = store
            .memo(ALICE, BOB, 10, 12, vec![0, 128, 255], b"v")
            .unwrap();
        assert_eq!(store.unread_from(BOB, ALICE), 1);
        store.save().unwrap();

        let mut store = Store::open(&dir).unwrap();
        let line = store.thread(ALICE, BOB, 1)[0].clone();
        assert_eq!((line.memo, line.seconds, line.from), (memo, 12, ALICE));
        assert_eq!(line.wave, [0, 128, 255]);
        assert_eq!(store.memo_file(BOB, memo).as_deref(), Some(&b"v"[..]));
        assert_eq!(store.memo_file(3, memo), None);
        assert_eq!(
            store.memo(BOB, ALICE, 11, 1, Vec::new(), b"w").unwrap(),
            memo + 1
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_printed_photo_is_for_everyone_to_see() {
        let dir = scratch("printed");
        let mut store = Store::open(&dir).unwrap();
        let id = store.add(ALICE, 1, b"png").unwrap();
        assert!(!store.may_see(BOB, id));
        assert!(store.print(id));
        assert!(!store.print(id));
        store.save().unwrap();
        let store = Store::open(&dir).unwrap();
        assert!(store.may_see(BOB, id));
        assert!(!store.may_see(BOB, id + 1));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn messages_to_everyone_are_kept_once_and_read_by_all() {
        let dir = scratch("general");
        let mut store = Store::open(&dir).unwrap();
        store.meet_general(ALICE);
        store.text(ALICE, GENERAL, 10, "salut");
        store.text(BOB, GENERAL, 20, "yo");
        // Bob comes for the first time now: nothing is new to him.
        store.meet_general(BOB);
        assert_eq!(store.unread_from(ALICE, GENERAL), 1, "not her own");
        assert_eq!(store.unread_from(BOB, GENERAL), 0);
        store.text(ALICE, GENERAL, 30, "ça va ?");
        store.meet_general(BOB);
        assert_eq!(store.unread_from(BOB, GENERAL), 1);
        store.save().unwrap();

        let mut store = Store::open(&dir).unwrap();
        let said: Vec<(u128, &str)> = store
            .thread(BOB, GENERAL, 2)
            .iter()
            .map(|m| (m.from, m.text.as_str()))
            .collect();
        assert_eq!(said, [(BOB, "yo"), (ALICE, "ça va ?")]);
        assert_eq!(store.unread_from(BOB, GENERAL), 1);
        assert!(store.mark_read(BOB, GENERAL));
        assert!(!store.mark_read(BOB, GENERAL));
        assert_eq!(store.unread_from(ALICE, GENERAL), 1);
        // It makes no conversation between them, nor anyone to add.
        assert!(store.conversations(ALICE).is_empty());
        assert!(store.thread(ALICE, BOB, 10).is_empty());
        assert!(store.strangers(ALICE, 40).is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn who_may_write_to_whom() {
        let mut store = Store::default();
        assert!(store.may_write(ALICE, GENERAL));
        assert!(!store.may_write(ALICE, BOB), "no such player");
        store.number_for(BOB, || 42, |_| false);
        assert!(store.may_write(ALICE, BOB));
        assert!(!store.may_write(BOB, BOB));
    }

    #[test]
    fn what_is_sent_to_everyone_is_for_all_to_see_and_in_no_gallery() {
        let dir = scratch("general-media");
        let mut store = Store::open(&dir).unwrap();
        let photo = store.add(ALICE, 0, b"png").unwrap();
        assert!(!store.may_see(BOB, photo));
        store.share(ALICE, GENERAL, 5, photo);
        let clip = store.clip(ALICE, GENERAL, 6, 3, b"clip").unwrap();
        let memo = store.memo(ALICE, GENERAL, 7, 3, vec![1], b"voice").unwrap();
        assert!(store.may_see(BOB, photo));
        assert!(!store.may_see(BOB, 0));
        assert!(store.album(BOB).is_empty());
        assert_eq!(store.clip_file(BOB, clip).as_deref(), Some(&b"clip"[..]));
        assert_eq!(store.clip_author(clip), Some(ALICE));
        assert_eq!(store.memo_file(BOB, memo).as_deref(), Some(&b"voice"[..]));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_oldest_messages_to_everyone_go_with_their_files() {
        let dir = scratch("general-limits");
        let mut store = Store::open(&dir).unwrap();
        let kept = store.add(ALICE, 0, b"png").unwrap();
        let deleted = store.add(ALICE, 0, b"png").unwrap();
        let private = store.add(ALICE, 0, b"png").unwrap();
        store.share(ALICE, BOB, 1, private);
        for photo in [kept, deleted, private] {
            store.share(ALICE, GENERAL, 1, photo);
        }
        for (who, photo) in [(ALICE, deleted), (ALICE, private), (BOB, private)] {
            store.remove(who, photo);
        }
        assert!(store.may_see(BOB, deleted), "still in the conversation");
        let memo = store.memo(ALICE, GENERAL, 2, 1, vec![], b"v").unwrap();
        store.text(ALICE, GENERAL, 2, "un texte");
        let clips: Vec<u32> = (0..GENERAL_MEDIA)
            .map(|_| store.clip(BOB, GENERAL, 3, 1, b"clip").unwrap())
            .collect();
        // The photos and the voice made room for the videos, not the text.
        let general = store.thread(BOB, GENERAL, usize::MAX);
        assert_eq!(general.len(), GENERAL_MEDIA + 1);
        assert_eq!(general[0].text, "un texte");
        assert!(store.png(kept).is_some(), "in Alice's gallery");
        assert!(store.png(private).is_some(), "in their conversation");
        assert!(store.png(deleted).is_none());
        assert!(store.photo(deleted).is_none());
        assert!(!store.may_see(BOB, kept));
        assert!(!dir.join(format!("voice/{memo}.voice")).exists());

        for i in 0..GENERAL_KEPT {
            store.text(BOB, GENERAL, 4, &i.to_string());
        }
        let general = store.thread(BOB, GENERAL, usize::MAX);
        assert_eq!(general.len(), GENERAL_KEPT);
        assert_eq!(general[0].text, "0");
        assert_eq!(fs::read_dir(dir.join("clips")).unwrap().count(), 0);
        store.save().unwrap();

        // The ids of what is gone aren't given again: phones keep posters
        // and voices by their ids.
        let mut store = Store::open(&dir).unwrap();
        let last = clips[GENERAL_MEDIA - 1];
        assert_eq!(store.clip(BOB, ALICE, 5, 1, b"x").unwrap(), last + 1);
        assert_eq!(
            store.memo(BOB, ALICE, 5, 1, vec![], b"x").unwrap(),
            memo + 1
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_index_from_before_the_general_chat_still_reads() {
        let dir = scratch("old-index");
        fs::create_dir_all(&dir).unwrap();
        let (alice, bob) = (format_uuid(ALICE), format_uuid(BOB));
        let old = format!(
            r#"{{"next": 3, "photos": [], "players": [
                {{"uuid": "{bob}", "name": "Bob", "phone": true, "number": 42,
                  "seen": 5, "contacts": [], "calls": [], "removed": [],
                  "unseen": [], "unread": [7]}}],
               "messages": [
                {{"id": 7, "from": "{alice}", "to": "{bob}", "sent": 10,
                  "text": "", "clip": 4, "seconds": 9}},
                {{"id": 6, "from": "{alice}", "to": "{bob}", "sent": 9,
                  "text": "", "voice": 2, "seconds": 3, "wave": "00ff"}}],
               "printed": []}}"#
        );
        fs::write(dir.join("index.json"), old).unwrap();
        let mut store = Store::open(&dir).unwrap();
        assert_eq!(store.unread_from(BOB, ALICE), 1);
        assert_eq!(store.thread(ALICE, BOB, 2)[1].wave, [0, 255]);
        assert!(store.thread(BOB, GENERAL, 10).is_empty());
        store.meet_general(BOB);
        assert_eq!(store.text(ALICE, GENERAL, 11, "salut"), 8);
        assert_eq!(store.unread_from(BOB, GENERAL), 1);
        assert_eq!(store.clip(ALICE, BOB, 12, 1, b"x").unwrap(), 5);
        assert_eq!(store.memo(ALICE, BOB, 12, 1, vec![], b"x").unwrap(), 3);
        assert!(store.points(BOB).is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    fn place(name: &str) -> Place {
        Place {
            name: name.into(),
            colour: 3,
            dimension: "minecraft:overworld".into(),
            at: [-1204, 88],
        }
    }

    #[test]
    fn points_are_kept_with_their_world() {
        let dir = scratch("points");
        let mut store = Store::open(&dir).unwrap();
        store.set_world(7);
        assert!(store.add_point(ALICE, place("La buvette")));
        assert!(store.add_point(ALICE, place("Chez Mémé")));
        let [buvette, meme] = &store.points(ALICE)[..] else {
            panic!("two points");
        };
        assert!(store.edit_point(ALICE, buvette.id, "Le PMU", 1));
        assert!(!store.edit_point(BOB, buvette.id, "Volé", 1));
        store.remove_point(BOB, meme.id);
        store.share_point(ALICE, BOB, 5, store.points(ALICE)[0].place.clone());
        store.save().unwrap();

        let mut store = Store::open(&dir).unwrap();
        assert!(store.points(ALICE).is_empty(), "another world");
        store.set_world(7);
        let points = store.points(ALICE);
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].place.name, "Le PMU");
        assert_eq!(points[0].place.colour, 1);
        assert_eq!(points[1], *meme);
        let sent = store.thread(ALICE, BOB, 1)[0].point.clone();
        assert_eq!(sent, Some((7, points[0].place.clone())));
        // Ids are never given again.
        store.remove_point(ALICE, meme.id);
        store.add_point(ALICE, place("Ailleurs"));
        assert!(store.points(ALICE)[1].id > meme.id);
        for i in store.points(ALICE).len()..MAX_POINTS {
            assert!(store.add_point(ALICE, place(&i.to_string())));
        }
        assert!(!store.add_point(ALICE, place("de trop")));
        store.set_world(8);
        assert!(store.add_point(ALICE, place("Nouveau monde")));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_points_name_is_plain_text() {
        assert_eq!(clean_point_name(" §cLe\tPMU "), "cLe PMU");
        assert_eq!(clean_point_name("\n §"), "Coin sans nom");
        assert_eq!(clean_point_name(&"é".repeat(99)).chars().count(), 24);
    }

    #[test]
    fn messages_are_one_short_line() {
        assert_eq!(clean_text("  a\tb\n "), "a b");
        assert_eq!(clean_text(&"x".repeat(500)).len(), MAX_TEXT);
    }
}
