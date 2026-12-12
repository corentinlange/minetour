//! Who has voice chat, where they stand, and what their voices reach.
//!
//! The game thread writes secrets, states and positions here; the UDP
//! thread reads them to answer datagrams. Neither does I/O under the lock:
//! the hub only returns what to send.
use crate::calls::Calls;
use crate::config::Config;
use crate::crypt::{Crypt, random};
use crate::proto::{self, COMPAT_27, In, Out, PlayerState, Secret};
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
            } => self.relay(uuid, data, sequence, whispering),
            In::KeepAlive | In::Ping => Vec::new(),
        }
    }

    /// A voice goes to whoever the speaker is on the phone with, as a call
    /// (heard beside them, at any distance), and to the others in range.
    fn relay(&self, sender: u128, data: Vec<u8>, sequence: i64, whispering: bool) -> Vec<Datagram> {
        let Some(from) = self.players.get(&sender) else {
            return Vec::new();
        };
        if !from.connected || from.disabled {
            return Vec::new();
        }
        let listening = |p: &&Player| p.connected && !p.disabled;
        let mut out = Vec::new();

        let partner = self.calls.in_call(sender);
        if let Some(p) = partner
            .and_then(|id| self.players.get(&id))
            .filter(listening)
            && let Some(addr) = p.addr
        {
            let call = Out::CallSound {
                sender,
                data: data.clone(),
                sequence,
            };
            out.push((addr, proto::write(&p.crypt, &call)));
        }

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
                .filter(|(id, _)| **id != sender && Some(**id) != partner)
                .map(|(_, p)| p)
                .filter(listening)
                .filter(|p| p.place.is_some_and(|there| there.within(&at, range)))
                .filter_map(|p| Some((p.addr?, proto::write(&p.crypt, &sound)))),
        );
        out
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

fn is_authentication(packet: &In) -> bool {
    matches!(packet, In::Authenticate { .. } | In::Authenticate27)
}
