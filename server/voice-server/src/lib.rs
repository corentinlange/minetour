//! The server side of Simple Voice Chat, for players running the Voice Chat
//! client mod: the secret handshake on plugin channels, player states, and a
//! UDP port that relays each voice to the players close enough to hear it.
//! Players without the mod talk through a page in their browser instead.
//!
//! Other mods (the smartphone) use [`calls`], [`music`], [`record`] and
//! [`clip`]; music and clips play from a [`Source`].
mod buf;
pub mod cache;
pub mod calls;
pub mod clip;
#[cfg(test)]
mod compat;
mod config;
mod crypt;
mod hub;
mod logs;
pub mod music;
mod page;
mod proto;
pub mod record;
mod said;
mod sound;
mod tokens;
mod udp;
mod web;
mod ws;

pub use sound::Source;

use config::Config;
use hub::{Hub, Place};

use mod_api::{
    Hooks, IPayloadContext, IPayloadHandler, PayloadBytes, PayloadHandleError, PayloadId,
    PlayerLoggedInEvent, PlayerLoggedOutEvent, Registrar, RegistrationContext, ServerHost,
    ServerStartedEvent, ServerStoppingEvent, ServerTickEvent, ServerTickPhase, Text,
    text::{TextClick, TextStyle},
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use udp::Udp;
use web::{Seen, Web};

#[derive(Default)]
struct VoiceServer {
    hub: Arc<Mutex<Hub>>,
    udp: Mutex<Option<Udp>>,
    web: Arc<Web>,
    web_server: Mutex<Option<web::Server>>,
    /// The page's address, empty while the page is off.
    web_url: Mutex<String>,
}

#[mod_api::horizon_mod]
impl Hooks for VoiceServer {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        for id in [
            proto::REQUEST_SECRET,
            proto::UPDATE_STATE,
            proto::CLIENT_STATE,
        ] {
            let receive = Receive {
                hub: self.hub.clone(),
                channel: id,
            };
            channels.play_raw(PayloadId(id.into()), Some(Arc::new(receive)));
        }
        for id in [
            proto::SECRET,
            proto::STATES,
            proto::STATE,
            proto::REMOVE_STATE,
        ] {
            channels.play_raw(PayloadId(id.into()), None);
        }
    }

    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        logs::listen();
        let dir = std::env::current_dir().unwrap_or_default();
        let config = match Config::load(&dir) {
            Ok(config) => config,
            Err(e) => {
                log::error!("voice server off: {e}");
                return;
            }
        };
        let port = config.port;
        let music = config.music.clone();
        cache::attach(
            dir.join("media-cache"),
            config.cache.clone(),
            config.music.yt_dlp.clone(),
        );
        if !config.web_url.is_empty() {
            match web::Server::start(self.web.clone(), &dir, config.web_port, config.distance) {
                Ok(server) => {
                    log::info!(
                        "voice page on TCP {}, at {}",
                        config.web_port,
                        config.web_url
                    );
                    *self.web_server.lock().unwrap() = Some(server);
                    *self.web_url.lock().unwrap() = config.web_url.clone();
                }
                Err(e) => log::error!("voice page off: TCP port {}: {e}", config.web_port),
            }
        }
        self.hub.lock().unwrap().config = config;
        match Udp::start(self.hub.clone()) {
            Ok(udp) => {
                log::info!("voice server listening on UDP {port}");
                match udp.socket() {
                    Ok(socket) => {
                        sound::attach(self.hub.clone(), socket);
                        music::attach(music);
                    }
                    Err(e) => log::error!("music and voice messages off: {e}"),
                }
                *self.udp.lock().unwrap() = Some(udp);
            }
            Err(e) => log::error!("voice server off: UDP port {port}: {e}"),
        }
    }

    fn server_stopping(&self, _: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        music::detach();
        clip::stop_all();
        sound::detach();
        if let Some(udp) = self.udp.lock().unwrap().take() {
            udp.stop();
        }
        if let Some(server) = self.web_server.lock().unwrap().take() {
            server.stop();
        }
    }

    /// Each player gets their own link to the voice page in the chat.
    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        let url = self.web_url.lock().unwrap().clone();
        let Some(player) = host.player(event.player).filter(|_| !url.is_empty()) else {
            return;
        };
        let mut style = TextStyle::default();
        style.color = Some("aqua".into());
        style.underlined = Some(true);
        style.click = Some(TextClick::OpenUrl(self.web.link(&url, event.player)));
        let line = Text::literal("Voix de proximité : ")
            .append(Text::literal("clique ici pour parler").with_style(style));
        let _ = player.tell(host, line);
    }

    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        calls::leave(event.player);
        music::forget(event.player);
        record::stop(event.player);
        record::stop_scene(event.player);
        self.hub.lock().unwrap().remove(event.player);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        if self.web.in_use() {
            self.web.set_seen(seen(host));
        }
        let uuids = self.hub.lock().unwrap().players();
        let places: Vec<_> = uuids
            .iter()
            .map(|&uuid| {
                let place = host.player(uuid).and_then(|player| {
                    Some(Place {
                        dimension: player.level(&*host)?.dimension(),
                        pos: player.entity().position(&*host)?,
                    })
                });
                (uuid, place)
            })
            .collect();
        let (updates, wanted) = {
            let mut hub = self.hub.lock().unwrap();
            for (uuid, place) in places {
                hub.set_place(uuid, place);
            }
            (hub.take_updates(), hub.take_wanted_dimensions())
        };
        // Dimensions sounds play in, by name, as keys the hub can compare.
        for name in wanted {
            if let Some(level) = host.level(&name) {
                self.hub
                    .lock()
                    .unwrap()
                    .learn_dimension(name, level.dimension());
            }
        }
        if updates.states.is_empty() && updates.removed.is_empty() {
            return;
        }
        for (uuid, compat) in updates.recipients {
            let Some(player) = host.player(uuid) else {
                continue;
            };
            for state in &updates.states {
                send(host, player, proto::STATE, state.write(compat));
            }
            for &gone in &updates.removed {
                send(
                    host,
                    player,
                    proto::REMOVE_STATE,
                    proto::write_remove_state(gone),
                );
            }
        }
    }
}

/// Every player in the game, for the voice page.
fn seen(host: &mut dyn ServerHost) -> HashMap<u128, Seen> {
    let host = &*host;
    let players = host.players().server_players();
    players
        .into_iter()
        .filter_map(|player| {
            let seen = Seen {
                name: player.name(host)?,
                place: Place {
                    dimension: player.level(host)?.dimension(),
                    pos: player.entity().position(host)?,
                },
                rotation: player.entity().rotation(host).unwrap_or_default(),
            };
            Some((player.uuid(), seen))
        })
        .collect()
}

fn send(host: &mut dyn ServerHost, player: mod_api::PlayerRef, id: &str, bytes: Vec<u8>) {
    let _ = player.send_payload(host, &PayloadId(id.into()), PayloadBytes(bytes));
}

/// What a client sends on one of the voice chat's plugin channels.
struct Receive {
    hub: Arc<Mutex<Hub>>,
    channel: &'static str,
}

impl IPayloadHandler for Receive {
    fn handle(
        &self,
        payload: PayloadBytes,
        cx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else {
            return Ok(());
        };
        let uuid = player.uuid();
        // A malformed packet is ignored: failing would end the player's session.
        if self.channel == proto::REQUEST_SECRET {
            let Ok(compat) = proto::parse_request_secret(&payload.0) else {
                return Ok(());
            };
            if compat != proto::COMPAT_26 && compat != proto::COMPAT_27 {
                return Ok(());
            }
            let name = cx
                .server_host()
                .ok()
                .and_then(|host| player.name(&*host))
                .unwrap_or_default();
            let (secret, states) = {
                let mut hub = self.hub.lock().unwrap();
                let secret = hub.open(uuid, &name, compat);
                (secret, hub.states())
            };
            let _ = cx.reply(
                &PayloadId(proto::SECRET.into()),
                PayloadBytes(secret.write()),
            );
            let states = proto::write_states(&states, compat);
            let _ = cx.reply(&PayloadId(proto::STATES.into()), PayloadBytes(states));
        } else if let Ok((muted, disabled)) = proto::parse_client_state(self.channel, &payload.0) {
            self.hub.lock().unwrap().set_flags(uuid, muted, disabled);
        }
        Ok(())
    }
}
