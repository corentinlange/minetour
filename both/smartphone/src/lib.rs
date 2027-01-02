//! A phone for every player. The use key with it in hand (or P)
//! takes it out: a home screen with its apps, a camera that takes real
//! screenshots (zoom, selfie, fisheye), a gallery, a phone number,
//! contacts, text and photo messages, group calls, shared positions with
//! a compass on the phone in the hand, and music.
//!
//! Installed on the server and on every client (`side = "both"`): the
//! server keeps the photos, galleries, numbers, contacts and messages
//! beside the world, in `smartphone/`, and connects the calls; the client
//! draws the phone and takes the photos.
mod calls;
mod caption;
pub mod capture;
mod chart;
mod client;
mod clock;
mod crack;
mod emergency;
mod field;
mod frame;
mod image;
mod instruments;
mod jitter;
mod json;
pub mod lens;
mod locate;
mod map;
mod memo;
mod movie;
mod png;
mod pose;
mod proto;
mod screen;
mod server;
mod shop;
mod store;
mod tube;
mod ui;
mod video;
mod voice;

use client::Client;
use mod_api::{
    ArmPoseTransformEvent, CameraDistanceEvent, CameraPoseEvent, CameraType,
    ClientDisconnectingEvent, ClientHost, ClientInformationUpdatedEvent, ClientSetupEvent,
    ClientTickPreEvent, Command, CommandSource, ComputeFovEvent, ContainerLootFilledEvent,
    EntityRenderLayer, EquipmentRenderPart, EquipmentRenderSlot, Flow, GetArmPoseEvent,
    GuiRenderPostEvent, Hand, Hooks, IPayloadContext, IPayloadHandler, InteractionAttempt,
    InteractionKey, InteractionKeyMappingTriggeredEvent, ItemDecorationsEvent, ItemPart,
    ItemTossEvent, KeyMappingPreEvent, KeyRegistration, LayerTarget, LevelHost, LevelRandomHost,
    LivingDamagePostEvent, LootDropsEvent, MainHand, MouseScrollingEvent, PayloadBytes,
    PayloadHandleError, PayloadId, PlayerLoggedInEvent, PlayerLoggedOutEvent, PlayerModel,
    RegisterCommandsEvent, RegisterEntityLayersEvent, Registrar, RegistrationContext,
    RenderFramePreEvent, RenderHandEvent, RenderWornEquipmentEvent, RunModCommandEvent,
    ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, ScreenRenderPreEvent, ScreenshotEvent, ServerHost, ServerStartedEvent,
    ServerTickEvent, ServerTickPhase, Text,
};
use png::Image;
use server::Server;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Smartphone {
    server: Arc<Mutex<Server>>,
    client: Arc<Mutex<Client>>,
    /// Pictures coming down: apart from the server, as removing their
    /// blocks from its tick calls back into the mod.
    takedown: Arc<Mutex<frame::Takedown>>,
    /// Players hit since the last tick, by entity id: their phone may crack.
    hits: Mutex<Vec<u32>>,
}

#[mod_api::horizon_mod]
impl Hooks for Smartphone {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new(client::OPEN_KEY, client::OPEN_DEFAULT)
                .label("key.smartphone.open")
                .category("key.category.smartphone"),
        );
        r.register_key_mapping(
            KeyRegistration::new(client::SELFIE_KEY, "key.keyboard.r")
                .label("key.smartphone.selfie")
                .category("key.category.smartphone"),
        );
        r.register_key_mapping(
            KeyRegistration::new(client::ROTATE_KEY, "key.keyboard.o")
                .label("key.smartphone.rotate")
                .category("key.category.smartphone"),
        );
        r.register_key_mapping(
            KeyRegistration::new(client::FORMAT_KEY, "key.keyboard.g")
                .label("key.smartphone.format")
                .category("key.category.smartphone"),
        );
        pose::register(|name, both, offhand| r.register_arm_pose(name, both, offhand));
        let unread = self.client.lock().unwrap().unread_flag();
        for phone in [server::ITEM, server::CRACKED] {
            let phone = r.item_key(phone);
            r.item_part(phone, RedDot(unread.clone()));
        }
        // Printed photos, and the blocks that hang them.
        let framed = r.item_key(frame::ITEM);
        r.item_part(framed, frame::FramedItem);
        let kind = r
            .block_entity_type(frame::BLOCK_ENTITY)
            .blocks(&[frame::BLOCK_ENTITY])
            .build();
        let part = frame::FramePart {
            item: framed,
            takedown: self.takedown.clone(),
            walls: self.client.lock().unwrap().walls(),
        };
        if let Err(e) = r.block_entity_part(&kind, part) {
            log::error!("smartphone: the photo frame's block: {e}");
        }
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        for id in [proto::UPLOAD, proto::ASK, proto::FRAME] {
            let handler = ToServer {
                server: self.server.clone(),
                channel: id,
            };
            channels.play_to_server(PayloadId(id.into()), Arc::new(handler));
        }
        for id in [
            proto::ALBUM,
            proto::PHOTO,
            proto::SAVED,
            proto::DIRECTORY,
            proto::THREAD,
            proto::LOOKUP,
            proto::NOTICE,
            proto::CALL,
            proto::LOCATE,
            proto::MUSIC,
            proto::VIDEO,
            proto::DIALED,
            proto::POSTER,
            proto::SHOP,
            proto::POSE,
            proto::MEMO,
            proto::MEMO_LEVEL,
            proto::HAND,
            proto::GLANCE,
            proto::POINTS,
        ] {
            let handler = ToClient {
                client: self.client.clone(),
                channel: id,
            };
            channels.play_to_client(PayloadId(id.into()), Some(Arc::new(handler)));
        }
    }

    // ---- Server ----

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        let dir = std::env::current_dir()
            .unwrap_or_default()
            .join("smartphone");
        self.server.lock().unwrap().start(&dir, host.world_dir());
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        self.server
            .lock()
            .unwrap()
            .joined(host, event.player, event.name);
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        self.server.lock().unwrap().left(host, event.player);
    }

    /// P is the phone's key and, in the game, the social interactions': the
    /// phone wins while both are on the same key.
    fn key_mapping_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut KeyMappingPreEvent<'_>,
    ) -> Flow {
        if event.pressed
            && event.mapping == "key.socialInteractions"
            && self.client.lock().unwrap().social_key(&*host)
        {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn client_information_updated(
        &self,
        _: &mut dyn ServerHost,
        event: &mut ClientInformationUpdatedEvent<'_>,
    ) {
        let left = event.new.main_hand == MainHand::Left;
        self.server.lock().unwrap().main_hand(event.player, left);
    }

    fn item_toss(&self, host: &mut dyn ServerHost, event: &mut ItemTossEvent) -> Flow {
        let phone = event
            .item
            .stack(&*host)
            .is_some_and(|s| server::is_phone(&*host, &s));
        if phone {
            self.server
                .lock()
                .unwrap()
                .dropped(host, event.player, event.item);
        }
        Flow::Continue
    }

    /// leboncoin's caps: from some mobs a player kills...
    fn loot_drops(&self, _: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        let context = event.context;
        // A death (not shears or a brush): it has a damage source.
        if context.entity.is_some() && context.damage_source.is_some() {
            let by_player = context.player.is_some();
            let mut server = self.server.lock().unwrap();
            server.mob_died(context.table, by_player, event.drops);
        }
    }

    /// ...from some chests...
    fn container_loot_filled(&self, _: &dyn LevelHost, event: &mut ContainerLootFilledEvent<'_>) {
        let table = event.context.table;
        self.server.lock().unwrap().chest_filled(table, event.drops);
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::new("smartphone"));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        if event.command.literals.first().map(String::as_str) != Some("smartphone") {
            return Flow::Continue;
        }
        match event.source {
            CommandSource::Player { player, .. } => {
                self.server.lock().unwrap().give_if_missing(host, *player);
            }
            _ => log::info!("smartphone: only players have a phone"),
        }
        Flow::Cancel
    }

    /// A player hit by something (not a fall, fire or drowning), and hurt:
    /// their phone may crack, at the next tick.
    fn living_damage_post(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut LivingDamagePostEvent<'_>,
    ) {
        let by_something = event.source.causing > 0 || event.source.direct > 0;
        let hurt =
            event.container.health_damage() > 0.0 && event.container.should_cause_side_effects();
        if event.kind == "minecraft:player" && by_something && hurt && event.entity > 0 {
            self.hits.lock().unwrap().push(event.entity as u32);
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            let hits = std::mem::take(&mut *self.hits.lock().unwrap());
            if !hits.is_empty() {
                self.server.lock().unwrap().blows(host, &hits);
            }
            self.server.lock().unwrap().tick(host);
            frame::take_down(host, &self.takedown);
        }
    }

    // ---- Client ----

    /// With the animations mod, the hand tapping on the phone bends at the
    /// elbow (`pose::layer`).
    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        mod_api::if_installed!(host, animations, {
            animations::add_layer(animations::Layer {
                id: "smartphone:reading",
                priority: 50,
                bones: &[
                    animations::Bone::RightArm,
                    animations::Bone::LeftArm,
                    animations::Bone::Head,
                ],
                pose: pose::layer,
            });
        });
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        self.client.lock().unwrap().tick(host);
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        self.client.lock().unwrap().disconnected();
    }

    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        let attack = match event.key {
            InteractionKey::Attack => true,
            InteractionKey::Use => false,
            _ => return Flow::Continue,
        };
        let press = event.attempt == InteractionAttempt::Press;
        if self
            .client
            .lock()
            .unwrap()
            .interaction(host, attack, press, event.hand)
        {
            event.swing_hand = false;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screenshot(&self, host: &mut dyn ClientHost, event: &mut ScreenshotEvent<'_>) -> Flow {
        let frame = Image {
            width: event.image.width,
            height: event.image.height,
            rgba: std::mem::take(&mut event.image.rgba),
        };
        let mine = self.client.lock().unwrap().screenshot(host, &frame);
        if mine {
            *event.message = Some(Text::literal("Clic !"));
            Flow::Cancel
        } else {
            // Someone else's screenshot (F2): give the pixels back.
            event.image.rgba = frame.rgba;
            Flow::Continue
        }
    }

    /// The arm holding the phone, as the player holds it (`pose`).
    fn get_arm_pose(
        &self,
        host: &dyn ClientHost,
        event: &mut GetArmPoseEvent<'_>,
    ) -> Option<mod_api::ArmPose> {
        if !server::is_phone(host, event.stack) {
            return None;
        }
        // The arm holding it: the main arm, or the other one for the off hand.
        let off = matches!(event.hand, Hand::Off);
        let left = event.humanoid.main_arm_left != off;
        let mut client = self.client.lock().unwrap();
        // A phone in each hand: the main one is the one held up.
        let main_phone = event
            .humanoid
            .main_hand
            .is_some_and(|s| server::is_phone(host, s));
        if off && main_phone {
            client.phone_seen(event.entity_id, left, off);
            return None;
        }
        client.arm_pose(event.entity_id, left, off)
    }

    /// Both arms of a player posed with the phone (`pose`).
    fn arm_pose_transform(&self, _: &dyn ClientHost, event: &mut ArmPoseTransformEvent<'_>) {
        let Some(entity) = pose::posed(event.pose) else {
            return;
        };
        if let Some([right, left]) = self.client.lock().unwrap().arm_angles(entity) {
            event.angles.right = right;
            event.angles.left = left;
        }
    }

    fn compute_fov(&self, _: &dyn ClientHost, event: &mut ComputeFovEvent) {
        if let Some(degrees) = self.client.lock().unwrap().fov(event.degrees) {
            event.degrees = degrees;
        }
    }

    fn render_frame_pre(&self, host: &mut dyn ClientHost, _: &mut RenderFramePreEvent) {
        let mut client = self.client.lock().unwrap();
        client.selfie_look(host);
        client.hand_frame(host);
        client.others_frame(host);
    }

    fn camera_distance(&self, _: &dyn ClientHost, event: &mut CameraDistanceEvent<'_>) {
        if let Some(distance) = self.client.lock().unwrap().camera_distance() {
            event.distance = distance;
        }
    }

    fn camera_pose(&self, host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        let player = host.local_player().map(|p| p.entity());
        let body_yaw = player
            .and_then(|p| p.body_yaw(host))
            .unwrap_or(event.yaw - 180.0);
        let mut client = self.client.lock().unwrap();
        // Where the player looks this frame, for the compass in their hand.
        let front = host.camera_type() == CameraType::ThirdPersonFront;
        client.look_yaw = if front { event.yaw - 180.0 } else { event.yaw };
        client.camera_pose(body_yaw, event.position, &mut event.yaw, &mut event.pitch);
    }

    /// The phone in the hand, in the first person: drawn here, with what its
    /// screen shows.
    fn render_hand(&self, host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        let Some(stack) = event.render.stack else {
            return Flow::Continue;
        };
        if !server::is_phone(host, stack) {
            return Flow::Continue;
        }
        let (shown, left) = {
            let client = self.client.lock().unwrap();
            (
                client.hand().cloned(),
                client.hand_is_left(event.render.hand),
            )
        };
        let icons = shown
            .as_ref()
            .map(|s| screen::icon_stacks(host, s))
            .unwrap_or_default();
        screen::in_hand(
            event.render,
            stack,
            left,
            event.draw,
            shown.as_ref(),
            &icons,
        );
        Flow::Cancel
    }

    fn register_entity_layers(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEntityLayersEvent<'_>,
    ) {
        let layer: Arc<dyn EntityRenderLayer> = Arc::new(screen::Layer(self.client.clone()));
        for model in [PlayerModel::Wide, PlayerModel::Slim] {
            if let Err(e) = event.layers.add(LayerTarget::Player(model), layer.clone()) {
                log::warn!("smartphone: no lit screen on the players' phones: {e:?}");
            }
        }
    }

    /// The selfie camera is the phone: the player's own phone isn't in its
    /// picture (the arm holding it is, coming from below).
    fn render_worn_equipment(
        &self,
        host: &dyn ClientHost,
        event: &mut RenderWornEquipmentEvent<'_>,
    ) {
        let me = host.local_player().map(|p| p.entity().id());
        let client = self.client.lock().unwrap();
        // The phones held are drawn with their screen, by the layer: in the
        // same place, with nothing between them.
        let mut offs: Vec<bool> = if client.phone_stack().is_some() {
            let held = client.phones_out(event.entity.id);
            held.into_iter().map(|(_, off)| off).collect()
        } else {
            Vec::new()
        };
        if me == Some(event.entity.id) {
            offs.extend(client.hidden_phone());
        }
        for off in offs {
            let slot = if off {
                EquipmentRenderSlot::OffHand
            } else {
                EquipmentRenderSlot::MainHand
            };
            event.equipment.hide(slot, EquipmentRenderPart::Base);
        }
    }

    fn mouse_scrolling(&self, _: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        if self.client.lock().unwrap().camera_scroll(event.scroll[1]) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        let mine =
            host.mod_screen() == Some(client::ID) && self.client.lock().unwrap().typed(event.c);
        if mine { Flow::Cancel } else { Flow::Continue }
    }

    /// No grey veil nor blur over the world behind the phone: the screen's
    /// own background isn't drawn.
    fn screen_render_pre(&self, host: &dyn ClientHost, _: &mut ScreenRenderPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some(client::ID) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() == Some(client::ID) {
            let mouse = event.screen.mouse;
            self.client
                .lock()
                .unwrap()
                .draw_phone(&mut *event.draw, host, mouse);
        }
    }

    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>) {
        self.client
            .lock()
            .unwrap()
            .draw_overlay(&mut *event.batch, host);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        let mine = host.mod_screen() == Some(client::ID)
            && self
                .client
                .lock()
                .unwrap()
                .clicked(event.screen.mouse, event.button);
        if mine { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        let mine = host.mod_screen() == Some(client::ID)
            && self
                .client
                .lock()
                .unwrap()
                .released(event.screen.mouse, event.button);
        if mine { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        let mine = host.mod_screen() == Some(client::ID)
            && event.button == 0
            && self.client.lock().unwrap().dragged(event.screen.mouse);
        if mine { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        let mine = host.mod_screen() == Some(client::ID)
            && self.client.lock().unwrap().scrolled(event.scroll[1]);
        if mine { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        let mine =
            host.mod_screen() == Some(client::ID) && self.client.lock().unwrap().key(event.key);
        if mine { Flow::Cancel } else { Flow::Continue }
    }
}

/// A red dot on the phone's icon, in the hotbar and the inventory, while
/// something is unread.
struct RedDot(Arc<AtomicBool>);

#[mod_api::horizon_part]
impl ItemPart for RedDot {
    fn item_decorations(&self, _: &dyn ClientHost, event: &mut ItemDecorationsEvent<'_>) {
        if self.0.load(Ordering::Relaxed) {
            let [x, y] = [event.x, event.y];
            // A round dot of 6 pixels at the top right, over the icon.
            event.draw.fill([x + 11.0, y - 1.0, 4.0, 6.0], 0xffff_3b30);
            event.draw.fill([x + 10.0, y, 6.0, 4.0], 0xffff_3b30);
            event.draw.fill([x + 12.0, y, 1.0, 1.0], 0xffff_a8a0);
        }
    }
}

/// What a phone sends on one of the mod's channels.
struct ToServer {
    server: Arc<Mutex<Server>>,
    channel: &'static str,
}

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
        let mut server = self.server.lock().unwrap();
        // A malformed message is ignored: failing would end the player's session.
        if self.channel == proto::UPLOAD {
            if let Some(part) = proto::Upload::read(&payload.0) {
                server.upload(host, player, part);
            }
        } else if self.channel == proto::FRAME {
            if let Some((purpose, frame)) = proto::read_frame(&payload.0) {
                server.frame(player, purpose, frame);
            }
        } else if let Some(ask) = proto::Ask::read(&payload.0) {
            server.ask(host, player, ask);
        }
        Ok(())
    }
}

/// What the server sends the phone.
struct ToClient {
    client: Arc<Mutex<Client>>,
    channel: &'static str,
}

impl IPayloadHandler for ToClient {
    fn handle(
        &self,
        payload: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let mut client = self.client.lock().unwrap();
        let bytes = &payload.0;
        match self.channel {
            proto::ALBUM => {
                if let Some(album) = proto::Album::read(bytes) {
                    client.album_received(album);
                }
            }
            proto::PHOTO => {
                if let Some((id, file)) = proto::read_photo(bytes) {
                    client.photo_received(id, file);
                }
            }
            proto::SAVED => {
                if let Some(saved) = proto::Saved::read(bytes) {
                    client.saved(saved);
                }
            }
            proto::DIRECTORY => {
                if let Some(directory) = proto::Directory::read(bytes) {
                    client.directory_received(directory);
                }
            }
            proto::THREAD => {
                if let Some(thread) = proto::Thread::read(bytes) {
                    client.thread_received(thread);
                }
            }
            proto::LOOKUP => {
                if let Some(lookup) = proto::Lookup::read(bytes) {
                    client.lookup_received(lookup);
                }
            }
            proto::NOTICE => {
                if let Some(notice) = proto::Notice::read(bytes) {
                    client.notice_received(notice);
                }
            }
            proto::LOCATE => {
                if let Some(locate) = proto::Locate::read(bytes) {
                    client.locate_received(locate);
                }
            }
            proto::MUSIC => {
                if let Some(music) = proto::Music::read(bytes) {
                    client.music_received(music);
                }
            }
            proto::POSTER => {
                if let Some((clip, frame)) = proto::read_poster(bytes) {
                    client.poster_received(clip, frame);
                }
            }
            proto::SHOP => {
                if let Some(shop) = proto::Shop::read(bytes) {
                    client.shop_received(shop);
                }
            }
            proto::POSE => {
                if let Some(holds) = pose::read(bytes) {
                    client.holds_received(&holds);
                }
            }
            proto::MEMO => {
                if let Some((id, file)) = proto::read_memo(bytes) {
                    client.memo_received(id, file);
                }
            }
            proto::HAND => client.main_hand_left(bytes.first() == Some(&1)),
            proto::GLANCE => {
                if let Some(glances) = proto::read_glances(bytes) {
                    client.glances_received(glances);
                }
            }
            proto::POINTS => {
                if let Some(points) = proto::Points::read(bytes) {
                    client.points_received(points);
                }
            }
            proto::MEMO_LEVEL => {
                if let Some(level) = proto::MemoLevel::read(bytes) {
                    client.memo_level(level);
                }
            }
            proto::DIALED => {
                if let Some(dialed) = proto::Dialed::read(bytes) {
                    client.dialed(dialed);
                }
            }
            proto::VIDEO => {
                if let Some((kind, from, frame)) = proto::read_video(bytes) {
                    client.video_received(kind, from, frame);
                }
            }
            _ => {
                if let Some(call) = proto::Call::read(bytes) {
                    client.call_received(call);
                }
            }
        }
        Ok(())
    }
}
