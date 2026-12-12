//! The server half: every player's gallery, number, contacts, messages and
//! calls, the photos phones send in, and what goes back to each phone.
use crate::calls::{self, Calls, Refusal};
use crate::proto::{
    self, Album, Ask, Call, Directory, Line, Lookup, Notice, NoticeKind, Person, Saved, Thread,
    Upload,
};
use crate::store::Store;
use crate::{call_voice, clock, png};
use mod_api::{
    Host, Identifier, ItemKey, ItemStack, PayloadBytes, PayloadId, PayloadSendError, PlayerRef,
    ServerHost, Text,
};
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, VecDeque};
use std::hash::BuildHasher;
use std::path::Path;
use std::time::{Duration, Instant};

pub const ITEM: &str = "smartphone:smartphone";
/// The least time between two photos of a player.
const PAUSE: Duration = Duration::from_millis(1500);
/// Messages of a conversation a phone gets.
const THREAD: usize = 50;

#[derive(Default)]
pub struct Server {
    /// None until the server starts, or when `index.json` can't be read.
    store: Option<Store>,
    /// The photo each player is sending, as far as it came.
    uploads: HashMap<u128, Upload>,
    last_photo: HashMap<u128, Instant>,
    /// What waits to be sent to each player, in order.
    outbox: HashMap<u128, VecDeque<(&'static str, Vec<u8>)>>,
    calls: Calls,
}

impl Server {
    pub fn start(&mut self, dir: &Path) {
        match Store::open(dir) {
            Ok(store) => self.store = Some(store),
            // Starting empty would overwrite every gallery at the next save.
            Err(e) => log::error!("smartphone off: {}: {e}", dir.join("index.json").display()),
        }
    }

    pub fn joined(&mut self, host: &mut dyn ServerHost, uuid: u128, name: &str) {
        let Some(store) = &mut self.store else {
            return;
        };
        store.set_name(uuid, name);
        store.number_for(uuid, random_number);
        let first = store.give_phone(uuid);
        save(store);
        if first && let Some(player) = host.player(uuid) {
            give_phone(host, player);
            tell(
                host,
                player,
                "Tu as reçu un smartphone ! Clic droit avec, ou flèche du haut, pour le sortir.",
            );
        }
        // Everyone's list of who is online changes.
        self.album_for_everyone(host, None);
        self.directory_for_everyone(host, None);
        self.queue(uuid, proto::CALL, Call::Idle.write());
    }

    pub fn left(&mut self, host: &mut dyn ServerHost, uuid: u128) {
        let events = self.calls.hang_up(uuid);
        self.call_events(host, events);
        self.uploads.remove(&uuid);
        self.outbox.remove(&uuid);
        self.album_for_everyone(host, Some(uuid));
        self.directory_for_everyone(host, Some(uuid));
    }

    /// `/smartphone`: a phone for a player who has none.
    pub fn give_if_missing(&mut self, host: &mut dyn ServerHost, player: PlayerRef) {
        let has_one = player
            .inventory(&*host)
            .is_some_and(|items| items.iter().any(|s| is_phone(&*host, s)));
        if has_one {
            tell(host, player, "Tu as déjà un smartphone sur toi.");
        } else {
            give_phone(host, player);
        }
    }

    pub fn upload(&mut self, host: &mut dyn ServerHost, player: PlayerRef, part: Upload) {
        let uuid = player.uuid();
        let total = part.total as usize;
        if total == 0 || total > proto::MAX_UPLOAD {
            return;
        }
        let upload = self.uploads.entry(uuid).or_insert_with(|| Upload {
            bytes: Vec::new(),
            ..part.clone()
        });
        // A new photo, or a piece out of order: start again from this one.
        if upload.shot != part.shot || upload.total != part.total {
            *upload = Upload {
                bytes: Vec::new(),
                ..part.clone()
            };
        }
        if part.offset as usize != upload.bytes.len()
            || upload.bytes.len() + part.bytes.len() > total
        {
            self.uploads.remove(&uuid);
            self.queue(
                uuid,
                proto::SAVED,
                Saved {
                    shot: part.shot,
                    id: 0,
                }
                .write(),
            );
            return;
        }
        upload.bytes.extend_from_slice(&part.bytes);
        if upload.bytes.len() < total {
            return;
        }
        let Some(upload) = self.uploads.remove(&uuid) else {
            return;
        };
        let id = self.keep(uuid, &upload.bytes);
        if id == 0 {
            tell(host, player, "Ta photo n'a pas pu être enregistrée.");
        }
        self.queue(
            uuid,
            proto::SAVED,
            Saved {
                shot: upload.shot,
                id,
            }
            .write(),
        );
        self.album(host, uuid);
    }

    /// Keeps a photo a player sent; its id, 0 if refused.
    fn keep(&mut self, uuid: u128, file: &[u8]) -> u32 {
        let now = Instant::now();
        if self.last_photo.get(&uuid).is_some_and(|t| now - *t < PAUSE) {
            return 0;
        }
        // Only a picture we can read again is kept.
        if png::read(file).is_none() {
            return 0;
        }
        let Some(store) = &mut self.store else {
            return 0;
        };
        match store.add(uuid, clock::now_secs(), file) {
            Ok(id) => {
                save(store);
                self.last_photo.insert(uuid, now);
                id
            }
            Err(e) => {
                log::error!("smartphone: saving a photo: {e}");
                0
            }
        }
    }

    pub fn ask(&mut self, host: &mut dyn ServerHost, player: PlayerRef, ask: Ask) {
        let uuid = player.uuid();
        let Some(store) = &mut self.store else {
            tell(
                host,
                player,
                "Le smartphone est en panne : voir le journal du serveur.",
            );
            return;
        };
        let mine = |id| store.album(uuid).contains(&id);
        match ask {
            // The phone came out: everything it shows, fresh.
            Ask::Album => self.directory(host, uuid),
            Ask::Photo(id) => {
                if mine(id)
                    && let Some(file) = store.png(id)
                {
                    self.queue(uuid, proto::PHOTO, proto::write_photo(id, &file));
                }
                return;
            }
            Ask::Seen(id) => {
                store.see(uuid, id);
                save(store);
            }
            Ask::Delete(id) => {
                store.remove(uuid, id);
                save(store);
            }
            Ask::Send { photo, to } => {
                if mine(photo) {
                    self.send(host, uuid, photo, to);
                }
            }
            Ask::Lookup(number) => {
                let found = store
                    .owner(number)
                    .map(|who| (who, store.name(who).to_owned()));
                self.queue(uuid, proto::LOOKUP, Lookup { number, found }.write());
                return;
            }
            Ask::AddContact(number) => {
                let line = match store.owner(number) {
                    None => format!("Personne n'a le numéro {number:04}."),
                    Some(who) if who == uuid => "C'est ton propre numéro !".into(),
                    Some(who) => {
                        let name = store.name(who).to_owned();
                        if store.add_contact(uuid, who) {
                            save(store);
                            format!("{name} est dans tes contacts.")
                        } else {
                            format!("{name} est déjà dans tes contacts.")
                        }
                    }
                };
                self.notice(uuid, Notice::info(&line));
                self.directory(host, uuid);
                return;
            }
            Ask::RemoveContact(who) => {
                store.remove_contact(uuid, who);
                save(store);
                self.directory(host, uuid);
                return;
            }
            Ask::Text { to, text } => {
                self.text(host, uuid, to, &text);
                return;
            }
            Ask::Thread(with) => {
                if store.mark_read(uuid, with) {
                    save(store);
                    self.directory(host, uuid);
                }
                self.thread(uuid, with);
                return;
            }
            Ask::Call(who) => {
                let online = host.player(who).is_some();
                let events = self.calls.dial(uuid, who, online, Instant::now());
                self.call_events(host, events);
                return;
            }
            Ask::Answer(accept) => {
                let events = self.calls.answer(uuid, accept, Instant::now());
                self.call_events(host, events);
                return;
            }
            Ask::HangUp => {
                let events = self.calls.hang_up(uuid);
                self.call_events(host, events);
                return;
            }
        }
        self.album(host, uuid);
    }

    /// Puts a photo in `to`'s gallery, even while they are away.
    fn send(&mut self, host: &mut dyn ServerHost, from: u128, photo: u32, to: u128) {
        let Some(store) = &mut self.store else {
            return;
        };
        if to == from {
            return;
        }
        let to_name = store.name(to).to_owned();
        if !store.send(photo, to) {
            self.notice(
                from,
                Notice::info(&format!("{to_name} a déjà cette photo.")),
            );
            return;
        }
        save(store);
        let from_name = store.name(from).to_owned();
        self.notice(from, Notice::info(&format!("Photo envoyée à {to_name}.")));
        self.notice(
            to,
            Notice {
                kind: NoticeKind::Photo,
                from,
                title: from_name,
                text: "t'a envoyé une photo".into(),
            },
        );
        self.album(host, to);
    }

    fn text(&mut self, host: &mut dyn ServerHost, from: u128, to: u128, text: &str) {
        let Some(store) = &mut self.store else {
            return;
        };
        let text = crate::store::clean_text(text);
        // Only to someone who has a phone number: a player of this server.
        if text.is_empty() || to == from || store.number(to).is_none() {
            return;
        }
        store.text(from, to, clock::now_secs(), &text);
        save(store);
        let from_name = store.name(from).to_owned();
        self.thread(from, to);
        self.directory(host, from);
        self.directory(host, to);
        self.notice(
            to,
            Notice {
                kind: NoticeKind::Text,
                from,
                title: from_name,
                text,
            },
        );
    }

    fn thread(&mut self, uuid: u128, with: u128) {
        let Some(store) = &self.store else {
            return;
        };
        let lines = store
            .thread(uuid, with, THREAD)
            .into_iter()
            .map(|m| Line {
                mine: m.from == uuid,
                sent: m.sent,
                text: m.text.clone(),
            })
            .collect();
        self.queue(uuid, proto::THREAD, Thread { with, lines }.write());
    }

    /// Tells the players and the voice what happened to their calls.
    fn call_events(&mut self, host: &dyn ServerHost, events: Vec<calls::Event>) {
        let name = |server: &Server, who: u128| {
            server
                .store
                .as_ref()
                .map_or_else(|| "?".to_owned(), |s| s.name(who).to_owned())
        };
        for event in events {
            match event {
                calls::Event::Changed(who) => {
                    let call = match self.calls.line(who) {
                        None => Call::Idle,
                        Some(line) => {
                            let with = line.peer;
                            let name = name(self, with);
                            match line.state {
                                calls::State::Calling => Call::Calling { with, name },
                                calls::State::Ringing => Call::Ringing { with, name },
                                calls::State::Active => Call::Active {
                                    with,
                                    name,
                                    secs: line.since.elapsed().as_secs() as u32,
                                },
                            }
                        }
                    };
                    self.queue(who, proto::CALL, call.write());
                }
                calls::Event::Refused { to, why } => {
                    let line = match why {
                        Refusal::InCall => "Tu es déjà en ligne.",
                        Refusal::Busy => "La ligne est occupée.",
                        Refusal::Offline => "Ce joueur n'est pas connecté.",
                        Refusal::Yourself => "Tu ne peux pas t'appeler toi-même.",
                    };
                    self.notice(to, Notice::info(line));
                }
                calls::Event::Missed { caller, callee } => {
                    let notice = Notice {
                        kind: NoticeKind::MissedCall,
                        from: caller,
                        title: name(self, caller),
                        text: "Appel manqué".into(),
                    };
                    self.notice(callee, notice);
                }
                calls::Event::Declined { caller } => {
                    self.notice(caller, Notice::info("Appel terminé : pas de réponse."));
                }
                calls::Event::Started(a, b) => call_voice::started(host, a, b),
                calls::Event::Ended(a, _) => call_voice::ended(host, a),
            }
        }
    }

    /// `uuid`'s number, contacts and conversations.
    fn directory(&mut self, host: &dyn ServerHost, uuid: u128) {
        self.directory_without(host, uuid, None);
    }

    fn directory_without(&mut self, host: &dyn ServerHost, uuid: u128, leaving: Option<u128>) {
        let Some(store) = &self.store else {
            return;
        };
        let online = |who: u128| Some(who) != leaving && host.player(who).is_some();
        let mut people: Vec<u128> = store.contacts(uuid).to_vec();
        for other in store.conversations(uuid) {
            if !people.contains(&other) {
                people.push(other);
            }
        }
        let people = people
            .into_iter()
            .map(|who| {
                let last = store.thread(uuid, who, 1).first().map(|m| (*m).clone());
                Person {
                    uuid: who,
                    name: store.name(who).to_owned(),
                    number: store.number(who).unwrap_or(0),
                    online: online(who),
                    contact: store.contacts(uuid).contains(&who),
                    unread: store.unread_from(uuid, who).min(999) as u16,
                    last: last.as_ref().map_or_else(String::new, |m| m.text.clone()),
                    last_sent: last.map_or(0, |m| m.sent),
                }
            })
            .collect();
        let directory = Directory {
            number: store.number(uuid).unwrap_or(0),
            people,
        };
        self.queue(uuid, proto::DIRECTORY, directory.write());
    }

    fn directory_for_everyone(&mut self, host: &dyn ServerHost, leaving: Option<u128>) {
        for player in host.players().server_players() {
            if Some(player.uuid()) != leaving {
                self.directory_without(host, player.uuid(), leaving);
            }
        }
    }

    /// A banner on `uuid`'s screen, if they are on.
    fn notice(&mut self, uuid: u128, notice: Notice) {
        self.queue(uuid, proto::NOTICE, notice.write());
    }

    /// Sends `uuid` their gallery and who else is online.
    fn album(&mut self, host: &dyn ServerHost, uuid: u128) {
        self.album_without(host, uuid, None);
    }

    /// The same, `leaving` left out of the players.
    fn album_without(&mut self, host: &dyn ServerHost, uuid: u128, leaving: Option<u128>) {
        let Some(store) = &self.store else {
            return;
        };
        let players = host
            .players()
            .server_players()
            .into_iter()
            .filter(|p| p.uuid() != uuid && Some(p.uuid()) != leaving)
            .map(|p| (p.uuid(), p.name(host).unwrap_or_default()))
            .collect();
        let album = Album {
            photos: store.entries(uuid),
            players,
        };
        self.queue(uuid, proto::ALBUM, album.write());
    }

    fn album_for_everyone(&mut self, host: &dyn ServerHost, leaving: Option<u128>) {
        for player in host.players().server_players() {
            if Some(player.uuid()) != leaving {
                self.album_without(host, player.uuid(), leaving);
            }
        }
    }

    fn queue(&mut self, uuid: u128, id: &'static str, bytes: Vec<u8>) {
        let outbox = self.outbox.entry(uuid).or_default();
        // A newer gallery or directory replaces one not sent yet.
        if id == proto::ALBUM || id == proto::DIRECTORY {
            outbox.retain(|(waiting, _)| *waiting != id);
        }
        outbox.push_back((id, bytes));
    }

    /// Every tick: calls that rang too long end.
    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        let events = self.calls.tick(Instant::now());
        for event in &events {
            if let calls::Event::Missed { caller, .. } = event {
                self.notice(*caller, Notice::info("Pas de réponse."));
            }
        }
        self.call_events(host, events);
        self.flush(host);
    }

    /// Sends what waits, as far as each connection takes it this tick.
    fn flush(&mut self, host: &mut dyn ServerHost) {
        for (&uuid, outbox) in &mut self.outbox {
            let Some(player) = host.player(uuid) else {
                outbox.clear();
                continue;
            };
            while let Some((id, bytes)) = outbox.pop_front() {
                let payload = PayloadBytes(bytes);
                match player.send_payload(host, &PayloadId(id.into()), payload.clone()) {
                    Ok(_) => {}
                    Err(PayloadSendError::Backpressure) => {
                        outbox.push_front((id, payload.0));
                        break;
                    }
                    Err(e) => log::warn!("smartphone: sending {id}: {e:?}"),
                }
            }
        }
        self.outbox.retain(|_, outbox| !outbox.is_empty());
    }
}

/// An item by its id, vanilla's or a mod's.
pub fn item(host: &dyn Host, id: &str) -> Option<ItemKey> {
    host.item_key(&Identifier::parse(id).ok()?)
}

pub fn is_phone(host: &dyn Host, stack: &ItemStack) -> bool {
    item(host, ITEM) == Some(stack.item())
}

fn give_phone(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(stack) = item(&*host, ITEM).and_then(|key| ItemStack::new(key, 1)) else {
        log::error!("smartphone: the game doesn't know {ITEM}");
        return;
    };
    if let Err(e) = player.give_stack(host, stack) {
        log::warn!("smartphone: giving a phone: {e:?}");
    }
}

/// A phone number, drawn at random.
fn random_number() -> u16 {
    (RandomState::new().hash_one(Instant::now()) % 10_000) as u16
}

fn save(store: &Store) {
    if let Err(e) = store.save() {
        log::error!("smartphone: saving index.json: {e}");
    }
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.tell(host, Text::literal(line));
}
