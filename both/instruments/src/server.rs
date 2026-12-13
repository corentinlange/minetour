//! The server half: free play heard by the players around, the band's
//! sessions, the bonks, and each new player's first instrument.
use crate::audience::Audience;
use crate::instrument::{Instrument, Quality, Rarity, Sound, Wear};
use crate::play;
use crate::proto::{self, Note};
use crate::session::{self, Band, Outcome, Place, Player};
use crate::stats::Stats;
use mod_api::{
    EntityRef, Hand, Host, Identifier, ItemKey, ItemStack, LevelRef, LivingRef, PayloadBytes,
    PayloadId, PlayerRef, ServerHost, SoundSource, Tag, Text,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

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
/// The beer, counted in the stats when drunk.
pub const BEER: &str = "instruments:beer";
/// The bottle cap, the players' money.
pub const BOTTLE_CAP: &str = "instruments:bottle_cap";

/// A blow given with an instrument, heard in the damage hook.
pub struct Blow {
    pub victim: u32,
    pub instrument: Instrument,
    /// The instrument is out of order: no damage, a sad sound.
    pub broken: bool,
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
    /// The last note each player entity started, and on what.
    last_note: HashMap<u32, (i64, Instrument)>,
    now: i64,
}

impl Server {
    pub fn start(&mut self, dir: &Path) {
        self.dir = dir.to_path_buf();
        self.starters = std::fs::read_to_string(self.starters_file())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| u128::from_str_radix(l.trim(), 16).ok())
            .collect();
        self.stats = Stats::load(dir);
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
        self.band = Band::default();
        self.audience.stop(host);
    }

    pub fn level_ticked(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        self.audience.level_ticked(host, level, self.now);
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
        let asking = Player {
            entity: player.entity().id(),
            instrument,
            quality,
            level: level.to_string(),
            at,
        };
        let line = match self.band.ask(&asking, tune, toggle, self.now) {
            Outcome::Started(id) => {
                self.send_session(host, id);
                format!("Tu joues « {} ».", self.tune_name(id))
            }
            Outcome::Joined(id) => {
                self.send_session(host, id);
                format!("Tu rejoins la fanfare : « {} ».", self.tune_name(id))
            }
            Outcome::Left(id) => {
                self.send_session(host, id);
                "Tu arrêtes de jouer.".to_owned()
            }
            Outcome::Full => "La fanfare est complète.".to_owned(),
        };
        action_bar(host, player, &line);
    }

    fn tune_name(&self, id: u32) -> &'static str {
        self.band
            .sessions
            .iter()
            .find(|s| s.id == id)
            .map_or("", |s| s.tune().name)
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
        let (changed, ended) = {
            let host = &*host;
            self.band.tick(now, |entity| {
                let player = by_entity.get(&entity)?;
                Some(Place {
                    level: player.dimension(host)?.to_string(),
                    at: player.entity().position(host)?,
                    holding: holding(host, *player)
                        .filter(|(_, _, wear)| *wear != Wear::Broken)
                        .map(|(i, q, _)| (i, q)),
                })
            })
        };
        // The sessions' notes count for the audience as the clients play them.
        for session in &self.band.sessions {
            let tune = session.tune();
            let beat = 4 * i64::from(tune.ticks_per_step);
            for member in &session.members {
                let Some(player) = by_entity.get(&member.entity) else {
                    continue;
                };
                self.audience.in_tune(*player, beat, session.start);
                for due in session::due(session, member, now - 1, now) {
                    let luck = play::seed(&[
                        u64::from(session.id),
                        u64::from(member.entity),
                        u64::from(due.round),
                        due.index as u64,
                    ]);
                    let wrong = play::goes_wrong(member.quality, luck);
                    self.audience
                        .played(*player, now, member.quality.wrong, wrong);
                }
                // A rest is still playing.
                self.audience.played_rest(*player, now);
            }
        }
        if now % 20 == 0 {
            self.audience.regroup(&*host, now);
        }
        self.count_playing(&*host, &by_entity, now);
        let resend = now % RESEND == 0;
        let ids: Vec<u32> = if resend {
            self.band.sessions.iter().map(|s| s.id).collect()
        } else {
            changed
        };
        for id in ids.into_iter().chain(ended) {
            self.send_session(host, id);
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
    pub fn drank(&mut self, host: &dyn ServerHost, player: PlayerRef) {
        self.stats.drank(player.uuid(), player.name(host));
    }

    // ---- The first instrument ----

    pub fn joined(&mut self, uuid: u128) {
        if !self.starters.contains(&uuid) {
            self.to_ask.push((uuid, self.now + STARTER_DELAY));
        }
    }

    /// A player left the game: their session hears of it at the next tick.
    pub fn left(&mut self, uuid: u128) {
        self.to_ask.retain(|(u, _)| *u != uuid);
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
        if self.starters.contains(&player.uuid()) {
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
    Some((instrument, Quality::of(rarity, shine, accuracy, wear), wear))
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
pub fn material(instrument: Instrument) -> &'static str {
    if instrument.is_drum() {
        "du cuir"
    } else {
        "des lingots de cuivre"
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

fn action_bar(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.action_bar(host, Text::literal(line));
}

pub fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.tell(host, Text::literal(line));
}
