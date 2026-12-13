//! The client: the driver's keys sent to the server, the view turned with
//! the vehicle, the engines heard, and what the renderer needs to draw the
//! vehicles (their colour, lights, wheels).
use crate::data::{self, Key, STATE, Vehicle};
use crate::kind::{Kind, SEAT};
use crate::physics::{self, Controls};
use crate::proto::{self, Act};
use crate::{items, quality, seats};
use mod_api::{
    ClientHost, EntityRef, Holder, ItemStack, PayloadBytes, PayloadId, SoundPlay, SoundRef,
    SoundSource, SoundState, Text,
};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

pub const ID: &str = "vehicles";
pub const HORN_KEY: &str = "horn";
pub const ENGINE_KEY: &str = "engine";

/// How far vehicles are followed (drawn, heard).
const NEAR: f64 = 96.0;
/// How far an engine is heard.
const HEARD: f64 = 40.0;

/// What a vehicle looks like this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub color: u32,
    pub lit: bool,
    /// The wheels' turn, in degrees, and how much they turned this tick.
    pub wheel: f32,
    pub wheel_step: f32,
    /// How far the front wheels are turned, in degrees, left above 0.
    pub steer: f32,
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
    pos: [f64; 3],
    yaw: f32,
    look: Look,
    locked: bool,
    /// Ticks left of the lights flashing, after a lock or an unlock.
    flash: u32,
    engine: Option<(SoundRef, u8)>,
}

/// The place the local player sits in.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    vehicle: u32,
    index: usize,
    kind: Kind,
}

#[derive(Default)]
pub struct Client {
    ticks: u64,
    seen: HashMap<u32, Seen>,
    place: Option<Place>,
    /// The vehicle's yaw last tick, to turn the view with it.
    turned: Option<(u32, f32)>,
    /// What was last sent, and when.
    sent: Option<(Controls, u64)>,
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
        if place != self.place {
            if let Some(p) = place {
                self.hint(host, p);
            }
            self.place = place;
            self.sent = None;
        }
        let Some(place) = place else {
            self.turned = None;
            return;
        };
        self.turn_view(host, me, place);
        if place.index == 0 {
            self.drive(host);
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
        for e in near {
            let Some(kind) = kind_id(&*host, e).and_then(|k| Kind::from_id(&k)) else {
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
                pos,
                yaw: rot[0],
                look: Look {
                    color: data::color_rgb(v.color),
                    lit: false,
                    wheel: 0.0,
                    wheel_step: 0.0,
                    steer: 0.0,
                },
                locked: v.locked,
                flash: 0,
                engine: None,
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
            let step = (speed / spec.wheel_radius).to_degrees() as f32;
            // The wheels turned the way it turns, as far as it turns for its speed.
            let wanted = if speed.abs() > 0.02 {
                (-turn / spec.handling.turn * speed.signum()).clamp(-1.0, 1.0) as f32 * 30.0
            } else {
                seen.look.steer
            };
            seen.look = Look {
                color: data::color_rgb(v.color),
                lit: v.engine || (seen.flash / 3) % 2 == 1,
                wheel: (seen.look.wheel + step) % 360.0,
                wheel_step: step,
                steer: seen.look.steer + (wanted - seen.look.steer) * 0.4,
            };
            seen.pos = pos;
            seen.yaw = rot[0];
            let distance = ((pos[0] - here[0]).powi(2)
                + (pos[1] - here[1]).powi(2)
                + (pos[2] - here[2]).powi(2))
            .sqrt();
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
        self.seen = found;
    }

    /// The view turns with the vehicle, as in a boat.
    fn turn_view(&mut self, host: &mut dyn ClientHost, me: EntityRef, place: Place) {
        let Some(yaw) = host
            .entity(place.vehicle)
            .and_then(|v| v.rotation(&*host))
            .map(|r| r[0])
        else {
            return;
        };
        if let Some((vehicle, last)) = self.turned
            && vehicle == place.vehicle
        {
            let delta = physics::wrap(f64::from(yaw - last)) as f32;
            if delta != 0.0
                && let Some([my_yaw, pitch]) = me.rotation(&*host)
            {
                let _ = host.set_local_rotation(my_yaw + delta, pitch);
            }
        }
        self.turned = Some((place.vehicle, yaw));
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
    }

    /// A number key, seated: that place. True when it was ours.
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
        if n == 0 || n > place.kind.spec().seats.len() {
            return false;
        }
        if pressed {
            send(host, proto::ACT, proto::write_act(Act::Seat(n as u8 - 1)));
        }
        true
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
            " · place {}/{n} · 1-{n} : changer · Maj : descendre",
            seats::label(place.index)
        );
        if place.index == 0 {
            rest += &format!(
                " · {} : moteur · {} : klaxon",
                key_name(&*host, ENGINE_KEY),
                key_name(&*host, HORN_KEY)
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
        self.place = None;
        self.turned = None;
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

/// The place `me` sits in, if in a vehicle.
fn riding(host: &dyn ClientHost, me: EntityRef) -> Option<Place> {
    let seat = me.vehicle(host)?;
    if kind_id(host, seat)? != SEAT {
        return None;
    }
    let vehicle = seat.vehicle(host)?;
    let kind = Kind::from_id(&kind_id(host, vehicle)?)?;
    let index = vehicle
        .passengers(host)?
        .into_iter()
        .filter(|p| kind_id(host, *p).as_deref() == Some(SEAT))
        .position(|p| p.id() == seat.id())?;
    Some(Place {
        vehicle: vehicle.id(),
        index,
        kind,
    })
}

fn kind_id(host: &dyn ClientHost, entity: EntityRef) -> Option<String> {
    Some(entity.kind(host)?.id(host))
}

fn send(host: &mut dyn ClientHost, id: &str, bytes: Vec<u8>) {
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

/// `key.keyboard.h` as `H`, `key.keyboard.left.alt` as `LEFT ALT`.
pub fn key_label(key: &str) -> String {
    let name = key
        .strip_prefix("key.keyboard.")
        .or_else(|| key.strip_prefix("key.mouse."))
        .unwrap_or(key);
    name.replace('.', " ").to_uppercase()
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
        assert_eq!(key_label("key.keyboard.left.alt"), "LEFT ALT");
        assert_eq!(key_label("key.mouse.4"), "4");
    }
}
