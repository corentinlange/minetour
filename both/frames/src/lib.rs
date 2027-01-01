//! Frames: picture frames, televisions and projectors that show a picture
//! or a video from a link, for every player, and keep it. A right click
//! opens a display's menu: its link, size, place, turn, light and sound,
//! and its video's buttons. A remote, linked to a display, plays and
//! pauses it from afar.
//!
//! Installed on the server and on every client (`side = "both"`): the
//! server fetches the links, keeps the settings in the blocks and plays
//! the videos; each client draws them. The sound of videos needs the
//! `voice_server` mod on the server, and its players' `voice_chat`.
//!
//! Inspired by WaterFrames (SrRapero720); none of its code or assets.

mod address;
mod body;
mod cache;
mod card;
mod client;
mod config;
mod decode;
mod display;
mod editor;
mod facing;
mod fetch;
mod geometry;
mod light;
mod logs;
mod media;
mod picture;
mod projection;
mod proto;
mod resume;
mod server;
mod slots;
mod voice;

use client::Client;
use display::{Display, Kind};
use facing::{Dir, Facing};
use mod_api::{
    BlockEntityEvent, BlockEntityPart, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent,
    BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    BlockEntityViewDistanceEvent, BlockPart, BlockState, ClientDisconnectingEvent, ClientHost,
    ClientTickPreEvent, Command, CommandArgumentValue, CommandSource, Compound, Flow, Hooks, Host,
    HostSide, IPayloadContext, IPayloadHandler, InteractionResult, ItemPart, LevelHost, LevelSide,
    LevelTickPostEvent, LevelTickPreEvent, PayloadBytes, PayloadHandleError, PayloadId,
    PlayerLoggedOutEvent, RegisterCommandsEvent, Registrar, RegistrationContext, RenderLevelStage,
    RenderLevelStageEvent, RenderLivingPostEvent, RightClickBlockEvent, RunModCommandEvent,
    ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenRenderPostEvent,
    ServerHost, ServerStartedEvent, ServerStoppingEvent, ServerTickEvent, ServerTickPhase,
    StateForPlacementEvent, Text, UseItemEvent,
};
use server::Server;
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

static SERVER: LazyLock<Mutex<Server>> = LazyLock::new(Default::default);
static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Default::default);

fn server() -> MutexGuard<'static, Server> {
    SERVER.lock().unwrap_or_else(|e| e.into_inner())
}

fn client() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct Frames;

#[mod_api::horizon_mod]
impl Hooks for Frames {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let blocks: Vec<&str> = Kind::ALL.iter().map(|k| k.id()).collect();
        let kind = r.block_entity_type("display").blocks(&blocks).build();
        r.block_entity_part(&kind, DisplayPart)
            .expect("frames: the display's part attaches to its own type");
        let remote = r.item_key(server::REMOTE);
        r.item_part(remote, RemoteItem);
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        let to_server = [
            proto::SAVE,
            proto::CONTROL,
            proto::WANT,
            proto::WATCH,
            proto::SEARCH,
        ];
        for id in to_server {
            channels.play_to_server(PayloadId(id.into()), Arc::new(ToServer(id)));
        }
        let to_client = [
            proto::OPEN,
            proto::STATE,
            proto::PIECE,
            proto::FRAME,
            proto::FOUND,
        ];
        for id in to_client {
            channels.play_to_client(PayloadId(id.into()), Some(Arc::new(ToClient(id))));
        }
    }

    // ---- Server ----

    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        logs::listen();
        let dir = std::env::current_dir().unwrap_or_default().join("frames");
        server().start(&dir);
    }

    fn server_stopping(&self, _: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        server().stop();
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            server::TICKS.fetch_add(1, Ordering::Relaxed);
            server().tick(host);
        }
    }

    fn level_tick_pre(&self, host: HostSide, event: &mut LevelTickPreEvent) {
        if let HostSide::Server(_) = host {
            server().level_started(event.level);
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            server().level_ticked(host, event.level);
        }
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::op("cadres test", 2));
        event
            .commands
            .push(Command::op("cadres test <mire:word>", 2));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        if event.command.literals.first().map(String::as_str) != Some("cadres") {
            return Flow::Continue;
        }
        let CommandSource::Player { player, .. } = event.source else {
            return Flow::Cancel;
        };
        let player = *player;
        let name = match event.command.argument("mire") {
            Some(CommandArgumentValue::String(name)) => name.clone(),
            _ => String::new(),
        };
        let answer = server().test_card(&*host, player, &name);
        let _ = player.tell(host, Text::literal(&answer));
        Flow::Cancel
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

    // ---- Client ----

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        client().tick(host);
    }

    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        if event.stage == RenderLevelStage::AfterTranslucentBlocks {
            client().draw_light(host, &mut *event.draw);
        }
    }

    /// A person's pose, for their shadow in a projector's beam.
    fn render_living_post(&self, _: &dyn ClientHost, event: &mut RenderLivingPostEvent<'_>) {
        client().living_drawn(event.entity, event.parts);
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        client().disconnected();
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() != Some(editor::ID) {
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
fn with_editor(host: &dyn ClientHost, f: impl FnOnce(&mut editor::Editor) -> bool) -> Flow {
    if host.mod_screen() != Some(editor::ID) {
        return Flow::Continue;
    }
    let mut client = client();
    let took = client.editor().is_some_and(f);
    if took { Flow::Cancel } else { Flow::Continue }
}

/// The face of the block clicked, from where the new block goes.
fn face_clicked(pos: [i32; 3], hit: [i32; 3]) -> Option<Dir> {
    let d = [pos[0] - hit[0], pos[1] - hit[1], pos[2] - hit[2]];
    Dir::ALL.into_iter().find(|dir| dir.vec() == d)
}

/// The three display blocks and their block entity.
struct DisplayPart;

#[mod_api::horizon_part]
impl BlockPart for DisplayPart {
    /// A frame hangs on the face clicked; a television stands facing the
    /// player, or hangs on a wall clicked; a projector points where the
    /// player looks.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let c = event.context;
        let kind = Kind::of_block(level.state_block(event.state)?)?;
        let pos = [c.pos.x, c.pos.y, c.pos.z];
        let face = face_clicked(pos, [c.hit_pos.x, c.hit_pos.y, c.hit_pos.z]);
        let towards_player = Dir::from_yaw(c.yaw).opposite();
        let set = |state, key, value| level.state_with_property(state, key, value);
        let state = match kind {
            Kind::Frame => {
                let facing = Facing::hung(face.unwrap_or(towards_player), c.yaw);
                let state = set(event.state, "facing", facing.front.name())?;
                set(state, "top", facing.top.name())?
            }
            Kind::Tv => {
                let (front, mount) = match face {
                    Some(side) if side.horizontal() => (side, "wall"),
                    _ => (towards_player, "stand"),
                };
                let state = set(event.state, "facing", front.name())?;
                set(state, "mount", mount)?
            }
            Kind::Projector => {
                let facing = Facing::aimed(c.yaw, c.pitch);
                let state = set(event.state, "facing", facing.front.name())?;
                set(state, "top", facing.top.name())?
            }
        };
        Some(Some(state))
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for DisplayPart {
    fn block_entity(&self, _: LevelSide, event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        let kind = Kind::of_block(event.block)?;
        Some(Display::new(kind).write())
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        server().ticked(event);
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(event.entity.nbt.clone())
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

    /// A big picture is seen from afar.
    fn block_entity_view_distance(
        &self,
        _: &dyn ClientHost,
        event: &mut BlockEntityViewDistanceEvent<'_>,
    ) {
        event.distance = event.distance.max(128.0);
    }
}

/// The remote: used in the air, it opens the panel of its display.
struct RemoteItem;

#[mod_api::horizon_part]
impl ItemPart for RemoteItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            server().use_remote(host, event.player, event.stack);
        }
        Some(InteractionResult::Success)
    }
}

/// What a client sends.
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
        let bytes = &payload.0;
        // A malformed message is ignored: failing would end the player's session.
        let mut server = server();
        match self.0 {
            proto::SAVE => {
                if let Some(save) = proto::Save::read(bytes) {
                    server.save(host, player, save);
                }
            }
            proto::CONTROL => {
                if let Some(control) = proto::Control::read(bytes) {
                    server.control(&*host, player, control);
                }
            }
            proto::WANT => {
                if let Some(want) = proto::Want::read(bytes) {
                    server.want(player, want);
                }
            }
            proto::SEARCH => {
                if let Some(search) = proto::Search::read(bytes) {
                    server.search(host, player, search);
                }
            }
            _ => {
                if let Some(watch) = proto::Watch::read(bytes) {
                    server.watch(&*host, player, watch);
                }
            }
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
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let bytes = &payload.0;
        let mut client = client();
        match self.0 {
            proto::OPEN => {
                if let Some(open) = proto::Open::read(bytes) {
                    client.received(open);
                }
            }
            proto::STATE => {
                if let Some(state) = proto::State::read(bytes) {
                    client.state(state);
                }
            }
            proto::PIECE => {
                if let Some(piece) = proto::Piece::read(bytes) {
                    client.piece(piece);
                }
            }
            proto::FOUND => {
                if let Some(found) = proto::Found::read(bytes) {
                    client.found(found);
                }
            }
            _ => {
                if let Some(frame) = proto::Frame::read(bytes) {
                    client.frame(frame);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_clicked_is_where_the_block_goes_from_it() {
        assert_eq!(face_clicked([0, 65, 0], [0, 64, 0]), Some(Dir::Up));
        assert_eq!(face_clicked([1, 64, 0], [0, 64, 0]), Some(Dir::East));
        assert_eq!(face_clicked([0, 64, 0], [0, 64, 0]), None, "grass replaced");
    }
}
