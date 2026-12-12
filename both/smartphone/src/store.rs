//! The photos and every player's album, kept in `smartphone/` beside the
//! world: `photos/<id>.png` for each photo and `index.json` for who took
//! it, when, and who has it.
use crate::clock;
use crate::json::Json;
use crate::proto::Entry;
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
}

impl Store {
    /// The store in `dir`, empty if it has no index yet.
    pub fn open(dir: &Path) -> io::Result<Store> {
        let mut store = Store {
            dir: dir.to_owned(),
            next: 1,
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
            let ids = |key| {
                player
                    .get(key)
                    .map_or(&[][..], Json::array)
                    .iter()
                    .filter_map(id)
            };
            self.removed.extend(ids("removed").map(|n| (who, n)));
            self.unseen.extend(ids("unseen").map(|n| (who, n)));
        }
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
        let everyone: BTreeSet<u128> = self.names.keys().chain(&self.phones).copied().collect();
        let players = everyone.into_iter().map(|who| {
            let ids = |set: &BTreeSet<(u128, u32)>| {
                let ids = set.range((who, 0)..=(who, u32::MAX));
                Json::Array(ids.map(|&(_, id)| Json::Number(f64::from(id))).collect())
            };
            Json::Object(vec![
                ("uuid".into(), string(&format_uuid(who))),
                ("name".into(), string(self.name(who))),
                ("phone".into(), Json::Bool(self.phones.contains(&who))),
                ("removed".into(), ids(&self.removed)),
                ("unseen".into(), ids(&self.unseen)),
            ])
        });
        Json::Object(vec![
            ("next".into(), Json::Number(f64::from(self.next))),
            ("photos".into(), Json::Array(photos.collect())),
            ("players".into(), Json::Array(players.collect())),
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
}
