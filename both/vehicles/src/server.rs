//! The server: it places and picks up the vehicles, seats people, drives
//! each vehicle a tick at a time with its driver's keys, and keeps the keys,
//! locks, engines and colours in the vehicles' attachment.
//!
//! A vehicle is a mob of its own type (a cat's class, its AI taken away)
//! moved by its velocity, which `physics` works out each tick; the places
//! are invisible mobs riding it in order, which the players ride. The boot
//! is a chest menu on the vehicle's own storage (`boot`).
use crate::boost::{self, Boost};
use crate::boot::{self, Viewer};
use crate::crowd::{Crowd, Passing};
use crate::data::{self, Key, STATE, Vehicle};
use crate::kind::{Kind, SEAT, Spec, TRACKING};
use crate::physics::{self, Controls, Footprint, Motion, Obstacle, Surroundings};
use crate::proto::Act;
use crate::solid::{self, Pose, add};
use crate::{items, quality, seats};
use mod_api::{
    BlockClick, Compound, EntityRef, Hand, Holder, ItemResource, ItemStack, LevelRef, MenuReplace,
    PlayerRef, ServerHost, SoundSource, StackList, Tag, Text,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};

/// Ticks between two horns.
const HORN_GAP: u64 = 12;
/// How far a key locks and unlocks its vehicle from.
const KEY_RANGE: f64 = 24.0;
/// What a vehicle keeps of its speed when it hits someone.
const HIT_KEEPS: f64 = 0.8;
/// Ticks a door opened for someone getting out stays open.
const DOOR_OPEN: u64 = 20;

/// One of our entities in a loaded level.
#[derive(Clone)]
struct Tracked {
    level: LevelRef,
    dimension: String,
    seat: bool,
}

/// Our entities in the loaded levels, as `entity_join_level` and
/// `entity_leave_level` tell them. Only ever locked for a moment, never
/// across a call to the game: summoning or removing one calls them back.
static TRACKED: Mutex<BTreeMap<u32, Tracked>> = Mutex::new(BTreeMap::new());

/// Who got off which seat, as `entity_mount` tells it, to be set down by
/// their door at the end of the level's tick.
static GOT_OFF: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

fn tracked() -> MutexGuard<'static, BTreeMap<u32, Tracked>> {
    TRACKED.lock().unwrap_or_else(|e| e.into_inner())
}

fn got_off_list() -> MutexGuard<'static, Vec<(u32, u32)>> {
    GOT_OFF.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn joined(host: &dyn ServerHost, id: u32, kind: &str, dimension: &str) {
    let seat = kind == SEAT;
    if !seat && Kind::from_id(kind).is_none() {
        return;
    }
    if let Some(level) = host.level(dimension) {
        let dimension = dimension.to_owned();
        tracked().insert(
            id,
            Tracked {
                level,
                dimension,
                seat,
            },
        );
    }
}

pub fn left(id: u32) {
    tracked().remove(&id);
}

pub fn got_off(rider: u32, seat: u32) {
    let mut list = got_off_list();
    if list.len() < 256 {
        list.push((rider, seat));
    }
}

/// What the server keeps of a vehicle between ticks.
struct Runtime {
    kind: Kind,
    level: LevelRef,
    motion: Motion,
    ready: bool,
    horn_at: u64,
    /// The starter turning until a tick, and whether the engine catches then.
    starting: Option<(u64, bool)>,
    boost: Boost,
    /// Where it was at the last tick.
    pose: Pose,
    /// Its speed, going down slowly: what a player says hit them a moment
    /// ago is no faster.
    fastest: f64,
    crowd: Crowd,
}

impl Runtime {
    fn new(kind: Kind, level: LevelRef, motion: Motion) -> Runtime {
        Runtime {
            kind,
            level,
            motion,
            ready: false,
            horn_at: 0,
            starting: None,
            boost: Boost::default(),
            pose: pose_of(&motion),
            fastest: 0.0,
            crowd: Crowd::default(),
        }
    }

    /// Its last tick, for the people around.
    fn passing(&self, driver: Option<PlayerRef>) -> Passing {
        Passing {
            level: self.level,
            spec: self.kind.spec(),
            before: self.pose,
            now: pose_of(&self.motion),
            way: if self.motion.speed < 0.0 { -1.0 } else { 1.0 },
            driver: driver.map(|d| d.entity()),
        }
    }
}

fn pose_of(m: &Motion) -> Pose {
    Pose {
        pos: m.pos,
        yaw: m.yaw,
    }
}

/// A place someone sits in.
#[derive(Clone, Copy)]
struct Place {
    vehicle: EntityRef,
    seat: EntityRef,
    index: usize,
    kind: Kind,
}

#[derive(Default)]
pub struct Server {
    now: u64,
    vehicles: HashMap<u32, Runtime>,
    inputs: HashMap<u128, Controls>,
    acts: Vec<(u128, Act)>,
    /// Who last clicked a vehicle, and when: a click comes once with its
    /// point, then may come again without.
    last_click: Option<(u128, u64)>,
    /// Doors opened for someone getting out, by vehicle and door, and
    /// when they shut. A door opened by hand stays open.
    closing: HashMap<(u32, usize), u64>,
    /// Who clicked which vehicle's boot: it opens after the level's tick.
    boot_asks: Vec<(u128, u32)>,
    /// The vehicles whose boot is open for a menu: it shuts when the last
    /// one closes.
    boots_open: HashSet<u32>,
    /// What each boot open in several menus held at the last tick.
    boots_seen: HashMap<u32, StackList<ItemResource>>,
}

impl Server {
    pub fn input(&mut self, player: u128, controls: Controls) {
        self.inputs.insert(player, controls);
    }

    pub fn act(&mut self, player: u128, act: Act) {
        if self.acts.len() < 256 {
            self.acts.push((player, act));
        }
    }

    /// The end of the server's tick: what no level took is dropped.
    pub fn tick(&mut self) {
        self.now += 1;
        self.acts.clear();
        self.boot_asks.clear();
        got_off_list().clear();
        let known = tracked();
        self.vehicles.retain(|id, _| known.contains_key(id));
    }

    pub fn logged_out(&mut self, host: &mut dyn ServerHost, uuid: u128) {
        self.inputs.remove(&uuid);
        let Some(player) = host.player(uuid) else {
            return;
        };
        // Out of the vehicle before leaving: the vehicle stays where it is,
        // and they come back beside it.
        let rider = player.entity();
        if let Some(place) = riding(&*host, rider) {
            rider.stop_riding(host);
            self.put_out(host, rider, place);
        }
    }

    /// After a level's tick: the boots open watched, what its players asked
    /// for, its vehicles driven, and who got off set down by their door.
    pub fn level_ticked(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let ours: Vec<(u32, Tracked)> = tracked()
            .iter()
            .filter(|(_, t)| t.level == level)
            .map(|(id, t)| (*id, t.clone()))
            .collect();
        self.watch_boots(host, level, &ours);
        if ours.is_empty() {
            return;
        }
        let acts = std::mem::take(&mut self.acts);
        for (uuid, act) in acts {
            let player = host.player(uuid);
            match player.filter(|p| p.entity().level(&*host) == Some(level)) {
                Some(player) => self.do_act(host, player, act),
                None => self.acts.push((uuid, act)),
            }
        }
        let asks = std::mem::take(&mut self.boot_asks);
        for (uuid, id) in asks {
            if ours.iter().any(|(o, _)| *o == id) {
                self.open_boot(host, uuid, id);
            } else {
                self.boot_asks.push((uuid, id));
            }
        }
        for (id, t) in &ours {
            if !t.seat {
                self.drive(host, *id, t);
            }
        }
        if self.now.is_multiple_of(20) {
            for (id, _) in ours.iter().filter(|(_, t)| t.seat) {
                if let Some(seat) = host.entity(*id)
                    && seat.vehicle(&*host).is_none()
                {
                    remove_seat(host, seat);
                }
            }
        }
        let off: Vec<(u32, u32)> = std::mem::take(&mut *got_off_list());
        for (rider, seat) in off {
            let here = host
                .entity(rider)
                .filter(|r| r.level(&*host) == Some(level));
            match (here, host.entity(seat)) {
                (Some(rider), Some(seat)) => self.set_down(host, rider, seat),
                (None, _) => got_off(rider, seat),
                _ => {}
            }
        }
    }

    // ---- Driving ----

    fn drive(&mut self, host: &mut dyn ServerHost, id: u32, t: &Tracked) {
        let Some(entity) = host.entity(id) else {
            return;
        };
        let Some(kind) = kind_of(&*host, entity) else {
            return;
        };
        let spec = kind.spec();
        let mut v = match STATE.get_existing(host, Holder::Entity(id)) {
            Ok(Some(v)) if v.quality > 0 => v,
            Err(e) => {
                log::warn!("vehicles: reading vehicle {id}: {e:?}");
                return;
            }
            Ok(_) => {
                // Summoned with a command: as if placed, but nobody has its key.
                let v = Vehicle::new(kind, quality::draw(quality::roll()), quality::new_key());
                let _ = STATE.set(host, Holder::Entity(id), v);
                v
            }
        };
        let before = v;
        let (Some(pos), Some(rot)) = (entity.position(&*host), entity.rotation(&*host)) else {
            return;
        };
        let mut rt = self
            .vehicles
            .remove(&id)
            .unwrap_or_else(|| Runtime::new(kind, t.level, Motion::at(pos, f64::from(rot[0]))));
        if !rt.ready {
            set_up(host, entity);
            rt.ready = true;
        }
        let mut places = seats_of(&*host, entity);
        if places.len() != spec.seats.len() || (self.now + u64::from(id)).is_multiple_of(20) {
            places = ensure_seats(host, entity, spec, &t.dimension);
        }
        let driver = places
            .first()
            .and_then(|s| rider_of(&*host, *s))
            .and_then(|r| player_of(host, r));

        let water = water_depth(&*host, entity);
        if v.engine && driver.is_none() {
            v.engine = false;
        }
        if let Some((at, catches)) = rt.starting
            && self.now >= at
        {
            rt.starting = None;
            if catches
                && water <= spec.flood_depth
                && let Some(driver) = driver
            {
                v.engine = true;
                bar(host, driver, "Moteur démarré.");
            }
        }
        if v.engine && water > spec.flood_depth {
            v.engine = false;
            if let Some(driver) = driver {
                bar(host, driver, "Le moteur a pris l'eau : il s'est arrêté.");
            }
        }
        let mut controls = driver
            .and_then(|p| self.inputs.get(&p.uuid()).copied())
            .unwrap_or_default();
        // A boost pushes on by itself, unless the driver brakes; it goes
        // faster than the vehicle ever does, never past its limit.
        let boosting = v.engine && rt.boost.active(self.now);
        if boosting && !controls.back && !controls.brake {
            controls.forward = true;
        }
        let handling = if boosting {
            spec.handling.boosted()
        } else {
            spec.handling
        };

        // Where the game moved it last tick is where it starts from.
        rt.motion.pos = pos;
        let passing = rt.passing(driver);
        rt.pose = passing.now;
        if rt.crowd.step(host, &passing, self.now) {
            rt.motion.speed *= HIT_KEEPS;
        }
        let region = physics::region(&spec.body, &spec.handling, &rt.motion);
        let blocks = t.level.collision_boxes(&*host, region).unwrap_or_default();
        let others = self.obstacles(t.level, pos);
        let env = Surroundings {
            blocks: &blocks,
            others: &others,
            water,
        };
        let report = physics::step(
            &mut rt.motion,
            &spec.body,
            &handling,
            controls,
            v.engine,
            &env,
        );
        let limit = spec.handling.limit();
        rt.motion.speed = rt.motion.speed.clamp(-limit, limit);
        rt.fastest = rt.motion.speed.abs().max(rt.fastest - 0.02);
        v.boost = boosting;
        let m = rt.motion;
        v.brake = v.engine
            && (controls.brake
                || (controls.back && m.speed > 0.02)
                || (controls.forward && m.speed < -0.02));
        self.shut_doors(host, t.level, m.pos, id, &mut v);
        let velocity = [m.pos[0] - pos[0], m.pos[1] - pos[1], m.pos[2] - pos[2]];
        entity.set_velocity(host, velocity);
        entity.set_rotation(host, m.yaw as f32, 0.0);
        entity.set_head_yaw(host, m.yaw as f32);
        // The game faces a rider the way of what they ride: the seat.
        for seat in places {
            if rider_of(&*host, seat).is_some() {
                seat.set_rotation(host, m.yaw as f32, 0.0);
                seat.set_head_yaw(host, m.yaw as f32);
            }
        }
        if report.crashed {
            let _ = t.level.play_sound(
                host,
                "minecraft:entity.iron_golem.damage",
                m.pos,
                SoundSource::Neutral,
                0.8,
                0.8,
            );
        }
        if entity.is_on_fire(&*host) == Some(true) {
            entity.extinguish_fire(host);
        }
        if v != before {
            let _ = STATE.set(host, Holder::Entity(id), v);
        }
        self.vehicles.insert(id, rt);
    }

    /// The doors opened for someone getting out whose time is up.
    fn shut_doors(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        at: [f64; 3],
        id: u32,
        v: &mut Vehicle,
    ) {
        let now = self.now;
        let due: Vec<usize> = self
            .closing
            .iter()
            .filter(|((vehicle, _), when)| *vehicle == id && **when <= now)
            .map(|((_, door), _)| *door)
            .collect();
        for door in due {
            self.closing.remove(&(id, door));
            if v.door_open(door) {
                v.set_door(door, false);
                sound(host, level, at, "vehicles:door", 0.8);
            }
        }
    }

    /// Opens `door` (with its sound) unless it is: for someone getting out
    /// (`a_moment`), it shuts again by itself; else it stays open. A door
    /// already open by hand stays so. The caller saves `v`.
    fn open_door(
        &mut self,
        host: &mut dyn ServerHost,
        vehicle: EntityRef,
        v: &mut Vehicle,
        door: usize,
        a_moment: bool,
    ) {
        let key = (vehicle.id(), door);
        if v.door_open(door) {
            if a_moment && self.closing.contains_key(&key) {
                self.closing.insert(key, self.now + DOOR_OPEN);
            }
            if !a_moment {
                self.closing.remove(&key);
            }
            return;
        }
        v.set_door(door, true);
        if a_moment {
            self.closing.insert(key, self.now + DOOR_OPEN);
        }
        if let (Some(level), Some(at)) = (vehicle.level(&*host), vehicle.position(&*host)) {
            sound(host, level, at, "vehicles:door.open", 0.8);
        }
    }

    /// Opens `door`, to stay open, or shuts it.
    fn toggle_door(
        &mut self,
        host: &mut dyn ServerHost,
        vehicle: EntityRef,
        v: Vehicle,
        door: usize,
    ) {
        let mut v = v;
        if v.door_open(door) {
            v.set_door(door, false);
            self.closing.remove(&(vehicle.id(), door));
            if let (Some(level), Some(at)) = (vehicle.level(&*host), vehicle.position(&*host)) {
                sound(host, level, at, "vehicles:door", 1.0);
            }
        } else {
            self.open_door(host, vehicle, &mut v, door, false);
        }
        let _ = STATE.set(host, Holder::Entity(vehicle.id()), v);
    }

    /// The other vehicles near `pos`, which this one can't drive into.
    fn obstacles(&self, level: LevelRef, pos: [f64; 3]) -> Vec<Obstacle> {
        self.vehicles
            .values()
            .filter(|r| r.level == level)
            .filter(|r| {
                let p = r.motion.pos;
                (p[0] - pos[0]).abs() < 12.0 && (p[2] - pos[2]).abs() < 12.0
            })
            .map(|r| {
                let body = r.kind.spec().body;
                Obstacle {
                    footprint: Footprint::of(&body, r.motion.pos, r.motion.yaw),
                    bottom: r.motion.pos[1],
                    top: r.motion.pos[1] + body.height,
                }
            })
            .collect()
    }

    fn yaw_of(&self, host: &dyn ServerHost, vehicle: EntityRef) -> f64 {
        match self.vehicles.get(&vehicle.id()) {
            Some(rt) => rt.motion.yaw,
            None => vehicle.rotation(host).map_or(0.0, |r| f64::from(r[0])),
        }
    }

    // ---- What the players ask ----

    fn do_act(&mut self, host: &mut dyn ServerHost, player: PlayerRef, act: Act) {
        match act {
            Act::Door { vehicle, door } => {
                return self.door_clicked(host, player, vehicle, usize::from(door));
            }
            Act::SitIn { vehicle, place } => {
                return self.sit_in(host, player, vehicle, usize::from(place));
            }
            Act::Hit { vehicle, speed } => {
                return self.hit(host, player, vehicle, f64::from(speed) / 100.0);
            }
            _ => {}
        }
        let Some(place) = riding(&*host, player.entity()) else {
            return;
        };
        match act {
            Act::Horn => self.horn(host, place),
            Act::Engine => self.engine(host, player, place),
            Act::Boost => self.boost(host, player, place),
            Act::Seat(n) => self.move_to(host, player, place, usize::from(n)),
            Act::OwnDoor => self.own_door(host, player, place),
            Act::Door { .. } | Act::SitIn { .. } | Act::Hit { .. } => {}
        }
    }

    /// `player`, on foot, says `vehicle` ran into them at `speed`: only they
    /// know when they were hit, but no faster than it went.
    fn hit(&mut self, host: &mut dyn ServerHost, player: PlayerRef, vehicle: u32, speed: f64) {
        let who = player.entity();
        let driver = host
            .entity(vehicle)
            .and_then(|v| seats_of(&*host, v).first().copied())
            .and_then(|s| rider_of(&*host, s))
            .and_then(|r| player_of(host, r));
        let (Some(rt), Some(at)) = (self.vehicles.get_mut(&vehicle), who.position(&*host)) else {
            return;
        };
        let away = solid::sub(at, rt.motion.pos);
        let near = away.iter().all(|d| d.abs() < 12.0) && who.level(&*host) == Some(rt.level);
        if !near || who.vehicle(&*host).is_some() || who.spectator(&*host) == Some(true) {
            return;
        }
        let passing = rt.passing(driver);
        let speed = speed.min(rt.fastest);
        if rt.crowd.hit_player(host, player, &passing, speed, self.now) {
            rt.motion.speed *= HIT_KEEPS;
        }
    }

    fn horn(&mut self, host: &mut dyn ServerHost, place: Place) {
        let Some(rt) = self.vehicles.get_mut(&place.vehicle.id()) else {
            return;
        };
        if place.index != 0 || self.now < rt.horn_at {
            return;
        }
        rt.horn_at = self.now + HORN_GAP;
        let (level, at) = (rt.level, rt.motion.pos);
        let _ = level.play_sound(
            host,
            place.kind.spec().horn,
            at,
            SoundSource::Neutral,
            3.0,
            1.0,
        );
    }

    /// The driver's boost, if the engine runs and it is charged.
    fn boost(&mut self, host: &mut dyn ServerHost, player: PlayerRef, place: Place) {
        if place.index != 0 {
            return;
        }
        let engine = vehicle_data(host, place.vehicle).is_some_and(|v| v.engine);
        let now = self.now;
        let Some(rt) = self.vehicles.get_mut(&place.vehicle.id()) else {
            return;
        };
        if !engine {
            bar(host, player, "Démarre d'abord le moteur.");
            return;
        }
        if !rt.boost.fire(now) {
            if !rt.boost.active(now) {
                let left = (1.0 - rt.boost.charge(now)) * boost::RECHARGE as f32 / 20.0;
                bar(
                    host,
                    player,
                    &format!("Boost en charge : encore {} s.", left.ceil()),
                );
            }
            return;
        }
        let (level, at) = (rt.level, rt.motion.pos);
        for (id, volume, pitch) in [
            ("minecraft:item.firecharge.use", 1.0, 0.7),
            ("minecraft:entity.firework_rocket.launch", 1.5, 0.6),
        ] {
            let _ = level.play_sound(host, id, at, SoundSource::Neutral, volume, pitch);
        }
    }

    fn engine(&mut self, host: &mut dyn ServerHost, player: PlayerRef, place: Place) {
        let spec = place.kind.spec();
        if place.index != 0 {
            bar(host, player, "Seul le conducteur démarre le moteur.");
            return;
        }
        let Some(mut v) = vehicle_data(host, place.vehicle) else {
            return;
        };
        if !carries_key(&*host, player, v.key) {
            bar(
                host,
                player,
                &format!("Il te faut la clé de {}.", spec.the()),
            );
            return;
        }
        let water = water_depth(&*host, place.vehicle);
        let now = self.now;
        let Some(rt) = self.vehicles.get_mut(&place.vehicle.id()) else {
            return;
        };
        let (level, at) = (rt.level, rt.motion.pos);
        if v.engine {
            v.engine = false;
            let _ = STATE.set(host, Holder::Entity(place.vehicle.id()), v);
            sound(host, level, at, "vehicles:engine.stop", 1.0);
            bar(host, player, "Moteur coupé.");
            return;
        }
        if rt.starting.is_some() {
            return;
        }
        if water > spec.flood_depth {
            bar(
                host,
                player,
                &format!("Le moteur est noyé : sors d'abord {} de l'eau.", spec.the()),
            );
            return;
        }
        let catches = quality::starts(v.quality, quality::roll());
        rt.starting = Some((now + if catches { 18 } else { 26 }, catches));
        if catches {
            sound(host, level, at, "vehicles:starter", 1.0);
        } else {
            sound(host, level, at, "vehicles:starter.fail", 1.0);
            bar(host, player, "Le moteur tousse…");
        }
    }

    fn move_to(&mut self, host: &mut dyn ServerHost, player: PlayerRef, place: Place, n: usize) {
        if n == place.index || n >= place.kind.spec().seats.len() {
            return;
        }
        let places = seats_of(&*host, place.vehicle);
        let Some(seat) = places.get(n).copied() else {
            return;
        };
        if rider_of(&*host, seat).is_some() {
            bar(host, player, &format!("La place {} est prise.", n + 1));
            return;
        }
        let rider = player.entity();
        rider.stop_riding(host);
        if !rider.start_riding(host, seat, true) {
            rider.start_riding(host, place.seat, true);
            return;
        }
        bar(
            host,
            player,
            &format!("Place {}.", seats::label(place.kind.spec(), n)),
        );
    }

    /// Someone got off a seat (Shift, or the game put them off): by their
    /// door, unless they went to another seat.
    fn set_down(&mut self, host: &mut dyn ServerHost, rider: EntityRef, seat: EntityRef) {
        if rider.vehicle(&*host).is_some() {
            return;
        }
        let Some(vehicle) = seat.vehicle(&*host) else {
            return;
        };
        let Some(kind) = kind_of(&*host, vehicle) else {
            return;
        };
        let index = seats_of(&*host, vehicle)
            .iter()
            .position(|s| s.id() == seat.id())
            .unwrap_or(0);
        self.put_out(
            host,
            rider,
            Place {
                vehicle,
                seat,
                index,
                kind,
            },
        );
    }

    /// Stands `rider` outside the door of the place they had, the door
    /// opening for them a moment.
    fn put_out(&mut self, host: &mut dyn ServerHost, rider: EntityRef, place: Place) {
        let spec = place.kind.spec();
        let (Some(pos), Some(level)) =
            (place.vehicle.position(&*host), place.vehicle.level(&*host))
        else {
            return;
        };
        let yaw = self.yaw_of(&*host, place.vehicle);
        let index = place.index.min(spec.seats.len() - 1);
        let seat = spec.seats[index];
        let door = spec.seat_doors[index];
        if let Some(mut v) = vehicle_data(host, place.vehicle) {
            self.open_door(host, place.vehicle, &mut v, door, true);
            let _ = STATE.set(host, Holder::Entity(place.vehicle.id()), v);
        }
        let spots: Vec<[f64; 3]> = seats::exits(&spec.body, seat, spec.doors[door].outside)
            .iter()
            .map(|l| add(pos, seats::to_world(*l, yaw)))
            .collect();
        let free = |p| standing_room(&*host, level, p).filter(|p| !self.in_a_vehicle(level, *p));
        let spot =
            seats::pick_exit(&spots, free).unwrap_or([pos[0], pos[1] + spec.body.height, pos[2]]);
        rider.teleport_to(host, spot, None);
    }

    fn in_a_vehicle(&self, level: LevelRef, p: [f64; 3]) -> bool {
        self.vehicles
            .values()
            .filter(|r| r.level == level)
            .any(|r| {
                let solids = r.kind.spec().solids;
                solid::holds(solids, pose_of(&r.motion), p, 0.3, 1.8)
            })
    }

    // ---- The boot ----

    /// Opens the boot of vehicle `id` for player `uuid`, as a chest, if the
    /// vehicle is still unlocked and within reach. The boot lifts while the
    /// menu is open.
    fn open_boot(&mut self, host: &mut dyn ServerHost, uuid: u128, id: u32) {
        let (Some(player), Some(vehicle)) = (host.player(uuid), host.entity(id)) else {
            return;
        };
        let Some(mut v) = vehicle_data(host, vehicle) else {
            return;
        };
        if v.locked || !self.near_boot(&*host, uuid, vehicle) {
            return;
        }
        let back = v.kind.spec().doors.len() - 1;
        let title = Text::literal(boot::title(v.kind));
        let rows = boot::rows(v.kind);
        let window = match host.open_menu(uuid, rows, title, Vec::new(), MenuReplace::CloseFirst) {
            Ok(Some(window)) => window,
            // No menu for this player (alone in their own world, with no
            // server): the boot only opens and shuts, as before.
            Ok(None) => {
                self.toggle_door(host, vehicle, v, back);
                return;
            }
            Err(e) => {
                log::warn!("vehicles: opening a boot: {e:?}");
                return;
            }
        };
        if let Err(e) = boot::show(host, player, window, vehicle, v.kind) {
            log::warn!("vehicles: showing a boot: {e:?}");
            host.close_menu(uuid);
            return;
        }
        boot::viewers().opened(Viewer {
            player: uuid,
            window,
            vehicle: id,
        });
        self.boots_open.insert(id);
        if !v.door_open(back) {
            self.open_door(host, vehicle, &mut v, back, false);
            let _ = STATE.set(host, Holder::Entity(id), v);
        }
    }

    /// Whether player `uuid` stands within reach of the back of `vehicle`.
    fn near_boot(&self, host: &dyn ServerHost, uuid: u128, vehicle: EntityRef) -> bool {
        let Some(me) = host.player(uuid).map(|p| p.entity()) else {
            return false;
        };
        let (Some(kind), Some(pos), Some(at)) = (
            kind_of(host, vehicle),
            vehicle.position(host),
            me.position(host),
        ) else {
            return false;
        };
        if me.level(host) != vehicle.level(host) {
            return false;
        }
        let back = add(
            pos,
            seats::to_world(boot::point(kind.spec()), self.yaw_of(host, vehicle)),
        );
        let d: f64 = (0..3).map(|i| (at[i] - back[i]).powi(2)).sum();
        d <= boot::REACH * boot::REACH
    }

    /// The boots open in this level, each tick: a menu closes once its
    /// player is too far, or the vehicle is locked or gone; what one menu
    /// moved shows in the others; a boot nobody has open any more shuts.
    fn watch_boots(&mut self, host: &mut dyn ServerHost, level: LevelRef, ours: &[(u32, Tracked)]) {
        let here = |id: u32| ours.iter().any(|(o, _)| *o == id);
        let open = boot::viewers().all();
        for viewer in open {
            // A vehicle gone from every level is seen by the first level.
            let known = tracked().contains_key(&viewer.vehicle);
            if known && !here(viewer.vehicle) {
                continue;
            }
            let mut keep = known && host.menu(viewer.player, viewer.window).is_some();
            if keep && let Some(vehicle) = host.entity(viewer.vehicle) {
                let unlocked = vehicle_data(host, vehicle).is_some_and(|v| !v.locked);
                keep = unlocked && self.near_boot(&*host, viewer.player, vehicle);
            }
            if !keep {
                boot::viewers().closed(viewer.player, viewer.window);
                boot::close(host, viewer);
            }
        }
        for (id, _) in ours.iter().filter(|(_, t)| !t.seat) {
            let open = boot::viewers().of(*id);
            if open.len() < 2 {
                self.boots_seen.remove(id);
                continue;
            }
            // The game shows a menu what its own clicks move: the others are
            // shown the boot again when it changed.
            let now = boot::CONTENTS
                .get_existing(host, Holder::Entity(*id))
                .ok()
                .flatten()
                .unwrap_or_default();
            if self.boots_seen.get(id) == Some(&now) {
                continue;
            }
            self.boots_seen.insert(*id, now);
            let Some(vehicle) = host.entity(*id) else {
                continue;
            };
            let Some(kind) = kind_of(&*host, vehicle) else {
                continue;
            };
            for viewer in open {
                if let Some(player) = host.player(viewer.player)
                    && let Err(e) = boot::show(host, player, viewer.window, vehicle, kind)
                {
                    log::warn!("vehicles: showing a boot again: {e:?}");
                }
            }
        }
        let shut: Vec<u32> = self
            .boots_open
            .iter()
            .copied()
            .filter(|id| here(*id) && boot::viewers().of(*id).is_empty())
            .collect();
        for id in shut {
            self.boots_open.remove(&id);
            let Some(vehicle) = host.entity(id) else {
                continue;
            };
            let Some(mut v) = vehicle_data(host, vehicle) else {
                continue;
            };
            let back = v.kind.spec().doors.len() - 1;
            if v.door_open(back) {
                v.set_door(back, false);
                let _ = STATE.set(host, Holder::Entity(id), v);
                if let Some(at) = vehicle.position(&*host) {
                    sound(host, level, at, "vehicles:door", 1.0);
                }
            }
        }
        let known = tracked();
        self.boots_open.retain(|id| known.contains_key(id));
    }

    // ---- Clicks ----

    /// A right click on a vehicle or one of its seats that the client let
    /// the game send: with its key or a dye in hand (the doors and places
    /// come as acts, `door_clicked` and `sit_in`). It comes twice, once
    /// with the point clicked on its box (`point`) and once without: the
    /// second is dropped.
    pub fn clicked(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        entity: EntityRef,
        point: Option<[f64; 3]>,
        stack: Option<&ItemStack>,
    ) {
        let vehicle = if kind_id(&*host, entity).as_deref() == Some(SEAT) {
            match entity.vehicle(&*host) {
                Some(v) => v,
                None => return,
            }
        } else {
            entity
        };
        let Some(mut v) = vehicle_data(host, vehicle) else {
            return;
        };
        let again = self
            .last_click
            .is_some_and(|(who, at)| who == player.uuid() && self.now - at <= 1);
        if point.is_none() && again {
            return;
        }
        self.last_click = Some((player.uuid(), self.now));
        let spec = v.kind.spec();
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let key = stack.and_then(key_of);
        let dye = stack.and_then(|s| data::dye(&s.item().id(&*host)));
        // At the wheel, a click goes to a seat or the body in front: its key
        // starts the engine there, as in the air.
        let at_wheel = riding(&*host, player.entity())
            .filter(|p| p.index == 0 && p.vehicle.id() == vehicle.id());
        if let (Some(k), Some(place)) = (key, at_wheel)
            && k.key == v.key
        {
            self.engine(host, player, place);
            return;
        }
        match (key, dye) {
            (Some(k), _) if k.key != v.key => {
                bar(
                    host,
                    player,
                    &format!("Cette clé n'ouvre pas {}.", spec.the()),
                );
            }
            (Some(_), _) if sneaking => self.pick_up(host, player, vehicle, v),
            (Some(_), _) => {
                v.locked = !v.locked;
                self.lock(host, player, vehicle, v);
            }
            (None, Some(dye)) => self.paint(host, player, vehicle, v, dye),
            (None, None) => self.use_vehicle(host, player, vehicle, v),
        }
    }

    /// The key used away from a vehicle: the driver starts or stops the
    /// engine, anyone else locks or unlocks its vehicle if it is near.
    pub fn key_used(&mut self, host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack) {
        let Some(key) = key_of(stack) else {
            bar(host, player, "Cette clé n'ouvre aucun véhicule.");
            return;
        };
        if let Some(place) = riding(&*host, player.entity()) {
            let opens = vehicle_data(host, place.vehicle).is_some_and(|v| v.key == key.key);
            if opens && place.index == 0 {
                self.engine(host, player, place);
                return;
            }
        }
        let Some(level) = player.entity().level(&*host) else {
            return;
        };
        let Some(me) = player.entity().position(&*host) else {
            return;
        };
        let ids: Vec<u32> = tracked()
            .iter()
            .filter(|(_, t)| t.level == level && !t.seat)
            .map(|(id, _)| *id)
            .collect();
        let mut nearest: Option<(f64, EntityRef, Vehicle)> = None;
        for id in ids {
            let Some(vehicle) = host.entity(id) else {
                continue;
            };
            let Some(v) = vehicle_data(host, vehicle).filter(|v| v.key == key.key) else {
                continue;
            };
            let Some(d) = vehicle.distance_to_sqr(&*host, me) else {
                continue;
            };
            if d <= KEY_RANGE * KEY_RANGE && nearest.as_ref().is_none_or(|n| d < n.0) {
                nearest = Some((d, vehicle, v));
            }
        }
        match nearest {
            Some((_, vehicle, mut v)) => {
                v.locked = !v.locked;
                self.lock(host, player, vehicle, v);
            }
            None => bar(
                host,
                player,
                &format!(
                    "{} est trop loin, ou nulle part.",
                    capitalize(&key.kind.spec().the())
                ),
            ),
        }
    }

    fn lock(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        vehicle: EntityRef,
        v: Vehicle,
    ) {
        let mut v = v;
        let shut = v.locked && v.doors != 0;
        if v.locked {
            v.doors = 0;
            self.closing.retain(|(id, _), _| *id != vehicle.id());
        }
        let _ = STATE.set(host, Holder::Entity(vehicle.id()), v);
        let (Some(level), Some(at)) = (vehicle.level(&*host), vehicle.position(&*host)) else {
            return;
        };
        if shut {
            sound(host, level, at, "vehicles:door", 1.0);
        }
        let e = if v.kind.spec().feminine { "e" } else { "" };
        if v.locked {
            sound(host, level, at, "vehicles:lock", 1.0);
            bar(host, player, &format!("{} verrouillé{e}.", v.title()));
        } else {
            sound(host, level, at, "vehicles:unlock", 1.0);
            bar(host, player, &format!("{} déverrouillé{e}.", v.title()));
        }
    }

    fn paint(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        vehicle: EntityRef,
        mut v: Vehicle,
        dye: u8,
    ) {
        let spec = v.kind.spec();
        if !carries_key(&*host, player, v.key) {
            bar(
                host,
                player,
                &format!("Il faut la clé pour repeindre {}.", spec.the()),
            );
            return;
        }
        if v.color == dye {
            return;
        }
        v.color = dye;
        let _ = STATE.set(host, Holder::Entity(vehicle.id()), v);
        if player.is_creative(&*host) != Some(true) {
            use_up(host, player, Hand::Main);
        }
        if let (Some(level), Some(at)) = (vehicle.level(&*host), vehicle.position(&*host)) {
            sound(host, level, at, "minecraft:item.dye.use", 1.0);
        }
        let e = if spec.feminine { "e" } else { "" };
        bar(host, player, &format!("{} repeint{e}.", v.title()));
    }

    /// A click on a vehicle with nothing special in hand that the client
    /// didn't take (it sends the doors and places it aims at as acts): only
    /// a locked vehicle answers, rattling.
    fn use_vehicle(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        vehicle: EntityRef,
        v: Vehicle,
    ) {
        if v.locked && riding(&*host, player.entity()).is_none() {
            self.rattle(host, player, vehicle, v.kind);
        }
    }

    /// A locked door tried: a handle rattles.
    fn rattle(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        vehicle: EntityRef,
        kind: Kind,
    ) {
        let spec = kind.spec();
        if let (Some(pos), Some(level)) = (vehicle.position(&*host), vehicle.level(&*host)) {
            sound(host, level, pos, "vehicles:locked", 1.0);
        }
        let e = if spec.feminine { "e" } else { "" };
        bar(
            host,
            player,
            &format!("{} est verrouillé{e}.", capitalize(&spec.the())),
        );
    }

    /// The vehicle `id` a player clicked from outside, and its data: one of
    /// ours in their level, near enough to reach (with a little slack for
    /// their ping), and they ride nothing.
    fn reached(
        &self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        id: u32,
    ) -> Option<(EntityRef, Vehicle)> {
        let me = player.entity();
        if me.vehicle(&*host).is_some() || player.is_spectator(&*host) == Some(true) {
            return None;
        }
        let level = me.level(&*host)?;
        if !tracked()
            .get(&id)
            .is_some_and(|t| !t.seat && t.level == level)
        {
            return None;
        }
        let vehicle = host.entity(id)?;
        let v = vehicle_data(host, vehicle)?;
        let (pos, eye) = (vehicle.position(&*host)?, me.eye_position(&*host)?);
        let offset = [eye[0] - pos[0], eye[1] - pos[1], eye[2] - pos[2]];
        let local = seats::to_local(offset, self.yaw_of(&*host, vehicle));
        let away = seats::distance_to(&seats::body_area(v.kind.spec()), local);
        (away <= seats::REACH + 1.5).then_some((vehicle, v))
    }

    /// A right click on a door from outside: it opens and stays open, or
    /// shuts; the boot opens its chest.
    fn door_clicked(&mut self, host: &mut dyn ServerHost, player: PlayerRef, id: u32, door: usize) {
        let Some((vehicle, v)) = self.reached(host, player, id) else {
            return;
        };
        let spec = v.kind.spec();
        if door >= spec.doors.len() {
            return;
        }
        if v.locked {
            self.rattle(host, player, vehicle, v.kind);
            return;
        }
        if boot::is_boot(spec, door) {
            // The boot opens as a chest after the level's tick, where
            // nobody's turn is being played.
            let ask = (player.uuid(), id);
            if self.boot_asks.len() < 256 && !self.boot_asks.contains(&ask) {
                self.boot_asks.push(ask);
            }
            return;
        }
        self.toggle_door(host, vehicle, v, door);
    }

    /// A right click from outside on a free place, through its open door:
    /// the player sits there. The door stays as it is.
    fn sit_in(&mut self, host: &mut dyn ServerHost, player: PlayerRef, id: u32, index: usize) {
        let Some((vehicle, v)) = self.reached(host, player, id) else {
            return;
        };
        let spec = v.kind.spec();
        if index >= spec.seats.len() {
            return;
        }
        if v.locked {
            self.rattle(host, player, vehicle, v.kind);
            return;
        }
        if !v.door_open(spec.seat_doors[index]) {
            let door = spec.doors[spec.seat_doors[index]].name.to_lowercase();
            bar(host, player, &format!("Ouvre d'abord la {door}."));
            return;
        }
        let Some(dimension) = tracked().get(&id).map(|t| t.dimension.clone()) else {
            return;
        };
        let places = ensure_seats(host, vehicle, spec, &dimension);
        let Some(seat) = places.get(index).copied() else {
            return;
        };
        if rider_of(&*host, seat).is_some() {
            bar(
                host,
                player,
                &format!("La place {} est prise.", seats::label(spec, index)),
            );
            return;
        }
        player.entity().start_riding(host, seat, true);
    }

    /// Seated, a right click: one's own door opens or shuts.
    fn own_door(&mut self, host: &mut dyn ServerHost, player: PlayerRef, place: Place) {
        let Some(v) = vehicle_data(host, place.vehicle) else {
            return;
        };
        if v.locked {
            self.rattle(host, player, place.vehicle, place.kind);
            return;
        }
        let spec = place.kind.spec();
        let door = spec.seat_doors[place.index.min(spec.seats.len() - 1)];
        self.toggle_door(host, place.vehicle, v, door);
    }

    fn pick_up(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        vehicle: EntityRef,
        v: Vehicle,
    ) {
        let spec = v.kind.spec();
        let places = seats_of(&*host, vehicle);
        if places.iter().any(|s| rider_of(&*host, *s).is_some()) {
            bar(
                host,
                player,
                &format!("Tout le monde descend avant de ranger {}.", spec.the()),
            );
            return;
        }
        let Some(stack) = vehicle_stack(&v) else {
            return;
        };
        for seat in places {
            seat.discard(host);
        }
        boot::empty_out(host, vehicle, v.kind);
        self.boots_open.remove(&vehicle.id());
        self.boots_seen.remove(&vehicle.id());
        let (level, at) = (vehicle.level(&*host), vehicle.position(&*host));
        vehicle.discard(host);
        self.vehicles.remove(&vehicle.id());
        if let Err(e) = player.give_stack(host, stack) {
            log::warn!("vehicles: giving back a vehicle: {e:?}");
        }
        if let (Some(level), Some(at)) = (level, at) {
            sound(host, level, at, "minecraft:entity.item.pickup", 1.0);
        }
        let e = if spec.feminine { "e" } else { "" };
        bar(
            host,
            player,
            &format!("{} rangé{e} dans ton inventaire.", v.title()),
        );
    }

    /// A vehicle's item used on a block: the vehicle, on the ground there,
    /// facing the way the player looks. A new one comes with its key.
    pub fn place(
        &mut self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        click: &BlockClick,
        kind: Kind,
    ) {
        let spec = kind.spec();
        let Some(stack) = click.stack else {
            return;
        };
        let dimension = click.dimension.key().id().to_string();
        let Some(level) = host.level(&dimension) else {
            return;
        };
        let yaw = player
            .entity()
            .rotation(&*host)
            .map_or(0.0, |r| f64::from(r[0]));
        let hit = click.hit.point;
        let face = click.hit.face;
        let out = if face[1] == 0 {
            spec.body.width / 2.0
        } else {
            0.0
        };
        let mut at = [
            hit[0] + f64::from(face[0]) * out,
            hit[1],
            hit[2] + f64::from(face[2]) * out,
        ];
        let mut m = Motion::at(at, yaw);
        m.speed = 0.0;
        let region = physics::region(&spec.body, &spec.handling, &m);
        let region = [
            region[0],
            region[1] - 1.0,
            region[2],
            region[3],
            region[4],
            region[5],
        ];
        let blocks = level.collision_boxes(&*host, region).unwrap_or_default();
        let fp = Footprint::of(&spec.body, at, yaw);
        let crowded = self
            .obstacles(level, at)
            .iter()
            .any(|o| o.footprint.overlaps(&fp));
        match physics::settle(&spec.body, at, yaw, &blocks) {
            Some(y) if !crowded => at[1] = y,
            _ => {
                bar(
                    host,
                    player,
                    &format!("Pas assez de place pour poser {} ici.", spec.the()),
                );
                return;
            }
        }
        let kept = custom_data(stack).and_then(|d| Vehicle::from_item(kind, &d));
        let v = kept.unwrap_or_else(|| {
            Vehicle::new(kind, quality::draw(quality::roll()), quality::new_key())
        });
        let nbt = Compound::from([
            ("PersistenceRequired".into(), Tag::Byte(1)),
            ("NoGravity".into(), Tag::Byte(1)),
            ("Silent".into(), Tag::Byte(1)),
            ("Invulnerable".into(), Tag::Byte(1)),
        ]);
        let Some(entity) = host
            .summon(&dimension, spec.id, at, nbt)
            .and_then(|id| host.entity(id))
        else {
            bar(
                host,
                player,
                &format!("{} ne peut pas aller ici.", capitalize(&spec.the())),
            );
            return;
        };
        entity.set_rotation(host, yaw as f32, 0.0);
        entity.set_head_yaw(host, yaw as f32);
        let _ = STATE.set(host, Holder::Entity(entity.id()), v);
        set_up(host, entity);
        ensure_seats(host, entity, spec, &dimension);
        self.vehicles.insert(
            entity.id(),
            Runtime {
                ready: true,
                ..Runtime::new(kind, level, Motion::at(at, yaw))
            },
        );
        if player.is_creative(&*host) != Some(true) {
            use_up(host, player, click.hand);
        }
        sound(host, level, at, "vehicles:door", 1.0);
        if kept.is_some() {
            return;
        }
        if let Some(key) = key_stack(v.key(), 1)
            && let Err(e) = player.give_stack(host, key)
        {
            log::warn!("vehicles: giving a key: {e:?}");
        }
        let mut line = Text::literal(format!("{} ", v.title()));
        let mut stars = Text::literal(quality::stars(v.quality));
        stars.style.color = Some(quality::color(v.quality).to_owned());
        line.children.push(stars);
        line.children.push(Text::literal(" : voici sa clé."));
        let _ = player.action_bar(host, line);
    }
}

// ---- Seats ----

/// The seats riding `vehicle`, in order.
fn seats_of(host: &dyn ServerHost, vehicle: EntityRef) -> Vec<EntityRef> {
    vehicle
        .passengers(host)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| kind_id(host, *p).as_deref() == Some(SEAT))
        .collect()
}

fn rider_of(host: &dyn ServerHost, seat: EntityRef) -> Option<EntityRef> {
    seat.passengers(host)?.first().copied()
}

/// The vehicle's seats, as many as its places, in order: missing ones made,
/// strays and extra ones taken off.
fn ensure_seats(
    host: &mut dyn ServerHost,
    vehicle: EntityRef,
    spec: &Spec,
    dimension: &str,
) -> Vec<EntityRef> {
    let mut places = Vec::new();
    for p in vehicle.passengers(&*host).unwrap_or_default() {
        let seat = kind_id(&*host, p).as_deref() == Some(SEAT);
        if seat && places.len() < spec.seats.len() {
            places.push(p);
        } else {
            p.stop_riding(host);
            if seat {
                remove_seat(host, p);
            }
        }
    }
    let Some(at) = vehicle.position(&*host) else {
        return places;
    };
    while places.len() < spec.seats.len() {
        let nbt = Compound::from([
            ("NoAI".into(), Tag::Byte(1)),
            ("Silent".into(), Tag::Byte(1)),
            ("Invulnerable".into(), Tag::Byte(1)),
            ("PersistenceRequired".into(), Tag::Byte(1)),
        ]);
        let Some(seat) = host
            .summon(dimension, SEAT, at, nbt)
            .and_then(|id| host.entity(id))
        else {
            break;
        };
        seat.set_invisible(host, true);
        if !seat.start_riding(host, vehicle, true) {
            seat.discard(host);
            break;
        }
        places.push(seat);
    }
    places
}

/// A seat gone: whoever sat on it gets off first.
fn remove_seat(host: &mut dyn ServerHost, seat: EntityRef) {
    seat.eject_passengers(host);
    seat.discard(host);
}

/// The place `rider` sits in, if in a vehicle.
fn riding(host: &dyn ServerHost, rider: EntityRef) -> Option<Place> {
    let seat = rider.vehicle(host)?;
    if kind_id(host, seat).as_deref() != Some(SEAT) {
        return None;
    }
    let vehicle = seat.vehicle(host)?;
    let kind = kind_of(host, vehicle)?;
    let index = seats_of(host, vehicle)
        .iter()
        .position(|s| s.id() == seat.id())?;
    Some(Place {
        vehicle,
        seat,
        index,
        kind,
    })
}

/// A vehicle mob made into a vehicle: no AI, no gravity or collisions of
/// the game's (ours instead), never hurt, seen from farther. Done again
/// after each load: the game rebuilds the goals and saves neither
/// `noPhysics` nor the tracking range.
fn set_up(host: &mut dyn ServerHost, entity: EntityRef) {
    if let Some(mob) = host.mob(entity) {
        for goal in mob.goals(&*host).unwrap_or_default() {
            mob.remove_goal(host, goal.id);
        }
        for goal in mob.target_goals(&*host).unwrap_or_default() {
            mob.remove_target_goal(host, goal.id);
        }
        mob.set_persistence_required(host);
    }
    entity.set_no_physics(host, true);
    entity.set_no_gravity(host, true);
    entity.set_silent(host, true);
    entity.set_invulnerable(host, true);
    entity.set_tracking_range(host, Some(TRACKING));
}

/// Where a player standing near `p` would stand: feet on a block, nothing
/// in the way of their body.
fn standing_room(host: &dyn ServerHost, level: LevelRef, p: [f64; 3]) -> Option<[f64; 3]> {
    let r = 0.3;
    let below = [
        p[0] - r,
        p[1] - 1.0,
        p[2] - r,
        p[0] + r,
        p[1] + 0.01,
        p[2] + r,
    ];
    let floor = level
        .collision_boxes(host, below)?
        .iter()
        .map(|b| b[4])
        .filter(|top| *top <= p[1] + 0.01)
        .fold(None, |best: Option<f64>, top| {
            Some(best.map_or(top, |b| b.max(top)))
        })?;
    let body = [
        p[0] - r,
        floor + 0.01,
        p[2] - r,
        p[0] + r,
        floor + 1.8,
        p[2] + r,
    ];
    (level.has_collisions(host, body) == Some(false)).then_some([p[0], floor, p[2]])
}

/// How deep the water is, from the vehicle's bottom.
fn water_depth(host: &dyn ServerHost, entity: EntityRef) -> f64 {
    entity
        .fluid_heights(host)
        .unwrap_or_default()
        .iter()
        .filter(|(fluid, _)| fluid.ends_with("water"))
        .map(|(_, h)| *h)
        .fold(0.0, f64::max)
}

// ---- Entities, items ----

fn kind_id(host: &dyn ServerHost, entity: EntityRef) -> Option<String> {
    Some(entity.kind(host)?.id(host))
}

fn kind_of(host: &dyn ServerHost, entity: EntityRef) -> Option<Kind> {
    Kind::from_id(&kind_id(host, entity)?)
}

fn player_of(host: &mut dyn ServerHost, entity: EntityRef) -> Option<PlayerRef> {
    if kind_id(&*host, entity)? != "minecraft:player" {
        return None;
    }
    let uuid = entity.uuid(host)?;
    host.player(uuid)
}

fn vehicle_data(host: &mut dyn ServerHost, vehicle: EntityRef) -> Option<Vehicle> {
    STATE
        .get_existing(host, Holder::Entity(vehicle.id()))
        .ok()
        .flatten()
        .filter(|v| v.quality > 0)
}

pub fn custom_data(stack: &ItemStack) -> Option<Compound> {
    let patch = stack.components()?.as_nbt();
    match patch.get(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(data)) => Some(data.clone()),
        _ => None,
    }
}

fn with_data(mut stack: ItemStack, data: Compound) -> Option<ItemStack> {
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Compound(data))]);
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

/// The key a stack is, if it is one of ours that opens something.
pub fn key_of(stack: &ItemStack) -> Option<Key> {
    let key = items()?.key;
    if stack.item() != key {
        return None;
    }
    Key::from_nbt(&custom_data(stack)?)
}

pub fn key_stack(key: Key, count: u32) -> Option<ItemStack> {
    let stack = ItemStack::new(items()?.key, count)?;
    with_data(stack, key.to_nbt())
}

fn vehicle_stack(v: &Vehicle) -> Option<ItemStack> {
    let stack = ItemStack::new(items()?.vehicle(v.kind), 1)?;
    with_data(stack, v.item_data())
}

fn carries_key(host: &dyn ServerHost, player: PlayerRef, key: u64) -> bool {
    player
        .inventory(host)
        .unwrap_or_default()
        .iter()
        .any(|s| key_of(s).is_some_and(|k| k.key == key))
}

/// One of the stack in `hand` used up.
fn use_up(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) {
    let slot = match hand {
        Hand::Off => 40,
        _ => match player.selected_slot(&*host) {
            Some(s) => s as u32,
            None => return,
        },
    };
    let Some((_, stack)) = player
        .inventory_slots(&*host)
        .unwrap_or_default()
        .into_iter()
        .find(|(s, _)| *s == slot)
    else {
        return;
    };
    if let Err(e) = player.set_inventory_slot(host, slot, stack.shrink(1)) {
        log::warn!("vehicles: using up an item: {e:?}");
    }
}

/// The two keys a copy gives, when the crafting grid holds a key that
/// opens something and an iron ingot, nothing else.
pub fn key_copy(host: &dyn ServerHost, player: u128) -> Option<ItemStack> {
    let menu = host.player(player)?.container_menu(host)?;
    let table = menu.kind(host).flatten().as_deref() == Some("minecraft:crafting");
    let grid = if table { 1..=9 } else { 1..=4 };
    let iron = host.item_key(&mod_api::Identifier::parse("minecraft:iron_ingot").ok()?)?;
    let (mut key, mut ingots) = (None, 0);
    for slot in grid {
        let Some(stack) = menu.slot(host, slot).flatten() else {
            continue;
        };
        if stack.item() == iron {
            ingots += stack.count().min(1);
        } else if key.is_none() {
            key = Some(key_of(&stack)?);
        } else {
            return None;
        }
    }
    if ingots != 1 {
        return None;
    }
    key_stack(key?, 2)
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn bar(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.action_bar(host, Text::literal(line));
}

fn sound(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], id: &str, volume: f32) {
    let _ = level.play_sound(host, id, at, SoundSource::Neutral, volume, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitals() {
        assert_eq!(capitalize("la voiture"), "La voiture");
        assert_eq!(capitalize(""), "");
    }
}
