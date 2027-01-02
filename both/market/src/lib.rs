//! Market: players sell each other stacks for the instruments mod's bottle
//! caps, at the bandstand. The seller is paid even when away, and collects at
//! the counter.
//!
//! - `market`: listings, accounts and trades, apart from the game;
//! - `slots`: an inventory to try a trade on;
//! - `store`: the market's file;
//! - `server`: visits, trades, messages;
//! - `ui`, `client`: the screen.
//!
//! Installed on the server and on every client (`side = "both"`). It opens
//! from another mod with [`open`], or for operators with `/marche`.
mod client;
mod config;
mod market;
mod proto;
mod server;
mod settings;
mod slots;
mod store;
mod ui;

use client::Client;
use config::Config;
use mod_api::{
    ClientDisconnectingEvent, ClientHost, ClientTickPreEvent, Command, CommandArgumentValue,
    CommandSource, Flow, Hooks, IPayloadContext, IPayloadHandler, PayloadBytes, PayloadHandleError,
    PayloadId, PlayerLoggedInEvent, PlayerLoggedOutEvent, PlayerRef, PlayerSaveToFileEvent,
    RegisterCommandsEvent, Registrar, RegistrationContext, RunModCommandEvent,
    ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, ServerHost, ServerStartedEvent,
    ServerStoppedEvent, ServerTickEvent, ServerTickPhase, Text, WorldSaveStartEvent,
};
use server::Server;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

static SERVER: LazyLock<Mutex<Server>> = LazyLock::new(Default::default);
static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Default::default);

fn server() -> MutexGuard<'static, Server> {
    SERVER.lock().unwrap_or_else(|e| e.into_inner())
}

fn client() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Opens the market for `player`, who must then stay within 8 blocks of where
/// they stand. False when it can't open (they are told why): its file can't
/// be read, or they have only just logged in.
pub fn open(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    server().open(host, player)
}

#[derive(Default)]
struct MarketMod;

fn ours(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(client::ID)
}

fn taken(taken: bool) -> Flow {
    if taken { Flow::Cancel } else { Flow::Continue }
}

#[mod_api::horizon_mod]
impl Hooks for MarketMod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        channels.play_to_server(PayloadId(proto::ASK.into()), Arc::new(ToServer));
        channels.play_to_client(PayloadId(proto::VIEW.into()), Some(Arc::new(ToClient)));
    }

    // ---- Server ----

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        let dir = std::env::current_dir().unwrap_or_default();
        server().start(&*host, &dir);
    }

    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        server().stop();
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            server().tick(host);
        }
    }

    fn world_save_start(&self, _: &mut dyn ServerHost, _: &mut WorldSaveStartEvent) {
        server().world_saving();
    }

    fn player_save_to_file(&self, _: &mut dyn ServerHost, event: &mut PlayerSaveToFileEvent<'_>) {
        server().player_saved(event.player);
    }

    fn player_logged_in(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        server().joined(event.player);
    }

    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        server().left(event.player);
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::op("marche", 2));
        event.commands.push(Command::op("marche regler", 2));
        event
            .commands
            .push(Command::op("marche regler <cle:word>", 2));
        event
            .commands
            .push(Command::op("marche regler <cle:word> <valeur:text>", 2));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        if event.command.literals.first().map(String::as_str) != Some("marche") {
            return Flow::Continue;
        }
        if event.command.literals.get(1).map(String::as_str) == Some("regler") {
            let said = regler(event);
            match event.source {
                CommandSource::Player { player, .. } => {
                    let _ = player.tell(host, Text::literal(said));
                }
                _ => log::info!("market: {said}"),
            }
            return Flow::Cancel;
        }
        match event.source {
            CommandSource::Player { player, .. } => {
                open(host, *player);
            }
            _ => log::info!("market: /marche is for a player"),
        }
        Flow::Cancel
    }

    // ---- Client ----

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        client().tick(host);
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        *client() = Client::default();
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if ours(host) {
            client().draw(&mut *event.draw, host, event.screen.mouse);
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if !ours(host) || event.button != 0 {
            return Flow::Continue;
        }
        let size = [event.screen.rect[2], event.screen.rect[3]];
        let clicked = client().clicked(size, event.screen.mouse);
        if clicked {
            client::tick_sound(host);
        }
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        taken(ours(host) && client().scrolled(event.scroll[1]))
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        taken(ours(host) && client().key(event.key))
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        taken(ours(host) && client().typed(event.c))
    }
}

/// What the screen asks.
struct ToServer;

impl IPayloadHandler for ToServer {
    fn handle(
        &self,
        payload: PayloadBytes,
        cx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        // A malformed message is ignored: failing would end the player's session.
        if let Some(ask) = proto::read_ask(&payload.0)
            && let Ok(player) = cx.player()
            && let Ok(host) = cx.server_host()
        {
            server().asked(host, player, ask);
        }
        Ok(())
    }
}

/// What the server shows.
struct ToClient;

impl IPayloadHandler for ToClient {
    fn handle(
        &self,
        payload: PayloadBytes,
        cx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if let Some(view) = proto::read_view(&payload.0)
            && let Ok(host) = cx.client_host()
        {
            client().receive(&*host, view);
        }
        Ok(())
    }
}

/// `regler`: the settings, or one, or a new value, in use at once.
fn regler(event: &RunModCommandEvent<'_>) -> String {
    let word = |name| match event.command.argument(name) {
        Some(CommandArgumentValue::String(s)) => Some(s.trim()),
        _ => None,
    };
    let here = std::env::current_dir().unwrap_or_default();
    let check = |text: &str| Config::parse(text).map(|_| ());
    let (file, default) = (here.join(config::FILE), config::DEFAULT);
    let said = settings::answer(&file, default, check, word("cle"), word("valeur"));
    match Config::load(&here) {
        Ok(config) => server().config = config,
        Err(e) => return e,
    }
    said.unwrap_or_else(|e| e)
}
