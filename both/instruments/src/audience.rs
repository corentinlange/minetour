//! The audience: people who come by when players play for a while, and toss
//! them bottle caps. The numbers are in `config/instruments.toml`, the
//! formulas in `crowd`.
//!
//! Every second the players who played in the last seconds are gathered
//! into groups (players within `group_distance` of each other's middle).
//! After `warmup_seconds` of playing, people come to each group from about
//! `arrival_distance` blocks away, one at a time, more often and more of
//! them for a better show: passers-by walk past, watchers stop a few blocks
//! away for a while, dancers stay and dance as long as the music goes on.
//! When it stops, everyone walks away and vanishes out of sight.
//!
//! Each second, each player who played in the last `tip_active_seconds`
//! and still holds an instrument earns a share of a cap; a whole one is
//! tossed to them by a dancer (more often) or a watcher, as a real item
//! only they can pick up. None without anyone staying to listen.
//!
//! They are entity types of this mod (`instruments:listener_1` to `_6`,
//! copies of the wandering trader's class), never saved, never hurt, never
//! hostile, dropping nothing.
use crate::config::Config;
use crate::crowd::{self, Place, Purse, Role, Show};
use crate::play::seed;
use crate::spot::{self, Cell, Terrain};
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
/// Walking speeds, as multiples of their own.
const STROLL: f64 = 0.5;
const COME: f64 = 0.6;
/// How far from the group's middle the listeners stand.
const RING: (f64, f64) = (3.5, 6.5);
/// Further than this from every player, someone leaving vanishes.
const OUT_OF_SIGHT: f64 = 24.0;
/// Someone who couldn't get where they were going in this long gives up.
const GIVE_UP: i64 = 90 * 20;
/// The beat dancers keep to free play: 120 a minute.
const FREE_BEAT: i64 = 10;
/// Players this close see the dancing and the tossing.
const SEEN_FROM: f64 = 64.0;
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
}

#[derive(Default)]
pub struct Audience {
    pub config: Config,
    musicians: HashMap<u128, Musician>,
    groups: Vec<Group>,
    listeners: Vec<Listener>,
    purses: HashMap<u128, Purse>,
    owed: HashMap<u128, f64>,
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

    /// Once a second: who still plays, where, in which groups.
    pub fn regroup(&mut self, host: &dyn ServerHost, now: i64) {
        let c = &self.config;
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
            group.interest = crowd::interest(&group.show, c);
            group.beat = members
                .iter()
                .find_map(|m| m.beat)
                .unwrap_or((FREE_BEAT, 0));
            let key = place_key(&group.dimension, group.middle);
            self.places.entry(key).or_default().played(now, 20);
        }
        let ids: Vec<u32> = self.groups.iter().map(|g| g.id).collect();
        for l in &mut self.listeners {
            if !ids.contains(&l.group) && l.state != State::Leaving {
                l.state = State::Leaving;
                l.to = l.away;
                l.since = now;
            }
        }
        self.places.retain(|_, p| now - p.last < 24 * crowd::HOUR);
        self.purses.retain(|_, p| !p.is_empty());
        self.owed.retain(|u, _| self.musicians.contains_key(u));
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
        let to = match role {
            // Past the players, to the other side.
            Role::Passerby => {
                let side = if jitter < 0.5 { 6.0 } else { -6.0 };
                let (dx, dz) = unit(from, middle);
                let far = c.arrival_distance;
                [
                    middle[0] + dx * far - dz * side,
                    middle[1],
                    middle[2] + dz * far + dx * side,
                ]
            }
            // Somewhere in the ring, on the side they come from.
            _ => {
                let (dx, dz) = unit(middle, from);
                let turn = (jitter - 0.5) * 1.6;
                let (dx, dz) = (
                    dx * turn.cos() - dz * turn.sin(),
                    dx * turn.sin() + dz * turn.cos(),
                );
                let r = RING.0 + (RING.1 - RING.0) * stay.fract();
                let x = (middle[0] + dx * r).floor() as i32;
                let z = (middle[2] + dz * r).floor() as i32;
                match spot::in_column(&mut world, x, middle[1].floor() as i32, z) {
                    Some(at) => standing_at(at),
                    None => [middle[0] + dx * r, middle[1], middle[2] + dz * r],
                }
            }
        };
        let kind = KINDS[(seed(&[self.dice]) % KINDS.len() as u64) as usize];
        let Some((entity, mob)) = spawn(host, &dimension, kind, from, to) else {
            return;
        };
        mob.move_to(host, to, if role == Role::Passerby { STROLL } else { COME });
        self.listeners.push(Listener {
            entity,
            mob,
            level,
            group: id,
            role,
            state: State::Coming,
            to,
            // A passer-by goes on the way they were going.
            away: if role == Role::Passerby { to } else { from },
            since: now,
        });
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
        let (min, max) = (self.config.watch_min_seconds, self.config.watch_max_seconds);
        let watch = |roll: f64| i64::from(min) * 20 + (f64::from(max - min) * 20.0 * roll) as i64;
        let mut gone = Vec::new();
        for n in 0..self.listeners.len() {
            let roll = self.roll();
            let l = &mut self.listeners[n];
            if l.level != level {
                continue;
            }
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
            let group = self.groups.iter().find(|g| g.id == l.group);
            let arrived = flat_distance(at, l.to) <= 1.5;
            let stuck = now - l.since > GIVE_UP;
            match l.state {
                State::Coming if l.role == Role::Passerby => {
                    if arrived || stuck {
                        l.state = State::Leaving;
                        l.since = now;
                    } else if l.mob.is_done(&*host).unwrap_or(true) {
                        l.mob.move_to(host, l.to, STROLL);
                    }
                }
                State::Coming => {
                    if arrived || (stuck && group.is_some()) {
                        l.mob.stop(host);
                        let until = (l.role == Role::Watcher).then_some(now + watch(roll));
                        l.state = State::Staying { until };
                        l.since = now;
                    } else if l.mob.is_done(&*host).unwrap_or(true) {
                        l.mob.move_to(host, l.to, COME);
                    }
                }
                State::Staying { until } => {
                    if until.is_some_and(|t| now >= t) {
                        l.state = State::Leaving;
                        l.since = now;
                        l.to = l.away;
                        l.mob.move_to(host, l.to, STROLL);
                    } else if let Some(g) = group {
                        let look = nearest(&players, at).unwrap_or(g.middle);
                        l.mob.look_at(host, [look[0], look[1] + 1.6, look[2]]);
                    }
                }
                State::Leaving => {
                    let unseen = players
                        .iter()
                        .all(|p| flat_distance(*p, at) >= OUT_OF_SIGHT);
                    if (unseen && (arrived || now - l.since > 100)) || now - l.since > GIVE_UP {
                        gone.push(n);
                    } else if l.mob.is_done(&*host).unwrap_or(true) {
                        l.to = l.away;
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
        let id = group.id;
        let mut tosses = Vec::new();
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
        }
        for (uuid, player, at) in tosses {
            // Dancers toss three times as often as watchers.
            let staying: Vec<(usize, f64)> = self
                .listeners
                .iter()
                .enumerate()
                .filter(|(_, l)| l.group == id && matches!(l.state, State::Staying { .. }))
                .map(|(n, l)| (n, if l.role == Role::Dancer { 3.0 } else { 1.0 }))
                .collect();
            let total: f64 = staying.iter().map(|(_, w)| w).sum();
            if total == 0.0 {
                continue;
            }
            let mut pick = self.roll() * total;
            let n = staying
                .iter()
                .find(|(_, w)| {
                    pick -= w;
                    pick < 0.0
                })
                .map_or(staying[0].0, |(n, _)| *n);
            if !self.purses.entry(uuid).or_default().take(now, max) {
                continue;
            }
            if let Some(owed) = self.owed.get_mut(&uuid) {
                *owed -= 1.0;
            }
            let l = &self.listeners[n];
            toss(host, l.entity, l.level, player, at);
        }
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

    /// The server stops: everyone goes.
    /// How many listeners dance where `near` says.
    pub fn dancing(&self, host: &dyn ServerHost, near: impl Fn([f64; 3]) -> bool) -> usize {
        self.listeners
            .iter()
            .filter(|l| l.role == Role::Dancer && matches!(l.state, State::Staying { .. }))
            .filter_map(|l| l.entity.position(host))
            .filter(|at| near(*at))
            .count()
    }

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
        let near = near(host, level, start);
        let bytes = PayloadBytes(from.id().to_le_bytes().to_vec());
        let _ = host.send_payload_to_players(&near, &PayloadId(TOSS.into()), bytes);
    }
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
