//! The server half: free play heard by the players around, the band's
//! sessions and their teuf, the tunes and who knows them, the scores, the
//! bonks, and each new player's first instrument.
use crate::audience::Audience;
use crate::bursts::Bursts;
use crate::config::Config;
use crate::instrument::{Instrument, Mode, Quality, Rarity, Scale, Sound, Wear};
use crate::play;
use crate::proto::{self, Note};
use crate::records::Records;
use crate::repertoire::{Progress, Repertoire};
use crate::session::{self, Band, Outcome, Place, Player, Session};
use crate::stats::Stats;
use crate::teuf::{self, Drinks, Lately};
use crate::tunes::{Tune, Tunes, part_label};
use mod_api::serde_json::{Value, json};
use mod_api::{
    Compound, EntityRef, Hand, Host, Identifier, ItemKey, ItemStack, LevelRef, LivingRef,
    PayloadBytes, PayloadId, PlayerRef, ServerHost, SoundSource, Tag, Text,
};
use std::collections::VecDeque;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The instruments' items, as the game numbers them, found at registration.
static ITEMS: OnceLock<Vec<(ItemKey, Instrument, Rarity)>> = OnceLock::new();

pub fn set_items(items: Vec<(ItemKey, Instrument, Rarity)>) {
    let _ = ITEMS.set(items);
}

/// The instrument and quality of `stack`, if it is one.
pub fn identify(stack: &ItemStack) -> Option<(Instrument, Rarity)> {
    ITEMS
        .get()?
        .iter()
        .find(|(key, _, _)| *key == stack.item())
        .map(|(_, i, r)| (*i, *r))
}

/// Players this close hear a player's notes and get their sessions.
const HEARING: f64 = 64.0;
/// Notes a player may start in a second (a roll is one note).
const NOTES_PER_SECOND: u32 = 30;
/// A player plays for this many ticks after starting a note (as the
/// clients' `Client::playing`).
const PLAYING: i64 = 30;
/// Every this many ticks, the sessions are sent again to the players
/// around, for those who just came near.
const RESEND: i64 = 40;
/// A new player is asked to pick an instrument this long after joining.
const STARTER_DELAY: i64 = 60;
/// The wear of a new player's first instrument: very dented.
pub const STARTER_WEAR: f64 = 0.85;
/// The trumpet's blast blinds whoever it hits one time in this many.
const BLAST_ODDS: u64 = 4;
/// The item tag of the beers, counted in the stats when drunk.
pub const BEERS: &str = "c:beers";
/// The bottle cap, the players' money.
pub const BOTTLE_CAP: &str = "instruments:bottle_cap";
/// A tune's score for an instrument: which, in its custom model data's
/// strings (`["trumpet", "marche"]`), as its item model draws it.
pub const SCORE: &str = "instruments:score";
/// A blank score, to write one on.
pub const BLANK_SCORE: &str = "instruments:blank_score";
/// An old score, from a chest of the villages mod's houses: deciphered when
/// used.
pub const OLD_SCORE: &str = "instruments:old_score";
/// The loot table of the villages mod's houses' chests.
const VILLAGE_HOUSE_CHEST: &str = "villages:chests/house";
/// The instrument's scale, in its custom data.
const SCALE_DATA: &str = "instruments_scale";
/// The most a server's own tune takes on the wire.
const MAX_TUNE_BYTES: usize = 900_000;

/// A blow given with an instrument, heard in the damage hook.
pub struct Blow {
    pub victim: u32,
    pub instrument: Instrument,
    /// The instrument is out of order: no damage, a sad sound.
    pub broken: bool,
}

/// Other mods' dancers (`crate::set_dancers`), by mod: when told, and where.
static OTHER_DANCERS: Mutex<Vec<OtherDancers>> = Mutex::new(Vec::new());

/// A mod's dancers: its name, when it told, where they stand.
type OtherDancers = (String, Instant, Vec<[f64; 3]>);
/// Other mods' dancers count this long after they were told.
const OTHER_DANCERS_FOR: Duration = Duration::from_secs(3);
/// A player who played this recently (ticks) is playing, for other mods.
const PLAYING_LATELY: i64 = 40;
/// The beat of free play, for other mods: 120 a minute.
const FREE_BEAT: i64 = 10;

pub fn set_dancers(source: &str, dancers: Vec<[f64; 3]>) {
    let mut all = OTHER_DANCERS.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|(s, _, _)| s != source);
    all.push((source.to_owned(), Instant::now(), dancers));
}

/// How many of other mods' dancers stand where `near` says.
fn other_dancers(near: impl Fn([f64; 3]) -> bool) -> usize {
    let all = OTHER_DANCERS.lock().unwrap_or_else(|e| e.into_inner());
    all.iter()
        .filter(|(_, at, _)| at.elapsed() < OTHER_DANCERS_FOR)
        .flat_map(|(_, _, d)| d.iter())
        .filter(|at| near(**at))
        .count()
}

#[derive(Default)]
pub struct Server {
    band: Band,
    dir: PathBuf,
    /// Players who got their first instrument.
    starters: HashSet<u128>,
    /// Players to ask for their first instrument, and when.
    to_ask: Vec<(u128, i64)>,
    blows: Vec<Blow>,
    /// Notes started in the current second, by player entity.
    rate: HashMap<u32, (i64, u32)>,
    pub audience: Audience,
    pub stats: Stats,
    records: Records,
    /// The scores shown over the bands.
    bursts: Bursts,
    /// How drunk each player is.
    drinks: Drinks,
    /// What each player played lately.
    lately: Lately,
    /// The fireworks that burst lately: when and where. Not in which level:
    /// the rocket is gone by then.
    fireworks: Vec<(i64, [f64; 3])>,
    /// Each player entity's notes in a band lately: when, and whether right.
    notes: HashMap<u32, VecDeque<(i64, bool)>>,
    /// Where each player entity was a second ago, to tell who stands still.
    was: HashMap<u32, [f64; 3]>,
    /// The last note each player entity started, and on what.
    last_note: HashMap<u32, (i64, Instrument)>,
    /// Other mods' people playing in a band (`start_band`), by entity: what
    /// they play.
    puppets: HashMap<u32, (Instrument, Quality)>,
    pub tunes: Tunes,
    pub repertoire: Repertoire,
    /// Players who just came, to send the tunes and what they know.
    welcome: Vec<u128>,
    now: i64,
}

impl Server {
    pub fn start(&mut self, dir: &Path, config: Config) {
        self.dir = dir.to_path_buf();
        self.starters = std::fs::read_to_string(self.starters_file())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| u128::from_str_radix(l.trim(), 16).ok())
            .collect();
        self.stats = Stats::load(dir);
        self.tunes = load_tunes(&dir.join("tunes")).0;
        self.repertoire = Repertoire::load(dir, &self.tunes);
        self.apply(config);
    }

    fn apply(&mut self, config: Config) {
        self.repertoire.everyone = config.known_tunes.clone();
        self.repertoire.reading_ticks = (config.reading_minutes * 1200.0) as u32;
        self.audience.config = config;
    }

    /// Other settings, the server running.
    pub fn set_config(&mut self, host: &mut dyn ServerHost, config: Config) {
        self.apply(config);
        for player in host.players().server_players() {
            self.send_known(host, player);
        }
    }

    fn starters_file(&self) -> PathBuf {
        self.dir.join("starters.txt")
    }

    fn save_starters(&self) {
        let mut lines: Vec<String> = self.starters.iter().map(|u| format!("{u:032x}")).collect();
        lines.sort();
        let write = std::fs::create_dir_all(&self.dir)
            .and_then(|()| std::fs::write(self.starters_file(), lines.join("\n") + "\n"));
        if let Err(e) = write {
            log::error!("instruments: can't save the first instruments given: {e}");
        }
    }

    pub fn stop(&mut self, host: &mut dyn ServerHost) {
        self.stats.save();
        self.repertoire.save();
        self.band = Band::default();
        self.puppets.clear();
        self.audience.stop(host);
        self.bursts.stop(host);
    }

    pub fn level_ticked(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        self.audience.level_ticked(host, level, self.now);
    }

    pub fn pass_hat(&mut self, host: &mut dyn ServerHost, player: PlayerRef, entity: i32) {
        self.audience.pass_hat(host, player, entity, self.now);
    }

    pub fn blow(&mut self, blow: Blow) {
        if self.blows.len() < 256 {
            self.blows.push(blow);
        }
    }

    // ---- Free play ----

    pub fn note(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        seq: u32,
        sound: Sound,
        on: bool,
    ) {
        let Some((instrument, quality, wear)) = holding(&*host, player) else {
            return;
        };
        if wear == Wear::Broken || !plays_or_rolls(instrument, sound) {
            return;
        }
        // An accessory's hit, only from a drum that carries it.
        if let Sound::Extra(n) = sound
            && !crate::percussion::held_has(&*host, player, n)
        {
            return;
        }
        let entity = player.entity().id();
        if on {
            let second = self.now / 20;
            let count = self.rate.entry(entity).or_insert((second, 0));
            if count.0 != second {
                *count = (second, 0);
            }
            count.1 += 1;
            if count.1 > NOTES_PER_SECOND {
                return;
            }
        }
        if on {
            self.last_note.insert(entity, (self.now, instrument));
            self.stats.noted(player.uuid(), instrument);
            let luck = play::seed(&[u64::from(entity), u64::from(seq), u64::from(sound.code())]);
            let wrong = play::goes_wrong(quality, luck);
            self.audience.played(player, self.now, quality.wrong, wrong);
        }
        let note = Note {
            entity,
            instrument,
            quality,
            seq,
            sound,
            on,
        };
        let Some(at) = player.entity().position(&*host) else {
            return;
        };
        let around: Vec<PlayerRef> = players_near(&*host, player.level(&*host), at)
            .into_iter()
            .filter(|p| *p != player)
            .collect();
        send(host, &around, proto::HEARD, proto::write_heard(&note));
    }

    // ---- Sessions ----

    pub fn ask(&mut self, host: &mut dyn ServerHost, player: PlayerRef, tune: usize, toggle: bool) {
        let Some((instrument, quality, wear)) = holding(&*host, player) else {
            return;
        };
        let Some(music) = self.tunes.get(tune).cloned() else {
            return;
        };
        if wear == Wear::Broken {
            action_bar(
                host,
                player,
                "Instrument hors d'usage : répare-le à l'enclume.",
            );
            return;
        }
        let (Some(at), Some(level)) = (player.entity().position(&*host), player.dimension(&*host))
        else {
            return;
        };
        let drunk = self.drinks.level(player.uuid(), self.now);
        let asking = Player {
            entity: player.entity().id(),
            instrument,
            voice: None,
            quality: quality.tipsy(teuf::drunk_wrong(drunk)),
            level: level.to_string(),
            at,
        };
        let near = self
            .band
            .near(&asking.level, at, self.now)
            .map_or(music.name.clone(), |s| s.tune().name.clone());
        let uuid = player.uuid();
        let repertoire = &self.repertoire;
        let knows = |t: &Tune| repertoire.progress(uuid, t, instrument);
        let reading = self.audience.config.learn_by_reading;
        let on = instrument.on_it();
        let line = match self.band.ask(
            &asking,
            (tune, music.clone()),
            toggle,
            self.now,
            knows,
            reading,
        ) {
            Outcome::Started(id) => {
                self.brought(id, uuid);
                self.send_session(host, id);
                let others = self.lately.others(uuid, id, tune, self.now);
                let change = match (others as f64 * teuf::PER_TUNE * 100.0).round() {
                    0.0 => String::new(),
                    percent => format!(" Ça change : teuf +{percent} %."),
                };
                format!(
                    "Tu joues « {} »{}.{change}",
                    music.name,
                    self.part_said(id, asking.entity)
                )
            }
            Outcome::Joined(id) => {
                self.brought(id, uuid);
                self.send_session(host, id);
                let part = self.part_said(id, asking.entity);
                format!("Tu rejoins la fanfare : « {near} »{part}.")
            }
            Outcome::Reading(id) => {
                self.brought(id, uuid);
                self.send_session(host, id);
                let part = self.part_said(id, asking.entity);
                format!("Tu déchiffres « {near} »{part} : gare aux fausses notes !")
            }
            Outcome::Left(id) => {
                self.send_session(host, id);
                "Tu arrêtes de jouer.".to_owned()
            }
            Outcome::Full => "La fanfare est complète.".to_owned(),
            Outcome::Unknown => format!(
                "Tu ne connais pas « {} » {on} : apprends-le sur sa partition, ou en le déchiffrant avec une fanfare.",
                music.name
            ),
            Outcome::CantRead => format!("Tu ne connais pas « {near} » {on}."),
        };
        action_bar(host, player, &line);
    }

    /// `uuid` comes to session `id` with what is left of their last teuf.
    fn brought(&mut self, id: u32, uuid: u128) {
        let teuf = self.lately.brings(uuid, self.now);
        self.band.brought(id, teuf, self.now);
    }

    /// " (Trompette 2)": the part `entity` plays in session `id`, when its
    /// tune has several for their instrument.
    fn part_said(&self, id: u32, entity: u32) -> String {
        let Some(session) = self.band.sessions.iter().find(|s| s.id == id) else {
            return String::new();
        };
        let Some(member) = session.members.iter().find(|m| m.entity == entity) else {
            return String::new();
        };
        match session.tune().voices(member.instrument) {
            0 | 1 => String::new(),
            n => format!(" ({})", part_label(member.instrument, member.voice, n)),
        }
    }

    /// Sends session `id` as it is (or its end) to the players around it.
    fn send_session(&self, host: &mut dyn ServerHost, id: u32) {
        let Some(session) = self.band.sessions.iter().find(|s| s.id == id) else {
            let everyone = host.players().server_players();
            send(host, &everyone, proto::SESSION, proto::write_ended(id));
            return;
        };
        let mut around: Vec<PlayerRef> = Vec::new();
        for member in &session.members {
            let Some((level, at)) = self.band.where_is(member.entity) else {
                continue;
            };
            let level = host.level(level);
            for p in players_near(&*host, level, at) {
                if !around.contains(&p) {
                    around.push(p);
                }
            }
        }
        send(host, &around, proto::SESSION, proto::write_session(session));
    }

    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        let Some(now) = host
            .level("minecraft:overworld")
            .and_then(|l| l.game_time(&*host))
        else {
            return;
        };
        self.now = now;
        let players = host.players().server_players();
        let by_entity: HashMap<u32, PlayerRef> =
            players.iter().map(|p| (p.entity().id(), *p)).collect();
        let ticked = {
            let host = &*host;
            let (drinks, puppets) = (&self.drinks, &self.puppets);
            self.band.tick(now, |entity| {
                let Some(player) = by_entity.get(&entity) else {
                    return puppet_place(host, puppets, entity);
                };
                // A beer too many makes wrong notes.
                let extra = teuf::drunk_wrong(drinks.level(player.uuid(), now));
                Some(Place {
                    level: player.dimension(host)?.to_string(),
                    at: player.entity().position(host)?,
                    holding: holding(host, *player)
                        .filter(|(_, _, wear)| *wear != Wear::Broken)
                        .map(|(i, q, _)| (i, q.tipsy(extra))),
                })
            })
        };
        let band = &self.band;
        self.puppets.retain(|e, _| band.session_of(*e).is_some());
        for (entity, tune, ticks) in ticked.read {
            if let Some(player) = by_entity.get(&entity) {
                self.read(host, *player, tune, ticks);
            }
        }
        // The sessions' notes count for the audience as the clients play them.
        for session in &self.band.sessions {
            let beat = i64::from(session.tune().beat);
            for member in &session.members {
                let Some(player) = by_entity.get(&member.entity) else {
                    continue;
                };
                self.audience.in_tune(*player, beat, session.start);
                for due in session::due(session, member, now - 1, now) {
                    // An accessory's hit without the accessory isn't played.
                    if !member.quality.sounds(due.note.sound) {
                        continue;
                    }
                    let luck = play::seed(&[
                        u64::from(session.id),
                        u64::from(member.entity),
                        u64::from(due.round),
                        due.index as u64,
                    ]);
                    let wrong = play::goes_wrong(member.quality, luck);
                    self.audience
                        .played(*player, now, member.quality.wrong, wrong);
                    let notes = self.notes.entry(member.entity).or_default();
                    notes.push_back((now, !wrong));
                    let kept = teuf::ACCURACY_BARS * session.bar_ticks();
                    while notes.front().is_some_and(|(at, _)| now - at > kept) {
                        notes.pop_front();
                    }
                    self.stats.noted(player.uuid(), member.instrument);
                }
                // A rest is still playing.
                self.audience.played_rest(*player, now);
            }
        }
        if now % 20 == 0 {
            let band = &self.band;
            self.audience.regroup(&*host, now, |entity| {
                band.session_of(entity).map_or(0.0, |s| s.teuf)
            });
            self.warm_up(&*host, &by_entity, now);
            self.keep_teufs(host, &by_entity);
            self.tell_records(host);
            self.repertoire.save_if_due();
        }
        self.bursts.tick(host, now);
        self.count_playing(&*host, &by_entity, now);
        let resend = now % RESEND == 0;
        let ids: Vec<u32> = if resend {
            self.band.sessions.iter().map(|s| s.id).collect()
        } else {
            ticked.changed
        };
        for id in ids.into_iter().chain(ticked.ended) {
            self.send_session(host, id);
        }
        for uuid in std::mem::take(&mut self.welcome) {
            match players.iter().find(|p| p.uuid() == uuid) {
                Some(player) => self.welcome(host, *player),
                None => self.welcome.push(uuid),
            }
        }
        for blow in std::mem::take(&mut self.blows) {
            bonk(host, &blow, now);
        }
        if now % 20 == 0 {
            self.rate.clear();
        }
        let due: Vec<u128> = self
            .to_ask
            .iter()
            .filter(|(_, at)| now >= *at)
            .map(|(u, _)| *u)
            .collect();
        self.to_ask.retain(|(_, at)| now < *at);
        for uuid in due {
            if let Some(player) = players.iter().find(|p| p.uuid() == uuid) {
                self.offer_starter(host, *player);
            }
        }
    }

    // ---- Other mods' bands ----

    /// Other mods' people (`musicians`: entity ids, what they play and
    /// which part of it, None for the next one free) start tune `tune` (its
    /// id) together: those without a part in it stay out. The band's id, or
    /// why not.
    pub fn start_band(
        &mut self,
        host: &mut dyn ServerHost,
        tune: &str,
        musicians: &[(u32, Instrument, Option<u8>)],
    ) -> Result<u32, String> {
        let (n, music) = self
            .tunes
            .find(tune)
            .map(|(n, music)| (n, music.clone()))
            .ok_or_else(|| format!("no tune {tune}"))?;
        let quality = puppet_quality();
        let mut players = Vec::new();
        for &(entity, instrument, voice) in musicians {
            let has_part = match voice {
                Some(v) => !music.part(instrument, v).is_empty(),
                None => music.has_part(instrument),
            };
            if !has_part {
                continue;
            }
            let Some(e) = host.entity(entity) else {
                continue;
            };
            let level = e.level(&*host).and_then(|l| l.dimension().id(&*host));
            let (Some(level), Some(at)) = (level, e.position(&*host)) else {
                continue;
            };
            players.push(Player {
                entity,
                instrument,
                voice,
                quality,
                level,
                at,
            });
        }
        if players.is_empty() {
            return Err(format!("nobody has a part in {tune}"));
        }
        for player in &players {
            // Out of an earlier band of theirs.
            self.band.leave(player.entity);
            self.puppets
                .insert(player.entity, (player.instrument, quality));
        }
        let id = self.band.start((n, music), &players, self.now);
        self.send_session(host, id);
        Ok(id)
    }

    /// Band `id` stops at once, for everyone in it: every client hears it end.
    pub fn stop_band(&mut self, host: &mut dyn ServerHost, id: u32) {
        if self.band.stop(id) {
            self.send_session(host, id);
        }
        let band = &self.band;
        self.puppets.retain(|e, _| band.session_of(*e).is_some());
    }

    /// Whether band `id` still plays.
    pub fn band_playing(&self, id: u32) -> bool {
        self.band.sessions.iter().any(|s| s.id == id)
    }

    // ---- Stats ----

    /// One more tick for each player playing: in a session, or who started
    /// a note in the last `PLAYING` ticks.
    fn count_playing(
        &mut self,
        host: &dyn ServerHost,
        by_entity: &HashMap<u32, PlayerRef>,
        now: i64,
    ) {
        self.last_note.retain(|_, (at, _)| now - *at < PLAYING);
        let mut playing: HashMap<u32, Instrument> = self
            .last_note
            .iter()
            .map(|(entity, (_, instrument))| (*entity, *instrument))
            .collect();
        for session in &self.band.sessions {
            for member in &session.members {
                playing.insert(member.entity, member.instrument);
            }
        }
        for (entity, instrument) in playing {
            if let Some(player) = by_entity.get(&entity) {
                self.stats.played(player.uuid(), instrument);
            }
        }
        if self.stats.due() {
            for player in by_entity.values() {
                if let Some(name) = player.name(host) {
                    self.stats.seen(player.uuid(), name);
                }
            }
            self.stats.save();
        }
    }

    /// `player` finished drinking a beer.
    pub fn drank(&mut self, host: &mut dyn ServerHost, player: PlayerRef) {
        self.stats.drank(player.uuid(), player.name(&*host));
        let (level, left) = self.drinks.drank(player.uuid(), self.now);
        action_bar(host, player, &teuf::beer_line(level, left));
        let dizzy = level.saturating_sub(teuf::DIZZY_FROM) * teuf::DIZZY;
        if dizzy > 0
            && let Some(key) = host.effect_key("minecraft:nausea")
        {
            let effect = mod_api::ActiveEffect::new(key, dizzy as i32, 0, false, true, true);
            let _ = LivingRef::new(player.entity()).add_effect(host, &effect);
        }
    }

    /// The police took `player` in.
    pub fn arrested(&mut self, host: &dyn ServerHost, player: PlayerRef) {
        self.stats.arrested(player.uuid(), player.name(host));
    }

    /// The bands playing: tune, teuf, players (`uuid` of a player entity).
    pub fn bands(&self, uuid: impl Fn(u32) -> Option<u128>) -> Vec<crate::BandTeuf> {
        self.band
            .sessions
            .iter()
            .map(|s| crate::BandTeuf {
                tune: s.tune().name.clone(),
                teuf: teuf::whole(s.teuf),
                players: s.members.iter().filter_map(|m| uuid(m.entity)).collect(),
            })
            .collect()
    }

    /// The players playing lately, with their band's teuf and beat.
    pub fn playing(&self, host: &dyn ServerHost) -> Vec<crate::Playing> {
        let bands: HashMap<u32, (u32, u32)> = self
            .band
            .sessions
            .iter()
            .flat_map(|s| {
                s.members
                    .iter()
                    .map(|m| (m.entity, (s.id, teuf::whole(s.teuf))))
            })
            .collect();
        self.audience
            .recent(self.now - PLAYING_LATELY)
            .into_iter()
            .filter_map(|r| {
                let band = bands.get(&r.player.entity().id()).copied();
                Some(crate::Playing {
                    player: r.player.uuid(),
                    dimension: r.player.dimension(host)?.to_string(),
                    at: r.player.entity().position(host).unwrap_or(r.at),
                    teuf: band.map_or(0, |b| b.1),
                    beat: r.beat.unwrap_or((FREE_BEAT, 0)),
                    band: band.map(|b| b.0),
                })
            })
            .collect()
    }

    /// Once a second: the bands' teufs in the stats, the records they beat,
    /// to tell, and the scores over their heads.
    fn keep_teufs(&mut self, host: &mut dyn ServerHost, by_entity: &HashMap<u32, PlayerRef>) {
        let mut feats = Vec::new();
        for session in &self.band.sessions {
            // Other mods' people make no records, nor help anyone beat one.
            if session
                .members
                .iter()
                .any(|m| self.puppets.contains_key(&m.entity))
            {
                continue;
            }
            let teuf = teuf::whole(session.earned);
            let mut names = Vec::new();
            let mut beaten = Vec::new();
            let mut players = Vec::new();
            for member in session.members.iter().filter(|m| m.joined <= self.now) {
                if let Some(player) = by_entity.get(&member.entity) {
                    if teuf > self.stats.best_teuf(player.uuid()) {
                        beaten.push(player.uuid());
                    }
                    self.stats.teuf(player.uuid(), member.instrument, teuf);
                    names.extend(player.name(&*host));
                    players.push(*player);
                }
            }
            let tune = session.tune();
            if names.is_empty() {
                continue;
            }
            let record = self.stats.tune_record(&tune.id).map_or(0, |r| r.1);
            if let Some(feat) = self.bursts.saw(session.id, teuf, record) {
                feats.push((session.id, players, feat));
            }
            let band = (teuf > record).then(|| names.clone());
            self.records
                .saw(session.id, &tune.name, teuf, &beaten, band);
            self.stats.tune_teuf(&tune.id, &tune.name, teuf, names);
        }
        let sessions = &self.band.sessions;
        self.bursts.keep(|id| sessions.iter().any(|s| s.id == id));
        for (id, players, feat) in feats {
            let at: Vec<[f64; 3]> = players
                .iter()
                .filter_map(|p| p.entity().position(&*host))
                .collect();
            let (Some(level), Some(dimension)) = (
                players[0].level(&*host),
                players[0].dimension(&*host).map(|d| d.to_string()),
            ) else {
                continue;
            };
            if !at.is_empty() {
                let middle =
                    [0, 1, 2].map(|k| at.iter().map(|p| p[k]).sum::<f64>() / at.len() as f64);
                self.bursts
                    .show(host, level, &dimension, id, middle, feat, self.now);
            }
        }
    }

    /// A firework burst at `at`.
    pub fn firework(&mut self, at: [f64; 3]) {
        self.fireworks.push((self.now, at));
    }

    /// Once a second: each band's teuf, from how right its musicians play,
    /// how drunk they are and who dances around it.
    fn warm_up(&mut self, host: &dyn ServerHost, by_entity: &HashMap<u32, PlayerRef>, now: i64) {
        self.notes
            .retain(|entity, _| self.band.session_of(*entity).is_some());
        let here: HashMap<u32, [f64; 3]> = by_entity
            .iter()
            .filter_map(|(e, p)| Some((*e, p.entity().position(host)?)))
            .collect();
        // Players standing still with their hands free dance by a band.
        let dancing: Vec<[f64; 3]> = by_entity
            .iter()
            .filter(|(e, _)| self.band.session_of(**e).is_none())
            .filter_map(|(e, p)| {
                let at = *here.get(e)?;
                let was = self.was.get(e)?;
                let still = session::distance(at, *was) < 0.3;
                let living = LivingRef::new(p.entity());
                let free = [Hand::Main, Hand::Off]
                    .iter()
                    .all(|h| living.hand_item(host, *h).is_none_or(|s| s.count() == 0));
                (still && free).then_some(at)
            })
            .collect();
        self.was = here;
        let (notes, drinks, audience) = (&self.notes, &self.drinks, &self.audience);
        let lately = &self.lately;
        let musician = |s: &Session, member: &session::Member| {
            let right = notes.get(&member.entity).map_or((0, 0), |n| {
                let right = n.iter().filter(|(_, r)| *r).count();
                (right, n.len())
            });
            let accuracy = match right {
                (_, 0) => 1.0 - member.quality.wrong,
                (r, n) => r as f64 / n as f64,
            };
            let uuid = by_entity.get(&member.entity).map(|p| p.uuid());
            let drunk = uuid.map_or(0, |u| drinks.level(u, now));
            let others = uuid.map_or(0, |u| lately.others(u, s.id, s.tune, now));
            teuf::Musician {
                accuracy,
                drunk,
                tier: member.quality.tier,
                others,
            }
        };
        let positions: Vec<(u32, [f64; 3])> = self
            .band
            .sessions
            .iter()
            .flat_map(|s| s.members.iter().map(|m| (m.entity, s.id)))
            .filter_map(|(e, id)| {
                let at = self.was.get(&e).copied();
                Some((id, at.or_else(|| self.band.where_is(e).map(|(_, at)| at))?))
            })
            .collect();
        let dancers = |session: &Session| {
            let near = |at: [f64; 3]| {
                positions.iter().any(|(id, m)| {
                    *id == session.id && session::distance(*m, at) <= teuf::DANCE_RANGE
                })
            };
            let players = if teuf::whole(session.teuf) >= teuf::DANCE_FROM {
                dancing.iter().filter(|at| near(**at)).count()
            } else {
                0
            };
            players + audience.dancing(host, near) + other_dancers(near)
        };
        self.fireworks
            .retain(|(at, _)| (0..teuf::FIREWORK_TICKS).contains(&(now - at)));
        let above: HashMap<u32, usize> = self
            .band
            .sessions
            .iter()
            .map(|s| {
                let places: Vec<_> = (s.members.iter())
                    .filter_map(|m| self.band.where_is(m.entity))
                    .collect();
                let seen = (self.fireworks.iter())
                    .filter(|(_, at)| places.iter().any(|(_, p)| teuf::lights(*at, *p)));
                (s.id, seen.count())
            })
            .collect();
        let fireworks = |s: &Session| above.get(&s.id).copied().unwrap_or(0);
        self.band.warm_up(now, musician, dancers, fireworks);
        for session in &self.band.sessions {
            for member in session.members.iter().filter(|m| m.joined <= now) {
                if let Some(player) = by_entity.get(&member.entity) {
                    let (id, tune, teuf) = (session.id, session.tune, session.earned);
                    self.lately.plays(player.uuid(), id, tune, teuf, now);
                }
            }
        }
    }

    /// The records beaten by the bands that just finished, or whose teuf
    /// fell back: the tune's to everyone, else each player's to them.
    fn tell_records(&mut self, host: &mut dyn ServerHost) {
        let playing: Vec<(u32, u32)> = self
            .band
            .sessions
            .iter()
            .map(|s| (s.id, teuf::whole(s.teuf)))
            .collect();
        for feat in self.records.due(&playing) {
            match &feat.band {
                Some(players) => {
                    let line = format!(
                        "Record de teuf sur « {} » : {} ! Bravo à {}.",
                        feat.tune,
                        feat.teuf,
                        crate::stats::names(players)
                    );
                    for player in host.players().server_players() {
                        tell(host, player, &line);
                    }
                }
                None => {
                    for (uuid, best) in &feat.personal {
                        if let Some(player) = host.player(*uuid) {
                            let line = format!(
                                "Nouveau record personnel : teuf {best} sur « {} » !",
                                feat.tune
                            );
                            tell(host, player, &line);
                        }
                    }
                }
            }
        }
    }

    // ---- Tunes and scores ----

    /// A player who just came: the server's own tunes, and what they know.
    fn welcome(&mut self, host: &mut dyn ServerHost, player: PlayerRef) {
        let first = self.tunes.len() - self.tunes.extra().len();
        for (n, tune) in self.tunes.extra().iter().enumerate() {
            send(
                host,
                &[player],
                proto::TUNE,
                proto::write_tune(first + n, tune),
            );
        }
        self.send_known(host, player);
    }

    /// Reads the tunes' folder again and sends everyone what changed, the
    /// server running: the bands playing a tune that changed stop. A tune
    /// whose file is gone stays until the server restarts, since the tunes
    /// go by their number. `known` is the tunes everyone knows, if the
    /// config can be read.
    pub fn reload_tunes(
        &mut self,
        host: &mut dyn ServerHost,
        known: Option<Vec<String>>,
    ) -> String {
        if let Some(known) = known {
            self.repertoire.everyone = known;
        }
        let (fresh, wrong) = load_tunes(&self.dir.join("tunes"));
        let update = self.tunes.update(&fresh);
        let playing: Vec<u32> = self
            .band
            .sessions
            .iter()
            .filter(|s| update.changed.contains(&s.tune))
            .map(|s| s.id)
            .collect();
        for id in playing {
            self.band.stop(id);
            self.send_session(host, id);
        }
        let everyone = host.players().server_players();
        for n in update.changed.iter().chain(&update.added) {
            if let Some(tune) = self.tunes.get(*n) {
                send(host, &everyone, proto::TUNE, proto::write_tune(*n, tune));
            }
        }
        for player in everyone {
            self.send_known(host, player);
        }
        let mut said = format!(
            "Morceaux relus : {} nouveau(x), {} modifié(s).",
            update.added.len(),
            update.changed.len()
        );
        if !update.gone.is_empty() {
            let gone = update.gone.join(", ");
            said += &format!(" Retirés au prochain redémarrage : {gone}.");
        }
        if !wrong.is_empty() {
            said += &format!(" Refusés (voir le journal) : {}.", wrong.join(", "));
        }
        said
    }

    fn send_known(&self, host: &mut dyn ServerHost, player: PlayerRef) {
        let r = &self.repertoire;
        let known: Vec<[u8; Instrument::COUNT]> = self
            .tunes
            .iter()
            .map(|tune| {
                Instrument::ALL.map(|i| match r.progress(player.uuid(), tune, i) {
                    Progress::Known => proto::KNOWN_BYTE,
                    Progress::Reading(percent) => percent,
                })
            })
            .collect();
        let reading = self.audience.config.learn_by_reading;
        let bytes = proto::write_known(reading, &known);
        send(host, &[player], proto::KNOWN, bytes);
    }

    /// `player` read tune number `tune` for `ticks` more.
    fn read(&mut self, host: &mut dyn ServerHost, player: PlayerRef, tune: usize, ticks: u32) {
        let entity = player.entity().id();
        let Some(member) = self
            .band
            .session_of(entity)
            .and_then(|s| s.members.iter().find(|m| m.entity == entity))
        else {
            return;
        };
        let instrument = member.instrument;
        let Some(music) = self.tunes.get(tune).cloned() else {
            return;
        };
        let uuid = player.uuid();
        let learned = self.repertoire.read(uuid, &music, instrument, ticks);
        let progress = self.repertoire.progress(uuid, &music, instrument);
        self.band.progressed(entity, progress);
        self.send_known(host, player);
        if learned {
            let line = format!(
                "Tu connais maintenant « {} » {} !",
                music.name,
                instrument.on_it()
            );
            tell(host, player, &line);
        }
    }

    /// A score used from `hand`: its tune learned, the score gone. False
    /// when it isn't a score.
    pub fn use_score(&mut self, host: &mut dyn ServerHost, uuid: u128, hand: Hand) -> bool {
        let Some(player) = host
            .players()
            .server_players()
            .into_iter()
            .find(|p| p.uuid() == uuid)
        else {
            return false;
        };
        let Some(stack) = LivingRef::new(player.entity()).hand_item(&*host, hand) else {
            return false;
        };
        let Some((instrument, id)) = score_of(&*host, &stack) else {
            return false;
        };
        let Some((_, tune)) = self.tunes.find(&id) else {
            tell(host, player, "Ce morceau n'est pas joué sur ce serveur.");
            return true;
        };
        let name = tune.name.clone();
        let on = instrument.on_it();
        if !self.repertoire.learn(uuid, &id, instrument) {
            action_bar(host, player, &format!("Tu connais déjà « {name} » {on}."));
            return true;
        }
        let slot = match hand {
            Hand::Main => player.selected_slot(&*host).map(|s| s as u32),
            Hand::Off => Some(OFFHAND_SLOT),
        };
        if let Some(slot) = slot {
            let _ = player.set_inventory_slot(host, slot, stack.shrink(1));
        }
        tell(host, player, &format!("Tu as appris « {name} » {on} !"));
        self.send_known(host, player);
        page_turn(host, player);
        true
    }

    /// For a shop: a score of each tune `player` doesn't know on the
    /// instrument in their hand, with the tune's id.
    pub fn scores_for(
        &self,
        host: &dyn ServerHost,
        player: PlayerRef,
    ) -> Option<Vec<(String, ItemStack)>> {
        let living = LivingRef::new(player.entity());
        let (instrument, _) = [Hand::Main, Hand::Off]
            .into_iter()
            .find_map(|hand| identify(&living.hand_item(host, hand)?))?;
        let tunes = self.tunes.iter().filter(|t| {
            t.has_part(instrument) && !self.repertoire.knows(player.uuid(), &t.id, instrument)
        });
        Some(
            tunes
                .filter_map(|t| Some((t.id.clone(), score_stack(host, t, instrument)?)))
                .collect(),
        )
    }

    /// An old score used from `hand`: deciphered into the score of one of
    /// the tunes not everyone knows, for the instrument in the other hand or
    /// any, one the player doesn't know if there is one. It stays when the
    /// server has no such tune. False when it isn't an old score.
    pub fn use_old_score(&mut self, host: &mut dyn ServerHost, uuid: u128, hand: Hand) -> bool {
        let Some(player) = host
            .players()
            .server_players()
            .into_iter()
            .find(|p| p.uuid() == uuid)
        else {
            return false;
        };
        let living = LivingRef::new(player.entity());
        let Some(stack) = living
            .hand_item(&*host, hand)
            .filter(|s| is_old_score(&*host, s))
        else {
            return false;
        };
        let other = match hand {
            Hand::Main => Hand::Off,
            Hand::Off => Hand::Main,
        };
        let held = living
            .hand_item(&*host, other)
            .and_then(|s| identify(&s))
            .map(|(i, _)| i);
        let roll = play::seed(&[uuid as u64, (uuid >> 64) as u64, self.now as u64]);
        let tunes = self.tunes.all();
        let Some((n, instrument)) = self.repertoire.decipher(uuid, tunes, held, roll) else {
            let line = "Aucun morceau sur ce serveur : la partition ancienne reste illisible.";
            action_bar(host, player, line);
            return true;
        };
        let tune = tunes[n].clone();
        let slot = match hand {
            Hand::Main => player.selected_slot(&*host).map(|s| s as u32),
            Hand::Off => Some(OFFHAND_SLOT),
        };
        let (Some(slot), Some(score)) = (slot, score_stack(&*host, &tune, instrument)) else {
            return true;
        };
        // The last one turns into the score in hand; else it comes beside.
        let done = match stack.shrink(1) {
            None => player.set_inventory_slot(host, slot, Some(score)).is_ok(),
            Some(rest) => {
                player.set_inventory_slot(host, slot, Some(rest)).is_ok()
                    && player.give_stack(host, score).is_ok()
            }
        };
        if !done {
            return true;
        }
        let on = instrument.on_it();
        let known = if self.repertoire.knows(uuid, &tune.id, instrument) {
            " Tu le connais déjà."
        } else {
            ""
        };
        let line = format!(
            "Tu déchiffres la partition ancienne : « {} » {on} !{known}",
            tune.name
        );
        tell(host, player, &line);
        page_turn(host, player);
        true
    }

    /// Writes the score of tune number `tune` for the instrument held, on a
    /// blank score from the inventory.
    pub fn write_score(&mut self, host: &mut dyn ServerHost, player: PlayerRef, tune: usize) {
        let Some((instrument, _, _)) = holding(&*host, player) else {
            return;
        };
        let Some(music) = self.tunes.get(tune).cloned() else {
            return;
        };
        let on = instrument.on_it();
        if !music.has_part(instrument) {
            let line = format!("« {} » : rien à jouer {on}.", music.name);
            action_bar(host, player, &line);
            return;
        }
        if !self.repertoire.knows(player.uuid(), &music.id, instrument) {
            let line = format!("Tu ne connais pas « {} » {on}.", music.name);
            action_bar(host, player, &line);
            return;
        }
        let blank = Identifier::parse(BLANK_SCORE)
            .ok()
            .and_then(|id| host.item_key(&id));
        let found = player
            .inventory_slots(&*host)
            .unwrap_or_default()
            .into_iter()
            .find(|(slot, s)| (*slot < 36 || *slot == OFFHAND_SLOT) && Some(s.item()) == blank);
        let Some((slot, stack)) = found else {
            action_bar(
                host,
                player,
                "Il te faut une partition vierge (papier et poche d'encre).",
            );
            return;
        };
        let Some(score) = score_stack(&*host, &music, instrument) else {
            return;
        };
        if player
            .set_inventory_slot(host, slot, stack.shrink(1))
            .is_err()
        {
            return;
        }
        if player.give_stack(host, score).is_ok() {
            let line = format!("Tu as écrit la partition de « {} » {on}.", music.name);
            tell(host, player, &line);
        }
    }

    /// The scale of the instrument held, changed.
    pub fn set_scale(&mut self, host: &mut dyn ServerHost, player: PlayerRef, scale: Scale) {
        let Some(slot) = player.selected_slot(&*host) else {
            return;
        };
        let Some(stack) = LivingRef::new(player.entity()).hand_item(&*host, Hand::Main) else {
            return;
        };
        let Some((instrument, _)) = identify(&stack).filter(|(i, _)| !i.is_drum()) else {
            return;
        };
        let Some(stack) = with_scale(stack, scale) else {
            return;
        };
        if player
            .set_inventory_slot(host, slot as u32, Some(stack))
            .is_ok()
        {
            let line = format!(
                "Gamme : {} — {} ({})",
                scale.name(0),
                scale.name(instrument.transposition()),
                instrument.in_key()
            );
            action_bar(host, player, &line);
        }
    }

    /// `player`'s stats, for their panel.
    pub fn send_mine(&self, host: &mut dyn ServerHost, player: PlayerRef) {
        let mine = self.stats.mine(player.uuid());
        let record = self
            .band
            .session_of(player.entity().id())
            .and_then(|s| self.stats.tune_record(&s.tune().id))
            .map(|(_, teuf, players)| (teuf, players.to_vec()));
        let bytes = proto::write_mine(&mine, record.as_ref());
        send(host, &[player], proto::MINE, bytes);
        self.send_known(host, player);
    }

    /// `/instruments partition`: scores of `tune` (an id, or `tout`) for
    /// `instrument` (an id, or `tout`), given to `player`.
    pub fn give_scores(
        &self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        tune: &str,
        instrument: &str,
    ) -> String {
        let tunes: Vec<&std::sync::Arc<Tune>> = if tune == "tout" {
            self.tunes.iter().collect()
        } else {
            self.tunes.find(tune).map(|(_, t)| t).into_iter().collect()
        };
        let instruments: Vec<Instrument> = if instrument == "tout" {
            Instrument::ALL.to_vec()
        } else {
            Instrument::from_id(instrument).into_iter().collect()
        };
        if tunes.is_empty() {
            let ids: Vec<&str> = self.tunes.iter().map(|t| t.id.as_str()).collect();
            return format!("Morceaux : {}, ou tout.", ids.join(", "));
        }
        if instruments.is_empty() {
            let ids: Vec<&str> = Instrument::ALL.iter().map(|i| i.id()).collect();
            return format!("Instruments : {}, ou tout.", ids.join(", "));
        }
        let mut given = 0;
        for tune in &tunes {
            // With "tout", only the instruments the tune has a part for.
            let parts = instruments
                .iter()
                .filter(|i| instruments.len() == 1 || tune.has_part(**i));
            for instrument in parts {
                if let Some(stack) = score_stack(&*host, tune, *instrument)
                    && player.give_stack(host, stack).is_ok()
                {
                    given += 1;
                }
            }
        }
        format!("{given} partition(s) données.")
    }

    // ---- The first instrument ----

    pub fn joined(&mut self, uuid: u128) {
        self.welcome.push(uuid);
        if !self.starters.contains(&uuid) {
            self.to_ask.push((uuid, self.now + STARTER_DELAY));
        }
    }

    /// A player left the game: their session hears of it at the next tick.
    pub fn left(&mut self, uuid: u128) {
        self.to_ask.retain(|(u, _)| *u != uuid);
        self.welcome.retain(|u| *u != uuid);
    }

    /// Opens the picker on `player`'s screen, unless they already chose.
    pub fn offer_starter(&mut self, host: &mut dyn ServerHost, player: PlayerRef) -> bool {
        if self.starters.contains(&player.uuid()) {
            return false;
        }
        send(host, &[player], proto::STARTER, Vec::new());
        true
    }

    pub fn choose(&mut self, host: &mut dyn ServerHost, player: PlayerRef, instrument: Instrument) {
        if self.starters.contains(&player.uuid()) || !instrument.starter() {
            return;
        }
        let Some(stack) = instrument_stack(&*host, instrument, Rarity::Normal, STARTER_WEAR) else {
            return;
        };
        match player.give_stack(host, stack) {
            Ok(()) => {
                self.starters.insert(player.uuid());
                self.save_starters();
                let (your, it, mend) = if instrument.feminine() {
                    ("ta", "Elle", "Répare-la")
                } else {
                    ("ton", "Il", "Répare-le")
                };
                let line = format!(
                    "Voilà {your} {} ! {it} a bien vécu… {mend} à l'enclume avec {}.",
                    instrument.name().to_lowercase(),
                    material(instrument)
                );
                tell(host, player, &line);
            }
            Err(e) => log::warn!("instruments: can't give a first instrument: {e:?}"),
        }
    }

    /// Lets `uuid` pick a first instrument again; true when they had one.
    pub fn reset_starter(&mut self, uuid: u128) -> bool {
        let had = self.starters.remove(&uuid);
        self.save_starters();
        had
    }
}

/// What a blow sounds like, and the trumpet's blast.
fn bonk(host: &mut dyn ServerHost, blow: &Blow, now: i64) {
    let Some(victim) = host.entity(blow.victim) else {
        return;
    };
    let (Some(at), Some(level)) = (victim.position(&*host), victim.level(&*host)) else {
        return;
    };
    let luck = crate::play::seed(&[u64::from(blow.victim), now as u64]);
    let pitch = if blow.broken {
        0.6
    } else {
        0.9 + (luck % 21) as f32 / 100.0
    };
    let sound = format!("instruments:bonk.{}", blow.instrument.id());
    let ear = [at[0], at[1] + 1.0, at[2]];
    let _ = level.play_sound(host, &sound, ear, SoundSource::Players, 1.0, pitch);
    if blow.instrument == Instrument::Trumpet && !blow.broken && luck.is_multiple_of(BLAST_ODDS) {
        blast(host, victim);
    }
}

/// The trumpet's blast in the ear: blind for a moment, dizzy for longer.
fn blast(host: &mut dyn ServerHost, victim: EntityRef) {
    let living = LivingRef::new(victim);
    for (effect, ticks) in [("minecraft:blindness", 30), ("minecraft:nausea", 80)] {
        if let Some(key) = host.effect_key(effect) {
            let effect = mod_api::ActiveEffect::new(key, ticks, 0, false, true, true);
            let _ = living.add_effect(host, &effect);
        }
    }
}

/// What `player` holds in their main hand, if it is one of the instruments:
/// which, how it sounds, how worn.
pub fn holding(host: &dyn Host, player: PlayerRef) -> Option<(Instrument, Quality, Wear)> {
    let stack = LivingRef::new(player.entity()).hand_item(host, Hand::Main)?;
    describe(&stack)
}

/// The instrument `stack` is, how it sounds and how worn it is.
pub fn describe(stack: &ItemStack) -> Option<(Instrument, Quality, Wear)> {
    let (instrument, rarity) = identify(stack)?;
    let wear = Wear::of(stack.damage(), rarity.durability());
    let shine = enchantment_level(stack, "instruments:lustre");
    let accuracy = enchantment_level(stack, "instruments:justesse");
    let mut quality = Quality::of(rarity, shine, accuracy, wear);
    if !instrument.is_drum() {
        quality.octave = enchantment_level(stack, "instruments:octave").min(3);
    }
    quality.accessories = accessories(stack);
    Some((instrument, quality, wear))
}

/// The accessories mounted on a drum, a bit for each of `ACCESSORY_HITS`.
pub fn accessories(stack: &ItemStack) -> u16 {
    crate::percussion::hits_mask(stack)
}

/// The server's own tunes from `dir`, after the built-in ones; the files
/// that are wrong left out, said in the log, and their names.
fn load_tunes(dir: &Path) -> (Tunes, Vec<String>) {
    let mut tunes = Tunes::default();
    let mut wrong = Vec::new();
    for (file, loaded) in crate::tunefile::load_dir(dir) {
        let added = loaded.and_then(|tune| {
            let size = proto::write_tune(tunes.len(), &tune).len();
            if size > MAX_TUNE_BYTES {
                return Err(format!("{size} bytes compiled, at most {MAX_TUNE_BYTES}"));
            }
            let summary = format!("{} ({}), {} bars", tune.id, tune.name, tune.bar_count());
            tunes.add(tune).map(|_| summary)
        });
        match added {
            Ok(summary) => log::info!("instruments: tune {summary} from tunes/{file}"),
            Err(e) => {
                log::error!("instruments: tunes/{file} left out: {e}");
                wrong.push(file);
            }
        }
    }
    (tunes, wrong)
}

/// The offhand's slot in a player's inventory.
const OFFHAND_SLOT: u32 = 40;

/// The instrument and tune id of a score.
pub fn score_of(host: &dyn Host, stack: &ItemStack) -> Option<(Instrument, String)> {
    let score = Identifier::parse(SCORE)
        .ok()
        .and_then(|id| host.item_key(&id))?;
    if stack.item() != score {
        return None;
    }
    let strings = stack.custom_model_data_strings();
    let instrument = Instrument::from_id(strings.first()?)?;
    Some((instrument, strings.get(1)?.clone()))
}

/// Whether `stack` is the hat.
pub fn is_hat(host: &dyn Host, stack: &ItemStack) -> bool {
    Identifier::parse(crate::hat::ITEM)
        .ok()
        .and_then(|id| host.item_key(&id))
        == Some(stack.item())
}

/// Whether `player` has the hat in a hand.
pub fn holds_hat(host: &dyn Host, player: PlayerRef) -> bool {
    [Hand::Main, Hand::Off].into_iter().any(|hand| {
        LivingRef::new(player.entity())
            .hand_item(host, hand)
            .is_some_and(|stack| is_hat(host, &stack))
    })
}

/// Whether `stack` is an old score, still to decipher.
pub fn is_old_score(host: &dyn Host, stack: &ItemStack) -> bool {
    Identifier::parse(OLD_SCORE)
        .ok()
        .and_then(|id| host.item_key(&id))
        .is_some_and(|key| stack.item() == key)
}

/// What the mod adds to loot table `id`: a beer or two, sometimes, in the
/// game's village houses' chests; an old score in about two of the villages
/// mod's houses in seven, one at most.
pub fn extra_loot(id: &str) -> Option<Value> {
    if id == VILLAGE_HOUSE_CHEST {
        return Some(json!({
            "rolls": 1,
            "entries": [
                { "type": "minecraft:item", "name": OLD_SCORE, "weight": 2 },
                { "type": "minecraft:empty", "weight": 5 }
            ]
        }));
    }
    let house = id.starts_with("minecraft:chests/village/village_") && id.ends_with("_house");
    house.then(|| {
        json!({
            "rolls": 1,
            "entries": [
                {
                    "type": "minecraft:item",
                    "name": "instruments:beer",
                    "weight": 1,
                    "modifier": {
                        "type": "minecraft:set_count",
                        "count": { "type": "minecraft:uniform", "min": 1, "max": 2 }
                    }
                },
                { "type": "minecraft:empty", "weight": 2 }
            ]
        })
    })
}

/// A score of `tune` for `instrument`: its name, and what its picture
/// shows (the instrument, the tune's colour).
pub fn score_stack(host: &dyn Host, tune: &Tune, instrument: Instrument) -> Option<ItemStack> {
    let key = Identifier::parse(SCORE)
        .ok()
        .and_then(|id| host.item_key(&id))?;
    let mut stack = ItemStack::new(key, 1)?;
    let mut data = Compound::new();
    let strings = vec![
        Tag::String(instrument.id().into()),
        Tag::String(tune.id.as_str().into()),
    ];
    data.insert("strings".into(), Tag::List(strings));
    data.insert(
        "colors".into(),
        Tag::List(vec![Tag::Int(score_colour(&tune.id))]),
    );
    let name = Text::literal(score_name(&tune.name, instrument));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_model_data".into(), Tag::Compound(data));
    patch.insert("minecraft:item_name".into(), host.text_to_nbt(&name).ok()?);
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

/// "Partition : La Marche (trompette)".
pub fn score_name(tune: &str, instrument: Instrument) -> String {
    format!("Partition : {tune} ({})", instrument.name().to_lowercase())
}

/// A tune's colour on its scores' seal, from its id: the same everywhere.
pub fn score_colour(id: &str) -> i32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in id.bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    // A hue, fairly bright and saturated.
    let hue = f64::from(h % 360) / 60.0;
    let x = 1.0 - (hue % 2.0 - 1.0).abs();
    let (r, g, b) = match hue as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    let channel = |v: f64| (40.0 + v * 180.0).round() as i32;
    (channel(r) << 16) | (channel(g) << 8) | channel(b)
}

/// The scale `stack` plays: B flat major unless one was chosen.
pub fn scale_of(stack: &ItemStack) -> Scale {
    let data = stack.components().and_then(|c| {
        c.as_nbt()
            .iter()
            .find(|(k, _)| k.to_string_lossy() == "minecraft:custom_data")
            .map(|(_, v)| v)
    });
    let Some(Tag::Compound(data)) = data else {
        return Scale::default();
    };
    match data.iter().find(|(k, _)| k.to_string_lossy() == SCALE_DATA) {
        Some((_, Tag::Int(code))) => {
            let code = (*code).clamp(0, 255) as u8;
            Mode::from_index(code % 8)
                .and_then(|mode| Scale::new(code / 8, mode))
                .unwrap_or_default()
        }
        _ => Scale::default(),
    }
}

/// `stack` with `scale` kept in its custom data, the rest of it kept.
fn with_scale(mut stack: ItemStack, scale: Scale) -> Option<ItemStack> {
    let mut data = match stack.components().and_then(|c| {
        c.as_nbt()
            .iter()
            .find(|(k, _)| k.to_string_lossy() == "minecraft:custom_data")
            .map(|(_, v)| v.clone())
    }) {
        Some(Tag::Compound(data)) => data,
        _ => Compound::new(),
    };
    let code = i32::from(scale.tonic) * 8 + i32::from(scale.mode.index());
    data.insert(SCALE_DATA.into(), Tag::Int(code));
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

/// The level of enchantment `id` on `stack`, 0 without it.
pub fn enchantment_level(stack: &ItemStack, id: &str) -> u8 {
    let Some(components) = stack.components() else {
        return 0;
    };
    let Some(Tag::Compound(enchantments)) = components
        .as_nbt()
        .iter()
        .find(|(k, _)| k.to_string_lossy() == "minecraft:enchantments")
        .map(|(_, v)| v)
    else {
        return 0;
    };
    // Written as a map of levels, or under "levels" as older saves have it.
    let levels = match enchantments
        .iter()
        .find(|(k, _)| k.to_string_lossy() == "levels")
    {
        Some((_, Tag::Compound(levels))) => levels,
        _ => enchantments,
    };
    levels
        .iter()
        .find(|(k, _)| k.to_string_lossy() == id)
        .and_then(|(_, v)| match v {
            Tag::Int(n) => Some((*n).clamp(0, 255) as u8),
            Tag::Byte(n) => Some((*n).max(0) as u8),
            Tag::Short(n) => Some((*n).clamp(0, 255) as u8),
            _ => None,
        })
        .unwrap_or(0)
}

/// A drum's roll and flam come from the key, not the item's hits list.
fn plays_or_rolls(instrument: Instrument, sound: Sound) -> bool {
    instrument.plays(sound)
}

/// What mends `instrument` at the anvil, in French.
/// How other mods' people play: Légendaire instruments, every octave and
/// accessory, so that the tune sounds as written.
fn puppet_quality() -> Quality {
    Quality {
        octave: 3,
        accessories: (1 << crate::ACCESSORY_HITS.len()) - 1,
        ..Quality::of(Rarity::Legendary, 0, 0, Wear::Fine)
    }
}

/// Where one of other mods' people playing in a band is: None once it is
/// dead or gone.
fn puppet_place(
    host: &dyn ServerHost,
    puppets: &HashMap<u32, (Instrument, Quality)>,
    entity: u32,
) -> Option<Place> {
    let &(instrument, quality) = puppets.get(&entity)?;
    let e = host.entity(entity)?;
    if !host.entity_is_valid(e) || host.living(e)?.alive(host) != Some(true) {
        return None;
    }
    Some(Place {
        level: e.level(host)?.dimension().id(host)?,
        at: e.position(host)?,
        holding: Some((instrument, quality)),
    })
}

pub fn material(instrument: Instrument) -> &'static str {
    match instrument {
        Instrument::Triangle | Instrument::Flute => "des lingots de fer",
        Instrument::Maracas
        | Instrument::Claves
        | Instrument::Guiro
        | Instrument::Clarinet
        | Instrument::Marimba => "des planches",
        _ if instrument.is_drum() => "du cuir",
        _ => "des lingots de cuivre",
    }
}

/// An instrument as an item: `wear` from 0 (new) to 1 (out of order).
pub fn instrument_stack(
    host: &dyn Host,
    instrument: Instrument,
    rarity: Rarity,
    wear: f64,
) -> Option<ItemStack> {
    let id = format!(
        "instruments:{}",
        crate::instrument::item_path(instrument, rarity)
    );
    let key = host.item_key(&Identifier::parse(&id).ok()?)?;
    let mut stack = ItemStack::new(key, 1)?;
    let max = rarity.durability();
    let damage = (wear.clamp(0.0, 1.0) * f64::from(max)).round() as u32;
    stack.set_damage(damage.min(max - 1));
    Some(stack)
}

/// Bottle caps `player` has in their inventory.
pub fn count_caps(host: &dyn ServerHost, player: PlayerRef) -> u32 {
    caps(host, player).iter().map(|(_, s)| s.count()).sum()
}

fn caps(host: &dyn ServerHost, player: PlayerRef) -> Vec<(u32, ItemStack)> {
    let Some(cap) = Identifier::parse(BOTTLE_CAP)
        .ok()
        .and_then(|id| host.item_key(&id))
    else {
        return Vec::new();
    };
    player
        .inventory_slots(host)
        .unwrap_or_default()
        .into_iter()
        .filter(|(slot, s)| *slot < 36 && s.item() == cap)
        .collect()
}

/// Takes `count` bottle caps from `player`'s inventory: all of them, or
/// none when they have fewer.
pub fn take_caps(host: &mut dyn ServerHost, player: PlayerRef, count: u32) -> bool {
    let found = caps(&*host, player);
    if found.iter().map(|(_, s)| s.count()).sum::<u32>() < count {
        return false;
    }
    let mut left = count;
    for (slot, stack) in found {
        if left == 0 {
            break;
        }
        let take = left.min(stack.count());
        left -= take;
        let rest = stack.count() - take;
        let new = if rest == 0 {
            None
        } else {
            let mut s = stack.clone();
            let _ = s.set_count(rest);
            Some(s)
        };
        if player.set_inventory_slot(host, slot, new).is_err() {
            log::error!("instruments: couldn't take bottle caps from slot {slot}");
            return false;
        }
    }
    true
}

/// Gives `player` `count` bottle caps (what doesn't fit drops at their feet).
pub fn give_caps(host: &mut dyn ServerHost, player: PlayerRef, count: u32) -> bool {
    let Some(cap) = Identifier::parse(BOTTLE_CAP)
        .ok()
        .and_then(|id| host.item_key(&id))
    else {
        return false;
    };
    let mut left = count;
    while left > 0 {
        let n = left.min(64);
        let Some(stack) = ItemStack::new(cap, n) else {
            return false;
        };
        if player.give_stack(host, stack).is_err() {
            return false;
        }
        left -= n;
    }
    true
}

fn players_near(host: &dyn ServerHost, level: Option<LevelRef>, at: [f64; 3]) -> Vec<PlayerRef> {
    host.players()
        .server_players()
        .into_iter()
        .filter(|p| level.is_some() && p.level(host) == level)
        .filter(|p| {
            p.entity()
                .position(host)
                .is_some_and(|pos| session::distance(pos, at) <= HEARING)
        })
        .collect()
}

fn send(host: &mut dyn ServerHost, to: &[PlayerRef], id: &str, bytes: Vec<u8>) {
    if !to.is_empty() {
        let _ = host.send_payload_to_players(to, &PayloadId(id.into()), PayloadBytes(bytes));
    }
}

/// A page turned, where `player` stands.
fn page_turn(host: &mut dyn ServerHost, player: PlayerRef) {
    let at = player.entity().position(&*host);
    if let (Some(at), Some(level)) = (at, player.level(&*host)) {
        let _ = level.play_sound(
            host,
            "minecraft:item.book.page_turn",
            at,
            SoundSource::Players,
            1.0,
            1.0,
        );
    }
}

fn action_bar(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.action_bar(host, Text::literal(line));
}

pub fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.tell(host, Text::literal(line));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_mods_dancers_count_near_and_replace_their_list() {
        let near = |at: [f64; 3]| at[0].abs() < 16.0;
        set_dancers("test-a", vec![[1.0, 0.0, 0.0], [40.0, 0.0, 0.0]]);
        set_dancers("test-b", vec![[2.0, 0.0, 0.0]]);
        assert_eq!(other_dancers(near), 2);
        set_dancers("test-a", Vec::new());
        assert_eq!(other_dancers(near), 1);
        set_dancers("test-b", Vec::new());
    }

    #[test]
    fn an_old_score_in_two_village_houses_in_seven() {
        let pool = extra_loot("villages:chests/house").unwrap();
        // One roll of one item: never two old scores in a chest.
        assert_eq!(pool["rolls"], 1);
        let entries = pool["entries"].as_array().unwrap();
        let weight = |kind: &str| -> f64 {
            entries
                .iter()
                .filter(|e| e["type"] == kind)
                .map(|e| e["weight"].as_f64().unwrap())
                .sum()
        };
        let score =
            weight("minecraft:item") / (weight("minecraft:item") + weight("minecraft:empty"));
        assert!((0.25..=1.0 / 3.0).contains(&score), "{score}");
        let item = entries
            .iter()
            .find(|e| e["type"] == "minecraft:item")
            .unwrap();
        assert_eq!(item["name"], OLD_SCORE);
        assert!(item.get("modifier").is_none());
        // The game's village houses: a beer, sometimes.
        let beer = extra_loot("minecraft:chests/village/village_plains_house").unwrap();
        assert_eq!(beer["entries"][0]["name"], "instruments:beer");
        assert_eq!(
            beer["entries"][0]["modifier"]["type"],
            "minecraft:set_count"
        );
        assert!(extra_loot("minecraft:chests/village/village_weaponsmith").is_none());
        assert!(extra_loot("minecraft:chests/simple_dungeon").is_none());
    }

    #[test]
    fn a_tunes_seal_colour_is_the_same_everywhere() {
        // As the platform's chest writes them too.
        assert_eq!(score_colour("marche"), 0xdcb528);
        assert_eq!(score_colour("riff"), 0x28dcd0);
        assert_eq!(score_colour("au_clair_de_la_lune"), 0x28c4dc);
        assert_eq!(
            score_name("La Marche", Instrument::Trumpet),
            "Partition : La Marche (trompette)"
        );
    }
}
