//! Who has voice chat, where they stand, and what their voices reach.
//!
//! The game thread writes secrets, states and positions here; the UDP
//! thread reads them to answer datagrams. Neither does I/O under the lock:
//! the hub only returns what to send.
use crate::calls::Calls;
use crate::config::Config;
use crate::crypt::{Crypt, random};
use crate::proto::{self, COMPAT_27, In, Out, PlayerState, Secret};
use crate::sound::Source;
use mod_api::DimensionKey;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub dimension: DimensionKey,
    pub pos: [f64; 3],
}

impl Place {
    pub fn within(&self, other: &Place, range: f64) -> bool {
        let d: f64 = (0..3).map(|i| (self.pos[i] - other.pos[i]).powi(2)).sum();
        self.dimension == other.dimension && d <= range * range
    }
}

struct Player {
    name: String,
    secret: Secret,
    crypt: Crypt,
    nonce: Option<[u8; 16]>,
    addr: Option<SocketAddr>,
    authenticated: bool,
    connected: bool,
    heard: Instant,
    muted: bool,
    disabled: bool,
    place: Option<Place>,
}

impl Player {
    fn listening(&self) -> bool {
        self.connected && !self.disabled
    }

    /// Videos and music still play for a player who turned voice chat off:
    /// the client (1.1.4 on) keeps its speakers for them.
    fn hears(&self, sound: &Out) -> bool {
        match sound {
            Out::LocationSound { .. } => self.connected,
            _ => self.listening(),
        }
    }

    fn state(&self, uuid: u128) -> PlayerState {
        PlayerState {
            uuid,
            name: self.name.clone(),
            muted: self.muted,
            disabled: self.disabled,
            disconnected: !self.connected,
        }
    }
}

pub type Datagram = (SocketAddr, Vec<u8>);

pub struct Hub {
    pub config: Config,
    calls: &'static Calls,
    players: HashMap<u128, Player>,
    /// The UUID a client's datagrams start with, to the player's.
    headers: HashMap<u128, u128>,
    changed: Vec<u128>,
    removed: Vec<u128>,
    /// Dimension names to their keys, for sounds played at a place.
    dimensions: HashMap<String, DimensionKey>,
    wanted: Vec<String>,
}

impl Default for Hub {
    fn default() -> Self {
        Self::with_calls(Calls::global())
    }
}

/// State changes to tell everyone with voice chat, in each one's version.
pub struct Updates {
    pub states: Vec<PlayerState>,
    pub removed: Vec<u128>,
    pub recipients: Vec<(u128, i32)>,
}

impl Hub {
    /// A hub reading its calls from `calls` rather than the shared table.
    pub fn with_calls(calls: &'static Calls) -> Self {
        Self {
            config: Config::default(),
            calls,
            players: HashMap::new(),
            headers: HashMap::new(),
            changed: Vec::new(),
            removed: Vec::new(),
            dimensions: [
                ("minecraft:overworld", DimensionKey::OVERWORLD),
                ("minecraft:the_nether", DimensionKey::NETHER),
                ("minecraft:the_end", DimensionKey::END),
            ]
            .into_iter()
            .map(|(name, key)| (name.to_owned(), key))
            .collect(),
            wanted: Vec::new(),
        }
    }

    /// A fresh secret for a player asking in version `compat`; a new one
    /// replaces their connection.
    pub fn open(&mut self, uuid: u128, name: &str, compat: i32) -> Secret {
        if let Some(old) = self.players.get(&uuid) {
            self.headers.remove(&old.secret.header_id());
        }
        let secret = Secret {
            compat,
            key: random(),
            connection_id: u128::from_be_bytes(random()),
            port: self.config.port,
            player: uuid,
            mtu: self.config.mtu,
            distance: self.config.distance,
            keep_alive_ms: self.config.keep_alive_ms,
            voice_host: self.config.voice_host.clone(),
        };
        self.headers.insert(secret.header_id(), uuid);
        let place = self.players.get(&uuid).and_then(|p| p.place);
        self.players.insert(
            uuid,
            Player {
                name: name.to_owned(),
                crypt: Crypt::new(&secret.key),
                secret: secret.clone(),
                nonce: None,
                addr: None,
                authenticated: false,
                connected: false,
                heard: Instant::now(),
                muted: false,
                disabled: false,
                place,
            },
        );
        self.changed.push(uuid);
        secret
    }

    pub fn states(&self) -> Vec<PlayerState> {
        self.players.iter().map(|(id, p)| p.state(*id)).collect()
    }

    pub fn set_flags(&mut self, uuid: u128, muted: bool, disabled: bool) {
        if let Some(p) = self.players.get_mut(&uuid)
            && (p.muted, p.disabled) != (muted, disabled)
        {
            (p.muted, p.disabled) = (muted, disabled);
            self.changed.push(uuid);
        }
    }

    pub fn remove(&mut self, uuid: u128) {
        if let Some(p) = self.players.remove(&uuid) {
            self.headers.remove(&p.secret.header_id());
            self.removed.push(uuid);
        }
    }

    pub fn players(&self) -> Vec<u128> {
        self.players.keys().copied().collect()
    }

    pub fn set_place(&mut self, uuid: u128, place: Option<Place>) {
        if let Some(p) = self.players.get_mut(&uuid) {
            p.place = place;
        }
    }

    pub fn take_updates(&mut self) -> Updates {
        let mut changed = std::mem::take(&mut self.changed);
        changed.sort_unstable();
        changed.dedup();
        Updates {
            states: changed
                .iter()
                .filter_map(|id| Some(self.players.get(id)?.state(*id)))
                .collect(),
            removed: std::mem::take(&mut self.removed),
            recipients: self
                .players
                .iter()
                .map(|(id, p)| (*id, p.secret.compat))
                .collect(),
        }
    }

    /// One datagram from a client: what to send back, or to the players
    /// who hear it.
    pub fn receive(&mut self, datagram: &[u8], from: SocketAddr, now: Instant) -> Vec<Datagram> {
        let Ok((header, sealed)) = proto::read_header(datagram) else {
            return Vec::new();
        };
        let Some(&uuid) = self.headers.get(&header) else {
            return Vec::new();
        };
        let Some(p) = self.players.get_mut(&uuid) else {
            return Vec::new();
        };
        let Ok(Some(packet)) = proto::read(&p.crypt, sealed) else {
            return Vec::new();
        };
        // Once authenticated, a connection only takes packets from its address.
        if p.authenticated && p.addr != Some(from) && !is_authentication(&packet) {
            return Vec::new();
        }
        p.heard = now;
        match packet {
            In::Authenticate { player, key } => {
                if player != uuid || key != p.secret.key {
                    return Vec::new();
                }
                p.authenticated = true;
                p.addr = Some(from);
                vec![(
                    from,
                    proto::write(&p.crypt, &Out::AuthenticateAck { nonce: None }),
                )]
            }
            In::Authenticate27 => {
                if p.secret.compat < COMPAT_27 {
                    return Vec::new();
                }
                let nonce = *p.nonce.get_or_insert_with(random);
                p.authenticated = true;
                p.addr = Some(from);
                let ack = Out::AuthenticateAck { nonce: Some(nonce) };
                vec![(from, proto::write(&p.crypt, &ack))]
            }
            In::ConnectionCheck { nonce } => {
                if !p.authenticated || (p.secret.compat >= COMPAT_27 && nonce != p.nonce) {
                    return Vec::new();
                }
                if !p.connected {
                    p.connected = true;
                    self.changed.push(uuid);
                }
                vec![(from, proto::write(&p.crypt, &Out::ConnectionCheckAck))]
            }
            In::Mic {
                data,
                sequence,
                whispering,
            } => {
                crate::record::keep(uuid, &data);
                self.relay(uuid, data, sequence, whispering)
            }
            In::KeepAlive | In::Ping => Vec::new(),
        }
    }

    /// A voice goes to everyone in the speaker's phone call, as a call (heard
    /// beside them, at any distance), and to the others in range.
    fn relay(&self, sender: u128, data: Vec<u8>, sequence: i64, whispering: bool) -> Vec<Datagram> {
        let Some(from) = self.players.get(&sender) else {
            return Vec::new();
        };
        if !from.connected || from.disabled {
            return Vec::new();
        }
        let call = self.calls.members(sender);
        let call_sound = Out::CallSound {
            sender,
            data: data.clone(),
            sequence,
        };
        let mut out: Vec<Datagram> = call
            .iter()
            .filter(|&&id| id != sender)
            .filter_map(|id| self.players.get(id))
            .filter(|p| p.listening())
            .filter_map(|p| Some((p.addr?, proto::write(&p.crypt, &call_sound))))
            .collect();

        let Some(at) = from.place else {
            return out;
        };
        let range = if whispering {
            self.config.whisper_distance
        } else {
            self.config.distance
        };
        let sound = Out::Sound {
            sender,
            data,
            sequence,
            distance: range as f32,
            whispering,
        };
        out.extend(
            self.players
                .iter()
                .filter(|(id, _)| **id != sender && !call.contains(id))
                .filter_map(|(_, p)| self.in_range(p, &at, range, &sound)),
        );
        out
    }

    /// A frame played at `source`, on `channel` (a phone's music or video
    /// message): heard by everyone within `phone_distance` of that place,
    /// full beside it and fading to nothing there, sooner than a voice.
    #[cfg(test)]
    pub fn location(
        &mut self,
        source: &Source,
        channel: u128,
        data: &[u8],
        sequence: i64,
    ) -> Vec<Datagram> {
        self.location_within(source, channel, data, sequence, None)
    }

    /// As [`Hub::location`], heard within `range` blocks instead of
    /// `phone_distance` when one is given (a television's own range).
    pub fn location_within(
        &mut self,
        source: &Source,
        channel: u128,
        data: &[u8],
        sequence: i64,
        range: Option<f64>,
    ) -> Vec<Datagram> {
        let Some(at) = self.place_of(source) else {
            return Vec::new();
        };
        let range = range.unwrap_or(self.config.phone_distance);
        for player in crate::record::scenes() {
            let there = self.players.get(&player).and_then(|p| p.place);
            if let Some(gain) = there.and_then(|there| loudness(&there, &at, range)) {
                crate::record::hear(player, channel, gain, data);
            }
        }
        let sound = Out::LocationSound {
            source: channel,
            at: at.pos,
            data: data.to_vec(),
            sequence,
            distance: range as f32,
        };
        self.players
            .values()
            .filter_map(|p| self.in_range(p, &at, range, &sound))
            .collect()
    }

    /// Where `source` is now: None for a player without a place, or a
    /// dimension the game hasn't named to the hub yet.
    pub fn place_of(&mut self, source: &Source) -> Option<Place> {
        match source {
            Source::Player(uuid) => self.players.get(uuid)?.place,
            Source::At { dimension, pos } => {
                let Some(&key) = self.dimensions.get(dimension) else {
                    if !self.wanted.contains(dimension) {
                        self.wanted.push(dimension.clone());
                    }
                    return None;
                };
                Some(Place {
                    dimension: key,
                    pos: *pos,
                })
            }
        }
    }

    /// The dimensions sounds were asked to play in that the hub can't place
    /// yet; the server tick looks their keys up and gives them back to
    /// [`Hub::learn_dimension`].
    pub fn take_wanted_dimensions(&mut self) -> Vec<String> {
        std::mem::take(&mut self.wanted)
    }

    pub fn learn_dimension(&mut self, name: String, key: DimensionKey) {
        self.dimensions.insert(name, key);
    }

    /// `sound` for `p`, when they listen and stand within `range` of `at`.
    fn in_range(&self, p: &Player, at: &Place, range: f64, sound: &Out) -> Option<Datagram> {
        let near = p.place.is_some_and(|there| there.within(at, range));
        if !near || !p.hears(sound) {
            return None;
        }
        Some((p.addr?, proto::write(&p.crypt, sound)))
    }

    /// Keep-alives for every connection, and the end of those that went quiet.
    pub fn keep_alive(&mut self, now: Instant) -> Vec<Datagram> {
        let quiet = Duration::from_millis(self.config.keep_alive_ms as u64 * 10);
        let mut out = Vec::new();
        for (id, p) in &mut self.players {
            if !p.connected {
                continue;
            }
            if now.duration_since(p.heard) > quiet {
                p.connected = false;
                p.authenticated = false;
                self.changed.push(*id);
            } else if let Some(addr) = p.addr {
                out.push((addr, proto::write(&p.crypt, &Out::KeepAlive)));
            }
        }
        out
    }
}

/// The part of its range a sound is heard at full volume.
const SPEAKER_FULL: f64 = 1.0 / 3.0;

/// How loud a sound played `at` is from `there`, as the client fades it
/// (`speaker` in its `mix.rs`): full up close, then less and less to
/// nothing at `range`. None out of range.
fn loudness(there: &Place, at: &Place, range: f64) -> Option<f32> {
    if !there.within(at, range) {
        return None;
    }
    let d: f64 = (0..3).map(|i| (there.pos[i] - at.pos[i]).powi(2)).sum();
    let near = range * SPEAKER_FULL;
    let gain = 1.0 - (d.sqrt() - near) / (range - near).max(0.001);
    Some(gain.clamp(0.0, 1.0) as f32)
}

fn is_authentication(packet: &In) -> bool {
    matches!(packet, In::Authenticate { .. } | In::Authenticate27)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hub with players listening at these distances along x.
    fn hub_with(distances: &[f64]) -> Hub {
        let mut hub = Hub::default();
        for (i, &x) in distances.iter().enumerate() {
            let uuid = i as u128 + 1;
            hub.open(uuid, "p", 0);
            let p = hub.players.get_mut(&uuid).unwrap();
            p.connected = true;
            p.addr = Some(([127, 0, 0, 1], 20000 + i as u16).into());
            p.place = Some(Place {
                dimension: DimensionKey::OVERWORLD,
                pos: [x, 64.0, 0.0],
            });
        }
        hub
    }

    #[test]
    fn a_phone_is_heard_closer_than_a_voice() {
        let mut hub = hub_with(&[3.0, 9.5, 12.0, 40.0]);
        let phone = Source::At {
            dimension: "minecraft:overworld".into(),
            pos: [0.0, 64.0, 0.0],
        };
        let heard = hub.location(&phone, 99, &[0; 10], 0);
        let ports: Vec<u16> = heard.iter().map(|(addr, _)| addr.port()).collect();
        assert_eq!(ports.len(), 2);
        assert!(ports.contains(&20000) && ports.contains(&20001));
        // A voice from there still carries 48 blocks.
        hub.config.phone_distance = 48.0;
        assert_eq!(hub.location(&phone, 99, &[0; 10], 1).len(), 4);
    }

    #[test]
    fn voice_chat_off_still_hears_videos_but_no_voices() {
        let mut hub = hub_with(&[3.0, 4.0]);
        hub.set_flags(2, false, true);
        let tv = Source::At {
            dimension: "minecraft:overworld".into(),
            pos: [0.0, 64.0, 0.0],
        };
        assert_eq!(hub.location(&tv, 99, &[0; 10], 0).len(), 2);
        let voice = hub.relay(1, vec![0; 10], 0, false);
        assert!(voice.is_empty(), "{voice:?}");
    }

    #[test]
    fn a_scene_hears_what_plays_around_it() {
        let player = 0x5ce_0002;
        let mut hub = hub_with(&[]);
        hub.open(player, "Alex", COMPAT_27);
        let place = |x: f64| Place {
            dimension: DimensionKey::OVERWORLD,
            pos: [x, 64.0, 0.0],
        };
        hub.set_place(player, Some(place(6.0)));
        let screen = |x: f64| Source::At {
            dimension: "minecraft:overworld".into(),
            pos: [x, 64.0, 0.0],
        };
        let samples = std::array::from_fn(|i| ((i as f32 * 0.06).sin() * 9_000.0) as i16);
        let frame = crate::music::encode(&samples).unwrap();
        crate::record::start_scene(player);
        hub.location_within(&screen(40.0), 98, &frame, 0, Some(20.0));
        let none = crate::record::stop_scene(player).unwrap();
        assert!(none.mix().is_empty(), "too far");
        crate::record::start_scene(player);
        hub.location_within(&screen(0.0), 99, &frame, 0, Some(20.0));
        assert_eq!(crate::record::stop_scene(player).unwrap().mix().len(), 1);

        assert_eq!(loudness(&place(6.0), &place(0.0), 18.0), Some(1.0));
        assert_eq!(loudness(&place(12.0), &place(0.0), 18.0), Some(0.5));
        assert_eq!(loudness(&place(19.0), &place(0.0), 18.0), None);
    }

    #[test]
    fn a_sound_may_carry_its_own_range() {
        let mut hub = hub_with(&[3.0, 9.5, 12.0, 40.0]);
        let screen = Source::At {
            dimension: "minecraft:overworld".into(),
            pos: [0.0, 64.0, 0.0],
        };
        assert_eq!(
            hub.location_within(&screen, 99, &[0; 10], 0, Some(20.0))
                .len(),
            3
        );
        assert_eq!(
            hub.location_within(&screen, 99, &[0; 10], 1, Some(5.0))
                .len(),
            1
        );
        assert_eq!(
            hub.location_within(&screen, 99, &[0; 10], 2, None).len(),
            2,
            "none: phone_distance"
        );
    }
}
