//! The client: the driver's keys sent to the server, the view turned with
//! the vehicle, the engines heard, the place or door looked at outlined and
//! a right click on it sent, the boost's gauge and flames, who sits where,
//! and what the renderer needs to draw the vehicles (their colour, lights,
//! wheels, doors, springs).
use crate::afoot::{Afoot, Near};
use crate::boost::Boost;
use crate::camera;
use crate::data::{self, Key, STATE, Vehicle};
use crate::doors;
use crate::far;
use crate::kind::{Kind, SEAT, TRACKING};
use crate::people::{self, Rider};
use crate::physics::{self, Controls};
use crate::proto::{self, Act};
use crate::ride::{self, Push, Sway};
use crate::seats::{self, Aim, Ray};
use crate::solid::Pose;
use crate::{items, quality};
use mod_api::{
    CameraEntity, CameraType, ClientHost, Corner, Corners, CrosshairTarget, DrawContext, EntityRef,
    Hand, Holder, ItemResource, ItemStack, LevelRef, LightCoords, LightLayer, ParticleKey,
    ParticleOptions, PayloadBytes, PayloadId, SetPlayerPoseEvent, SoundPlay, SoundRef, SoundSource,
    SoundState, Text, WorldDepth, WorldDrawContext, WorldLine, WorldQuad, WorldRenderView,
    WorldText,
};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub const ID: &str = "vehicles";
pub const HORN_KEY: &str = "horn";
pub const ENGINE_KEY: &str = "engine";
pub const BOOST_KEY: &str = "boost";

/// The flames and smoke of a boost, vanilla's.
pub static FLAME: OnceLock<ParticleKey> = OnceLock::new();
pub static SMOKE: OnceLock<ParticleKey> = OnceLock::new();

/// How far vehicles are followed (drawn, heard): as far as they are sent.
const NEAR: f64 = TRACKING;
/// How far an engine is heard.
const HEARD: f64 = 40.0;

/// Up to this many doors a vehicle.
pub const DOORS: usize = 8;

/// What a vehicle looks like this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub color: u32,
    /// Headlights and tail lights on.
    pub lit: bool,
    /// Brake lights on.
    pub brake: bool,
    /// The wheels' turn, in degrees, and how much they turned this tick.
    pub wheel: f32,
    pub wheel_step: f32,
    /// How far the front wheels are turned, in degrees, left above 0, this
    /// tick and the last.
    pub steer: f32,
    pub steer_before: f32,
    /// The body on its springs, this tick and the last.
    pub sway: Sway,
    pub sway_before: Sway,
    /// Flames at the exhaust.
    pub boost: bool,
    /// How open each door is, 0 to 1, this tick and the last.
    pub doors: [f32; DOORS],
    pub doors_before: [f32; DOORS],
}

impl Look {
    pub fn new(color: u8) -> Look {
        Look {
            color: data::color_rgb(color),
            lit: false,
            brake: false,
            wheel: 0.0,
            wheel_step: 0.0,
            steer: 0.0,
            steer_before: 0.0,
            sway: Sway::default(),
            sway_before: Sway::default(),
            boost: false,
            doors: [0.0; DOORS],
            doors_before: [0.0; DOORS],
        }
    }

    /// How far the front wheels are turned at `partial` of a tick.
    pub fn steer_at(&self, partial: f32) -> f32 {
        self.steer_before + (self.steer - self.steer_before) * partial
    }

    /// How open `door` is at `partial` of a tick, eased.
    pub fn door(&self, door: usize, partial: f32) -> f32 {
        let (a, b) = (self.doors_before[door], self.doors[door]);
        let t = a + (b - a) * partial;
        t * t * (3.0 - 2.0 * t)
    }
}

/// Read by the renderer, which has no host: only locked for a moment.
static LOOKS: Mutex<Option<HashMap<u32, Look>>> = Mutex::new(None);

fn looks() -> MutexGuard<'static, Option<HashMap<u32, Look>>> {
    LOOKS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn look(id: u32) -> Option<Look> {
    looks().as_ref()?.get(&id).copied()
}

/// What the client follows of a vehicle near it.
struct Seen {
    kind: Kind,
    pos: [f64; 3],
    yaw: f32,
    /// Where it was the tick before, to draw outlines between ticks.
    pos_before: [f64; 3],
    yaw_before: f32,
    look: Look,
    locked: bool,
    /// Its doors open, and its places taken (only kept up near the player).
    open: [bool; DOORS],
    taken: Vec<bool>,
    /// Ticks left of the lights flashing, after a lock or an unlock.
    flash: u32,
    engine: Option<(SoundRef, u8)>,
    /// Its speed along its heading, smoothed, and how fast it rose, a tick
    /// ago: what its body feels comes from them.
    speed: f64,
    rise: f64,
    /// Its boost as seen from here: when it last boosted.
    boost: Boost,
    /// The light where it stands, for `far.rs`.
    light: LightCoords,
}

impl Seen {
    /// Where it is at `partial` of a tick, as the game draws it.
    fn pos_at(&self, partial: f32) -> [f64; 3] {
        between(self.pos_before, self.pos, partial)
    }

    /// The way it faces at `partial` of a tick, as the game draws it.
    fn yaw_at(&self, partial: f32) -> f32 {
        yaw_between(self.yaw_before, self.yaw, partial)
    }
}

fn between(from: [f64; 3], to: [f64; 3], t: f32) -> [f64; 3] {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * f64::from(t))
}

/// The yaw at `t` of the way from `from` to `to` (degrees), turning the
/// short way round, as the game turns an entity between two ticks.
fn yaw_between(from: f32, to: f32, t: f32) -> f32 {
    (f64::from(from) + physics::wrap(f64::from(to - from)) * f64::from(t)) as f32
}

/// The place the local player sits in.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    vehicle: u32,
    index: usize,
    kind: Kind,
}

/// What is outlined: a box of a vehicle (its corners in its frame, in the
/// order of `doors::corners`) and its name.
struct Outline {
    vehicle: u32,
    corners: Option<[[f64; 3]; 8]>,
    label: String,
    color: u32,
}

#[derive(Default)]
pub struct Client {
    ticks: u64,
    seen: HashMap<u32, Seen>,
    place: Option<Place>,
    /// The place or door looked at, outside a vehicle, at the last frame:
    /// what a right click acts on. Its outline, and the tick it was seen.
    target: Option<(u32, Aim)>,
    aimed: Option<Outline>,
    aimed_at: u64,
    /// A place a number key asked for, outlined until a tick.
    asked: Option<(Outline, u64)>,
    /// The vehicle's yaw as the view last turned with it, a frame ago.
    turned: Option<(u32, f32)>,
    /// The view the player had before getting in, given back on getting out.
    view_before: Option<CameraType>,
    /// What was last sent, and when.
    sent: Option<(Controls, u64)>,
    /// The players in the vehicles seen: which, and their place.
    riders: HashMap<u32, (u32, usize)>,
    afoot: Afoot,
}

impl Client {
    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        self.ticks += 1;
        let Some(me) = host.local_player().map(|p| p.entity()) else {
            self.disconnected(&*host);
            return;
        };
        self.follow(host, me);
        let place = riding(&*host, me);
        if self
            .asked
            .as_ref()
            .is_some_and(|(_, until)| self.ticks >= *until)
        {
            self.asked = None;
        }
        if place != self.place {
            if let Some(p) = place {
                self.hint(host, p);
            }
            // Seated, the first person by default; F5 still changes it.
            match (self.place, place) {
                (None, Some(_)) => {
                    self.view_before = Some(host.camera_type());
                    host.set_camera_type(CameraType::FirstPerson);
                }
                (Some(_), None) => {
                    if let Some(view) = self.view_before.take() {
                        host.set_camera_type(view);
                    }
                }
                _ => {}
            }
            self.place = place;
            self.sent = None;
        }
        if place.is_some_and(|p| p.index == 0) {
            self.drive(host);
        } else {
            // Keys pressed away from the wheel (Ctrl to sprint) don't wait for it.
            for key in [HORN_KEY, ENGINE_KEY, BOOST_KEY] {
                while host.consume_click(ID, key) {}
            }
        }
    }

    /// The vehicles around: their looks for the renderer, their engines.
    fn follow(&mut self, host: &mut dyn ClientHost, me: EntityRef) {
        let (Some(level), Some(here)) = (me.level(&*host), me.position(&*host)) else {
            return;
        };
        let min = [here[0] - NEAR, here[1] - NEAR, here[2] - NEAR];
        let max = [here[0] + NEAR, here[1] + NEAR, here[2] + NEAR];
        let near = level.entities_in(&*host, min, max).unwrap_or_default();
        let mut found = HashMap::new();
        // The players, to see who sits in them; the window's own among them.
        let mut players = vec![me];
        for e in near {
            let Some(id) = kind_id(&*host, e) else {
                continue;
            };
            if id == "minecraft:player" && e.id() != me.id() {
                players.push(e);
            }
            let Some(kind) = Kind::from_id(&id) else {
                continue;
            };
            let (Some(pos), Some(rot)) = (e.position(&*host), e.rotation(&*host)) else {
                continue;
            };
            let id = e.id();
            let v = STATE
                .get_existing(host, Holder::Entity(id))
                .ok()
                .flatten()
                .unwrap_or_else(|| Vehicle::new(kind, 0, 0));
            let mut seen = self.seen.remove(&id).unwrap_or(Seen {
                kind,
                pos,
                yaw: rot[0],
                pos_before: pos,
                yaw_before: rot[0],
                look: Look::new(v.color),
                locked: v.locked,
                open: [false; DOORS],
                taken: Vec::new(),
                flash: 0,
                engine: None,
                speed: 0.0,
                rise: 0.0,
                boost: Boost::default(),
                light: LightCoords::FULL_BRIGHT,
            });
            let spec = kind.spec();
            let f = physics::forward(f64::from(rot[0]));
            let speed = (pos[0] - seen.pos[0]) * f[0] + (pos[2] - seen.pos[2]) * f[1];
            let turn = physics::wrap(f64::from(rot[0] - seen.yaw));
            if v.locked != seen.locked {
                seen.flash = 12;
                seen.locked = v.locked;
            }
            seen.flash = seen.flash.saturating_sub(1);
            seen.open = std::array::from_fn(|i| v.door_open(i));
            let step = ride::roll(speed, spec.wheel_radius);
            let steer = ride::steer(turn, speed, spec.handling.turn, seen.look.steer);
            // What the body feels, from its speed (smoothed: the game
            // moves it a little unevenly from tick to tick) and its rise.
            let smooth = (seen.speed + speed) / 2.0;
            let rise = pos[1] - seen.pos[1];
            let mut sway = seen.look.sway;
            sway.step(Push {
                ahead: (smooth - seen.speed) as f32,
                out: (turn.to_radians() * smooth) as f32,
                up: (rise - seen.rise) as f32,
            });
            seen.speed = smooth;
            seen.rise = rise;
            if v.boost && !seen.look.boost {
                seen.boost.started(self.ticks);
            } else if !v.boost && seen.look.boost {
                seen.boost.ended(self.ticks);
            }
            // Each door swings open or shut in about five ticks.
            let before = seen.look.doors;
            let mut doors = before;
            for (i, d) in doors.iter_mut().enumerate() {
                let target = if v.door_open(i) { 1.0 } else { 0.0 };
                *d += (target - *d).clamp(-0.2, 0.2);
            }
            seen.look = Look {
                color: data::color_rgb(v.color),
                lit: v.engine || (seen.flash / 3) % 2 == 1,
                brake: v.brake,
                wheel: (seen.look.wheel + step) % 360.0,
                wheel_step: step,
                steer,
                steer_before: seen.look.steer,
                sway,
                sway_before: seen.look.sway,
                boost: v.boost,
                doors,
                doors_before: before,
            };
            seen.pos_before = seen.pos;
            seen.yaw_before = seen.yaw;
            seen.pos = pos;
            seen.yaw = rot[0];
            seen.light = light_at(&*host, level, pos).unwrap_or(seen.light);
            let distance = ((pos[0] - here[0]).powi(2)
                + (pos[1] - here[1]).powi(2)
                + (pos[2] - here[2]).powi(2))
            .sqrt();
            if v.boost {
                flames(host, kind, pos, rot[0]);
            }
            let running = v.engine && distance < HEARD;
            seen.engine = engine_sound(&*host, seen.engine, running, kind, speed, pos);
            found.insert(id, seen);
        }
        for (_, gone) in self.seen.drain() {
            if let Some((sound, _)) = gone.engine {
                sound.fade(&*host, 0.0, 6);
            }
        }
        *looks() = Some(found.iter().map(|(id, s)| (*id, s.look)).collect());
        // Who sits where, in the vehicles near enough to be clicked.
        for (id, seen) in found.iter_mut() {
            let away: f64 = (0..3).map(|i| (seen.pos[i] - here[i]).powi(2)).sum();
            seen.taken = if away < 16.0 * 16.0 {
                taken(&*host, *id, seen)
            } else {
                Vec::new()
            };
        }
        self.seen = found;
        self.riders = self.seated(&*host, &players);
    }

    /// The players sitting in the vehicles seen, and where.
    fn seated(&self, host: &dyn ClientHost, players: &[EntityRef]) -> HashMap<u32, (u32, usize)> {
        let mut out = HashMap::new();
        for p in players {
            let Some(seat) = p.vehicle(host) else {
                continue;
            };
            let Some(vehicle) = seat.vehicle(host) else {
                continue;
            };
            let Some(seen) = self.seen.get(&vehicle.id()) else {
                continue;
            };
            if kind_id(host, seat).as_deref() != Some(SEAT) {
                continue;
            }
            let Some(i) = place_of(host, seat, seen.pos, seen.yaw, seen.kind) else {
                continue;
            };
            out.insert(p.id(), (vehicle.id(), i));
        }
        out
    }

    /// Someone seated, as they are drawn this frame.
    pub fn pose_rider(&self, host: &dyn ClientHost, event: &mut SetPlayerPoseEvent<'_>) {
        let drawn = event.player;
        let Some(&(vehicle, place)) = self.riders.get(&drawn.id) else {
            return;
        };
        let (Some(seen), Some(entity)) = (self.seen.get(&vehicle), host.entity(drawn.id)) else {
            return;
        };
        let (Some(at), Some(before)) = (entity.position(host), entity.previous_position(host))
        else {
            return;
        };
        let partial = drawn.partial;
        let look = &seen.look;
        let rider = Rider {
            spec: seen.kind.spec(),
            place,
            vehicle: Pose {
                pos: seen.pos_at(partial),
                yaw: f64::from(seen.yaw_at(partial)),
            },
            sway: look.sway_before.lerp(look.sway, partial),
            wheel: look.steer_at(partial) * ride::STEERING_RATIO,
            at: between(before, at, partial),
            body: f64::from(drawn.body_yaw),
            look: [
                f64::from(drawn.body_yaw + drawn.head_yaw),
                f64::from(drawn.pitch),
            ],
            holding: [Hand::Main, Hand::Off]
                .into_iter()
                .any(|hand| hand_item(host, entity, hand).is_some()),
        };
        if let Err(e) = people::pose(&rider, event.pose) {
            log::warn!("vehicles: posing someone seated: {e:?}");
        }
    }

    /// The player on foot among the vehicles, after its own move of the tick.
    /// `seen` still has them where they were a tick ago.
    pub fn walk(&mut self, host: &mut dyn ClientHost, me: EntityRef) {
        let Some(at) = me.position(&*host) else {
            return;
        };
        let near: Vec<Near> = self
            .seen
            .iter()
            .filter(|(_, s)| {
                let reach = s.kind.spec().body.length + 3.0;
                (0..3).all(|i| (s.pos[i] - at[i]).abs() < reach)
            })
            .map(|(id, s)| Near {
                id: *id,
                kind: s.kind,
                before: Pose {
                    pos: s.pos,
                    yaw: f64::from(s.yaw),
                },
            })
            .collect();
        self.afoot.step(host, me, &near);
    }

    /// The view turns with the vehicle, as in a boat: each frame, by as much
    /// as the vehicle turned since the last one, at the frame's `partial`
    /// tick, as the game draws it. Turned once a tick, the view would jump
    /// from tick to tick while the vehicle turns smoothly.
    pub fn turn_view(&mut self, host: &mut dyn ClientHost, partial: f32) {
        let Some((vehicle, yaw)) = self
            .place
            .and_then(|p| Some((p.vehicle, self.seen.get(&p.vehicle)?.yaw_at(partial))))
        else {
            self.turned = None;
            return;
        };
        if let Some((last_vehicle, last)) = self.turned
            && last_vehicle == vehicle
        {
            let delta = physics::wrap(f64::from(yaw - last)) as f32;
            if delta != 0.0
                && let Some([my_yaw, pitch]) = host
                    .local_player()
                    .and_then(|p| p.entity().rotation(&*host))
            {
                let _ = host.set_local_rotation(my_yaw + delta, pitch);
            }
        }
        self.turned = Some((vehicle, yaw));
    }

    /// The driver's pedals and wheel, and the horn and engine keys.
    fn drive(&mut self, host: &mut dyn ClientHost) {
        let down = |name: &str| host.mapping(name).ok().flatten().is_some_and(|m| m.down);
        let controls = Controls {
            forward: down("key.forward"),
            back: down("key.back"),
            left: down("key.left"),
            right: down("key.right"),
            brake: down("key.jump"),
        };
        let stale = self
            .sent
            .is_none_or(|(c, at)| c != controls || self.ticks - at >= 20);
        if stale {
            send(host, proto::INPUT, proto::write_input(controls));
            self.sent = Some((controls, self.ticks));
        }
        if host.consume_click(ID, HORN_KEY) {
            send(host, proto::ACT, proto::write_act(Act::Horn));
        }
        if host.consume_click(ID, ENGINE_KEY) {
            send(host, proto::ACT, proto::write_act(Act::Engine));
        }
        if host.consume_click(ID, BOOST_KEY) {
            send(host, proto::ACT, proto::write_act(Act::Boost));
        }
    }

    /// The boost's gauge, at the wheel: full and ready, burning, or charging.
    pub fn hud(&self, draw: &mut dyn DrawContext, corners: &mut Corners) {
        let Some(place) = self.place.filter(|p| p.index == 0) else {
            return;
        };
        let Some(seen) = self.seen.get(&place.vehicle) else {
            return;
        };
        let (width, height) = (96.0, 14.0);
        let (x, y) = corners.place(Corner::BottomRight, width, height);
        draw.fill([x, y, width, height], 0x7800_0000);
        draw.text("Boost", [x + 3.0, y + 3.0], 0xffff_ffff, true);
        let bar = [x + 34.0, y + 5.0, 58.0, 4.0];
        draw.fill(bar, 0xff30_3030);
        let (full, color) = if seen.look.boost {
            (1.0, 0xffff_e060)
        } else {
            let charge = seen.boost.charge(self.ticks);
            let color = if charge >= 1.0 {
                0xffff_8a1c
            } else {
                0xff6a_9bd8
            };
            (charge, color)
        };
        draw.fill([bar[0], bar[1], bar[2] * full, bar[3]], color);
    }

    /// The camera's distance from the eyes behind or in front of the
    /// vehicle the player sits in (`camera.rs`); None elsewhere.
    pub fn camera_distance(&self, partial: f32, mirrored: bool, me: &CameraEntity) -> Option<f32> {
        let place = self.place?;
        let seen = self.seen.get(&place.vehicle)?;
        let spec = place.kind.spec();
        let t = f64::from(partial);
        let mut middle = seen.pos_at(partial);
        middle[1] += spec.body.height / 2.0;
        let mut eye: [f64; 3] =
            std::array::from_fn(|i| me.previous[i] + (me.position[i] - me.previous[i]) * t);
        eye[1] += f64::from(me.eye_height);
        let ahead = camera::look(me.view_y_rot(partial), me.view_x_rot(partial));
        let out = if mirrored { ahead } else { ahead.map(|c| -c) };
        Some(camera::distance(eye, out, middle, camera::reach(spec)) as f32)
    }

    /// A number key, seated: that place, outlined a moment. True when it
    /// was ours (then the game doesn't act on it).
    pub fn key(&mut self, host: &mut dyn ClientHost, mapping: &str, pressed: bool) -> bool {
        let Some(place) = self.place else {
            return false;
        };
        let Some(n) = mapping
            .strip_prefix("key.hotbar.")
            .and_then(|n| n.parse::<usize>().ok())
        else {
            return false;
        };
        // Seated, the number keys are the places' and never the hotbar's,
        // even those past the last place (the mouse wheel still picks).
        if n == 0 || n > 9 {
            return false;
        }
        if pressed && n <= place.kind.spec().seats.len() {
            send(host, proto::ACT, proto::write_act(Act::Seat(n as u8 - 1)));
            let spec = place.kind.spec();
            let taken = n - 1 != place.index
                && self
                    .seen
                    .get(&place.vehicle)
                    .is_some_and(|seen| taken(&*host, place.vehicle, seen)[n - 1]);
            let outline = Outline {
                vehicle: place.vehicle,
                corners: Some(doors::corners(&seats::seat_area(spec.seats[n - 1]))),
                label: if taken {
                    format!("{} (prise)", seats::label(spec, n - 1))
                } else {
                    seats::label(spec, n - 1)
                },
                color: if taken { TAKEN } else { FREE },
            };
            self.asked = Some((outline, self.ticks + 30));
        }
        true
    }

    /// A right click (`press`), or the use key held: true when it is ours,
    /// then the game does nothing with it. Seated, it opens or shuts one's
    /// door; outside, it acts on the door or place outlined. The key and
    /// dyes in hand are left to the game (the server locks, starts the
    /// engine, paints), and so is what is used over time seated (food...).
    pub fn use_key(&mut self, host: &mut dyn ClientHost, press: bool) -> bool {
        let Some(me) = host.local_player().map(|p| p.entity()) else {
            return false;
        };
        if me.spectator(&*host) == Some(true) || held_for_the_game(&*host, me) {
            return false;
        }
        if self.place.is_some() {
            let used = [Hand::Main, Hand::Off].into_iter().any(|hand| {
                hand_item(&*host, me, hand).is_some_and(|stack| {
                    ItemResource::of(&stack)
                        .use_duration(&*host)
                        .is_some_and(|ticks| ticks > 0)
                })
            });
            if used {
                return false;
            }
            if press {
                send(host, proto::ACT, proto::write_act(Act::OwnDoor));
            }
            return true;
        }
        // What the last frame showed; worked out again if none was drawn.
        let target = if self.aimed_at + 2 >= self.ticks {
            self.target
        } else {
            let eye = me.eye_position(&*host);
            eye.and_then(|eye| self.look_at(&*host, me, eye, 1.0))
                .map(|(id, aim, _)| (id, aim))
        };
        let Some((vehicle, aim)) = target else {
            return false;
        };
        if press {
            let act = match aim {
                Aim::Door(door) => Some(Act::Door {
                    vehicle,
                    door: door as u8,
                }),
                Aim::Seat(place) => Some(Act::SitIn {
                    vehicle,
                    place: place as u8,
                }),
                Aim::Taken(_) | Aim::Body => None,
            };
            if let Some(act) = act {
                send(host, proto::ACT, proto::write_act(act));
            }
        }
        true
    }

    /// The vehicle, the door or place and how far, that the player at
    /// `eye` looks at, outside a vehicle, with the vehicles where they are
    /// at `partial` of a tick: the first one along the look, unless a
    /// block or another entity the game aims at comes before it.
    fn look_at(
        &self,
        host: &dyn ClientHost,
        me: EntityRef,
        eye: [f64; 3],
        partial: f32,
    ) -> Option<(u32, Aim, f64)> {
        if self.place.is_some() || me.vehicle(host).is_some() {
            return None;
        }
        let look = me.rotation(host)?;
        let sneaking = me.is_shift_key_down(host) == Some(true);
        let mut first: Option<(u32, Aim, f64)> = None;
        for (id, seen) in &self.seen {
            let at = seen.pos_at(partial);
            let away: f64 = (0..3).map(|i| (at[i] - eye[i]).powi(2)).sum();
            let r = seats::REACH + seen.kind.spec().body.length;
            if away > r * r {
                continue;
            }
            let ray = Ray::of_look(eye, look, at, f64::from(seen.yaw_at(partial)));
            let spec = seen.kind.spec();
            if let Some((aim, t)) = seats::aim(spec, &seen.taken, &seen.open, &ray, sneaking)
                && first.is_none_or(|(_, _, best)| t < best)
            {
                first = Some((*id, aim, t));
            }
        }
        let (_, _, t) = first?;
        let nearer = |point: [f64; 3]| {
            let d: f64 = (0..3).map(|i| (point[i] - eye[i]).powi(2)).sum();
            d.sqrt() < t
        };
        match host.crosshair_target() {
            Some(CrosshairTarget::Block { hit, .. }) if nearer(hit.point) => None,
            Some(CrosshairTarget::Entity { entity, point })
                if nearer(point) && !kind_id(host, entity).is_some_and(|k| crate::ours(&k)) =>
            {
                None
            }
            _ => first,
        }
    }

    /// The outline of `aim` on `vehicle`, its doors drawn where they are at
    /// `partial` of a tick.
    fn outline_of(&self, vehicle: u32, aim: Aim, partial: f32) -> Option<Outline> {
        let seen = self.seen.get(&vehicle)?;
        let spec = seen.kind.spec();
        let seat = |i: usize| Some(doors::corners(&seats::seat_area(spec.seats[i])));
        let door = |i: usize| {
            let area = spec.doors[i].area;
            let open = seen.look.door(i, partial);
            let shape = &spec.shape.doors[i];
            if open < 0.01 || i + 1 == spec.doors.len() {
                return Some(doors::corners(&area));
            }
            let panel = doors::corners(&doors::panel(shape));
            Some(panel.map(|c| doors::to_open(shape, open, c)))
        };
        let (corners, label, color) = match aim {
            Aim::Door(i) if seen.locked => (door(i), "Verrouillé".to_owned(), LOCKED),
            _ if seen.locked => (None, "Verrouillé".to_owned(), LOCKED),
            Aim::Seat(i) => (seat(i), seats::label(spec, i), FREE),
            Aim::Taken(i) => (seat(i), format!("{} (prise)", seats::label(spec, i)), TAKEN),
            Aim::Door(i) => {
                let what = match (seen.open[i], i + 1 == spec.doors.len()) {
                    (false, _) => " · Ouvrir",
                    (true, false) => " · Fermer",
                    (true, true) => "",
                };
                (door(i), format!("{}{what}", spec.doors[i].name), FREE)
            }
            Aim::Body => return None,
        };
        Some(Outline {
            vehicle,
            corners,
            label,
            color,
        })
    }

    /// The vehicles the game left out this frame, then the outline of the
    /// place or door looked at (worked out again each frame, with the look
    /// as it is drawn), or asked for, with its name above.
    pub fn draw(
        &mut self,
        host: &dyn ClientHost,
        view: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
    ) {
        let drawn = far::take_drawn();
        let mut left_out = Vec::new();
        for (id, seen) in &self.seen {
            if drawn.contains(id) {
                continue;
            }
            let at = seen.pos_at(view.partial_tick);
            let away: f64 = (0..3).map(|i| (at[i] - view.camera[i]).powi(2)).sum();
            if away > far::FAR * far::FAR {
                continue;
            }
            left_out.push(far::Far {
                kind: seen.kind,
                at,
                yaw: seen.yaw_at(view.partial_tick),
                look: seen.look,
                light: seen.light,
                partial: view.partial_tick,
            });
        }
        far::draw(&left_out, draw);
        self.aim(host, view);
        self.outline(view, draw);
    }

    /// What the player looks at this frame, from where the view is in the
    /// first person (the eyes as drawn), else from their eyes.
    fn aim(&mut self, host: &dyn ClientHost, view: &WorldRenderView) {
        let me = host.local_player().map(|p| p.entity());
        let partial = view.partial_tick;
        let target = me
            .filter(|me| !held_for_the_game(host, *me))
            .and_then(|me| {
                let eye = match host.camera_type() {
                    CameraType::FirstPerson => Some(view.camera),
                    _ => me.eye_position(host),
                }?;
                self.look_at(host, me, eye, partial)
            });
        self.target = target.map(|(id, aim, _)| (id, aim));
        self.aimed = self
            .target
            .and_then(|(id, aim)| self.outline_of(id, aim, partial));
        self.aimed_at = self.ticks;
    }

    fn outline(&self, view: &WorldRenderView, draw: &mut dyn WorldDrawContext) {
        let asked = self.asked.as_ref().map(|(o, _)| o);
        let Some(outline) = asked.or(self.aimed.as_ref()) else {
            return;
        };
        let Some(seen) = self.seen.get(&outline.vehicle) else {
            return;
        };
        let at = seen.pos_at(view.partial_tick);
        let yaw = f64::from(seen.yaw_at(view.partial_tick));
        let world = |p: [f64; 3]| {
            let o = seats::to_world(p, yaw);
            [at[0] + o[0], at[1] + o[1], at[2] + o[2]]
        };
        let top = match outline.corners {
            Some(local) => {
                let corner = local.map(world);
                let lines: Vec<WorldLine> = EDGES
                    .iter()
                    .map(|(a, b)| {
                        WorldLine::new(
                            corner[*a],
                            corner[*b],
                            outline.color,
                            3.0,
                            WorldDepth::ThroughWalls,
                        )
                    })
                    .collect();
                let _ = draw.lines(&lines);
                // Its faces filled in lightly, both ways round.
                let fill = (outline.color & 0x00FF_FFFF) | 0x3000_0000;
                let quads: Vec<WorldQuad> = FACES
                    .iter()
                    .flat_map(|f| {
                        let [a, b, c, d] = f.map(|i| corner[i]);
                        [
                            WorldQuad::new([a, b, c, d], fill, WorldDepth::Tested),
                            WorldQuad::new([d, c, b, a], fill, WorldDepth::Tested),
                        ]
                    })
                    .collect();
                let _ = draw.quads(&quads);
                let top = local.iter().fold([0.0, f64::MIN, 0.0], |acc, c| {
                    [acc[0] + c[0] / 8.0, acc[1].max(c[1]), acc[2] + c[2] / 8.0]
                });
                world([top[0], top[1] + 0.25, top[2]])
            }
            None => world([0.0, seen.kind.spec().body.height + 0.4, 0.0]),
        };
        let text = WorldText::new(
            top,
            outline.label.clone(),
            outline.color | 0xFF00_0000,
            WorldDepth::ThroughWalls,
        )
        .scale(0.5)
        .background();
        let _ = draw.text(&text);
    }

    /// On getting in: the vehicle, its quality, the place and the keys.
    fn hint(&self, host: &mut dyn ClientHost, place: Place) {
        let v = STATE
            .get_existing(host, Holder::Entity(place.vehicle))
            .ok()
            .flatten();
        let spec = place.kind.spec();
        let mut line = Text::literal(match v {
            Some(v) => format!("{} ", v.title()),
            None => format!("{} ", spec.name),
        });
        if let Some(v) = v.filter(|v| v.quality > 0) {
            let mut stars = Text::literal(quality::stars(v.quality));
            stars.style.color = Some(quality::color(v.quality).to_owned());
            line.children.push(stars);
        }
        let n = spec.seats.len();
        let mut rest = format!(
            " · place {} · 1-{n} : changer · clic droit : porte · Maj : descendre",
            seats::label(spec, place.index)
        );
        if place.index == 0 {
            rest += &format!(
                " · {} : moteur · {} : klaxon · {} : boost",
                key_name(&*host, ENGINE_KEY),
                key_name(&*host, HORN_KEY),
                key_name(&*host, BOOST_KEY)
            );
        }
        line.children.push(Text::literal(rest));
        let _ = host.show_action_bar(line);
    }

    pub fn disconnected(&mut self, host: &dyn ClientHost) {
        for (_, seen) in self.seen.drain() {
            if let Some((sound, _)) = seen.engine {
                sound.stop(host);
            }
        }
        *looks() = None;
        self.riders.clear();
        self.afoot.left_the_world();
        self.place = None;
        self.target = None;
        self.aimed = None;
        self.asked = None;
        self.turned = None;
        self.view_before = None;
        self.sent = None;
    }
}

/// The engine's hum, its pitch rising with the speed in five steps (a
/// playing sound's pitch can't change): each step crossfades into the next.
fn engine_sound(
    host: &dyn ClientHost,
    playing: Option<(SoundRef, u8)>,
    running: bool,
    kind: Kind,
    speed: f64,
    at: [f64; 3],
) -> Option<(SoundRef, u8)> {
    if !running {
        if let Some((sound, _)) = playing {
            sound.fade(host, 0.0, 6);
        }
        return None;
    }
    let spec = kind.spec();
    let gear = ((speed.abs() / spec.handling.max_speed * 4.0).round() as u8).min(4);
    if let Some((sound, was)) = playing {
        let alive = sound.state(host).is_some_and(|s| s != SoundState::Stopped);
        if alive && was == gear {
            sound.set_position(host, at);
            return Some((sound, gear));
        }
        sound.fade(host, 0.0, 4);
    }
    let play = SoundPlay::at("vehicles:engine", SoundSource::Neutral, at)
        .with_volume(0.3)
        .with_pitch(spec.engine_pitch * (0.85 + 0.17 * f32::from(gear)))
        .looping(0);
    let sound = host.play_local_sound(&play, 0)?;
    sound.fade(host, 1.2, 4);
    Some((sound, gear))
}

/// Flames and smoke out of the exhaust, under the back on the right, blown
/// back: a tick's worth.
fn flames(host: &mut dyn ClientHost, kind: Kind, pos: [f64; 3], yaw: f32) {
    let (Some(flame), Some(smoke)) = (FLAME.get(), SMOKE.get()) else {
        return;
    };
    let body = kind.spec().body;
    let yaw = f64::from(yaw);
    let pipe = seats::to_world([-body.width / 4.0, 0.35, -body.length / 2.0 - 0.1], yaw);
    let at = [pos[0] + pipe[0], pos[1] + pipe[1], pos[2] + pipe[2]];
    let back = seats::to_world([0.0, 0.02, -0.12], yaw);
    for (key, n) in [(flame, 2), (smoke, 1)] {
        for i in 0..n {
            let spread = 0.03 * f64::from(i);
            let velocity = [back[0] + spread, back[1], back[2] - spread];
            host.add_particle(&ParticleOptions::simple(*key), at, velocity);
        }
    }
}

/// The block and sky light a little above `pos`.
fn light_at(host: &dyn ClientHost, level: LevelRef, pos: [f64; 3]) -> Option<LightCoords> {
    let at = [pos[0].floor(), pos[1].floor() + 1.0, pos[2].floor()].map(|c| c as i32);
    let block = level.brightness(host, LightLayer::Block, at)?;
    let sky = level.brightness(host, LightLayer::Sky, at)?;
    LightCoords::new(block.clamp(0, 15) as u8, sky.clamp(0, 15) as u8)
}

/// Outline colours: a free place or a door, a taken place, a locked
/// vehicle. Bright, to be seen on any paint.
const FREE: u32 = 0xFF_FF_E0_30;
const TAKEN: u32 = 0xFF_FF_90_30;
const LOCKED: u32 = 0xFF_FF_40_40;

/// A box's edges and faces, by the corners of `doors::corners`.
const EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];
const FACES: [[usize; 4]; 6] = [
    [0, 1, 3, 2],
    [4, 6, 7, 5],
    [0, 4, 5, 1],
    [2, 3, 7, 6],
    [0, 2, 6, 4],
    [1, 5, 7, 3],
];

/// Which places of `vehicle` (seen as `seen`) someone sits in: the client
/// has the seats and who rides them, not the order the server keeps, so
/// each seat is known by where it is.
fn taken(host: &dyn ClientHost, vehicle: u32, seen: &Seen) -> Vec<bool> {
    let spec = seen.kind.spec();
    let mut taken = vec![false; spec.seats.len()];
    let Some(level) = host.entity(vehicle).and_then(|v| v.level(host)) else {
        return taken;
    };
    let r = spec.body.length;
    let p = seen.pos;
    let near = level
        .entities_in(
            host,
            [p[0] - r, p[1] - 1.0, p[2] - r],
            [p[0] + r, p[1] + 4.0, p[2] + r],
        )
        .unwrap_or_default();
    for e in near {
        let Some(seat) = e
            .vehicle(host)
            .filter(|s| kind_id(host, *s).as_deref() == Some(SEAT))
        else {
            continue;
        };
        if seat.vehicle(host).map(|v| v.id()) != Some(vehicle) {
            continue;
        }
        if let Some(i) = place_of(host, seat, p, seen.yaw, seen.kind) {
            taken[i] = true;
        }
    }
    taken
}

fn hand_item(host: &dyn ClientHost, me: EntityRef, hand: Hand) -> Option<ItemStack> {
    host.living(me)?.hand_item(host, hand)
}

/// Whether the main hand holds a key or a dye, whose click on a vehicle
/// the server takes from the game (lock, engine, paint).
fn held_for_the_game(host: &dyn ClientHost, me: EntityRef) -> bool {
    let Some(stack) = hand_item(host, me, Hand::Main) else {
        return false;
    };
    items().is_some_and(|i| stack.item() == i.key) || data::dye(&stack.item().id(host)).is_some()
}

/// The place `me` sits in, if in a vehicle.
fn riding(host: &dyn ClientHost, me: EntityRef) -> Option<Place> {
    let seat = me.vehicle(host)?;
    if kind_id(host, seat)? != SEAT {
        return None;
    }
    let vehicle = seat.vehicle(host)?;
    let kind = Kind::from_id(&kind_id(host, vehicle)?)?;
    let at = vehicle.position(host)?;
    let yaw = vehicle.rotation(host)?[0];
    Some(Place {
        vehicle: vehicle.id(),
        index: place_of(host, seat, at, yaw, kind)?,
        kind,
    })
}

/// Which place a seat is, from where it sits on its vehicle at `at`
/// facing `yaw` (the client doesn't know the order the seats ride in).
fn place_of(
    host: &dyn ClientHost,
    seat: EntityRef,
    at: [f64; 3],
    yaw: f32,
    kind: Kind,
) -> Option<usize> {
    let p = seat.position(host)?;
    let local = seats::to_local([p[0] - at[0], p[1] - at[1], p[2] - at[2]], f64::from(yaw));
    seats::index_at(kind.spec(), local)
}

fn kind_id(host: &dyn ClientHost, entity: EntityRef) -> Option<String> {
    Some(entity.kind(host)?.id(host))
}

pub fn send(host: &mut dyn ClientHost, id: &str, bytes: Vec<u8>) {
    if let Err(e) = host.send_payload_to_server(&PayloadId(id.into()), PayloadBytes(bytes)) {
        log::warn!("vehicles: sending {id}: {e:?}");
    }
}

/// The key a mapping of ours is on, as shown: `I`, `H`.
fn key_name(host: &dyn ClientHost, mapping: &str) -> String {
    let key = host
        .mod_key(ID, mapping)
        .map(|(k, _)| k)
        .unwrap_or_default();
    key_label(&key)
}

/// `key.keyboard.h` as `H`, `key.keyboard.left.control` as `Ctrl gauche`.
pub fn key_label(key: &str) -> String {
    let name = key
        .strip_prefix("key.keyboard.")
        .or_else(|| key.strip_prefix("key.mouse."))
        .unwrap_or(key);
    let words: Vec<&str> = name.split('.').collect();
    let (side, key) = match words.as_slice() {
        ["left", key] => (" gauche", *key),
        ["right", key] => (" droit", *key),
        _ => ("", name),
    };
    let key = match key {
        "control" => "Ctrl".to_owned(),
        "shift" => "Maj".to_owned(),
        "alt" => "Alt".to_owned(),
        "space" => "Espace".to_owned(),
        _ => return name.replace('.', " ").to_uppercase(),
    };
    key + side
}

/// The vehicles' and keys' tooltips.
pub fn tooltip(stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    let Some(items) = items() else {
        return;
    };
    let data = crate::server::custom_data(stack);
    let line = |text: &str, color: &str| {
        let mut line = Text::literal(text);
        line.style.color = Some(color.to_owned());
        (line, u32::MAX)
    };
    if stack.item() == items.key {
        match data.as_ref().and_then(Key::from_nbt) {
            Some(key) => {
                lines.push(line(&format!("Ouvre : {}", key.describe()), "gray"));
                lines.push(line("Clic droit : verrouille, déverrouille", "dark_gray"));
                lines.push(line("Au volant, clic droit : moteur", "dark_gray"));
                lines.push(line("Copie : clé + lingot de fer", "dark_gray"));
            }
            None => lines.push(line("N'ouvre rien", "dark_gray")),
        }
        return;
    }
    let Some(kind) = items.kind_of(stack.item()) else {
        return;
    };
    match data.as_ref().and_then(|d| Vehicle::from_item(kind, d)) {
        Some(v) => {
            lines.push(line(&quality::stars(v.quality), quality::color(v.quality)));
            lines.push(line(&v.key().describe(), "gray"));
        }
        None => lines.push(line("Qualité révélée à la première pose", "gray")),
    }
    let places = format!("{} places, tout-terrain", kind.spec().seats.len());
    lines.push(line(&places, "dark_gray"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_labels() {
        assert_eq!(key_label("key.keyboard.h"), "H");
        assert_eq!(key_label("key.keyboard.left.alt"), "Alt gauche");
        assert_eq!(key_label("key.keyboard.left.control"), "Ctrl gauche");
        assert_eq!(key_label("key.keyboard.right.shift"), "Maj droit");
        assert_eq!(key_label("key.keyboard.page.up"), "PAGE UP");
        assert_eq!(key_label("key.mouse.4"), "4");
    }

    fn same_angle(a: f32, b: f32) -> bool {
        physics::wrap(f64::from(a - b)).abs() < 1e-3
    }

    #[test]
    fn yaws_between_ticks() {
        assert_eq!(yaw_between(10.0, 30.0, 0.0), 10.0);
        assert_eq!(yaw_between(10.0, 30.0, 1.0), 30.0);
        assert_eq!(yaw_between(10.0, 30.0, 0.25), 15.0);
        // The short way round, across 180 and from either side.
        assert!(same_angle(yaw_between(170.0, -170.0, 0.5), 180.0));
        assert!(same_angle(yaw_between(170.0, -170.0, 1.0), -170.0));
        assert!(same_angle(yaw_between(-170.0, 170.0, 0.25), -175.0));
        // The game keeps a mob's yaw going past 360.
        assert!(same_angle(yaw_between(350.0, 370.0, 0.5), 0.0));
        assert!(same_angle(yaw_between(-10.0, 730.0, 0.5), 0.0));
    }

    fn seen(yaw_before: f32, yaw: f32) -> Seen {
        Seen {
            kind: Kind::Car,
            pos: [2.0, 65.0, -4.0],
            yaw,
            pos_before: [0.0, 64.0, -4.0],
            yaw_before,
            look: Look::new(0),
            locked: false,
            open: [false; DOORS],
            taken: Vec::new(),
            flash: 0,
            engine: None,
            speed: 0.0,
            rise: 0.0,
            boost: Boost::default(),
            light: LightCoords::FULL_BRIGHT,
        }
    }

    #[test]
    fn a_vehicle_between_ticks() {
        let s = seen(170.0, -170.0);
        assert_eq!(s.pos_at(0.0), [0.0, 64.0, -4.0]);
        assert_eq!(s.pos_at(1.0), [2.0, 65.0, -4.0]);
        assert_eq!(s.pos_at(0.5), [1.0, 64.5, -4.0]);
        assert_eq!(s.yaw_at(0.0), 170.0);
        assert!(same_angle(s.yaw_at(1.0), -170.0));
        let mut look = Look::new(0);
        look.steer_before = -10.0;
        look.steer = 20.0;
        assert_eq!(look.steer_at(0.0), -10.0);
        assert_eq!(look.steer_at(1.0), 20.0);
        assert_eq!(look.steer_at(0.5), 5.0);
    }

    /// Turned a little each frame, the view turns as far as the vehicle,
    /// across ticks and across 180, never by more in a frame than the
    /// vehicle turned in that time.
    #[test]
    fn the_view_turns_with_the_vehicle_frame_by_frame() {
        let ticks = [150.0, 165.0, 179.0, -167.0, -152.0, -152.0];
        let mut view = 0.0f32;
        let mut last = ticks[0];
        for pair in ticks.windows(2) {
            let s = seen(pair[0], pair[1]);
            let turn = physics::wrap(f64::from(pair[1] - pair[0])) as f32;
            // Frames at uneven partial ticks, the last of them at the tick.
            for partial in [0.0, 0.2, 0.45, 0.5, 0.9, 1.0] {
                let yaw = s.yaw_at(partial);
                let delta = physics::wrap(f64::from(yaw - last)) as f32;
                assert!(
                    delta.abs() <= turn.abs() * 0.55 + 1e-3,
                    "{pair:?} {partial}"
                );
                view += delta;
                last = yaw;
            }
        }
        assert!((view - 58.0).abs() < 1e-3, "{view}");
    }
}
