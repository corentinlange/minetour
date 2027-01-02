//! The audience: people who come by when players play for a while, and toss
//! them bottle caps. The numbers are in `config/instruments.toml`, the
//! formulas in `crowd`.
//!
//! Every second the players who played in the last seconds are gathered
//! into groups (players within `group_distance` of each other's middle).
//! After `warmup_seconds` of playing, people come to each group from about
//! `arrival_distance` blocks away, one at a time, more often and more of
//! them for a better show. They all walk up and listen: the curious for a
//! moment, watchers for a while, dancers as long as the music goes on. When
//! their time is up they may be taken by the show and stay on, and a few
//! always do. They follow a group that walks. When the music stops they
//! wait a little for the next tune, then walk away one after the other and
//! vanish out of sight.
//!
//! Each second, each player who played in the last `tip_active_seconds`
//! and still holds an instrument earns a share of a cap; a whole one is
//! tossed to them by a dancer (more often) or a watcher, as a real item
//! only they can pick up. None without anyone staying to listen. With a tip
//! box (`tip_box`) close to the group they earn a little more, which goes in
//! the box.
//!
//! They are entity types of this mod (`instruments:listener_1` to `_6`,
//! copies of the wandering trader's class), never saved, never hurt, never
//! hostile, dropping nothing.
//!
//! A right click on one of them with the hat (`hat`) asks them for caps.
//! Without music, someone comes now and then with a cap for whoever holds
//! the hat out and stays there.
use crate::config::Config;
use crate::crowd::{self, Place, Purse, Role, Show};
use crate::hat::{self, Answer, Heard, Wait};
use crate::play::seed;
use crate::spot::{self, Cell, Terrain};
use crate::tip_box;
use mod_api::{
    BlockFace, Compound, EntityRef, LeashHolder, LevelRef, MobRef, PayloadBytes, PayloadId,
    PlayerRef, ServerHost, SoundSource, SupportType, Tag,
};
use std::collections::HashMap;

/// The audience's entity types, one per skin (`data/instruments/horizon/entity_type/`).
pub const KINDS: [&str; 6] = [
    "instruments:listener_1",
    "instruments:listener_2",
    "instruments:listener_3",
    "instruments:listener_4",
    "instruments:listener_5",
    "instruments:listener_6",
];
/// Tells the clients around who dances, to what beat: per dancer its
/// entity id (u32), the beat in ticks (u16) and a tick on the beat (i64),
/// little-endian.
pub const DANCE: &str = "instruments:dance";
/// Tells the clients around who tosses a cap: entity ids (u32).
pub const TOSS: &str = "instruments:toss";
/// The audience acts every this many ticks.
const EVERY: i64 = 10;
/// Walking speeds, as multiples of their own. A mob goes about as fast as
/// the square of it: 0.45 is a player's walk, 0.53 a sprint.
const STROLL: f64 = 0.36;
const COME: f64 = 0.4;
/// How far from the group's middle the listeners stand, and the curious.
const RING: (f64, f64) = (3.5, 6.5);
const OUTER_RING: (f64, f64) = (6.0, 8.5);
/// Listeners stand at least this far from each other.
const ELBOW_ROOM: f64 = 1.3;
/// Listeners this far from the group's middle walk up to it again.
const LEFT_BEHIND: f64 = 13.0;
/// How long the curious listen, and how long everyone waits for the music
/// to start again, in ticks.
const MOMENT: (i64, i64) = (10 * 20, 20 * 20);
const WAIT: (i64, i64) = (8 * 20, 25 * 20);
/// Further than this from every player, someone leaving vanishes.
const OUT_OF_SIGHT: f64 = 24.0;
/// Someone who couldn't get where they were going in this long gives up.
const GIVE_UP: i64 = 90 * 20;
/// Someone with a cap for a hat tosses it from this close, and stays this
/// long after.
const GIVES_FROM: f64 = 2.5;
const GIVEN: i64 = 3 * 20;
/// The beat dancers keep to free play: 120 a minute.
const FREE_BEAT: i64 = 10;
/// Players this close see the dancing and the tossing.
const SEEN_FROM: f64 = 64.0;
/// A click this soon after an answer is the same click, held.
const HELD: i64 = 10;
/// Shares of tips kept for later when nobody stays to toss them.
const MOST_OWED: f64 = 3.0;
/// The goals they keep of their template's: no wandering, fleeing, trading or drinking.
const KEPT_GOALS: [&str; 2] = ["float", "look_at_player"];
/// Blocks nobody should be sent onto or into.
const DANGER: [&str; 12] = [
    "minecraft:fire",
    "minecraft:soul_fire",
    "minecraft:lava",
    "minecraft:magma_block",
    "minecraft:campfire",
    "minecraft:soul_campfire",
    "minecraft:cactus",
    "minecraft:sweet_berry_bush",
    "minecraft:cobweb",
    "minecraft:powder_snow",
    "minecraft:wither_rose",
    "minecraft:pointed_dripstone",
];

/// A player who played lately: where they were at the last second, the
/// beat of the tune they play.
pub struct Recent {
    pub player: PlayerRef,
    pub at: [f64; 3],
    pub beat: Option<(i64, i64)>,
}

/// A player who plays, as the audience hears them.
struct Musician {
    player: PlayerRef,
    level: Option<LevelRef>,
    at: [f64; 3],
    /// The last tick they played a note, and since when they play without a pause.
    last: i64,
    since: i64,
    /// Their instrument's chance of a wrong note.
    wrong: f64,
    /// The notes and the wrong ones of the last seconds, fading.
    notes: f64,
    slips: f64,
    /// The dancers' beat while they play a tune: its length and a tick on it.
    beat: Option<(i64, i64)>,
}

struct Group {
    id: u32,
    level: LevelRef,
    dimension: String,
    middle: [f64; 3],
    players: Vec<u128>,
    /// Since when its longest-playing player plays.
    since: i64,
    show: Show,
    interest: f64,
    next_arrival: i64,
    beat: (i64, i64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// Walking to `to`; then watching until the tick given, or dancing.
    Coming,
    Staying {
        until: Option<i64>,
    },
    Leaving,
}

struct Listener {
    entity: EntityRef,
    mob: MobRef,
    level: LevelRef,
    group: u32,
    role: Role,
    state: State,
    /// Where they are going: their place in the ring, or away.
    to: [f64; 3],
    /// Where they go when they leave: back where they came from.
    away: [f64; 3],
    since: i64,
    /// Who passed them the hat already, and who they last answered, when.
    asked: Vec<u128>,
    answered: (u128, i64),
    /// Here to put a cap in this player's hat, not to listen.
    alms: Option<u128>,
}

impl Listener {
    fn leave(&mut self, now: i64) {
        self.state = State::Leaving;
        self.to = self.away;
        self.since = now;
    }

    /// How long they listen from `now` on; a dancer, to the end.
    fn until(&self, c: &Config, now: i64, roll: f64) -> Option<i64> {
        let watch = (
            i64::from(c.watch_min_seconds) * 20,
            i64::from(c.watch_max_seconds) * 20,
        );
        match self.role {
            Role::Curious => Some(now + between(MOMENT, roll)),
            Role::Watcher => Some(now + between(watch, roll)),
            Role::Dancer => None,
        }
    }
}

#[derive(Default)]
pub struct Audience {
    pub config: Config,
    musicians: HashMap<u128, Musician>,
    groups: Vec<Group>,
    listeners: Vec<Listener>,
    purses: HashMap<u128, Purse>,
    /// Each player's last note, kept for the hat.
    heard: HashMap<u128, Heard<LevelRef>>,
    owed: HashMap<u128, f64>,
    /// The same for what goes in a tip box.
    box_purses: HashMap<u128, Purse>,
    box_owed: HashMap<u128, f64>,
    /// Who holds the hat out.
    waits: HashMap<u128, Wait>,
    places: HashMap<(String, i32, i32), Place>,
    next_id: u32,
    dice: u64,
}

impl Audience {
    /// `player` played a note at `now` (`wrong` whether it went wrong) with
    /// an instrument whose chance of a wrong note is `chance`.
    pub fn played(&mut self, player: PlayerRef, now: i64, chance: f64, wrong: bool) {
        let quiet = i64::from(self.config.quiet_seconds) * 20;
        let m = self.musicians.entry(player.uuid()).or_insert(Musician {
            player,
            level: None,
            at: [0.0; 3],
            last: now,
            since: now,
            wrong: chance,
            notes: 0.0,
            slips: 0.0,
            beat: None,
        });
        if now - m.last > quiet {
            m.since = now;
        }
        m.player = player;
        m.last = now;
        m.wrong = chance;
        m.notes += 1.0;
        m.slips += f64::from(u8::from(wrong));
    }

    /// `player` is in a tune but has a rest: still playing, no note.
    pub fn played_rest(&mut self, player: PlayerRef, now: i64) {
        if let Some(m) = self.musicians.get_mut(&player.uuid()) {
            m.last = now;
        }
    }

    /// `player` plays a tune whose beat is `beat` ticks long, starting at `start`.
    pub fn in_tune(&mut self, player: PlayerRef, beat: i64, start: i64) {
        if let Some(m) = self.musicians.get_mut(&player.uuid()) {
            m.beat = Some((beat, start));
        }
    }

    /// The players who played since `since` (a game tick).
    pub fn recent(&self, since: i64) -> Vec<Recent> {
        self.musicians
            .values()
            .filter(|m| m.last >= since)
            .map(|m| Recent {
                player: m.player,
                at: m.at,
                beat: m.beat,
            })
            .collect()
    }

    fn roll(&mut self) -> f64 {
        self.dice += 1;
        (seed(&[self.dice, 0x6175_6469]) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Once a second: who still plays, where, in which groups. `teuf` is
    /// that of the band a player (by entity) plays in.
    pub fn regroup(&mut self, host: &dyn ServerHost, now: i64, teuf: impl Fn(u32) -> f64) {
        let c = &self.config.clone();
        let quiet = i64::from(c.quiet_seconds) * 20;
        self.musicians.retain(|_, m| {
            m.notes *= 0.9;
            m.slips *= 0.9;
            now - m.last <= quiet && host.player(m.player.uuid()).is_some()
        });
        for m in self.musicians.values_mut() {
            m.level = m.player.level(host);
            m.at = m.player.entity().position(host).unwrap_or(m.at);
            if now - m.last > 2 {
                m.beat = None;
            }
        }
        for group in &mut self.groups {
            group.players.clear();
        }
        let mut uuids: Vec<u128> = self.musicians.keys().copied().collect();
        uuids.sort();
        for uuid in uuids {
            let m = &self.musicians[&uuid];
            let Some(level) = m.level else {
                continue;
            };
            let near = self
                .groups
                .iter_mut()
                .find(|g| g.level == level && flat_distance(g.middle, m.at) <= c.group_distance);
            match near {
                Some(group) => group.players.push(uuid),
                None => {
                    self.next_id += 1;
                    self.groups.push(Group {
                        id: self.next_id,
                        level,
                        dimension: m
                            .player
                            .dimension(host)
                            .map(|d| d.to_string())
                            .unwrap_or_default(),
                        middle: m.at,
                        players: vec![uuid],
                        since: m.since,
                        show: Show {
                            players: 0,
                            wrong: 0.0,
                            slips: 0.0,
                        },
                        interest: 0.0,
                        next_arrival: now,
                        beat: (FREE_BEAT, 0),
                    });
                }
            }
        }
        // Groups that came together become one; those left without players end.
        let mut i = 0;
        while i < self.groups.len() {
            let close = (0..i).find(|&j| {
                self.groups[j].level == self.groups[i].level
                    && flat_distance(self.groups[j].middle, self.groups[i].middle)
                        <= c.group_distance / 2.0
            });
            if let Some(j) = close {
                let gone = self.groups.remove(i);
                self.groups[j].players.extend(gone.players);
                for l in &mut self.listeners {
                    if l.group == gone.id {
                        l.group = self.groups[j].id;
                    }
                }
            } else {
                i += 1;
            }
        }
        self.groups.retain(|g| !g.players.is_empty());
        for group in &mut self.groups {
            let members: Vec<&Musician> =
                group.players.iter().map(|u| &self.musicians[u]).collect();
            let n = members.len() as f64;
            group.middle = [0, 1, 2].map(|k| members.iter().map(|m| m.at[k]).sum::<f64>() / n);
            group.since = members.iter().map(|m| m.since).min().unwrap_or(now);
            let notes: f64 = members.iter().map(|m| m.notes).sum();
            let wrong = members.iter().map(|m| m.wrong).sum::<f64>() / n;
            group.show = Show {
                players: members.len(),
                wrong,
                slips: if notes > 1.0 {
                    members.iter().map(|m| m.slips).sum::<f64>() / notes
                } else {
                    wrong
                },
            };
            let teuf = members
                .iter()
                .map(|m| teuf(m.player.entity().id()))
                .fold(0.0, f64::max);
            group.interest = crowd::warmed(crowd::interest(&group.show, c), teuf);
            group.beat = members
                .iter()
                .find_map(|m| m.beat)
                .unwrap_or((FREE_BEAT, 0));
            let key = place_key(&group.dimension, group.middle);
            self.places.entry(key).or_default().played(now, 20);
        }
        for n in 0..self.listeners.len() {
            let roll = self.roll();
            let l = &mut self.listeners[n];
            let State::Staying { until } = l.state else {
                continue;
            };
            if l.alms.is_some() {
                continue;
            }
            if self.groups.iter().any(|g| g.id == l.group) {
                continue;
            }
            // Their group is over: they listen to one that starts there,
            // else wait a little.
            let at = l.entity.position(host).unwrap_or(l.to);
            let next = self
                .groups
                .iter()
                .find(|g| g.level == l.level && flat_distance(g.middle, at) <= c.group_distance);
            if let Some(group) = next {
                l.group = group.id;
                l.state = State::Staying {
                    until: l.until(c, now, roll),
                };
            } else if l.group != 0 {
                l.group = 0;
                let patience = now + between(WAIT, roll);
                l.state = State::Staying {
                    until: Some(until.map_or(patience, |t| t.min(patience))),
                };
            }
        }
        for (&player, m) in &self.musicians {
            if let Some(level) = m.level {
                let heard = Heard {
                    player,
                    at_tick: m.last,
                    level,
                    at: m.at,
                };
                self.heard.insert(player, heard);
            }
        }
        self.heard.retain(|_, h| now - h.at_tick <= hat::LATELY);
        self.places.retain(|_, p| now - p.last < 24 * crowd::HOUR);
        self.purses.retain(|_, p| !p.is_empty());
        self.owed.retain(|u, _| self.musicians.contains_key(u));
        self.box_purses.retain(|_, p| !p.is_empty());
        // So little that it lasts from one tune to the next.
        self.box_owed.retain(|&u, _| host.player(u).is_some());
        self.waits.retain(|&u, _| host.player(u).is_some());
    }

    /// After `level` ticked: arrivals, everyone's walk, the tips.
    pub fn level_ticked(&mut self, host: &mut dyn ServerHost, level: LevelRef, now: i64) {
        if now % EVERY != 0 {
            return;
        }
        let groups: Vec<usize> = (0..self.groups.len())
            .filter(|&i| self.groups[i].level == level)
            .collect();
        for &i in &groups {
            self.arrive(host, i, now);
        }
        self.walk(host, level, now);
        if now % 20 == 0 {
            for &i in &groups {
                self.tip(host, i, now);
                self.show_dancers(host, i);
            }
            self.hold_out(host, level, now);
        }
    }

    /// Someone comes, when it is time.
    fn arrive(&mut self, host: &mut dyn ServerHost, i: usize, now: i64) {
        let c = &self.config;
        let group = &self.groups[i];
        let here = self
            .listeners
            .iter()
            .filter(|l| l.group == group.id)
            .count();
        if !c.audience
            || now - group.since < i64::from(c.warmup_seconds) * 20
            || now < group.next_arrival
            || here >= crowd::crowd(group.interest, c)
        {
            return;
        }
        let (interest, middle, level, id) = (group.interest, group.middle, group.level, group.id);
        let dimension = group.dimension.clone();
        let (stay, dance, angle, jitter) = (self.roll(), self.roll(), self.roll(), self.roll());
        let c = &self.config;
        let next = (crowd::arrival_ticks(interest, c) as f64 * (0.6 + 0.8 * jitter)) as i64;
        self.groups[i].next_arrival = now + next;
        let role = crowd::role(interest, c, stay, dance);
        let mut world = World {
            host: &*host,
            level,
        };
        let Some(from) = spot::find(&mut world, middle, c.arrival_distance, angle) else {
            return;
        };
        let from = standing_at(from);
        let taken = self.taken(id);
        let to = place(&mut world, role, middle, from, &taken, jitter);
        let kind = KINDS[(seed(&[self.dice]) % KINDS.len() as u64) as usize];
        let Some((entity, mob)) = spawn(host, &dimension, kind, from, to) else {
            return;
        };
        mob.move_to(host, to, COME);
        self.listeners.push(Listener {
            entity,
            mob,
            level,
            group: id,
            role,
            state: State::Coming,
            to,
            away: from,
            since: now,
            asked: Vec::new(),
            answered: (0, 0),
            alms: None,
        });
    }

    /// Who in `level` holds the hat out, and who comes to them with a cap.
    fn hold_out(&mut self, host: &mut dyn ServerHost, level: LevelRef, now: i64) {
        let mean = self.config.hat_wait_seconds;
        if mean == 0 {
            return;
        }
        for player in host.players().server_players() {
            if player.level(&*host) != Some(level) {
                continue;
            }
            let uuid = player.uuid();
            let Some(at) = player
                .entity()
                .position(&*host)
                .filter(|_| crate::server::holds_hat(&*host, player))
            else {
                self.waits.remove(&uuid);
                continue;
            };
            let roll = self.roll();
            let wait = self
                .waits
                .entry(uuid)
                .or_insert_with(|| Wait::new(at, now, mean, roll));
            if !wait.still(at) {
                *wait = Wait::new(at, now, mean, roll);
            }
            if now < wait.next {
                continue;
            }
            *wait = Wait::new(at, now, mean, roll);
            if !self.listeners.iter().any(|l| l.alms == Some(uuid)) {
                self.bring_alms(host, level, player, at, now);
            }
        }
    }

    fn bring_alms(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        player: PlayerRef,
        at: [f64; 3],
        now: i64,
    ) {
        let Some(dimension) = player.dimension(&*host).map(|d| d.to_string()) else {
            return;
        };
        let angle = self.roll();
        let mut world = World {
            host: &*host,
            level,
        };
        let Some(from) = spot::find(&mut world, at, self.config.arrival_distance, angle) else {
            return;
        };
        let from = standing_at(from);
        let kind = KINDS[(seed(&[self.dice]) % KINDS.len() as u64) as usize];
        let Some((entity, mob)) = spawn(host, &dimension, kind, from, at) else {
            return;
        };
        mob.move_to(host, at, COME);
        self.listeners.push(Listener {
            entity,
            mob,
            level,
            group: 0,
            role: Role::Curious,
            state: State::Coming,
            to: at,
            away: from,
            since: now,
            asked: Vec::new(),
            answered: (0, 0),
            alms: Some(player.uuid()),
        });
    }

    /// Listener `n`, at `at`, walks up to the player whose hat they bring a
    /// cap to, and tosses it.
    fn give_alms(&mut self, host: &mut dyn ServerHost, n: usize, at: [f64; 3], now: i64) {
        let roll = self.roll();
        let max = self.config.tips_max_per_hour;
        let l = &mut self.listeners[n];
        let uuid = l.alms.unwrap_or_default();
        let to = host
            .player(uuid)
            .filter(|&p| p.level(&*host) == Some(l.level) && crate::server::holds_hat(&*host, p))
            .and_then(|p| Some((p, p.entity().position(&*host)?)));
        // The hat is put away, or its owner walked off: they turn back.
        let Some((player, to)) = to.filter(|(_, to)| {
            flat_distance(*to, l.to) <= 2.0 * hat::STILL && now - l.since <= GIVE_UP
        }) else {
            l.leave(now);
            l.mob.move_to(host, l.to, STROLL);
            return;
        };
        if flat_distance(at, to) > GIVES_FROM {
            if l.mob.is_done(&*host).unwrap_or(true) {
                l.mob.move_to(host, to, COME);
            }
            return;
        }
        l.mob.stop(host);
        l.mob.look_at(host, [to[0], to[1] + 1.6, to[2]]);
        l.state = State::Staying {
            until: Some(now + GIVEN),
        };
        if self.purses.entry(uuid).or_default().take(now, max) {
            let line = hat::alms((roll * 1e6) as u64);
            toss(host, l.entity, l.level, player, to);
            crate::server::tell(host, player, &format!("§ePassant§r : {line}"));
        }
    }

    /// Where the listeners of group `id` stand or go.
    fn taken(&self, id: u32) -> Vec<[f64; 3]> {
        self.listeners
            .iter()
            .filter(|l| l.group == id && l.state != State::Leaving)
            .map(|l| l.to)
            .collect()
    }

    /// Everyone in `level` goes on: walks, stops, watches, leaves, vanishes.
    fn walk(&mut self, host: &mut dyn ServerHost, level: LevelRef, now: i64) {
        let players: Vec<[f64; 3]> = host
            .players()
            .server_players()
            .into_iter()
            .filter(|p| p.level(&*host) == Some(level))
            .filter_map(|p| p.entity().position(&*host))
            .collect();
        let c = &self.config.clone();
        let mut gone = Vec::new();
        for n in 0..self.listeners.len() {
            if self.listeners[n].level != level {
                continue;
            }
            let (roll, stay, dance) = (self.roll(), self.roll(), self.roll());
            let taken = self.taken(self.listeners[n].group);
            let l = &mut self.listeners[n];
            let Some(at) = l
                .entity
                .position(&*host)
                .filter(|_| host.entity_is_valid(l.entity))
            else {
                gone.push(n);
                continue;
            };
            keep_free(host, l.entity);
            let mut world = World {
                host: &*host,
                level,
            };
            let feet = at.map(|v| v.floor() as i32);
            if matches!(world.cell(feet), Cell::Liquid | Cell::Danger) {
                gone.push(n);
                continue;
            }
            if l.alms.is_some() && l.state == State::Coming {
                self.give_alms(host, n, at, now);
                continue;
            }
            let group = self.groups.iter().find(|g| g.id == l.group);
            let arrived = flat_distance(at, l.to) <= 1.5;
            let stuck = now - l.since > GIVE_UP;
            match l.state {
                State::Coming => {
                    if arrived || stuck {
                        l.mob.stop(host);
                        l.state = State::Staying {
                            until: l.until(c, now, roll),
                        };
                        l.since = now;
                    } else if l.mob.is_done(&*host).unwrap_or(true) {
                        l.mob.move_to(host, l.to, COME);
                    }
                }
                State::Staying { until } => {
                    let over = until.is_some_and(|t| now >= t);
                    match group {
                        Some(g) if flat_distance(at, g.middle) > LEFT_BEHIND => {
                            l.to = place(&mut world, l.role, g.middle, at, &taken, roll);
                            l.state = State::Coming;
                            l.since = now;
                            l.mob.move_to(host, l.to, COME);
                        }
                        Some(g) if over => {
                            let role = crowd::role(g.interest, c, stay, dance);
                            let needed = taken.len() <= crowd::faithful(g.interest, c);
                            if role != Role::Curious {
                                l.role = role;
                            } else if !needed {
                                l.leave(now);
                                l.mob.move_to(host, l.to, STROLL);
                                continue;
                            }
                            l.state = State::Staying {
                                until: l.until(c, now, roll),
                            };
                        }
                        None if over => {
                            l.leave(now);
                            l.mob.move_to(host, l.to, STROLL);
                        }
                        _ => {
                            let middle = group.map_or(l.to, |g| g.middle);
                            let look = nearest(&players, at).unwrap_or(middle);
                            l.mob.look_at(host, [look[0], look[1] + 1.6, look[2]]);
                        }
                    }
                }
                State::Leaving => {
                    let unseen = players
                        .iter()
                        .all(|p| flat_distance(*p, at) >= OUT_OF_SIGHT);
                    if (unseen && (arrived || now - l.since > 100)) || now - l.since > GIVE_UP {
                        gone.push(n);
                    } else if l.mob.is_done(&*host).unwrap_or(true) {
                        l.mob.move_to(host, l.to, STROLL);
                    }
                }
            }
        }
        for n in gone.into_iter().rev() {
            let l = self.listeners.swap_remove(n);
            l.entity.discard(host);
        }
    }

    /// Group `i`'s players earn their share; whole caps are tossed.
    fn tip(&mut self, host: &mut dyn ServerHost, i: usize, now: i64) {
        let c = &self.config;
        let group = &self.groups[i];
        let place = self
            .places
            .get(&place_key(&group.dimension, group.middle))
            .map_or(0.0, |p| p.hours);
        let per_second =
            crowd::tips_per_hour(&group.show, c) * crowd::farm_factor(place, c) / 3600.0;
        let active = i64::from(c.tip_active_seconds) * 20;
        let max = c.tips_max_per_hour;
        let box_max = (c.box_bonus * f64::from(max)).round() as u32;
        let (id, level) = (group.id, group.level);
        let tip_box = (box_max > 0)
            .then(|| tip_box::near(&*host, level, group.middle, c.group_distance))
            .flatten();
        let box_share = per_second * c.box_bonus;
        let (mut tosses, mut box_tosses) = (Vec::new(), Vec::new());
        for uuid in group.players.clone() {
            let Some(m) = self.musicians.get(&uuid) else {
                continue;
            };
            let holding = crate::server::holding(&*host, m.player)
                .is_some_and(|(_, _, wear)| wear != crate::instrument::Wear::Broken);
            if now - m.last > active || !holding {
                continue;
            }
            let owed = self.owed.entry(uuid).or_default();
            *owed = (*owed + per_second).min(MOST_OWED);
            if *owed >= 1.0 {
                tosses.push((uuid, m.player, m.at));
            }
            if tip_box.is_some() {
                let owed = self.box_owed.entry(uuid).or_default();
                *owed = (*owed + box_share).min(MOST_OWED);
                if *owed >= 1.0 {
                    box_tosses.push(uuid);
                }
            }
        }
        for (uuid, player, at) in tosses {
            let Some(n) = self.generous(id) else {
                break;
            };
            if !self.purses.entry(uuid).or_default().take(now, max) {
                continue;
            }
            if let Some(owed) = self.owed.get_mut(&uuid) {
                *owed -= 1.0;
            }
            let l = &self.listeners[n];
            toss(host, l.entity, l.level, player, at);
        }
        for uuid in box_tosses {
            let (Some(pos), Some(n)) = (tip_box, self.generous(id)) else {
                break;
            };
            let purse = self.box_purses.entry(uuid).or_default();
            if !purse.take(now, box_max) || !tip_box::tip(host, level, pos) {
                continue;
            }
            if let Some(owed) = self.box_owed.get_mut(&uuid) {
                *owed -= 1.0;
            }
            let l = &self.listeners[n];
            l.mob.look_at(host, pos.map(|v| f64::from(v) + 0.5));
            if let Some(at) = l.entity.position(&*host) {
                show_toss(host, l.entity, level, at);
            }
        }
    }

    /// Someone staying with group `id` who tosses a cap: a dancer three times
    /// as often as a watcher.
    fn generous(&mut self, id: u32) -> Option<usize> {
        let staying: Vec<(usize, f64)> = self
            .listeners
            .iter()
            .enumerate()
            .filter(|(_, l)| l.group == id && matches!(l.state, State::Staying { .. }))
            .map(|(n, l)| (n, if l.role == Role::Dancer { 3.0 } else { 1.0 }))
            .collect();
        let total: f64 = staying.iter().map(|(_, w)| w).sum();
        let first = staying.first()?.0;
        let mut pick = self.roll() * total;
        let found = staying.iter().find(|(_, w)| {
            pick -= w;
            pick < 0.0
        });
        Some(found.map_or(first, |(n, _)| *n))
    }

    /// Group `i`'s dancers and their beat, to the players around.
    fn show_dancers(&self, host: &mut dyn ServerHost, i: usize) {
        let group = &self.groups[i];
        let mut bytes = Vec::new();
        for l in &self.listeners {
            if l.group == group.id
                && l.role == Role::Dancer
                && matches!(l.state, State::Staying { .. })
            {
                bytes.extend(l.entity.id().to_le_bytes());
                bytes.extend((group.beat.0.clamp(1, 60) as u16).to_le_bytes());
                bytes.extend(group.beat.1.to_le_bytes());
            }
        }
        if !bytes.is_empty() {
            let near = near(host, group.level, group.middle);
            let _ =
                host.send_payload_to_players(&near, &PayloadId(DANCE.into()), PayloadBytes(bytes));
        }
    }

    /// `player` passes the hat to the entity `entity`: when it is one of the
    /// audience, they answer, and toss what they give.
    pub fn pass_hat(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        entity: i32,
        now: i64,
    ) {
        let uuid = player.uuid();
        let (Some(level), Some(at)) = (player.level(&*host), player.entity().position(&*host))
        else {
            return;
        };
        let played = hat::played_lately(
            self.heard.values(),
            uuid,
            &level,
            at,
            self.config.group_distance,
            now,
        );
        // Not the same draws after each restart.
        let (roll, said) = (seed(&[uuid as u64, now as u64, self.dice]), self.roll());
        let roll = (roll >> 11) as f64 / (1u64 << 53) as f64;
        let c = &self.config;
        let Some(l) = self
            .listeners
            .iter_mut()
            .find(|l| l.entity.id() as i32 == entity)
        else {
            return;
        };
        if l.answered.0 == uuid && now - l.answered.1 < HELD {
            return;
        }
        l.answered = (uuid, now);
        let answer = hat::ask(
            &mut l.asked,
            uuid,
            played,
            self.purses.entry(uuid).or_default(),
            c.tips_max_per_hour,
            now,
            (c.hat_one, c.hat_two),
            roll,
        );
        let (from, level) = (l.entity, l.level);
        let line = hat::line(answer, (said * 1e6) as u64);
        crate::server::tell(host, player, &format!("§eSpectateur§r : {line}"));
        if let Answer::Caps(caps) = answer {
            for _ in 0..caps {
                toss(host, from, level, player, at);
            }
            let _ = level.play_sound(
                host,
                "minecraft:block.metal_pressure_plate.click_on",
                at,
                SoundSource::Neutral,
                0.8,
                1.8,
            );
        }
    }

    /// How many listeners dance where `near` says.
    pub fn dancing(&self, host: &dyn ServerHost, near: impl Fn([f64; 3]) -> bool) -> usize {
        self.listeners
            .iter()
            .filter(|l| l.role == Role::Dancer && matches!(l.state, State::Staying { .. }))
            .filter_map(|l| l.entity.position(host))
            .filter(|at| near(*at))
            .count()
    }

    /// The server stops: everyone goes.
    pub fn stop(&mut self, host: &mut dyn ServerHost) {
        for l in self.listeners.drain(..) {
            l.entity.discard(host);
        }
        self.groups.clear();
        self.musicians.clear();
    }
}

/// A cap tossed by `from` to `player` at `at`: a real item that only they can
/// pick up, thrown so as to land at their feet.
fn toss(
    host: &mut dyn ServerHost,
    from: EntityRef,
    level: LevelRef,
    player: PlayerRef,
    at: [f64; 3],
) {
    let Some(start) = from.position(&*host).map(|p| [p[0], p[1] + 1.4, p[2]]) else {
        return;
    };
    let Some(dimension) = player.dimension(&*host).map(|d| d.to_string()) else {
        return;
    };
    let (dx, dy, dz) = (at[0] - start[0], at[1] + 0.3 - start[1], at[2] - start[2]);
    let distance = (dx * dx + dz * dz).sqrt();
    // An item falls 0.04 a tick, and keeps 98 % of its speed each tick.
    let ticks = (distance * 1.5).clamp(8.0, 24.0);
    let along = 0.02 / (1.0 - 0.98f64.powf(ticks));
    let up = (dy + 0.02 * ticks * ticks) / ticks * 1.05;
    let uuid = player.uuid();
    let owner = [uuid >> 96, uuid >> 64, uuid >> 32, uuid].map(|w| w as u32 as i32);
    let nbt = Compound::from([
        (
            "Item".into(),
            Tag::Compound(Compound::from([
                ("id".into(), Tag::String(crate::server::BOTTLE_CAP.into())),
                ("count".into(), Tag::Int(1)),
            ])),
        ),
        ("PickupDelay".into(), Tag::Short(5)),
        ("Owner".into(), Tag::IntArray(owner.to_vec())),
        (
            "Motion".into(),
            Tag::List(
                [dx * along, up, dz * along]
                    .map(|v| Tag::Double(v.to_bits()))
                    .to_vec(),
            ),
        ),
    ]);
    if host
        .summon(&dimension, "minecraft:item", start, nbt)
        .is_some()
    {
        let _ = level.play_sound(
            host,
            "minecraft:entity.snowball.throw",
            start,
            SoundSource::Neutral,
            0.5,
            1.6,
        );
        show_toss(host, from, level, start);
    }
}

/// `from`, at `at`, makes the move of tossing a cap, for the players around.
fn show_toss(host: &mut dyn ServerHost, from: EntityRef, level: LevelRef, at: [f64; 3]) {
    let near = near(host, level, at);
    let bytes = PayloadBytes(from.id().to_le_bytes().to_vec());
    let _ = host.send_payload_to_players(&near, &PayloadId(TOSS.into()), bytes);
}

/// One of the audience, unsaved, with only the goals it needs, facing `to`.
fn spawn(
    host: &mut dyn ServerHost,
    dimension: &str,
    kind: &str,
    at: [f64; 3],
    to: [f64; 3],
) -> Option<(EntityRef, MobRef)> {
    let nbt = Compound::from([
        ("PersistenceRequired".into(), Tag::Byte(1)),
        ("CanPickUpLoot".into(), Tag::Byte(0)),
    ]);
    let id = host.summon(dimension, kind, at, nbt)?;
    let entity = host.entity(id)?;
    let (Some(mob), Some(living)) = (host.mob(entity), host.living(entity)) else {
        entity.discard(host);
        return None;
    };
    // Never written with the chunk: a restart leaves nobody behind.
    entity.set_saved(host, false);
    for goal in mob.goals(&*host).unwrap_or_default() {
        if !KEPT_GOALS.contains(&goal.id) {
            mob.remove_goal(host, goal.id);
        }
    }
    for goal in mob.target_goals(&*host).unwrap_or_default() {
        mob.remove_target_goal(host, goal.id);
    }
    living.set_attribute_base(host, "minecraft:follow_range", 48.0);
    let (dx, dz) = (to[0] - at[0], to[2] - at[2]);
    let yaw = (-dx).atan2(dz).to_degrees() as f32;
    entity.set_rotation(host, yaw, 0.0);
    entity.set_head_yaw(host, yaw);
    Some((entity, mob))
}

/// Where someone coming from `from` stands to listen: on their side of the
/// `middle`, with some room from the places `taken`.
fn place(
    world: &mut World,
    role: Role,
    middle: [f64; 3],
    from: [f64; 3],
    taken: &[[f64; 3]],
    roll: f64,
) -> [f64; 3] {
    let ring = if role == Role::Curious {
        OUTER_RING
    } else {
        RING
    };
    let (dx, dz) = unit(middle, from);
    let mut to = from;
    for attempt in 0..8 {
        // Further round at each attempt, one side then the other.
        let roll = (roll + 0.38 * f64::from(attempt)).fract();
        let turn = (roll - 0.5) * (1.6 + 0.4 * f64::from(attempt));
        let r = ring.0 + (ring.1 - ring.0) * (roll * 7.0).fract();
        let x = middle[0] + (dx * turn.cos() - dz * turn.sin()) * r;
        let z = middle[2] + (dx * turn.sin() + dz * turn.cos()) * r;
        let y = middle[1].floor() as i32;
        match spot::in_column(world, x.floor() as i32, y, z.floor() as i32) {
            Some(at) => to = standing_at(at),
            None => continue,
        }
        if taken.iter().all(|t| flat_distance(*t, to) >= ELBOW_ROOM) {
            break;
        }
    }
    to
}

fn between((min, max): (i64, i64), roll: f64) -> i64 {
    min + ((max - min) as f64 * roll) as i64
}

/// Nobody leads them away on a lead or carries them off in a boat.
fn keep_free(host: &mut dyn ServerHost, entity: EntityRef) {
    if !matches!(
        entity.leash_holder(&*host),
        None | Some(LeashHolder::Unleashed)
    ) {
        entity.detach_leash(host, true);
    }
    if entity.is_passenger(&*host) == Some(true) {
        entity.stop_riding(host);
    }
}

fn near(host: &dyn ServerHost, level: LevelRef, at: [f64; 3]) -> Vec<PlayerRef> {
    host.players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(host) == Some(level))
        .filter(|p| {
            p.entity()
                .position(host)
                .is_some_and(|pos| flat_distance(pos, at) < SEEN_FROM)
        })
        .collect()
}

fn nearest(players: &[[f64; 3]], at: [f64; 3]) -> Option<[f64; 3]> {
    players
        .iter()
        .copied()
        .min_by(|a, b| flat_distance(*a, at).total_cmp(&flat_distance(*b, at)))
}

/// Places are counted in squares of 32 blocks.
fn place_key(dimension: &str, at: [f64; 3]) -> (String, i32, i32) {
    let cell = |v: f64| (v / 32.0).floor() as i32;
    (dimension.to_string(), cell(at[0]), cell(at[2]))
}

fn flat_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (dx, dz) = (a[0] - b[0], a[2] - b[2]);
    (dx * dx + dz * dz).sqrt()
}

/// The flat direction from `a` to `b`.
fn unit(a: [f64; 3], b: [f64; 3]) -> (f64, f64) {
    let d = flat_distance(a, b).max(1e-6);
    ((b[0] - a[0]) / d, (b[2] - a[2]) / d)
}

fn standing_at(spot: [i32; 3]) -> [f64; 3] {
    [
        f64::from(spot[0]) + 0.5,
        f64::from(spot[1]),
        f64::from(spot[2]) + 0.5,
    ]
}

/// The world as the spot search reads it.
struct World<'a> {
    host: &'a dyn ServerHost,
    level: LevelRef,
}

impl Terrain for World<'_> {
    fn cell(&mut self, pos: [i32; 3]) -> Cell {
        let (host, level) = (self.host, self.level);
        if !level.is_loaded(host, pos) {
            return Cell::Unloaded;
        }
        if level.fluid_state(host, pos).is_some_and(|f| !f.is_empty()) {
            return Cell::Liquid;
        }
        if let Some(block) = level.block(host, pos)
            && DANGER.contains(&block.id(host).as_str())
        {
            return Cell::Danger;
        }
        let [x, y, z] = pos.map(f64::from);
        match level.has_collisions(host, [x, y, z, x + 1.0, y + 1.0, z + 1.0]) {
            Some(false) => Cell::Air,
            Some(true) => {
                let top = level.block_face_sturdy(host, pos, BlockFace::Up, SupportType::Full);
                if top == Some(true) {
                    Cell::Ground
                } else {
                    Cell::Blocked
                }
            }
            None => Cell::Unloaded,
        }
    }
}
