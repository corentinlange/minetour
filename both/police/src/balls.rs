//! The Fanfareball in the world. Thrown with a right click (a projectile of
//! this mod's, `police:fanfareball`, which the client draws as a brass ball
//! spinning), an empty ball catches the thrower's own happening: the band
//! stops, shrinks into the ball, which wobbles three times on the ground and
//! goes « clic », and the full ball goes to the thrower. A full ball lets the
//! band out where it lands: they grow out of it, line up in front of the
//! thrower and play their tune again, then go back in. `ball` has the rules.
//!
//! Every ball out of an inventory is in the ledger, written to the world's
//! folder whenever it changes: a ball the server couldn't hand back (its
//! owner offline, the server stopping) is given at its owner's next login.
use crate::ball::{self, Fanfare, Landing, Ledger, Musician, Out, Outing, Stage, Watch};
use crate::client::HAPPENING_OUTFITS;
use crate::happening;
use crate::patrol::{TICKS_PER_SECOND, flat_distance};
use crate::server::{self, EVERY, HURRY, Npc, Police, tell};
use crate::visit::Errand;
use crate::visitors::Service;
use mod_api::{
    Compound, EntityRef, Flow, Hand, Identifier, ItemKey, ItemStack, LevelRef, LivingRef,
    ParticleKey, ParticleOptions, PayloadBytes, PayloadId, PlayerRef, ProjectileImpactEvent,
    ServerHost, SoundSource, Tag, Text,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// The ball's item and its flying entity type.
pub const BALL: &str = "police:fanfareball";
/// The ball on the ground, wobbling while it catches a band.
pub const LANDED: &str = "police:fanfareball_landed";
/// Tells the clients around which outfit the musicians of a band let out
/// wear: entity id (four bytes, little-endian) and outfit (a byte), each.
pub const OUTFITS: &str = "police:outfits";
/// A player throws a ball at most every this many ticks.
const THROW_GAP: u64 = 8;
/// A snowball's throw.
const POWER: f32 = 1.5;
const INACCURACY: f32 = 1.0;
/// A ball still in the air after this long is taken back to its thrower.
const FLIGHT_TICKS: u64 = 30 * TICKS_PER_SECOND;
/// Within this of their place, a musician is there.
const THERE: f64 = 1.2;
/// Players this close to a band let out are told its outfits.
const NEAR: f64 = 80.0;
/// An empty ball landing this close to one of its thrower's musicians
/// catches their band.
const CATCH_REACH: f64 = 3.5;

fn within(a: [f64; 3], b: [f64; 3], reach: f64) -> bool {
    let d = [a[0] - b[0], a[1] + 1.0 - b[1], a[2] - b[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= reach * reach
}
/// The ledger, in the world's folder.
const FILE: &str = "police/fanfareballs.txt";
/// A gold, for the beams.
const GOLD: [f32; 4] = [1.0, 0.78, 0.25, 1.0];

/// The ball's item and the particles it makes, from the registrar.
pub struct Keys {
    pub item: ItemKey,
    pub dust: ParticleKey,
    pub end_rod: ParticleKey,
    pub note: ParticleKey,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

pub fn set_keys(keys: Keys) {
    let _ = KEYS.set(keys);
}

pub fn keys() -> Option<&'static Keys> {
    KEYS.get()
}

/// A thrown ball met something, as the impact hook saw it.
struct Impact {
    projectile: u32,
    entity: Option<u32>,
    at: [f64; 3],
    face: [i32; 3],
}

/// Apart from [`Police`], as `server::hit` is: the hooks never wait for it.
static IMPACTS: Mutex<Vec<Impact>> = Mutex::new(Vec::new());
/// Musicians right-clicked, and by whom (entity id, player's UUID).
static RECALLS: Mutex<Vec<(u32, u128)>> = Mutex::new(Vec::new());
/// The musicians shrinking or let out: hits on them do no harm.
static GUARDED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// The impact hook: a ball goes no further, and its impact does nothing
/// of the game's (no damage, no knockback); the server sees to it after the
/// level's tick. The ball on the ground never hits anything.
pub fn impact(host: &mut dyn ServerHost, event: &ProjectileImpactEvent<'_>) -> Flow {
    if event.kind == LANDED {
        return Flow::Cancel;
    }
    if event.kind != BALL {
        return Flow::Continue;
    }
    let at = match event.entity.and_then(|id| host.entity(id)) {
        Some(hit) => hit.position(&*host).unwrap_or(event.at),
        None => event.at,
    };
    IMPACTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Impact {
            projectile: event.projectile,
            entity: event.entity,
            at,
            face: event.face,
        });
    if let Some(ball) = host.entity(event.projectile) {
        ball.discard(host);
    }
    Flow::Cancel
}

/// `player` right-clicked the entity `id`: their musician comes back.
pub fn recall(id: u32, player: u128) {
    RECALLS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((id, player));
}

/// Whether the entity `id` is a musician shrinking into a ball or let out.
pub fn guarded(id: u32) -> bool {
    GUARDED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&id)
}

/// A ball in the air.
struct Flight {
    entity: EntityRef,
    level: LevelRef,
    thrower: u128,
    since: u64,
    /// Its line in the ledger.
    ledger: u64,
    fanfare: Option<Fanfare>,
}

/// A band shrinking into a ball on the ground.
struct Capture {
    level: LevelRef,
    ball: Option<EntityRef>,
    at: [f64; 3],
    members: Vec<Npc>,
    thrower: u128,
    ledger: u64,
    since: u64,
}

/// A musician let out.
struct Bandsman {
    npc: Npc,
    /// Their place in the lineup, and their outfit.
    place: usize,
    outfit: u8,
}

/// A band let out of its ball.
struct Band {
    owner: u128,
    level: LevelRef,
    members: Vec<Bandsman>,
    /// The parts in the order they stand (`happening::lineup`).
    parts: Vec<String>,
    /// Where the ball opened.
    origin: [f64; 3],
    tune: String,
    ledger: u64,
    outing: Outing,
    /// Its band in the instruments mod, while it plays.
    playing: Option<u32>,
    hit: bool,
    recalled: bool,
    /// Where they shrink to: their owner, or where they stand.
    target: [f64; 3],
}

impl Band {
    fn has(&self, id: u32) -> bool {
        self.members.iter().any(|m| m.npc.entity.id() == id)
    }

    /// The music stops at once, for everyone.
    fn hush(&mut self, host: &mut dyn ServerHost) {
        if let Some(id) = self.playing.take() {
            happening::stop(host, id);
        }
    }

    fn centre(&self, host: &dyn ServerHost) -> [f64; 3] {
        let at: Vec<[f64; 3]> = self
            .members
            .iter()
            .filter_map(|m| m.npc.entity.position(host))
            .collect();
        if at.is_empty() {
            return self.origin;
        }
        let n = at.len() as f64;
        [0, 1, 2].map(|k| at.iter().map(|a| a[k]).sum::<f64>() / n)
    }
}

#[derive(Default)]
pub struct Balls {
    ledger: Ledger,
    /// Where the ledger is written; None before the server started.
    file: Option<PathBuf>,
    dirty: bool,
    flights: Vec<Flight>,
    captures: Vec<Capture>,
    bands: Vec<Band>,
    last_throw: HashMap<u128, u64>,
}

impl Balls {
    /// The ledger of the world in `dir`: every ball in it waits for its owner.
    pub fn load(&mut self, dir: Option<PathBuf>) {
        let Some(file) = dir.map(|d| d.join(FILE)) else {
            log::warn!("police: no world folder, the Fanfareballs out won't be kept");
            return;
        };
        self.ledger = match std::fs::read_to_string(&file) {
            Ok(text) => Ledger::from_text(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ledger::default(),
            Err(e) => {
                log::error!("police: reading {}: {e}", file.display());
                Ledger::default()
            }
        };
        self.file = Some(file);
    }

    /// Writes the ledger, through a file renamed over the old one.
    fn save(&mut self) {
        let Some(file) = &self.file else {
            return;
        };
        self.dirty = false;
        let tmp = file.with_extension("tmp");
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&tmp, self.ledger.to_text()))
            .and_then(|()| std::fs::rename(&tmp, file));
        if let Err(e) = written {
            log::error!("police: writing {}: {e}", file.display());
        }
    }

    /// The musicians to spare from hits: those of the captures and bands.
    fn guard(&self) {
        let ids = self
            .captures
            .iter()
            .flat_map(|c| c.members.iter().map(|n| n.entity.id()))
            .chain(
                self.bands
                    .iter()
                    .flat_map(|b| b.members.iter().map(|m| m.npc.entity.id())),
            )
            .collect();
        *GUARDED.lock().unwrap_or_else(|e| e.into_inner()) = ids;
    }

    /// Ball `ledger` goes back to its owner: into their inventory (at
    /// their feet when it is full) when they are online, else it waits.
    fn hand_back(&mut self, host: &mut dyn ServerHost, ledger: u64) {
        self.dirty = true;
        let Some(entry) = self.ledger.get(ledger).cloned() else {
            return;
        };
        let Some(player) = host.player(entry.owner) else {
            self.ledger.set(ledger, Out::Waiting);
            return;
        };
        self.ledger.remove(ledger);
        let mut fanfare = entry.fanfare;
        if let Some(f) = fanfare.as_mut() {
            f.owner = entry.owner;
        }
        if let Some(stack) = ball_stack(fanfare.as_ref()) {
            give(host, player, stack);
        }
    }
}

impl Police {
    /// `player` throws the ball in `hand`.
    pub fn throw(&mut self, host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) {
        let (Some(keys), Some(level)) = (keys(), player.level(&*host)) else {
            return;
        };
        let living = LivingRef::new(player.entity());
        let Some(stack) = living
            .hand_item(&*host, hand)
            .filter(|s| s.item() == keys.item)
        else {
            return;
        };
        let uuid = player.uuid();
        let now = self.now;
        if self
            .balls
            .last_throw
            .get(&uuid)
            .is_some_and(|at| now.saturating_sub(*at) < THROW_GAP)
        {
            return;
        }
        let mut fanfare = fanfare_of(&stack);
        if fanfare.is_some() && self.balls.ledger.has_band_out(uuid) {
            bar(
                host,
                player,
                "Ta fanfare est déjà sortie : clic droit sur un de ses musiciens pour la rappeler.",
            );
            return;
        }
        let Ok(kind) = Identifier::parse(BALL) else {
            return;
        };
        let mut one = stack.clone();
        let _ = one.set_count(1);
        let Some(projectile) =
            host.spawn_projectile_from_rotation(living, &kind, &one, 0.0, POWER, INACCURACY)
        else {
            log::warn!("police: could not throw a Fanfareball");
            return;
        };
        let entity = projectile.entity();
        // Never written with the chunk: the ledger keeps it.
        entity.set_saved(host, false);
        let mut rest = stack;
        let left = rest.count().saturating_sub(1);
        let rest = (left > 0 && rest.set_count(left).is_ok()).then_some(rest);
        let _ = living.set_hand_item(host, hand, rest);
        if let Some(f) = fanfare.as_mut() {
            // The owner is who threw it last.
            f.owner = uuid;
        }
        let ledger = self.balls.ledger.add(uuid, fanfare.clone(), Out::Flying);
        self.balls.dirty = true;
        self.balls.flights.push(Flight {
            entity,
            level,
            thrower: uuid,
            since: now,
            ledger,
            fanfare,
        });
        self.balls.last_throw.insert(uuid, now);
        if let Some(eye) = player.entity().eye_position(&*host) {
            let _ = level.play_sound(
                host,
                "minecraft:entity.snowball.throw",
                eye,
                SoundSource::Players,
                0.6,
                0.6,
            );
        }
    }

    /// Every tick, after `level`'s: the balls that landed there, the bands
    /// shrinking into a ball or let out.
    pub fn balls_ticked(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let impacts = std::mem::take(&mut *IMPACTS.lock().unwrap_or_else(|e| e.into_inner()));
        for impact in impacts {
            let Some(n) = self
                .balls
                .flights
                .iter()
                .position(|f| f.entity.id() == impact.projectile)
            else {
                continue;
            };
            if self.balls.flights[n].level != level {
                IMPACTS
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(impact);
                continue;
            }
            let flight = self.balls.flights.swap_remove(n);
            self.landed(host, flight, impact);
        }
        let recalls = std::mem::take(&mut *RECALLS.lock().unwrap_or_else(|e| e.into_inner()));
        for (id, player) in recalls {
            if let Some(band) = self
                .balls
                .bands
                .iter_mut()
                .find(|b| b.owner == player && b.has(id))
            {
                band.recalled = true;
                band.hush(host);
            }
        }
        self.captures_tick(host, level);
        self.bands_tick(host, level);
        self.balls.guard();
    }

    /// Every half second: the balls lost in the air go back to their
    /// throwers, the balls waiting go to their owners who are online, and
    /// the ledger is written when it changed.
    pub fn balls_half_second(&mut self, host: &mut dyn ServerHost) {
        let now = self.now;
        let pending: Vec<u32> = IMPACTS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|i| i.projectile)
            .collect();
        let mut i = 0;
        while i < self.balls.flights.len() {
            let f = &self.balls.flights[i];
            let lost = !host.entity_is_valid(f.entity) && !pending.contains(&f.entity.id());
            if lost || now.saturating_sub(f.since) > FLIGHT_TICKS {
                let flight = self.balls.flights.swap_remove(i);
                flight.entity.discard(host);
                self.balls.hand_back(host, flight.ledger);
            } else {
                i += 1;
            }
        }
        for (ledger, owner) in self.balls.ledger.waiting() {
            if let Some(player) = host.player(owner) {
                tell(host, player, "Ta Fanfareball t'attendait : la voici.");
                self.balls.hand_back(host, ledger);
            }
        }
        if self.balls.dirty {
            self.balls.save();
        }
    }

    /// Entity `id` was hit: one of a band let out, it goes back into its
    /// ball. True when it was one of those this file looks after.
    pub fn ball_hit(&mut self, host: &mut dyn ServerHost, id: u32) -> bool {
        if let Some(band) = self.balls.bands.iter_mut().find(|b| b.has(id)) {
            band.hit = true;
            band.hush(host);
            return true;
        }
        self.balls
            .captures
            .iter()
            .any(|c| c.members.iter().any(|n| n.entity.id() == id))
    }

    /// The server stops: the balls out wait for their owners, written now.
    pub fn balls_stop(&mut self, host: &mut dyn ServerHost) {
        for flight in std::mem::take(&mut self.balls.flights) {
            flight.entity.discard(host);
            self.balls.ledger.set(flight.ledger, Out::Waiting);
        }
        for capture in std::mem::take(&mut self.balls.captures) {
            if let Some(ball) = capture.ball {
                ball.discard(host);
            }
            for npc in &capture.members {
                npc.entity.discard(host);
            }
            self.balls.ledger.set(capture.ledger, Out::Waiting);
        }
        for mut band in std::mem::take(&mut self.balls.bands) {
            band.hush(host);
            for m in &band.members {
                m.npc.entity.discard(host);
            }
            self.balls.ledger.set(band.ledger, Out::Waiting);
        }
        self.balls.guard();
        self.balls.save();
    }

    /// A thrown ball met something.
    fn landed(&mut self, host: &mut dyn ServerHost, flight: Flight, impact: Impact) {
        // The happening the ball fell on, if it did: its place in the visits.
        let visit = impact
            .entity
            .and_then(|id| {
                self.visits.iter().position(|v| {
                    v.service == Service::Happening && v.trip.errand != Errand::Done && v.has(id)
                })
            })
            .or_else(|| {
                // An empty ball falling near one's own band catches it too:
                // a musician is a narrow thing to hit.
                if flight.fanfare.is_some() {
                    return None;
                }
                self.visits.iter().position(|v| {
                    v.service == Service::Happening
                        && v.trip.errand != Errand::Done
                        && v.caller == flight.thrower
                        && v.members.iter().any(|m| {
                            m.npc
                                .entity
                                .position(&*host)
                                .is_some_and(|at| within(at, impact.at, CATCH_REACH))
                        })
                })
            });
        let caller = visit.map(|n| self.visits[n].caller);
        match ball::landing(flight.fanfare.is_some(), flight.thrower, caller) {
            Landing::Capture => {
                if let Some(n) = visit {
                    self.capture(host, flight, n, impact.at);
                }
            }
            Landing::Release => self.release(host, flight, &impact),
            Landing::Drop => {
                // Out of the block it hit, and down as an item.
                let at = [0, 1, 2].map(|k| impact.at[k] + f64::from(impact.face[k]) * 0.25);
                self.balls.ledger.remove(flight.ledger);
                self.balls.dirty = true;
                if let Some(stack) = ball_stack(None) {
                    let _ = flight
                        .level
                        .spawn_item(host, at[0], at[1], at[2], stack, 10);
                }
                let _ = flight.level.play_sound(
                    host,
                    "minecraft:block.chain.hit",
                    at,
                    SoundSource::Players,
                    0.6,
                    1.4,
                );
            }
        }
    }

    /// The empty ball of `flight` caught the happening `visit` (its place in
    /// the visits) at `at`: the music stops, the visit is over for its
    /// caller, and the band shrinks into the ball.
    fn capture(&mut self, host: &mut dyn ServerHost, flight: Flight, visit: usize, at: [f64; 3]) {
        let mut visit = self.visits.swap_remove(visit);
        visit.hush(host);
        let cooldown = u64::from(self.config.happening_cooldown_seconds) * TICKS_PER_SECOND;
        self.happenings.finished(visit.caller, self.now, cooldown);
        let name = happening::tune_name(&*host, &visit.tune).unwrap_or_else(|| visit.tune.clone());
        let musicians = visit
            .members
            .iter()
            .map(|m| Musician {
                part: visit.parts[m.place].clone(),
                outfit: (m.npc.entity.id() as usize % HAPPENING_OUTFITS) as u8,
            })
            .collect();
        let fanfare = Fanfare {
            tune: visit.tune.clone(),
            name,
            owner: flight.thrower,
            musicians,
        };
        // The empty ball's line becomes the full one's.
        self.balls.ledger.remove(flight.ledger);
        let ledger = self
            .balls
            .ledger
            .add(flight.thrower, Some(fanfare), Out::Capturing);
        self.balls.dirty = true;
        let members: Vec<Npc> = visit.members.into_iter().map(|m| m.npc).collect();
        for npc in &members {
            npc.mob.stop(host);
            npc.mob.look_at(host, [at[0], at[1] + 0.2, at[2]]);
        }
        let ball = summon_still(host, flight.level, LANDED, at);
        let level = flight.level;
        flash(host, level, [at[0], at[1] + 0.3, at[2]], 12);
        let _ = level.play_sound(
            host,
            "minecraft:block.beacon.power_select",
            at,
            SoundSource::Players,
            1.0,
            1.6,
        );
        self.balls.captures.push(Capture {
            level,
            ball,
            at,
            members,
            thrower: flight.thrower,
            ledger,
            since: self.now,
        });
    }

    /// Every tick: the bands shrinking into their balls, the balls wobbling,
    /// and their « clic ».
    fn captures_tick(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let now = self.now;
        let mut i = 0;
        while i < self.balls.captures.len() {
            let c = &mut self.balls.captures[i];
            if c.level != level {
                i += 1;
                continue;
            }
            let t = now.saturating_sub(c.since);
            let ball_at = [c.at[0], c.at[1] + 0.2, c.at[2]];
            if t < ball::SHRINK_TICKS {
                for npc in &c.members {
                    let scale = ball::shrink_scale(t + 1);
                    npc.living
                        .set_attribute_base(host, "minecraft:scale", scale);
                    if t.is_multiple_of(2)
                        && let Some(p) = npc.entity.position(&*host)
                    {
                        let chest = [p[0], p[1] + scale, p[2]];
                        beam(host, level, chest, ball_at);
                    }
                }
            } else if t == ball::SHRINK_TICKS {
                for npc in c.members.drain(..) {
                    npc.entity.discard(host);
                }
                flash(host, level, ball_at, 8);
            }
            if (0..ball::WOBBLES).any(|n| ball::wobble_start(n) == t) {
                let _ = level.play_sound(
                    host,
                    "minecraft:block.note_block.hat",
                    c.at,
                    SoundSource::Players,
                    0.7,
                    0.8,
                );
            }
            if t < ball::CLICK_TICK {
                i += 1;
                continue;
            }
            let c = self.balls.captures.swap_remove(i);
            if let Some(ball) = c.ball {
                ball.discard(host);
            }
            for npc in &c.members {
                npc.entity.discard(host);
            }
            click(host, level, ball_at);
            if let Some(player) = host.player(c.thrower) {
                let name = self
                    .balls
                    .ledger
                    .get(c.ledger)
                    .and_then(|e| e.fanfare.as_ref())
                    .map(|f| f.name.clone())
                    .unwrap_or_default();
                bar(
                    host,
                    player,
                    &format!("Clic ! « {name} » est dans ta Fanfareball."),
                );
            }
            self.balls.hand_back(host, c.ledger);
        }
    }

    /// The full ball of `flight` landed: the band comes out, unless its
    /// tune is gone from the server or its thrower from the level.
    fn release(&mut self, host: &mut dyn ServerHost, flight: Flight, impact: &Impact) {
        let level = flight.level;
        let Some(fanfare) = flight.fanfare else {
            return;
        };
        let owner = host
            .player(flight.thrower)
            .filter(|p| p.level(&*host) == Some(level));
        let (Some(owner), Some(dimension)) = (owner, level.dimension().id(&*host)) else {
            self.balls.hand_back(host, flight.ledger);
            return;
        };
        let at = [0, 1, 2].map(|k| impact.at[k] + f64::from(impact.face[k]) * 0.4);
        if happening::tune_name(&*host, &fanfare.tune).is_none() {
            bar(
                host,
                owner,
                "Ce morceau n'est plus sur le serveur : la fanfare reste dans sa Fanfareball.",
            );
            let _ = level.play_sound(
                host,
                "minecraft:block.chain.hit",
                at,
                SoundSource::Players,
                0.6,
                1.4,
            );
            self.balls.hand_back(host, flight.ledger);
            return;
        }
        let parts: Vec<String> = fanfare.musicians.iter().map(|m| m.part.clone()).collect();
        let lineup = happening::lineup(&parts);
        let facing = owner.entity().position(&*host).unwrap_or(at);
        let spots = server::spots_near(&*host, level, at, lineup.len());
        let mut free: Vec<&Musician> = fanfare.musicians.iter().collect();
        let mut members = Vec::new();
        for (place, part) in lineup.iter().enumerate() {
            let Some(n) = free.iter().position(|m| m.part == *part) else {
                continue;
            };
            let outfit = free.swap_remove(n).outfit;
            let Some(kind) = happening::kind(part) else {
                continue;
            };
            let spot = spots
                .get(place % spots.len().max(1))
                .map_or(at, |s| server::standing_at(*s));
            let health = self.config.health;
            let Some(npc) = server::spawn_npc(host, &dimension, kind, spot, facing, health) else {
                log::warn!("police: could not let {kind} out at {spot:?}");
                continue;
            };
            npc.living
                .set_attribute_base(host, "minecraft:scale", ball::TINY);
            members.push(Bandsman { npc, place, outfit });
        }
        if members.is_empty() {
            self.balls.hand_back(host, flight.ledger);
            return;
        }
        self.balls.ledger.set(flight.ledger, Out::Released);
        self.balls.dirty = true;
        flash(host, level, [at[0], at[1] + 0.5, at[2]], 20);
        for (sound, pitch) in [
            ("minecraft:entity.firework_rocket.blast", 1.2),
            ("minecraft:block.note_block.pling", 1.0),
        ] {
            let _ = level.play_sound(host, sound, at, SoundSource::Players, 1.0, pitch);
        }
        let band = Band {
            owner: flight.thrower,
            level,
            members,
            parts: lineup,
            origin: at,
            tune: fanfare.tune,
            ledger: flight.ledger,
            outing: Outing::new(self.now),
            playing: None,
            hit: false,
            recalled: false,
            target: at,
        };
        show_outfits(host, &band);
        self.balls.bands.push(band);
    }

    /// The bands let out: every tick their size, every half second what they
    /// do, and back into the ball for good reasons.
    fn bands_tick(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let now = self.now;
        let longest = u64::from(self.config.happening_seconds) * TICKS_PER_SECOND;
        let mut i = 0;
        while i < self.balls.bands.len() {
            let band = &mut self.balls.bands[i];
            if band.level != level {
                i += 1;
                continue;
            }
            let t = now.saturating_sub(band.outing.since);
            match band.outing.stage {
                Stage::Growing => {
                    for m in &band.members {
                        let scale = ball::grow_scale(t + 1);
                        m.npc
                            .living
                            .set_attribute_base(host, "minecraft:scale", scale);
                    }
                }
                Stage::Shrinking => {
                    for m in &band.members {
                        let scale = ball::shrink_scale(t + 1);
                        m.npc
                            .living
                            .set_attribute_base(host, "minecraft:scale", scale);
                        if t.is_multiple_of(2)
                            && let Some(p) = m.npc.entity.position(&*host)
                        {
                            beam(host, level, [p[0], p[1] + scale, p[2]], band.target);
                        }
                    }
                }
                _ => {}
            }
            if !now.is_multiple_of(EVERY) {
                i += 1;
                continue;
            }
            if now.is_multiple_of(4 * EVERY) {
                show_outfits(host, band);
            }
            if band_step(host, band, now, longest) == Stage::Done {
                let band = self.balls.bands.swap_remove(i);
                for m in &band.members {
                    m.npc.entity.discard(host);
                }
                click(host, level, band.target);
                self.balls.hand_back(host, band.ledger);
            } else {
                i += 1;
            }
        }
    }
}

/// A band let out's half second: what it sees, its stage, each one's walk.
fn band_step(host: &mut dyn ServerHost, band: &mut Band, now: u64, longest: u64) -> Stage {
    band.members
        .retain(|m| host.entity_is_valid(m.npc.entity) && m.npc.living.alive(&*host) == Some(true));
    let owner = host.player(band.owner);
    let here = owner.filter(|p| p.level(&*host) == Some(band.level));
    let owner_at = here.and_then(|p| p.entity().position(&*host));
    let centre = band.centre(&*host);
    let mut places = Vec::new();
    let mut arrived = true;
    for m in &band.members {
        let at = m.npc.entity.position(&*host);
        let place = owner_at.map(|o| happening::spot(o, band.origin, &band.parts, m.place));
        if let (Some(at), Some(place)) = (at, place) {
            arrived &= flat_distance(at, place) < THERE;
        }
        places.push((at, place));
    }
    let stage = band.outing.stage;
    let elapsed = now.saturating_sub(band.outing.since);
    let over = stage == Stage::Playing
        && (band.playing.is_none_or(|b| !happening::playing(&*host, b)) || elapsed >= longest);
    let watch = Watch {
        left: band.members.len(),
        hit: band.hit,
        recalled: band.recalled,
        owner_online: owner.is_some(),
        owner_here: owner_at.is_some(),
        distance: owner_at.map_or(f64::MAX, |o| flat_distance(o, centre)),
        over,
    };
    let why = match stage {
        Stage::Shrinking | Stage::Done => None,
        _ => ball::back(&watch),
    };
    let next = band.outing.step(now, arrived, why);
    if stage == Stage::Walking && next == Stage::Playing {
        let musicians: Vec<(u32, &str)> = band
            .members
            .iter()
            .map(|m| (m.npc.entity.id(), band.parts[m.place].as_str()))
            .collect();
        band.playing = happening::start(host, &band.tune, &musicians);
    }
    if next == Stage::Shrinking && stage != Stage::Shrinking {
        band.hush(host);
        for m in &band.members {
            m.npc.mob.stop(host);
        }
        // Pulled back to their owner, when they are by them.
        band.target = match (owner_at, here) {
            (Some(o), Some(p)) if flat_distance(o, centre) <= ball::FAR => p
                .entity()
                .eye_position(&*host)
                .map_or(o, |eye| [eye[0], eye[1] - 0.5, eye[2]]),
            _ => [centre[0], centre[1] + 0.3, centre[2]],
        };
        let _ = band.level.play_sound(
            host,
            "minecraft:block.beacon.deactivate",
            centre,
            SoundSource::Players,
            1.0,
            1.5,
        );
        if let (Some(why), Some(player)) = (why, owner) {
            tell(host, player, why.message());
        }
    }
    for (m, (at, place)) in band.members.iter().zip(places) {
        server::keep_free(host, m.npc.entity);
        let (Some(at), Some(place), Some(o)) = (at, place, owner_at) else {
            continue;
        };
        let npc = &m.npc;
        let idle = npc.mob.is_done(&*host).unwrap_or(true);
        match next {
            Stage::Walking | Stage::Playing if flat_distance(at, place) > THERE => {
                if idle || now.is_multiple_of(2 * EVERY) {
                    npc.mob.move_to(host, place, HURRY);
                }
            }
            Stage::Growing | Stage::Walking | Stage::Playing => {
                if !idle {
                    npc.mob.stop(host);
                }
                npc.mob.look_at(host, [o[0], o[1] + 1.6, o[2]]);
            }
            _ => {}
        }
    }
    next
}

/// Whether `stack` is a Fanfareball, empty or full.
pub fn is_ball(stack: &ItemStack) -> bool {
    keys().is_some_and(|k| stack.item() == k.item)
}

/// The ball's custom data, read: what a full ball holds; None for an empty one.
pub fn fanfare_of(stack: &ItemStack) -> Option<Fanfare> {
    let patch = stack.components()?.as_nbt();
    match patch.get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(data)) => Fanfare::from_nbt(data),
        _ => None,
    }
}

/// A ball: empty, or holding `fanfare` (alone in its stack, shining).
pub fn ball_stack(fanfare: Option<&Fanfare>) -> Option<ItemStack> {
    let mut stack = ItemStack::new(keys()?.item, 1)?;
    if let Some(fanfare) = fanfare {
        let patch = Compound::from([
            (
                "minecraft:custom_data".into(),
                Tag::Compound(fanfare.to_nbt()),
            ),
            ("minecraft:max_stack_size".into(), Tag::Int(1)),
            ("minecraft:enchantment_glint_override".into(), Tag::Byte(1)),
        ]);
        stack.apply_components(&patch).ok()?;
    }
    Some(stack)
}

/// `stack` into `player`'s inventory, at their feet when it is full.
fn give(host: &mut dyn ServerHost, player: PlayerRef, stack: ItemStack) {
    if let Err(e) = player.give_stack(host, stack.clone()) {
        log::debug!("police: the inventory is full ({e:?}): the ball drops");
        if let (Some(level), Some(at)) = (player.level(&*host), player.entity().position(&*host)) {
            let _ = level.spawn_item(host, at[0], at[1] + 0.5, at[2], stack, 10);
        }
    }
}

/// A ball that doesn't move or fall, never saved: on the ground, catching.
fn summon_still(
    host: &mut dyn ServerHost,
    level: LevelRef,
    kind: &str,
    at: [f64; 3],
) -> Option<EntityRef> {
    let dimension = level.dimension().id(&*host)?;
    let nbt = Compound::from([
        ("NoGravity".into(), Tag::Byte(1)),
        ("Silent".into(), Tag::Byte(1)),
        ("Invulnerable".into(), Tag::Byte(1)),
    ]);
    let id = host.summon(&dimension, kind, at, nbt)?;
    let entity = host.entity(id)?;
    entity.set_saved(host, false);
    Some(entity)
}

/// A golden beam of dust from `from` to `to`.
fn beam(host: &mut dyn ServerHost, level: LevelRef, from: [f64; 3], to: [f64; 3]) {
    let Some(keys) = keys() else {
        return;
    };
    let mut dust = ParticleOptions::simple(keys.dust);
    dust.color = GOLD;
    dust.scale = 0.8;
    let count = (flat_distance(from, to) * 3.0).clamp(3.0, 40.0) as usize;
    let points = ball::beam(from, to, count);
    let _ = level.send_particles_at(host, &dust, None, &points, [0.02; 3], 0.0, 1);
}

/// A flash of light: sparks flying out of `at`.
fn flash(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], count: i32) {
    if let Some(keys) = keys() {
        let sparks = ParticleOptions::simple(keys.end_rod);
        let _ = level.send_particles(host, &sparks, None, at, [0.1; 3], 0.15, count);
    }
}

/// The « clic »: a ball shutting, a few notes over it.
fn click(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
    for (sound, pitch) in [
        ("minecraft:block.iron_trapdoor.close", 1.8),
        ("minecraft:block.note_block.bell", 1.5),
    ] {
        let _ = level.play_sound(host, sound, at, SoundSource::Players, 0.8, pitch);
    }
    if let Some(keys) = keys() {
        let notes = ParticleOptions::simple(keys.note);
        let above = [at[0], at[1] + 0.5, at[2]];
        let _ = level.send_particles(host, &notes, None, above, [0.3, 0.2, 0.3], 1.0, 5);
    }
}

/// The players around `band` hear which outfit each of its musicians wears.
fn show_outfits(host: &mut dyn ServerHost, band: &Band) {
    let centre = band.centre(&*host);
    let near: Vec<PlayerRef> = host
        .players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(&*host) == Some(band.level))
        .filter(|p| {
            p.entity()
                .position(&*host)
                .is_some_and(|at| flat_distance(at, centre) < NEAR)
        })
        .collect();
    if near.is_empty() {
        return;
    }
    let bytes = band
        .members
        .iter()
        .flat_map(|m| {
            let mut b = m.npc.entity.id().to_le_bytes().to_vec();
            b.push(m.outfit);
            b
        })
        .collect();
    let _ = host.send_payload_to_players(&near, &PayloadId(OUTFITS.into()), PayloadBytes(bytes));
}

fn bar(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.action_bar(host, Text::literal(line));
}
