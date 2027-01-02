//! The server half: the patrols out, what their officers do each half
//! second, who they fight, and where they appear; the calls to the courier
//! and the brass band, whose visits `visitors` runs with those of the bands
//! passing through (`passing`).
use crate::anger::{self, Grudge, Move};
use crate::arrest::Blows;
use crate::balls::Balls;
use crate::config::Config;
use crate::happening;
use crate::missiles::Missiles;
use crate::noise::{self, Action};
use crate::passing::{self, Passing};
use crate::patrol::{self, Desk, Phase, Refusal, Seen, TICKS_PER_SECOND, Timeline, flat_distance};
use crate::spot::{self, Cell, Terrain};
use crate::throwing::{self, PICK_UP, RANGE, Reach, Rules, Throw, WIND_UP};
use crate::vans::{Step, Van};
use crate::visit::Errand;
use crate::visitors::{self, Service, Visit};
use crate::waves::{Fury, Wave};
use mod_api::{
    BlockFace, Compound, EntityRef, Hand, LeashHolder, LevelRef, LivingRef, MobRef, PayloadBytes,
    PayloadId, PlayerRef, ServerHost, SupportType, Tag, Text,
};
use std::sync::Mutex;

/// The officers' entity types, one per skin (`data/police/horizon/entity_type/`).
pub const KINDS: [&str; 4] = [
    "police:officer_1",
    "police:officer_2",
    "police:officer_3",
    "police:officer_4",
];
/// The riot police's.
pub const RIOT: [&str; 2] = ["police:riot_1", "police:riot_2"];
/// The world spawn is in this dimension.
pub const OVERWORLD: &str = "minecraft:overworld";
/// No reinforcements past this many officers out, all players together.
const MOST_OUT: usize = 48;
/// Reinforcements appear no further than this: an officer further than
/// `anger::GIVE_UP` would let the attacker go.
const REINFORCEMENT_DISTANCE: f64 = 30.0;
/// Ticks an officer runs after someone who stopped playing.
const CALM: u64 = 2 * TICKS_PER_SECOND;
/// How far away a van appears.
const VAN_DISTANCE: f64 = 45.0;
/// Patrols and visitors act every this many ticks.
pub const EVERY: u64 = 10;
/// How far around the caller the officers stand.
const RING: f64 = 3.5;
/// An officer this close to their place stops there.
const IN_PLACE: f64 = 0.7;
/// Officers set off one after another, this many ticks apart, so as not to
/// walk in a bunch.
const STAGGER: u64 = 15;
/// Closer than this to the caller, an officer has arrived.
const ARRIVED: f64 = 5.0;
/// Officers who found no way appear this close, in blocks.
const CLOSER: f64 = 10.0;
/// Further than this from the caller, an officer leaving may vanish.
pub const OUT_OF_SIGHT: f64 = 24.0;
/// Walking speeds, as multiples of the officers' own (a wandering trader's,
/// 0.7). A mob goes about as fast as the square of its speed: 0.45 is a
/// player's walk (4.3 blocks a second), 0.4 a stroll, 0.53 a sprint.
pub const HURRY: f64 = 0.45;
pub const WALK: f64 = 0.4;
const CHASE: f64 = 0.53;
/// Tells the clients around that officers or visitors move their arm: their
/// entity ids, four bytes each, little-endian.
pub const SWING: &str = "police:swing";
/// Tells the clients around what a passing band's musicians, or one let out
/// of a ball, wear: entity id (four bytes, little-endian), outfit (a byte)
/// and jacket (red, green, blue), each.
pub const CLOTHES: &str = "police:clothes";
/// Tells the clients around that officers raise an arm to throw something:
/// entity ids, as `SWING`.
pub const THROW: &str = "police:throw";
/// Officers who may look for a way to who they are after in the same tick
/// (the game allows 16 searches, for all the mods).
const SEARCHES: usize = 8;
/// Players this close to a blow see the swing.
const SEEN_FROM: f64 = 64.0;
/// Sent to the players within this, not the template's 160 blocks: they
/// come from 64 blocks at most (`distance`), and the band is heard to 48.
const TRACKED: f64 = 80.0;
/// The goals officers keep of their template's: no wandering, fleeing, trading or drinking.
const KEPT_GOALS: [&str; 2] = ["float", "look_at_player"];
/// Blocks nobody should be sent onto or into.
const DANGER: [&str; 14] = [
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
    "minecraft:nether_portal",
    "minecraft:end_portal",
];

struct Officer {
    entity: EntityRef,
    mob: MobRef,
    living: LivingRef,
    grudge: Option<Grudge>,
    /// What their blows take, in half hearts.
    damage: f32,
    /// Whether they can get to who they are angry at.
    reach: Reach,
    throwing: Option<Throwing>,
}

/// An officer about to throw something.
#[derive(Clone, Copy)]
struct Throwing {
    throw: Throw,
    target: u32,
    /// When it leaves their hand.
    at: u64,
}

/// What the officers throw, as a patrol's half second needs it.
struct Arms<'a> {
    missiles: &'a mut Missiles,
    rules: Rules,
    /// Ways that may still be looked for this tick.
    searches: usize,
}

/// What the officers of a patrol are made of.
#[derive(Clone, Copy)]
struct Squad {
    kinds: &'static [&'static str],
    health: f32,
    damage: f32,
    /// Their armour's points, and how much they stand their ground (0 to 1).
    armor: f64,
    steady: f64,
}

/// Whether `kind` is one of the officers', in a cap or a helmet.
pub fn is_officer(kind: &str) -> bool {
    KINDS.contains(&kind) || RIOT.contains(&kind)
}

/// Officers hit since the last tick, and by whom (entity ids), as the damage
/// hook saw them. Apart from [`Police`]: the hook may run while the police
/// is busy, an officer's blow thrown back by thorns.
static HITS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

/// The officer or visitor `officer` was hit by `attacker`.
pub fn hit(officer: u32, attacker: u32) {
    HITS.lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((officer, attacker));
}

/// Officers' blows taken since the last tick: the attacker's entity id and
/// what each is worth, apart from [`Police`] as `HITS` is.
static STRUCK: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

/// `attacker` (an entity id, 0 or less for none) struck an officer.
pub fn struck(attacker: i32, blows: u32) {
    if attacker > 0 {
        STRUCK
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((attacker as u32, blows));
    }
}

/// Why a patrol is out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Called,
    /// The noise at this place.
    Noise(u32),
    /// Against whoever keeps hitting officers: they leave once calm.
    Reinforcement,
    /// The same, out of this van.
    Van(u32),
}

struct Patrol {
    caller: u128,
    level: LevelRef,
    officers: Vec<Officer>,
    timeline: Timeline,
    /// Where they appeared, and go back to.
    origin: [f64; 3],
    why: Why,
}

#[derive(Default)]
pub struct Police {
    pub config: Config,
    /// Whether the server started: calls wait for it.
    pub running: bool,
    /// Server ticks since the start.
    pub now: u64,
    pub desk: Desk,
    patrols: Vec<Patrol>,
    blows: Blows,
    /// The calls to the courier and the brass band, with their own cooldowns.
    pub deliveries: Desk,
    pub bands: Desk,
    pub passing: Passing,
    pub visits: Vec<Visit>,
    /// The Fanfareballs out of their owners' inventories.
    pub balls: Balls,
    /// What the officers threw.
    pub missiles: Missiles,
    /// Where players play music, and the last number given to a place.
    places: Vec<noise::Place>,
    last_place: u32,
    /// Who keeps hitting officers.
    fury: Fury,
    vans: Vec<Van>,
    last_van: u32,
}

impl Police {
    /// A patrol for `caller`; Err, a sentence for them, when refused.
    pub fn call(&mut self, caller: u128) -> Result<(), String> {
        if !self.running {
            return Err("La police ne répond pas.".into());
        }
        self.desk.call(caller, self.now).map_err(|r| match r {
            Refusal::Busy => "Une patrouille est déjà en route.".into(),
            Refusal::Wait(s) => format!("La police est occupée, rappelle dans {s} s."),
        })
    }

    /// The calls to `service`; nobody calls a passing band.
    fn desk(&mut self, service: Service) -> Option<&mut Desk> {
        match service {
            Service::Delivery => Some(&mut self.deliveries),
            Service::Band => Some(&mut self.bands),
            Service::Passing => None,
        }
    }

    /// The courier or the brass band for `caller`; Err, a sentence for them,
    /// when refused.
    pub fn order(&mut self, caller: u128, service: Service) -> Result<(), String> {
        if !self.running {
            return Err("Personne ne répond.".into());
        }
        let now = self.now;
        let Some(desk) = self.desk(service) else {
            return Err("Personne ne répond.".into());
        };
        desk.call(caller, now).map_err(|r| match (r, service) {
            (Refusal::Busy, Service::Delivery) => "Un livreur est déjà en route.".into(),
            (Refusal::Busy, _) => "La fanfare est déjà en route.".into(),
            (Refusal::Wait(s), Service::Delivery) => {
                format!("Aucun livreur disponible, rappelle dans {s} s.")
            }
            (Refusal::Wait(s), _) => format!("La fanfare se repose, rappelle dans {s} s."),
        })
    }

    /// Whether `number` is one of the services'.
    pub fn is_service_number(&self, number: &str) -> bool {
        let c = &self.config;
        [&c.police_number, &c.delivery_number, &c.band_number]
            .iter()
            .any(|n| n.as_str() == number)
    }

    /// `caller` dials `number`: None when it is no service's; else the
    /// service's name and what to tell the caller.
    pub fn dial(&mut self, caller: u128, number: &str) -> Option<(String, Result<String, String>)> {
        if number == self.config.police_number {
            let answer = self
                .call(caller)
                .map(|()| "Une patrouille arrive.".to_owned());
            Some(("Police".into(), answer))
        } else if number == self.config.delivery_number {
            let answer = self
                .order(caller, Service::Delivery)
                .map(|()| "Un livreur est en route.".to_owned());
            Some(("Livraison".into(), answer))
        } else if number == self.config.band_number {
            let answer = self
                .order(caller, Service::Band)
                .map(|()| "La fanfare arrive !".to_owned());
            Some(("Fanfare".into(), answer))
        } else {
            None
        }
    }

    /// At the end of every server tick.
    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        self.now += 1;
        let hits = std::mem::take(&mut *HITS.lock().unwrap_or_else(|e| e.into_inner()));
        for (hit, attacker) in hits {
            if self.ball_hit(host, hit) {
                // A band let out goes back into its ball.
            } else if let Some(visit) = self.visits.iter_mut().find(|v| v.has(hit)) {
                // They run off, and a passing band's music stops now.
                visit.hit = true;
                visit.hush(host);
            } else if self.config.retaliate {
                self.provoked(&*host, hit, attacker);
            }
        }
        self.count_blows(&*host);
        if !self.now.is_multiple_of(EVERY) {
            return;
        }
        // Calls from players who left before anyone went out.
        let desks = [&mut self.desk, &mut self.deliveries, &mut self.bands];
        for desk in desks {
            let gone: Vec<u128> = desk
                .pending()
                .iter()
                .copied()
                .filter(|&c| host.player(c).is_none())
                .collect();
            for caller in gone {
                desk.cancelled(caller);
            }
            desk.tidy(self.now);
        }
        self.balls_half_second(host);
        self.missiles.chases.tidy(self.now);
    }

    /// After `level` ticked: the patrols and visitors called there go out,
    /// those there act, the bands there play.
    pub fn level_ticked(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        self.balls_ticked(host, level);
        self.missiles_ticked(host, level);
        if !self.now.is_multiple_of(EVERY) {
            self.play(host, level);
            return;
        }
        for (caller, player) in callers_in(&mut self.desk, host, level) {
            match self.send(
                host,
                level,
                player,
                self.squad(false),
                self.config.officers,
                self.config.distance,
            ) {
                Some(patrol) => {
                    log::info!(
                        "police: {} officers sent to {caller:032x}",
                        patrol.officers.len()
                    );
                    tell(host, player, "Police secours : une patrouille arrive.");
                    self.patrols.push(patrol);
                }
                None => {
                    self.desk.cancelled(caller);
                    tell(
                        host,
                        player,
                        "Police secours : aucune patrouille ne peut venir jusqu'ici.",
                    );
                }
            }
        }
        if (self.config.night_noise || self.config.day_noise)
            && host.level(OVERWORLD) == Some(level)
        {
            self.listen(host, level);
        }
        self.reinforce(host, level);
        self.drive(host, level);
        let stay = u64::from(self.config.stay_seconds) * TICKS_PER_SECOND;
        let noise_stay = u64::from(self.config.noise_stay_seconds) * TICKS_PER_SECOND;
        let mut beaten = Vec::new();
        let cooldown = u64::from(self.config.cooldown_seconds) * TICKS_PER_SECOND;
        let now = self.now;
        let c = &self.config;
        let mut arms = Arms {
            missiles: &mut self.missiles,
            rules: Rules::from_seconds(c.smoke_seconds, c.smoke_cooldown_seconds, c.stone_seconds),
            searches: SEARCHES,
        };
        let mut i = 0;
        while i < self.patrols.len() {
            let patrol = &mut self.patrols[i];
            if patrol.level != level {
                i += 1;
                continue;
            }
            let stay = if matches!(patrol.why, Why::Noise(_)) {
                noise_stay
            } else {
                stay
            };
            if act(host, patrol, now, stay, &mut beaten, &mut arms) == Phase::Done {
                let patrol = self.patrols.swap_remove(i);
                for officer in &patrol.officers {
                    officer.entity.discard(host);
                }
                log::info!("police: the patrol of {:032x} left", patrol.caller);
                if patrol.why == Why::Called {
                    self.desk.finished(patrol.caller, now, cooldown);
                }
            } else {
                i += 1;
            }
        }
        for player in beaten {
            self.beaten(host, player);
        }
        self.visit(host, level, Service::Delivery);
        self.visit(host, level, Service::Band);
        if host.level(OVERWORLD) == Some(level) {
            self.pass_by(host, level);
        }
        let now = self.now;
        let mut i = 0;
        while i < self.visits.len() {
            let visit = &mut self.visits[i];
            if visit.level != level {
                i += 1;
                continue;
            }
            let seed = now / EVERY + i as u64;
            if visitors::act(host, visit, now, seed, &self.config) == Errand::Done {
                let mut visit = self.visits.swap_remove(i);
                visit.remove(host);
                let cooldown = match visit.service {
                    Service::Delivery => self.config.delivery_cooldown_seconds,
                    _ => self.config.band_cooldown_seconds,
                };
                let cooldown = u64::from(cooldown) * TICKS_PER_SECOND;
                match self.desk(visit.service) {
                    Some(desk) => desk.finished(visit.caller, now, cooldown),
                    None => log::info!("police: the band left"),
                }
            } else {
                if now.is_multiple_of(4 * EVERY) {
                    passing::show_clothes(host, visit);
                }
                i += 1;
            }
        }
        self.play(host, level);
    }

    /// The bands in `level` play on.
    fn play(&self, host: &mut dyn ServerHost, level: LevelRef) {
        for visit in &self.visits {
            if visit.level == level {
                visitors::play(host, visit, self.now);
            }
        }
    }

    /// The courier or the brass band, called from `level`, goes out.
    fn visit(&mut self, host: &mut dyn ServerHost, level: LevelRef, service: Service) {
        let callers = match self.desk(service) {
            Some(desk) => callers_in(desk, host, level),
            None => return,
        };
        for (caller, player) in callers {
            let seed = self.now / EVERY + (caller as u64 & 0xffff);
            let (coming, nobody) = match service {
                Service::Delivery => (
                    "Livraison : un livreur arrive.",
                    "Livraison : aucun livreur ne peut venir jusqu'ici.",
                ),
                _ => (
                    "La fanfare arrive !",
                    "La fanfare ne peut pas venir jusqu'ici.",
                ),
            };
            let config = &self.config;
            match visitors::send(host, level, player, service, self.now, seed, config) {
                Some(visit) => {
                    tell(host, player, coming);
                    self.visits.push(visit);
                }
                None => {
                    if let Some(desk) = self.desk(service) {
                        desk.cancelled(caller);
                    }
                    tell(host, player, nobody);
                }
            }
        }
    }

    /// `player` took an officer's blow: the last of too many, and they are
    /// taken to the station, and everyone calms down.
    fn beaten(&mut self, host: &mut dyn ServerHost, player: PlayerRef) {
        let c = &self.config;
        let within = u64::from(c.arrest_seconds) * TICKS_PER_SECOND;
        // Each wave called makes the fight longer, or nobody would see it.
        let enough = c.arrest_blows * (1 + self.fury.called(player.uuid()));
        if host.living(player.entity()).and_then(|l| l.alive(&*host)) != Some(true)
            || !self.blows.take(player.uuid(), self.now, enough, within)
            || !lock_up(host, player)
        {
            return;
        }
        self.fury.forget(player.uuid());
        let id = player.entity().id();
        for officer in self.patrols.iter_mut().flat_map(|p| &mut p.officers) {
            if officer.grudge.is_some_and(|g| g.target == id) {
                officer.grudge = None;
                officer.mob.stop(host);
            }
        }
    }

    /// The blows of this tick: one per attacker, a sweep or a killing blow
    /// counting once. Whoever died, left or is out of play is forgotten.
    fn count_blows(&mut self, host: &dyn ServerHost) {
        let mut struck = std::mem::take(&mut *STRUCK.lock().unwrap_or_else(|e| e.into_inner()));
        // The dearest first for each attacker, the others dropped.
        struck.sort_unstable_by_key(|&(attacker, blows)| (attacker, std::cmp::Reverse(blows)));
        struck.dedup_by_key(|s| s.0);
        if self.config.waves && self.config.retaliate {
            for (attacker, blows) in struck {
                let player = host.entity(attacker).and_then(|e| player_of(host, e));
                if let Some(player) = player.filter(|&p| fair_game(host, p)) {
                    self.fury.strike(player.uuid(), self.now, blows);
                }
            }
        }
        for uuid in self.fury.players() {
            let standing = host.player(uuid).is_some_and(|p| {
                fair_game(host, p)
                    && host.living(p.entity()).and_then(|l| l.alive(host)) == Some(true)
            });
            if !standing {
                self.fury.forget(uuid);
            }
        }
        self.fury.tidy(self.now);
    }

    /// The waves due to the players of `level`, where there is room for them.
    fn reinforce(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        for uuid in self.fury.players() {
            let Some(wave) = self.fury.due(uuid, self.now) else {
                continue;
            };
            let Some(player) = host.player(uuid).filter(|p| p.level(&*host) == Some(level)) else {
                continue;
            };
            let id = player.entity().id();
            let around: usize = self
                .patrols
                .iter()
                .map(|p| {
                    let theirs =
                        |o: &&Officer| p.caller == uuid || o.grudge.is_some_and(|g| g.target == id);
                    p.officers.iter().filter(theirs).count()
                })
                .sum();
            let loaded = |v: &&Van| v.loaded();
            let riding = |v: &Van| v.wave.officers;
            let coming: usize = self.vans.iter().filter(loaded).map(riding).sum();
            let theirs = |v: &&Van| v.loaded() && v.target == uuid;
            let around = around + self.vans.iter().filter(theirs).map(riding).sum::<usize>();
            let out: usize = self.patrols.iter().map(|p| p.officers.len()).sum();
            let out = out + coming;
            let most = self.config.waves_most;
            let officers = wave.officers.min(most);
            if officers == 0 || around + officers > most || out + officers > MOST_OUT {
                continue;
            }
            let wave = Wave { officers, ..wave };
            let sent = wave.riot && self.send_van(host, level, player, wave)
                || self.send_on_foot(host, level, player, wave);
            if sent {
                self.fury.sent(uuid);
                let line = wave.line(self.now / EVERY);
                tell(host, player, &format!("Police : « {line} »"));
            }
        }
    }

    fn send_on_foot(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        player: PlayerRef,
        wave: Wave,
    ) -> bool {
        let distance = self.config.distance.min(REINFORCEMENT_DISTANCE);
        let squad = self.squad(wave.riot);
        let Some(patrol) = self.send(host, level, player, squad, wave.officers, distance) else {
            return false;
        };
        self.charge(player, wave, patrol, Why::Reinforcement);
        true
    }

    /// The van of `wave` sets off towards `player`; false when none can come.
    fn send_van(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        player: PlayerRef,
        wave: Wave,
    ) -> bool {
        #[allow(unused_mut)] // Only the game's build has `vehicles`.
        let mut driven = false;
        mod_api::if_installed!(&*host, vehicles, {
            driven = true;
        });
        let (Some(to), Some(dimension)) =
            (player.entity().position(&*host), player.dimension(&*host))
        else {
            return false;
        };
        if !driven {
            return false;
        }
        let dimension = dimension.to_string();
        let seed = self.now / EVERY + (player.uuid() as u64 & 0xffff);
        let Some(spots) = find_spots(&*host, level, to, VAN_DISTANCE, seed, 1) else {
            return false;
        };
        let at = standing_at(spots[0]);
        self.last_van = self.last_van.wrapping_add(1);
        let (id, now) = (self.last_van, self.now);
        let Some(van) = Van::send(
            host,
            id,
            player.uuid(),
            level,
            &dimension,
            at,
            to,
            wave,
            now,
        ) else {
            return false;
        };
        log::info!("police: a van to {:032x}", van.target);
        self.vans.push(van);
        true
    }

    /// The vans' half second in `level`.
    fn drive(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let mut vans = std::mem::take(&mut self.vans);
        vans.retain_mut(|van| {
            if van.level != level {
                return true;
            }
            let player = host
                .player(van.target)
                .filter(|p| p.level(&*host) == Some(level) && self.fury.called(van.target) > 0);
            let to = player.and_then(|p| p.entity().position(&*host));
            let squad = self.patrols.iter().any(|p| p.why == Why::Van(van.id));
            match van.step(host, self.now, to, squad) {
                Step::Nothing => {}
                Step::Unload => {
                    if let Some(player) = player {
                        self.unload(host, player, van);
                    }
                }
                Step::Gone => {
                    van.entity.discard(host);
                    return false;
                }
            }
            true
        });
        self.vans = vans;
    }

    /// The squad of `van` gets out around it and runs at `player`.
    fn unload(&mut self, host: &mut dyn ServerHost, player: PlayerRef, van: &Van) {
        let Some(at) = van.entity.position(&*host) else {
            self.send_on_foot(host, van.level, player, van.wave);
            return;
        };
        let spots = spots_near(&*host, van.level, at, van.wave.officers + 1);
        // Not under the van, when there is room elsewhere.
        let spots = spots.get(1..).filter(|s| !s.is_empty()).unwrap_or(&spots);
        let squad = self.squad(true);
        match self.appear(host, van.level, player, squad, van.wave.officers, spots) {
            Some(mut patrol) => {
                patrol.origin = at;
                self.charge(player, van.wave, patrol, Why::Van(van.id));
            }
            None => {
                self.send_on_foot(host, van.level, player, van.wave);
            }
        }
    }

    fn squad(&self, riot: bool) -> Squad {
        let c = &self.config;
        if riot {
            Squad {
                kinds: &RIOT,
                health: c.riot_health,
                damage: c.riot_damage,
                armor: 8.0,
                steady: 0.6,
            }
        } else {
            Squad {
                kinds: &KINDS,
                health: c.health,
                damage: c.damage,
                armor: 0.0,
                steady: 0.0,
            }
        }
    }

    /// The officers of `wave`, just there, run at `player`.
    fn charge(&mut self, player: PlayerRef, wave: Wave, mut patrol: Patrol, why: Why) {
        let anger = u64::from(self.config.anger_seconds) * TICKS_PER_SECOND;
        let target = player.entity().id();
        for officer in &mut patrol.officers {
            officer.grudge = Some(Grudge::provoke(None, target, self.now, anger));
        }
        patrol.why = why;
        patrol.timeline.phase = Phase::Leaving;
        log::info!(
            "police: wave {} of {} officers against {:032x}",
            wave.rank + 1,
            patrol.officers.len(),
            patrol.caller
        );
        self.patrols.push(patrol);
    }

    /// Officer `hit` was hit by `attacker`: its patrol and the officers
    /// nearby turn against them.
    fn provoked(&mut self, host: &dyn ServerHost, hit: u32, attacker: u32) {
        let Some(target) = host.entity(attacker) else {
            return;
        };
        let officers = || self.patrols.iter().flat_map(|p| &p.officers);
        if officers().any(|o| o.entity.id() == attacker) {
            return;
        }
        if let Some(player) = player_of(host, target)
            && !fair_game(host, player)
        {
            return;
        }
        let Some((patrol, at)) = self.patrols.iter().enumerate().find_map(|(n, p)| {
            let officer = p.officers.iter().find(|o| o.entity.id() == hit)?;
            Some((n, officer.entity.position(host)?))
        }) else {
            return;
        };
        let level = self.patrols[patrol].level;
        let mut around = Vec::new();
        let mut which = Vec::new();
        for (n, p) in self.patrols.iter().enumerate() {
            if p.level != level {
                continue;
            }
            for (m, officer) in p.officers.iter().enumerate() {
                if let Some(pos) = officer.entity.position(host) {
                    around.push((n, pos));
                    which.push((n, m));
                }
            }
        }
        let anger = u64::from(self.config.anger_seconds) * TICKS_PER_SECOND;
        for i in anger::rally(at, patrol, &around) {
            let (n, m) = which[i];
            let officer = &mut self.patrols[n].officers[m];
            officer.grudge = Some(Grudge::provoke(officer.grudge, attacker, self.now, anger));
        }
    }

    /// Removes every officer: the server stops.
    pub fn stop(&mut self, host: &mut dyn ServerHost) {
        for patrol in self.patrols.drain(..) {
            for officer in &patrol.officers {
                officer.entity.discard(host);
            }
        }
        for mut visit in self.visits.drain(..) {
            visit.remove(host);
        }
        self.balls_stop(host);
        self.missiles_stop(host);
        for van in self.vans.drain(..) {
            van.entity.discard(host);
        }
        self.places.clear();
        self.fury.clear();
        self.running = false;
    }

    /// The neighbors' half second: who plays where, and what the neighbors
    /// and the patrol they called do about it.
    fn listen(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let mut places = std::mem::take(&mut self.places);
        let night = level.day_time(&*host).is_some_and(noise::night);
        let players = players_heard(&*host, night);
        noise::gather(&mut places, &players, &mut self.last_place);
        for place in &mut places {
            self.disturbed(host, level, place, night);
        }
        places.retain(|p| p.playing || !p.watch.over(self.now));
        self.places = places;
    }

    fn disturbed(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        place: &mut noise::Place,
        night: bool,
    ) {
        let why = Why::Noise(place.id);
        let patrol = self.patrols.iter().position(|p| p.why == why);
        let phase = patrol.map(|n| self.patrols[n].timeline.phase);
        let c = &self.config;
        let (minded, warn) = if night {
            (c.night_noise, c.noise_warn_seconds)
        } else {
            let warn = c.day_noise_seconds.saturating_sub(c.noise_patrol_seconds);
            (c.day_noise, warn)
        };
        let strikes = night && c.retaliate && c.noise_strike_seconds > 0;
        let strike = strikes.then_some(c.noise_strike_seconds);
        let times = noise::Times::from_seconds(
            [
                warn,
                c.noise_patrol_seconds,
                c.noise_silence_seconds,
                c.noise_cooldown_seconds,
            ],
            strike,
        );
        // Whoever they came for left: on to another.
        if let Some(n) = patrol
            && host.player(self.patrols[n].caller).is_none()
            && let Some(&other) = place.offenders.iter().find(|&&p| host.player(p).is_some())
        {
            self.patrols[n].caller = other;
        }
        let action = place
            .watch
            .step(self.now, minded, place.playing, phase, times);
        let line = match action {
            Action::Nothing => return,
            Action::Warn => {
                let seed = (self.now / EVERY) as usize + place.offenders[0] as usize;
                let shouts: &[&str] = if night {
                    &noise::WARNINGS
                } else {
                    &noise::DAY_WARNINGS
                };
                let shout = shouts[seed % shouts.len()];
                format!("Un voisin, à sa fenêtre : « {shout} »")
            }
            Action::Call => {
                let target = place.offenders.iter().find_map(|&p| host.player(p));
                match target.and_then(|p| {
                    let c = &self.config;
                    self.send(host, level, p, self.squad(false), c.officers, c.distance)
                }) {
                    Some(mut patrol) => {
                        log::info!("police: noise, a patrol to {:032x}", patrol.caller);
                        patrol.why = why;
                        self.patrols.push(patrol);
                    }
                    None => {
                        log::info!("police: noise, but no patrol can get there");
                        place.watch.missed(self.now);
                    }
                }
                return;
            }
            Action::Scold if night => noise::SCOLDING.into(),
            Action::Scold => noise::DAY_SCOLDING.into(),
            Action::Strike { first } => {
                if let Some(n) = patrol {
                    self.strike(host, n, &place.offenders);
                }
                if !first {
                    return;
                }
                noise::STRIKING.into()
            }
            Action::Thank => {
                if let Some(n) = patrol {
                    self.patrols[n].timeline = Timeline {
                        phase: Phase::Leaving,
                        since: self.now,
                    };
                }
                if night {
                    noise::THANKS.into()
                } else {
                    noise::DAY_THANKS.into()
                }
            }
        };
        for &offender in &place.offenders {
            if let Some(player) = host.player(offender) {
                tell(host, player, &line);
            }
        }
    }

    /// The officers of patrol `n` go for the `players`, who still play, each
    /// for one of them; they calm down soon after the last note.
    fn strike(&mut self, host: &dyn ServerHost, n: usize, players: &[u128]) {
        let targets: Vec<u32> = players
            .iter()
            .filter_map(|&p| host.player(p))
            .filter(|&p| fair_game(host, p))
            .map(|p| p.entity().id())
            .collect();
        if targets.is_empty() {
            return;
        }
        for (i, officer) in self.patrols[n].officers.iter_mut().enumerate() {
            // Whoever hit them comes first.
            let busy = |g: Grudge| g.until > self.now + CALM && !targets.contains(&g.target);
            if !officer.grudge.is_some_and(busy) {
                let target = targets[i % targets.len()];
                let grudge = Grudge::provoke(officer.grudge, target, self.now, CALM);
                let until = officer.grudge.map_or(0, |g| g.until).max(grudge.until);
                officer.grudge = Some(Grudge { until, ..grudge });
            }
        }
    }

    /// `count` officers appear about `distance` blocks from `player`, and set off.
    fn send(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        player: PlayerRef,
        squad: Squad,
        count: usize,
        distance: f64,
    ) -> Option<Patrol> {
        let center = player.entity().position(&*host)?;
        // A direction that changes from call to call.
        let seed = self.now / EVERY + (player.uuid() as u64 & 0xffff);
        let spots = find_spots(&*host, level, center, distance, seed, count)?;
        self.appear(host, level, player, squad, count, &spots)
    }

    /// `count` officers of `squad` appear at `spots`, for `player`.
    fn appear(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        player: PlayerRef,
        squad: Squad,
        count: usize,
        spots: &[[i32; 3]],
    ) -> Option<Patrol> {
        let center = player.entity().position(&*host)?;
        let dimension = player.dimension(&*host)?.to_string();
        let seed = self.now / EVERY + (player.uuid() as u64 & 0xffff);
        let origin = spots.first()?.map(f64::from);
        let mut officers = Vec::new();
        for n in 0..count {
            let at = spots[n % spots.len()];
            let at = [
                f64::from(at[0]) + 0.5,
                f64::from(at[1]),
                f64::from(at[2]) + 0.5,
            ];
            let kind = squad.kinds[(seed as usize + n) % squad.kinds.len()];
            match spawn(host, &dimension, kind, at, center, squad) {
                Some(officer) => officers.push(officer),
                None => log::warn!("police: could not summon {kind} at {at:?}"),
            }
        }
        if officers.is_empty() {
            return None;
        }
        Some(Patrol {
            caller: player.uuid(),
            level,
            officers,
            timeline: Timeline::new(self.now),
            origin: [origin[0] + 0.5, origin[1], origin[2] + 0.5],
            why: Why::Called,
        })
    }
}

/// The players playing music in the Overworld, and where; none without the
/// instruments mod. At night, not those in a village of the villages mod,
/// which has its own police.
#[cfg_attr(not(feature = "instruments"), allow(unused_variables, unused_mut))]
fn players_heard(host: &dyn ServerHost, night: bool) -> Vec<(u128, [f64; 3])> {
    let mut players = Vec::new();
    mod_api::if_installed!(host, instruments, {
        players = instruments::playing(host)
            .into_iter()
            .filter(|p| p.dimension == OVERWORLD)
            .map(|p| (p.player, p.at))
            .collect();
    });
    mod_api::if_installed!(host, villages, {
        players.retain(|(_, at)| !night || !villages::minds_music(OVERWORLD, *at));
    });
    players
}

/// The calls of `desk` from players in `level`, now marked as sent.
fn callers_in(desk: &mut Desk, host: &dyn ServerHost, level: LevelRef) -> Vec<(u128, PlayerRef)> {
    let mut here = Vec::new();
    for &caller in desk.pending() {
        if let Some(player) = host.player(caller)
            && player.level(host) == Some(level)
        {
            here.push((caller, player));
        }
    }
    for (caller, _) in &here {
        desk.sent(*caller);
    }
    here
}

/// Where `count` people may appear about `distance` blocks from `center`,
/// the direction chosen by `seed`.
pub fn find_spots(
    host: &dyn ServerHost,
    level: LevelRef,
    center: [f64; 3],
    distance: f64,
    seed: u64,
    count: usize,
) -> Option<Vec<[i32; 3]>> {
    let start = (seed % 16) as f64 / 16.0;
    let mut world = World { host, level };
    let spot = spot::find(&mut world, center, distance, start)?;
    Some(spot::around(&mut world, spot, count))
}

/// Up to `count` spots to stand on around `at`, where a ball fell: the
/// nearest first. Empty when nobody can stand there.
pub fn spots_near(
    host: &dyn ServerHost,
    level: LevelRef,
    at: [f64; 3],
    count: usize,
) -> Vec<[i32; 3]> {
    let mut world = World { host, level };
    let [x, y, z] = at.map(|c| c.floor() as i32);
    match spot::in_column(&mut world, x, y, z) {
        Some(spot) => spot::around(&mut world, spot, count),
        None => Vec::new(),
    }
}

/// The middle of the block at `spot`, on its floor.
pub fn standing_at(spot: [i32; 3]) -> [f64; 3] {
    [
        f64::from(spot[0]) + 0.5,
        f64::from(spot[1]),
        f64::from(spot[2]) + 0.5,
    ]
}

/// A mob of this mod's, as `spawn` makes it.
pub struct Npc {
    pub entity: EntityRef,
    pub mob: MobRef,
    pub living: LivingRef,
}

/// One officer of `squad`, unsaved, with only the goals it needs.
fn spawn(
    host: &mut dyn ServerHost,
    dimension: &str,
    kind: &str,
    at: [f64; 3],
    facing: [f64; 3],
    squad: Squad,
) -> Option<Officer> {
    let Npc {
        entity,
        mob,
        living,
    } = spawn_npc(host, dimension, kind, at, facing, squad.health)?;
    living.set_attribute_base(host, "minecraft:armor", squad.armor);
    living.set_attribute_base(host, "minecraft:knockback_resistance", squad.steady);
    Some(Officer {
        entity,
        mob,
        living,
        grudge: None,
        damage: squad.damage,
        reach: Reach::default(),
        throwing: None,
    })
}

/// One of this mod's mobs, unsaved, with `health` and only the goals it needs.
pub fn spawn_npc(
    host: &mut dyn ServerHost,
    dimension: &str,
    kind: &str,
    at: [f64; 3],
    facing: [f64; 3],
    health: f32,
) -> Option<Npc> {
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
    // Never written with the chunk: a restart leaves no officer behind.
    entity.set_saved(host, false);
    entity.set_tracking_range(host, Some(TRACKED));
    for goal in mob.goals(&*host).unwrap_or_default() {
        if !KEPT_GOALS.contains(&goal.id) {
            mob.remove_goal(host, goal.id);
        }
    }
    for goal in mob.target_goals(&*host).unwrap_or_default() {
        mob.remove_target_goal(host, goal.id);
    }
    // Paths as long as the walk to the caller.
    living.set_attribute_base(host, "minecraft:follow_range", 48.0);
    living.set_attribute_base(host, "minecraft:max_health", f64::from(health));
    living.set_health(host, health);
    let yaw = patrol::yaw_towards(at, facing);
    entity.set_rotation(host, yaw, 0.0);
    entity.set_head_yaw(host, yaw);
    Some(Npc {
        entity,
        mob,
        living,
    })
}

/// A patrol's half second: its fights, what it sees, its phase, each
/// officer's walk. The players it hits go to `beaten`.
fn act(
    host: &mut dyn ServerHost,
    patrol: &mut Patrol,
    now: u64,
    stay: u64,
    beaten: &mut Vec<PlayerRef>,
    arms: &mut Arms,
) -> Phase {
    // The killed drop out; the game takes them away once they have fallen.
    patrol.officers.retain(|o| {
        host.entity_is_valid(o.entity)
            && o.entity.position(&*host).is_some()
            && o.living.alive(&*host) == Some(true)
    });
    let mut fighting = vec![false; patrol.officers.len()];
    let count = patrol.officers.len();
    for (n, officer) in patrol.officers.iter_mut().enumerate() {
        let Some(mut grudge) = officer.grudge else {
            officer.throwing = None;
            continue;
        };
        let Some(at) = officer.entity.position(&*host) else {
            continue;
        };
        let target = sight(&*host, patrol.level, grudge.target);
        match grudge.next(now, at, target.map(|t| t.1)) {
            Move::Calm => {
                officer.grudge = None;
                officer.mob.stop(host);
                continue;
            }
            Move::Chase(to) => {
                // One of them at a time looks whether to throw a canister.
                let turn = (now / EVERY + n as u64).is_multiple_of(count as u64);
                let who = target.map(|t| t.0);
                if !throws(host, patrol.level, officer, who, [at, to], now, turn, arms) {
                    officer.mob.move_to(host, to, CHASE);
                }
            }
            Move::Strike(to) => {
                officer.throwing = None;
                officer.reach.open(now, to);
                officer.mob.look_at(host, [to[0], to[1] + 1.0, to[2]]);
                officer.living.swing(host, Hand::Main, false);
                let victim = target.map(|t| t.0);
                let _ = victim.and_then(|v| {
                    v.hurt(
                        host,
                        "minecraft:mob_attack",
                        officer.damage,
                        Some(officer.entity),
                        Some(officer.entity),
                    )
                });
                beaten.extend(victim.and_then(|v| player_of(&*host, v)));
                show_swings(host, patrol.level, &[officer.entity], at);
                officer.mob.move_to(host, to, CHASE);
            }
        }
        officer.grudge = Some(grudge);
        fighting[n] = true;
    }
    let caller = host
        .player(patrol.caller)
        .filter(|&p| p.level(&*host) == Some(patrol.level))
        .and_then(|p| p.entity().position(&*host));
    let mut seen = Seen {
        caller_here: caller.is_some(),
        arrived: false,
        gone: true,
        angry: fighting.contains(&true),
        fallen: patrol.officers.is_empty(),
    };
    let mut near = 0;
    for officer in &patrol.officers {
        let Some(at) = officer.entity.position(&*host) else {
            continue;
        };
        let near_origin = flat_distance(at, patrol.origin) < 2.0;
        match caller {
            Some(c) => {
                near += usize::from(flat_distance(at, c) < ARRIVED);
                seen.gone &= near_origin || flat_distance(at, c) > OUT_OF_SIGHT;
            }
            None => seen.gone &= near_origin,
        }
    }
    seen.arrived = near > 0 && near * 2 >= patrol.officers.len();
    let phase = patrol.timeline.step(now, seen, stay);
    if let Some(c) = caller.filter(|_| patrol.timeline.late(now, EVERY)) {
        come_closer(host, patrol, c, now);
    }
    for (n, officer) in patrol.officers.iter().enumerate() {
        keep_free(host, officer.entity);
        if fighting[n] {
            continue;
        }
        let Some(at) = officer.entity.position(&*host) else {
            continue;
        };
        let idle = officer.mob.is_done(&*host).unwrap_or(true);
        // Paths are asked for again now and then: the caller moves.
        let repath = idle || now.is_multiple_of(2 * EVERY);
        if phase == Phase::Arriving && now < patrol.timeline.since + n as u64 * STAGGER {
            continue;
        }
        let target = match (phase, caller) {
            (Phase::Arriving | Phase::Staying, Some(c)) => {
                patrol::slot_towards(c, patrol.origin, n, count, RING)
            }
            (Phase::Leaving, _) => patrol::slot(patrol.origin, n, count, 1.0),
            _ => continue,
        };
        // In place, or already as close to the caller as they stand: no
        // further, not into them.
        let close = caller.is_some_and(|c| {
            flat_distance(at, target) <= IN_PLACE || flat_distance(at, c) < RING - 0.5
        });
        match (phase, caller) {
            (Phase::Arriving | Phase::Staying, Some(c)) if close => {
                if !idle {
                    officer.mob.stop(host);
                }
                officer.mob.look_at(host, [c[0], c[1] + 1.6, c[2]]);
            }
            _ if repath => {
                let speed = if phase == Phase::Arriving {
                    HURRY
                } else {
                    WALK
                };
                officer.mob.move_to(host, target, speed);
            }
            _ => {}
        }
    }
    phase
}

/// What an angry officer at `at` throws at `target`, who is at `to`, instead
/// of running after them: a canister when everyone has been after them for
/// too long, stones when there is no way to them. False when they run on.
#[allow(clippy::too_many_arguments)]
fn throws(
    host: &mut dyn ServerHost,
    level: LevelRef,
    officer: &mut Officer,
    target: Option<EntityRef>,
    [at, to]: [[f64; 3]; 2],
    now: u64,
    turn: bool,
    arms: &mut Arms,
) -> bool {
    let Some(target) = target.filter(|&t| player_of(&*host, t).is_some()) else {
        officer.throwing = None;
        return false;
    };
    let id = target.id();
    arms.missiles.chases.after(id, now, to);
    if let Some(t) = officer.throwing {
        if t.target != id {
            officer.throwing = None;
        } else if now >= t.at {
            officer.throwing = None;
            let entity = officer.entity;
            (arms.missiles).launch(host, level, t.throw, entity, (id, to), now);
            return true;
        } else {
            raise_arm(host, level, officer, to, at, t.at - now);
            return true;
        }
    }
    let far = flat_distance(at, to) > RANGE;
    if arms.rules.stones_after.is_none() || far {
        officer.reach.open(now, to);
    } else if arms.searches > 0 && officer.reach.ask(now, to) {
        arms.searches -= 1;
        let feet = to.map(|c| c.floor() as i32);
        match officer.mob.find_path(&*host, feet, 1) {
            Ok(Some(path)) => {
                let end = path.can_reach.then(|| f64::from(path.target[1]));
                officer.reach.found(now, to, end);
            }
            // In the air, or too many searches: another time.
            _ => officer.reach.unknown(now, to),
        }
    }
    let perched = officer.reach.perched(now, arms.rules);
    let rules = Rules {
        smoke_after: arms.rules.smoke_after.filter(|_| turn),
        ..arms.rules
    };
    let ready = perched && officer.reach.rested(now);
    let due = (arms.missiles).due(id, now, rules, ready).filter(|_| !far);
    // They look at them only to throw something, or to stay where they do.
    let sees = (due.is_some() || perched && now.is_multiple_of(2 * EVERY))
        && officer.living.has_line_of_sight(&*host, target) == Some(true);
    if let Some(throw) = due.filter(|_| sees) {
        arms.missiles.chases.thrown(id, now, throw, arms.rules);
        officer.mob.stop(host);
        let pick_up = match throw {
            Throw::Smoke => 0,
            Throw::Stone => {
                officer.reach.threw(now);
                // At their feet, for a stone.
                let ahead = [0, 2].map(|k| at[k] + (to[k] - at[k]).clamp(-0.6, 0.6));
                officer.mob.look_at(host, [ahead[0], at[1], ahead[1]]);
                PICK_UP
            }
        };
        let leaves = now + pick_up + WIND_UP;
        officer.throwing = Some(Throwing {
            throw,
            target: id,
            at: leaves,
        });
        raise_arm(host, level, officer, to, at, leaves - now);
        return true;
    }
    if !perched {
        return false;
    }
    if sees {
        officer.mob.stop(host);
        officer.mob.look_at(host, [to[0], to[1] + 1.0, to[2]]);
    } else if now.is_multiple_of(2 * EVERY) {
        let left = officer.entity.id().is_multiple_of(2);
        let post = throwing::post(to, at, officer.reach.tries, left);
        officer.reach.tries += 1;
        officer.mob.move_to(host, post, CHASE);
    }
    true
}

/// `officer`, at `at`, looks at who is at `to` and raises an arm, when what
/// they throw leaves it `left` ticks from now.
fn raise_arm(
    host: &mut dyn ServerHost,
    level: LevelRef,
    officer: &Officer,
    to: [f64; 3],
    at: [f64; 3],
    left: u64,
) {
    if left == WIND_UP {
        officer.mob.look_at(host, [to[0], to[1] + 1.0, to[2]]);
        show(host, level, THROW, &[officer.entity], at);
    }
}

/// The officers of `patrol` who found no way to `caller` appear nearer.
fn come_closer(host: &mut dyn ServerHost, patrol: &Patrol, caller: [f64; 3], now: u64) {
    let far: Vec<EntityRef> = (patrol.officers.iter())
        .filter(|o| o.grudge.is_none())
        .map(|o| o.entity)
        .filter(|e| (e.position(&*host)).is_some_and(|at| flat_distance(at, caller) > CLOSER))
        .collect();
    let seed = now / EVERY;
    let Some(spots) = find_spots(&*host, patrol.level, caller, CLOSER, seed, far.len()) else {
        return;
    };
    for (entity, [x, y, z]) in far.into_iter().zip(spots) {
        let at = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
        let yaw = patrol::yaw_towards(at, caller);
        entity.teleport_to(host, at, Some([yaw, 0.0]));
    }
}

/// Takes `player` to the hub's cell; false without one.
#[cfg_attr(not(feature = "hub"), allow(unused_variables, unused_mut))]
fn lock_up(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    let mut cell: Option<([f64; 3], f32)> = None;
    mod_api::if_installed!(&*host, hub, {
        cell = hub::cell(&*host);
    });
    let Some((at, yaw)) = cell else {
        return false;
    };
    let entity = player.entity();
    entity.stop_riding(host);
    if !entity.teleport_to_level(host, OVERWORLD, at, Some([yaw, 0.0])) {
        return false;
    }
    tell(
        host,
        player,
        "Tu es en état d'arrestation : direction le commissariat. La cellule s'ouvre dans 20 secondes.",
    );
    mod_api::if_installed!(&*host, instruments, {
        instruments::arrested(&*host, player);
    });
    true
}

/// No officer is led away on a lead or carried off in a boat.
pub fn keep_free(host: &mut dyn ServerHost, entity: EntityRef) {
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

/// Where the entity `id` is, and who it is, while an officer may fight it:
/// alive, in `level`, and not a player in creative or spectator.
fn sight(host: &dyn ServerHost, level: LevelRef, id: u32) -> Option<(EntityRef, [f64; 3])> {
    let entity = host.entity(id)?;
    if entity.level(host)? != level || host.living(entity)?.alive(host) != Some(true) {
        return None;
    }
    if let Some(player) = player_of(host, entity)
        && !fair_game(host, player)
    {
        return None;
    }
    Some((entity, entity.position(host)?))
}

fn player_of(host: &dyn ServerHost, entity: EntityRef) -> Option<PlayerRef> {
    host.players()
        .server_players()
        .into_iter()
        .find(|p| p.entity() == entity)
}

/// Officers fight players in survival or adventure only.
pub fn fair_game(host: &dyn ServerHost, player: PlayerRef) -> bool {
    player.is_creative(host) != Some(true) && player.is_spectator(host) != Some(true)
}

/// The players of `level` within `distance` of `at`, heights aside.
pub fn players_within(
    host: &dyn ServerHost,
    level: LevelRef,
    at: [f64; 3],
    distance: f64,
) -> Vec<PlayerRef> {
    let near = |p: &PlayerRef| {
        p.level(host) == Some(level)
            && p.entity()
                .position(host)
                .is_some_and(|pos| flat_distance(pos, at) < distance)
    };
    host.players()
        .server_players()
        .into_iter()
        .filter(near)
        .collect()
}

/// The players around `at` hear what the musicians `worn` wear: each one's
/// outfit, and their band's `jacket`.
pub fn show_clothes(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: [f64; 3],
    worn: &[(EntityRef, u8)],
    jacket: Option<u32>,
) {
    let near = players_within(&*host, level, at, TRACKED);
    if near.is_empty() {
        return;
    }
    let [_, r, g, b] = jacket.unwrap_or(happening::RED).to_be_bytes();
    let bytes = worn
        .iter()
        .flat_map(|(musician, outfit)| {
            let [i, j, k, l] = musician.id().to_le_bytes();
            [i, j, k, l, *outfit, r, g, b]
        })
        .collect();
    let _ = host.send_payload_to_players(&near, &PayloadId(CLOTHES.into()), PayloadBytes(bytes));
}

/// The players around `at` see `swung` move their arm: a baton's blow, a
/// courier handing over, a musician playing.
pub fn show_swings(host: &mut dyn ServerHost, level: LevelRef, swung: &[EntityRef], at: [f64; 3]) {
    show(host, level, SWING, swung, at);
}

/// Sends the players around `at` who does what `payload` says.
fn show(
    host: &mut dyn ServerHost,
    level: LevelRef,
    payload: &str,
    who: &[EntityRef],
    at: [f64; 3],
) {
    let near = players_within(&*host, level, at, SEEN_FROM);
    if !near.is_empty() {
        let bytes = PayloadBytes(who.iter().flat_map(|e| e.id().to_le_bytes()).collect());
        let _ = host.send_payload_to_players(&near, &PayloadId(payload.into()), bytes);
    }
}

pub fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.tell(host, Text::literal(line));
}

/// The world as the spot search reads it.
pub struct World<'a> {
    pub host: &'a dyn ServerHost,
    pub level: LevelRef,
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
        let solid = level.has_collisions(host, [x, y, z, x + 1.0, y + 1.0, z + 1.0]);
        match solid {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dial_answers_for_the_three_services_only() {
        let mut police = Police::default();
        let (name, answer) = police.dial(1, "17").unwrap();
        assert_eq!(
            (name.as_str(), answer),
            ("Police", Err("La police ne répond pas.".into()))
        );
        police.running = true;
        assert!(police.dial(1, "112").is_none());
        let (name, answer) = police.dial(1, "17").unwrap();
        assert_eq!(
            (name.as_str(), answer),
            ("Police", Ok("Une patrouille arrive.".into()))
        );
        assert!(
            police
                .dial(1, "17")
                .unwrap()
                .1
                .unwrap_err()
                .contains("déjà")
        );
        // The others have their own desks.
        let (name, answer) = police.dial(1, "420").unwrap();
        assert_eq!(
            (name.as_str(), answer),
            ("Livraison", Ok("Un livreur est en route.".into()))
        );
        let (name, answer) = police.dial(1, "6139").unwrap();
        assert_eq!(
            (name.as_str(), answer),
            ("Fanfare", Ok("La fanfare arrive !".into()))
        );
        assert!(
            police
                .dial(1, "6139")
                .unwrap()
                .1
                .unwrap_err()
                .contains("déjà")
        );
        police.deliveries.sent(1);
        police
            .deliveries
            .finished(1, police.now, 60 * TICKS_PER_SECOND);
        let refused = police.dial(1, "420").unwrap().1.unwrap_err();
        assert!(refused.contains("60 s"), "{refused}");
        assert!(police.dial(2, "420").unwrap().1.is_ok());
    }

    #[test]
    fn the_numbers_come_from_the_config_and_asking_changes_nothing() {
        let mut police = Police {
            running: true,
            ..Police::default()
        };
        for number in ["17", "420", "6139"] {
            assert!(police.is_service_number(number));
        }
        assert!(!police.is_service_number("18"));
        assert!(police.desk.pending().is_empty());
        police.config.police_number = "18".into();
        assert!(police.dial(1, "17").is_none());
        assert!(police.dial(1, "18").is_some());
    }

    #[test]
    fn no_number_calls_a_passing_band_any_more() {
        let mut police = Police {
            config: Config::parse("happening_number = \"0000\"").unwrap(),
            running: true,
            ..Police::default()
        };
        for number in ["", "0", "0000"] {
            assert!(!police.is_service_number(number));
            assert!(police.dial(1, number).is_none());
        }
        assert!(police.order(1, Service::Passing).is_err());
    }
}
