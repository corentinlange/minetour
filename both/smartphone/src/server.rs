//! The server half: every player's gallery, number, contacts, messages,
//! calls, shared positions and music, the photos phones send in, and what
//! goes back to each phone.
use crate::calls::{self, Calls, Refusal};
use crate::locate::{self, Sharing};
use crate::proto::{
    self, Album, Ask, Call, Directory, Line, Locate, Lookup, Music, Notice, NoticeKind, Peer,
    Person, Saved, Spot, Thread, Upload,
};
use crate::store::Store;
use crate::voice::{self, Done, Job, Jukebox};
use crate::{clock, png};
use mod_api::{
    Host, Identifier, ItemKey, ItemStack, PayloadBytes, PayloadId, PayloadSendError, PlayerRef,
    ServerHost, Text,
};
use std::collections::hash_map::RandomState;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::hash::BuildHasher;
use std::path::Path;
use std::time::{Duration, Instant};

pub const ITEM: &str = "smartphone:smartphone";
/// The least time between two photos of a player.
const PAUSE: Duration = Duration::from_millis(1500);
/// Messages of a conversation a phone gets.
const THREAD: usize = 50;
/// Shared positions go out every this many ticks: twice a second.
const POSITIONS_EVERY: u32 = 10;
/// Who is on a call without a phone, what music ended: checked every second.
const CHECK_EVERY: u32 = 20;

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
    sharing: Sharing,
    /// Who was sent positions last time: they get an empty list once done.
    locating: BTreeSet<u128>,
    jukebox: Jukebox,
    music: HashMap<u128, Music>,
    /// Checks in a row a player on a call had no phone.
    phoneless: HashMap<u128, u8>,
    ticks: u32,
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
        for other in self.sharing.forget(uuid) {
            self.locate(host, other);
        }
        self.locating.remove(&uuid);
        if self
            .music
            .remove(&uuid)
            .is_some_and(|m| m.playing.is_some())
        {
            voice::stop_music(host, uuid);
        }
        self.phoneless.remove(&uuid);
        self.uploads.remove(&uuid);
        self.outbox.remove(&uuid);
        self.album_for_everyone(host, Some(uuid));
        self.directory_for_everyone(host, Some(uuid));
    }

    /// `/smartphone`: a phone for a player who has none.
    pub fn give_if_missing(&mut self, host: &mut dyn ServerHost, player: PlayerRef) {
        if carries_phone(&*host, player) {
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
            Ask::Album => {
                self.directory(host, uuid);
                self.locate(host, uuid);
                self.send_music(host, uuid);
            }
            Ask::Photo(id) => {
                if store.may_see(uuid, id)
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
                if online && host.player(who).is_some_and(|p| !carries_phone(&*host, p)) {
                    let name = store.name(who).to_owned();
                    self.notice(
                        uuid,
                        Notice::info(&format!("{name} n'a pas son téléphone.")),
                    );
                    return;
                }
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
            Ask::Locate(who) => {
                self.ask_position(host, uuid, who);
                return;
            }
            Ask::LocateAnswer { from, accept } => {
                if self.sharing.answer(uuid, from, accept) {
                    let name = store.name(uuid).to_owned();
                    let text = if accept {
                        format!("{name} partage sa position avec toi.")
                    } else {
                        format!("{name} ne partage pas sa position.")
                    };
                    self.notice(from, Notice::info(&text));
                    self.locate(host, from);
                }
                self.locate(host, uuid);
                return;
            }
            Ask::StopLocate { who, sharing } => {
                let (viewer, target) = if sharing { (who, uuid) } else { (uuid, who) };
                if self.sharing.stop(viewer, target) && sharing {
                    let name = store.name(uuid).to_owned();
                    let text = format!("{name} ne partage plus sa position.");
                    self.notice(viewer, Notice::info(&text));
                }
                self.locate(host, viewer);
                self.locate(host, target);
                return;
            }
            Ask::MusicSearch(query) => {
                self.music_job(host, uuid, Job::Search(query));
                return;
            }
            Ask::MusicPlay(query) => {
                self.music_job(host, uuid, Job::Play(query));
                return;
            }
            Ask::MusicStop => {
                voice::stop_music(host, uuid);
                let music = self.music.entry(uuid).or_default();
                music.playing = None;
                music.error.clear();
                self.send_music(host, uuid);
                return;
            }
        }
        self.album(host, uuid);
    }

    /// `viewer` asks `target` to share their position.
    fn ask_position(&mut self, host: &mut dyn ServerHost, viewer: u128, target: u128) {
        let Some(store) = &self.store else {
            return;
        };
        let name = store.name(target).to_owned();
        let line = if host.player(target).is_none() {
            Some(format!("{name} n'est pas connecté."))
        } else {
            match self.sharing.ask(viewer, target, Instant::now()) {
                Ok(()) => None,
                Err(locate::Refusal::Yourself) => Some("Tu sais déjà où tu es !".into()),
                Err(locate::Refusal::Already) => Some(format!("Tu vois déjà {name}.")),
                Err(locate::Refusal::Waiting) => Some(format!("{name} n'a pas encore répondu.")),
            }
        };
        if let Some(line) = line {
            self.notice(viewer, Notice::info(&line));
            return;
        }
        let from_name = store.name(viewer).to_owned();
        self.notice(viewer, Notice::info(&format!("Demande envoyée à {name}.")));
        self.notice(
            target,
            Notice {
                kind: NoticeKind::Locate,
                from: viewer,
                title: from_name,
                text: "veut voir ta position".into(),
                photo: 0,
            },
        );
        self.locate(host, viewer);
        self.locate(host, target);
    }

    fn music_job(&mut self, host: &mut dyn ServerHost, uuid: u128, job: Job) {
        let available = voice::installed(host);
        let music = self.music.entry(uuid).or_default();
        music.available = available;
        if !available {
            music.error = "Le serveur n'a pas le mod voice_server.".into();
        } else if self.jukebox.start(uuid, job) {
            music.error.clear();
        } else {
            music.error = "Patiente, la recherche précédente n'est pas finie.".into();
        }
        self.send_music(host, uuid);
    }

    fn send_music(&mut self, host: &dyn ServerHost, uuid: u128) {
        let available = voice::installed(host);
        let busy = self.jukebox.is_busy(uuid);
        let music = self.music.entry(uuid).or_default();
        music.available = available;
        music.busy = busy;
        let bytes = music.write();
        self.queue(uuid, proto::MUSIC, bytes);
    }

    /// The phone was thrown away: a player left with no phone hangs up.
    pub fn dropped(&mut self, host: &mut dyn ServerHost, uuid: u128) {
        if self.calls.member(uuid).is_none() {
            return;
        }
        if host.player(uuid).is_some_and(|p| carries_phone(&*host, p)) {
            return;
        }
        self.hang_up_phoneless(host, uuid);
    }

    fn hang_up_phoneless(&mut self, host: &mut dyn ServerHost, uuid: u128) {
        self.phoneless.remove(&uuid);
        let events = self.calls.hang_up(uuid);
        if !events.is_empty() {
            self.notice(
                uuid,
                Notice::info("Appel coupé : tu as lâché ton téléphone."),
            );
        }
        self.call_events(host, events);
    }

    /// Puts a photo in `to`'s gallery, even while they are away.
    fn send(&mut self, host: &mut dyn ServerHost, from: u128, photo: u32, to: u128) {
        let Some(store) = &mut self.store else {
            return;
        };
        if to == from {
            return;
        }
        // Only to someone who has a phone number: a player of this server.
        if store.number(to).is_none() {
            return;
        }
        // Sent again, it comes back to their gallery, new, and to the
        // conversation.
        store.send(photo, to);
        store.photo_message(from, to, clock::now_secs(), photo);
        save(store);
        let from_name = store.name(from).to_owned();
        self.thread(from, to);
        self.directory(host, from);
        self.directory(host, to);
        self.notice(
            to,
            Notice {
                kind: NoticeKind::Photo,
                from,
                title: from_name,
                text: "t'a envoyé une photo".into(),
                photo,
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
                photo: 0,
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
                photo: m.photo,
            })
            .collect();
        self.queue(uuid, proto::THREAD, Thread { with, lines }.write());
    }

    /// Tells the players and the voice what happened to their calls.
    fn call_events(&mut self, host: &dyn ServerHost, events: Vec<calls::Event>) {
        for event in events {
            match event {
                calls::Event::Changed(who) => {
                    let call = self.call_state(who);
                    self.queue(who, proto::CALL, call.write());
                }
                calls::Event::Refused { to, why } => {
                    let line = match why {
                        Refusal::Ringing => "Réponds d'abord à l'appel qui sonne.",
                        Refusal::Busy => "La ligne est occupée.",
                        Refusal::AlreadyThere => "Ce joueur est déjà dans l'appel.",
                        Refusal::Full => "L'appel est complet.",
                        Refusal::Offline => "Ce joueur n'est pas connecté.",
                        Refusal::Yourself => "Tu ne peux pas t'appeler toi-même.",
                    };
                    self.notice(to, Notice::info(line));
                }
                calls::Event::Missed {
                    caller,
                    callee,
                    rang_out,
                } => {
                    let notice = Notice {
                        kind: NoticeKind::MissedCall,
                        from: caller,
                        title: self.name(caller),
                        text: "Appel manqué".into(),
                        photo: 0,
                    };
                    self.notice(callee, notice);
                    if rang_out {
                        let line = format!("{} ne répond pas.", self.name(callee));
                        self.notice(caller, Notice::info(&line));
                    }
                }
                calls::Event::Declined { caller, callee } => {
                    if caller != callee {
                        let line = format!("{} n'a pas décroché.", self.name(callee));
                        self.notice(caller, Notice::info(&line));
                    }
                }
                calls::Event::Started(a, b) => voice::started(host, a, b),
                calls::Event::Joined { member, new } => voice::joined(host, member, new),
                calls::Event::Left(who) => voice::left(host, who),
            }
        }
    }

    /// `who`'s call as their phone shows it.
    fn call_state(&self, who: u128) -> Call {
        let (Some(call), Some(me)) = (self.calls.call_of(who), self.calls.member(who)) else {
            return Call::Idle;
        };
        if me.state == calls::State::Ringing {
            let others = call
                .members
                .iter()
                .filter(|m| m.state == calls::State::Joined && m.who != me.by)
                .map(|m| self.name(m.who))
                .collect();
            return Call::Ringing {
                from: me.by,
                name: self.name(me.by),
                others,
            };
        }
        let people = call
            .members
            .iter()
            .filter(|m| m.who != who)
            .map(|m| Peer {
                uuid: m.who,
                name: self.name(m.who),
                ringing: m.state == calls::State::Ringing,
            })
            .collect();
        Call::On {
            people,
            secs: call.live.map(|t| t.elapsed().as_secs() as u32),
        }
    }

    fn name(&self, who: u128) -> String {
        self.store
            .as_ref()
            .map_or_else(|| "?".to_owned(), |s| s.name(who).to_owned())
    }

    /// `uuid`'s side of the map: where the players they see are.
    fn locate(&mut self, host: &dyn ServerHost, uuid: u128) {
        let named = |list: Vec<u128>| -> Vec<(u128, String)> {
            list.into_iter().map(|w| (w, self.name(w))).collect()
        };
        let seeing = self
            .sharing
            .seeing(uuid)
            .into_iter()
            .filter_map(|w| spot(host, w, self.name(w)))
            .collect();
        let locate = Locate {
            seeing,
            shown_to: named(self.sharing.shown_to(uuid)),
            asked_by: named(self.sharing.asked_by(uuid)),
            asking: named(self.sharing.asking(uuid)),
        };
        if locate.is_empty() {
            self.locating.remove(&uuid);
        } else {
            self.locating.insert(uuid);
        }
        self.queue(uuid, proto::LOCATE, locate.write());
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
        // A newer gallery, directory, map or music replaces one not sent yet.
        if [proto::ALBUM, proto::DIRECTORY, proto::LOCATE, proto::MUSIC].contains(&id) {
            outbox.retain(|(waiting, _)| *waiting != id);
        }
        outbox.push_back((id, bytes));
    }

    /// Every tick: phones that rang too long, positions, music, and what
    /// waits to be sent.
    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        self.ticks = self.ticks.wrapping_add(1);
        let now = Instant::now();
        let events = self.calls.tick(now);
        self.call_events(host, events);

        for (viewer, target) in self.sharing.tick(now) {
            let line = format!("{} n'a pas répondu à ta demande.", self.name(target));
            self.notice(viewer, Notice::info(&line));
            self.locate(host, viewer);
            self.locate(host, target);
        }
        if self.ticks.is_multiple_of(POSITIONS_EVERY) {
            let everyone: BTreeSet<u128> = self
                .sharing
                .involved()
                .union(&self.locating)
                .copied()
                .collect();
            for uuid in everyone {
                self.locate(host, uuid);
            }
        }

        for (uuid, done) in self.jukebox.done() {
            let music = self.music.entry(uuid).or_default();
            match done {
                Done::Found(results) => {
                    music.error = if results.is_empty() {
                        "Rien trouvé.".into()
                    } else {
                        String::new()
                    };
                    music.results = results;
                }
                Done::Playing(track) => {
                    music.error.clear();
                    let notice = Notice {
                        kind: NoticeKind::Music,
                        from: 0,
                        title: "Musique".into(),
                        text: track.title.clone(),
                        photo: 0,
                    };
                    music.playing = Some(track);
                    self.notice(uuid, notice);
                }
                Done::Failed(error) => music.error = error,
            }
            self.send_music(host, uuid);
        }

        if self.ticks.is_multiple_of(CHECK_EVERY) {
            self.check_phones(host);
            let playing: Vec<u128> = self
                .music
                .iter()
                .filter(|(_, m)| m.playing.is_some())
                .map(|(&uuid, _)| uuid)
                .collect();
            for uuid in playing {
                let now_playing = voice::now_playing(host, uuid);
                if let Some(music) = self.music.get_mut(&uuid)
                    && music.playing != now_playing
                {
                    music.playing = now_playing;
                    self.send_music(host, uuid);
                }
            }
        }
        self.flush(host);
    }

    /// Hangs up players on a call who put their phone away for good: two
    /// checks in a row without it, so moving it in the inventory doesn't.
    fn check_phones(&mut self, host: &mut dyn ServerHost) {
        for uuid in self.calls.everyone() {
            let has_one = host.player(uuid).is_none_or(|p| carries_phone(&*host, p));
            if has_one {
                self.phoneless.remove(&uuid);
                continue;
            }
            let strikes = self.phoneless.entry(uuid).or_default();
            *strikes += 1;
            if *strikes >= 2 {
                self.hang_up_phoneless(host, uuid);
            }
        }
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

/// A phone in the player's inventory, or held by the mouse in a menu.
fn carries_phone(host: &dyn Host, player: PlayerRef) -> bool {
    let in_inventory = player
        .inventory(host)
        .is_some_and(|items| items.iter().any(|s| is_phone(host, s)));
    let carried = || {
        player
            .container_menu(host)
            .and_then(|menu| menu.carried(host))
            .flatten()
            .is_some_and(|s| is_phone(host, &s))
    };
    in_inventory || carried()
}

/// Where `who` is, if they are on.
fn spot(host: &dyn ServerHost, who: u128, name: String) -> Option<Spot> {
    let player = host.player(who)?;
    Some(Spot {
        uuid: who,
        name,
        dimension: player.dimension(host)?.to_string(),
        pos: player.entity().position(host)?,
    })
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
