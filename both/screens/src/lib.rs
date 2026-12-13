//! Screens: blocks that join into big screens, side by side on a wall, a
//! floor or a ceiling (up to 8 by 6), and show a leaderboard, a title and
//! a few lines, who is online or the time of day. A right click opens the
//! menu that chooses what and in which colours; a dye colours one too.
//!
//! Other mods give leaderboards with [`register_board`].
//!
//! Installed on the server and on every client (`side = "both"`): the
//! server joins the blocks into screens, works out what they show and keeps
//! the settings in the blocks; each client draws them and shows the menu.
mod boards;
mod client;
mod instruments;
mod layout;
mod plane;
mod proto;
mod scores;
mod screen;
mod server;

use client::Client;
use mod_api::{
    BlockEntityEvent, BlockEntityPart, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent,
    BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    BlockEntityViewDistanceEvent, BlockPart, BlockState, ClientDisconnectingEvent, ClientHost,
    ClientTickPreEvent, Command, CommandSource, Compound, Flow, Hooks, Host, HostSide,
    IPayloadContext, IPayloadHandler, InteractionResult, LevelHost, LevelSide, LevelTickPostEvent,
    OnBlockStateChangeEvent, PayloadBytes, PayloadHandleError, PayloadId, PlayerLoggedOutEvent,
    RegisterCommandsEvent, Registrar, RegistrationContext, RightClickBlockEvent,
    RunModCommandEvent, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenRenderPostEvent, ServerHost, ServerStartedEvent,
    ServerStoppingEvent, ServerTickEvent, ServerTickPhase, StateForPlacementEvent,
};
use plane::{Dir, Facing};
use server::Server;
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

/// Adds a leaderboard screens can show, or replaces the one with the same
/// `id` (`instruments:play_time`). `title` is what the menu and the screen
/// call it, in French. `rows` is called on the server, about once a second
/// for each screen showing the board: it returns a row for each player, as
/// `(name, value, text)`, in any order; the screen ranks them by `value`,
/// highest first, keeps the best ten and shows `text` for each
/// (`"2 h 15"`). Call it from `server_started` or later, through
/// `if_installed!(host, screens, { ... })`.
pub fn register_board(id: &str, title: &str, rows: Rows) {
    boards::register(id, title, rows);
}

/// Takes a leaderboard away; the screens that showed it say to choose another.
pub fn remove_board(id: &str) {
    boards::unregister(id);
}

/// "45 s", "12 min", "3 h 05": a time as the boards show it.
pub fn format_duration(seconds: u64) -> String {
    boards::duration(seconds)
}

pub use boards::Rows;

static SERVER: LazyLock<Mutex<Server>> = LazyLock::new(Default::default);
static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Default::default);

fn server() -> MutexGuard<'static, Server> {
    SERVER.lock().unwrap_or_else(|e| e.into_inner())
}

fn client() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct Screens;

#[mod_api::horizon_mod]
impl Hooks for Screens {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let kind = r.block_entity_type("screen").blocks(&["screen"]).build();
        r.block_entity_part(&kind, ScreenPart)
            .expect("screens: the screen's part attaches to its own type");
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        channels.play_to_server(PayloadId(proto::SAVE.into()), Arc::new(ToServer));
        channels.play_to_client(PayloadId(proto::OPEN.into()), Some(Arc::new(ToClient)));
    }

    // ---- Server ----

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        instruments::register_boards(host);
        let dir = std::env::current_dir().unwrap_or_default().join("screens");
        scores::load(dir);
    }

    fn server_stopping(&self, _: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        scores::save();
    }

    fn server_tick(&self, _: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            let ticks = server::TICKS.fetch_add(1, Ordering::Relaxed);
            // Every five minutes.
            if ticks % 6000 == 5999 {
                scores::save();
            }
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            server().level_ticked(host, event.level);
        }
    }

    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        server().left(event.player);
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let click = event.click;
        let ours = match host {
            HostSide::Server(host) => server().clicked(host, click),
            HostSide::Client(host) => {
                let level = host.level(click.dimension.key().id());
                level.is_some_and(|level| server::what_it_does(&*host, level, click).is_some())
            }
        };
        if ours {
            *event.cancellation_result = InteractionResult::Success;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::op("screens essai", 2));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        if event.command.literals.first().map(String::as_str) != Some("screens") {
            return Flow::Continue;
        }
        let player = match event.source {
            CommandSource::Player { player, .. } => Some(*player),
            _ => None,
        };
        server::trial(host, player);
        Flow::Cancel
    }

    // ---- Client ----

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        client().tick(host);
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        client().disconnected();
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() != Some(client::ID) {
            return;
        }
        if let Some(editor) = client().editor() {
            editor.draw(host, &mut *event.draw, event.screen.mouse);
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        with_editor(host, |editor| {
            let at = event.screen.mouse;
            let outcome = editor
                .widgets()
                .mouse_pressed(host, at, event.button, event.modifiers);
            editor.outcome(outcome)
        })
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        with_editor(host, |editor| {
            editor.widgets().mouse_released(event.button).handled()
        })
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        with_editor(host, |editor| {
            let at = event.screen.mouse;
            editor
                .widgets()
                .mouse_dragged(host, at, event.button)
                .handled()
        })
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        with_editor(host, |editor| {
            let outcome = editor
                .widgets()
                .key_pressed(host, event.key, event.modifiers);
            editor.outcome(outcome)
        })
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        with_editor(host, |editor| {
            let outcome = editor.widgets().char_typed(host, event.c);
            editor.outcome(outcome)
        })
    }
}

/// Runs `f` on the menu when it is the screen open; cancels the input when
/// it took it.
fn with_editor(host: &dyn ClientHost, f: impl FnOnce(&mut client::Editor) -> bool) -> Flow {
    if host.mod_screen() != Some(client::ID) {
        return Flow::Continue;
    }
    let mut client = client();
    let took = client.editor().is_some_and(f);
    if took { Flow::Cancel } else { Flow::Continue }
}

/// The screen block and its block entity.
struct ScreenPart;

#[mod_api::horizon_part]
impl BlockPart for ScreenPart {
    /// Placed beside another screen, on its wall, it faces the same way; else
    /// it faces the player (on the floor when they look down, on the ceiling
    /// when up).
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let context = event.context;
        let hit = [context.hit_pos.x, context.hit_pos.y, context.hit_pos.z];
        let beside = level.block_state(hit).and_then(|state| {
            if level.state_block(state)? != server::BLOCK {
                return None;
            }
            let dir = |key| level.state_property(state, key).and_then(Dir::parse);
            Some(Facing::new(
                dir("facing")?,
                dir("top").unwrap_or(Dir::North),
            ))
        });
        let pos = [context.pos.x, context.pos.y, context.pos.z];
        // Not one put on its front or back: that is another wall.
        let beside = beside.filter(|f| f.place(pos).2 == f.place(hit).2);
        let facing = beside.unwrap_or_else(|| Facing::placed(context.yaw, context.pitch));
        let state = level.state_with_property(event.state, "facing", facing.front.name())?;
        let state = level.state_with_property(state, "top", facing.top.name())?;
        Some(Some(state))
    }

    /// Placed or broken: its wall's screens are joined again.
    fn on_block_state_change(&self, level: LevelSide, event: &mut OnBlockStateChangeEvent) {
        let LevelSide::Server(level) = level else {
            return;
        };
        let dir = |key| level.state_property(event.state, key).and_then(Dir::parse);
        let Some(front) = dir("facing") else {
            return;
        };
        let facing = Facing::new(front, dir("top").unwrap_or(Dir::North));
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        server().changed(event.dimension.key().id(), pos, facing);
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ScreenPart {
    /// A new block is a screen of one until it is joined.
    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(screen::Block::default().write())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        server::tick(host, event);
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(screen::Block::read(&event.entity.nbt).write())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        client::submit(host, event);
    }

    fn block_entity_render_bounding_box(
        &self,
        host: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        client::bounds(host, event);
    }

    /// Big screens are read from afar.
    fn block_entity_view_distance(
        &self,
        _: &dyn ClientHost,
        event: &mut BlockEntityViewDistanceEvent<'_>,
    ) {
        event.distance = event.distance.max(128.0);
    }
}

/// The settings a player sends from the menu.
struct ToServer;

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
        // A malformed message is ignored: failing would end the player's session.
        if let Some(save) = proto::Save::read(&payload.0) {
            server().save(host, player, save);
        }
        Ok(())
    }
}

/// The server opens a screen's menu.
struct ToClient;

impl IPayloadHandler for ToClient {
    fn handle(
        &self,
        payload: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if let Some(open) = proto::Open::read(&payload.0) {
            client().received(open);
        }
        Ok(())
    }
}
