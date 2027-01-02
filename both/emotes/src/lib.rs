//! Emotes: gestures everyone knows, and the animations mod's dances, which
//! a player learns by watching someone of a mod's (the instruments'
//! audience, villagers) dance them. A dance is a choreography: whoever
//! knows it can join in, in step with the others and with the band.
//!
//! Installed on the server and on every client (`side = "both"`): the
//! server keeps who knows what and who dances with whom; each client draws
//! the menu and says which dances its player watched.
mod client;
mod gestures;
mod known;
mod proto;
mod server;
mod stage;

use client::client;
use mod_api::{
    ClientDisconnectingEvent, ClientHost, ClientSetupEvent, ClientTickPreEvent, Command,
    CommandSource, Flow, Hooks, IPayloadContext, IPayloadHandler, KeyRegistration, PayloadBytes,
    PayloadHandleError, PayloadId, PlayerLoggedInEvent, PlayerRef, RegisterCommandsEvent,
    Registrar, RegistrationContext, RenderGuiPostEvent, RunModCommandEvent,
    ScreenMouseButtonPressedPreEvent, ScreenRenderPostEvent, ServerHost, ServerStartedEvent,
    ServerTickEvent, ServerTickPhase,
};
use server::Server;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

static SERVER: LazyLock<Mutex<Server>> = LazyLock::new(Default::default);
/// Clicks on the menu since the last tick: the screen's size and where.
static CLICKS: Mutex<Vec<([f32; 2], [f32; 2])>> = Mutex::new(Vec::new());

fn server() -> MutexGuard<'static, Server> {
    SERVER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Server: `player` dabs for a second and a half, seen by everyone around,
/// the right arm out or else the left. They may walk meanwhile and their view
/// stays as it is. False when nothing is seen: without the animations mod, or
/// when they dance, hold a pose or ride. An arm that holds something is left
/// where the game puts it. Since 0.1.1.
pub fn dab(host: &mut dyn ServerHost, player: PlayerRef, right: bool) -> bool {
    server().dab(host, player, right)
}

#[derive(Default)]
struct Emotes;

#[mod_api::horizon_mod]
impl Hooks for Emotes {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        // B is the game's own emote wheel.
        r.register_key_mapping(
            KeyRegistration::new(client::KEY, "key.keyboard.y")
                .label("key.emotes.menu")
                .category("key.category.emotes"),
        );
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        for id in [proto::ASK, proto::SEEN] {
            channels.play_to_server(PayloadId(id.into()), Arc::new(ToServer(id)));
        }
        for id in [proto::KNOWN, proto::GROUPS] {
            channels.play_to_client(PayloadId(id.into()), Some(Arc::new(ToClient(id))));
        }
    }

    // ---- Server ----

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        server().start(&*host);
    }

    fn player_logged_in(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        server().welcome.push(event.player);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if let ServerTickPhase::ServerTickEnd { .. } = event.phase {
            server().tick(host);
        }
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::op("emotes tout", 2));
        event.commands.push(Command::op("emotes rien", 2));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let words = &event.command.literals;
        if words.first().map(String::as_str) != Some("emotes") {
            return Flow::Continue;
        }
        if let CommandSource::Player { player, .. } = event.source {
            let all = words.get(1).map(String::as_str) == Some("tout");
            server().set_all(host, *player, all);
        }
        Flow::Cancel
    }

    // ---- Client ----

    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        stage::add_clips(host);
        stage::show_choreographies(host);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        let clicks = std::mem::take(&mut *CLICKS.lock().unwrap_or_else(|e| e.into_inner()));
        client::tick(host, clicks);
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        client().disconnected();
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        client().draw_hud(host, &mut *event.draw);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() == Some(client::ID) {
            client().draw_menu(&mut *event.draw, event.screen.mouse);
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(client::ID) || event.button != 0 {
            return Flow::Continue;
        }
        let size = [event.screen.rect[2], event.screen.rect[3]];
        let mut clicks = CLICKS.lock().unwrap_or_else(|e| e.into_inner());
        clicks.push((size, event.screen.mouse));
        Flow::Cancel
    }
}

/// What a client sends. A malformed message is ignored: failing would end
/// the player's session.
struct ToServer(&'static str);

impl IPayloadHandler for ToServer {
    fn handle(
        &self,
        payload: PayloadBytes,
        cx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else {
            return Ok(());
        };
        let Ok(host) = cx.server_host() else {
            return Ok(());
        };
        if self.0 == proto::ASK {
            if let Some(ask) = proto::Ask::read(&payload.0) {
                server().ask(host, player, ask);
            }
        } else if let Some((dance, dancer)) = proto::read_seen(&payload.0) {
            server().seen(host, player, dance, dancer);
        }
        Ok(())
    }
}

/// What the server sends.
struct ToClient(&'static str);

impl IPayloadHandler for ToClient {
    fn handle(
        &self,
        payload: PayloadBytes,
        cx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if cx.client_host().is_ok() {
            if self.0 == proto::KNOWN {
                client().known(&payload.0);
            } else {
                client().groups(&payload.0);
            }
        }
        Ok(())
    }
}
