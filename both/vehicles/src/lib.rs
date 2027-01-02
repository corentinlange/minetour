//! Vehicles to drive with friends: a car with five places and a minibus
//! with nine, off-road (they climb a block or two), each with its keys.
//!
//! The key locks and unlocks its vehicle (a right click on it, or in the air
//! nearby); the driver needs it to start the engine, which may cough
//! instead, more often the worse the vehicle (one to five stars, drawn when
//! it is first placed). A right click on a door opens or shuts it, where it
//! is (outlined); through an open door, a right click on a free place sits
//! there. Seated, a right click opens or shuts one's door, the number keys
//! change places, Shift gets out by the door, which opens and shuts for
//! them. A click at the back opens the boot, a chest that goes with the
//! vehicle (single in the car, double in the minibus).
//!
//! Installed on the server and on every client (`side = "both"`): the
//! server drives the vehicles and keeps their keys, locks and engines with
//! them; each client sends its driver's keys, draws the vehicles and plays
//! their engines.
mod afoot;
mod boost;
mod boot;
mod camera;
mod client;
mod crowd;
mod data;
mod doors;
mod far;
mod kind;
mod models;
mod people;
mod physics;
mod proto;
mod quality;
mod render;
mod ride;
mod seats;
mod server;
mod shapes;
mod solid;
mod turn;

use client::Client;
use kind::{Kind, SEAT};
use mod_api::{
    AttackEntityEvent, CameraDistanceEvent, ClientDisconnectingEvent, ClientHost,
    ClientTickPostEvent, EntityInteractEvent, EntityInteractSpecificEvent, EntityJoinLevelEvent,
    EntityLeaveLevelEvent, EntityMountEvent, Flow, Hooks, HostSide, IPayloadContext,
    IPayloadHandler, InteractionAttempt, InteractionKey, InteractionKeyMappingTriggeredEvent,
    InteractionResult, ItemKey, ItemTooltipEvent, KeyMappingPreEvent, KeyRegistration,
    LevelRandomHost, LevelTickPostEvent, LivingDropsEvent, LivingExperienceDropEvent,
    LivingIncomingDamageEvent, LoopContext, MenuClosedEvent, ModelBakingCompletedEvent,
    PayloadBytes, PayloadHandleError, PayloadId, PlayerLoggedOutEvent,
    PlayerStaysOnGroundSurfaceEvent, PlayerTickPostEvent, PrepareItemCraftEvent,
    RegisterEntityRenderersEvent, Registrar, RegistrationContext, RenderFramePreEvent,
    RenderGuiPostEvent, RightClickBlockEvent, RightClickItemEvent, ServerHost, ServerTickEvent,
    ServerTickPhase, SetPlayerPoseEvent, StandaloneModelsEvent, SubmitCustomGeometryEvent,
};
use server::Server;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};

static SERVER: LazyLock<Mutex<Server>> = LazyLock::new(Default::default);
static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Default::default);

fn server() -> MutexGuard<'static, Server> {
    SERVER.lock().unwrap_or_else(|e| e.into_inner())
}

fn client() -> MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// The mod's items.
pub(crate) struct Items {
    pub car: ItemKey,
    pub minibus: ItemKey,
    pub key: ItemKey,
}

impl Items {
    pub fn vehicle(&self, kind: Kind) -> ItemKey {
        match kind {
            Kind::Car => self.car,
            Kind::Minibus => self.minibus,
        }
    }

    pub fn kind_of(&self, item: ItemKey) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| self.vehicle(*k) == item)
    }
}

/// Draws a minibus from its feet, doors shut and lights on, for another
/// mod's entity: in `texture`, laid out as `minibus.png` (a sprite, its
/// paint in its own colours), facing `yaw` (degrees), after `driven` blocks.
/// Since 0.3.2.
pub fn draw_minibus(
    draw: &mut dyn mod_api::BlockEntityDrawContext,
    texture: &str,
    yaw: f32,
    driven: f32,
) {
    let radius = Kind::Minibus.spec().wheel_radius as f32;
    let look = client::Look {
        color: 0xFFFFFF,
        lit: true,
        wheel: (driven / radius).to_degrees() % 360.0,
        ..client::Look::new(0)
    };
    render::draw_vehicle(draw, Kind::Minibus, &look, texture, yaw, 1.0);
}

static ITEMS: OnceLock<Items> = OnceLock::new();

pub(crate) fn items() -> Option<&'static Items> {
    ITEMS.get()
}

/// Our entity types: the vehicles and their seats.
fn ours(kind: &str) -> bool {
    kind == SEAT || Kind::from_id(kind).is_some()
}

#[derive(Default)]
struct Vehicles;

#[mod_api::horizon_mod]
impl Hooks for Vehicles {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for (id, key) in [
            (client::HORN_KEY, "key.keyboard.h"),
            (client::ENGINE_KEY, "key.keyboard.i"),
            // Sprint's key: it does nothing seated, and it is in the same
            // place on every keyboard (the game reads keys as QWERTY ones).
            (client::BOOST_KEY, "key.keyboard.left.control"),
        ] {
            r.register_key_mapping(
                KeyRegistration::new(id, key)
                    .label(&format!("key.vehicles.{id}"))
                    .category("key.category.vehicles"),
            );
        }
        // The boot is the vehicle's items, ahead of the game's answer for a
        // mob (its equipment).
        for kind in Kind::ALL {
            r.entity_capability_before_game(
                &mod_api::ENTITY_ITEMS,
                kind.spec().id,
                move |_, vehicle, ()| {
                    let boot = boot::handler(vehicle, kind)?;
                    Some(Box::new(boot) as Box<dyn mod_api::ResourceHandler<mod_api::ItemResource>>)
                },
            );
        }
        let _ = client::FLAME.set(r.particle_key("minecraft:flame"));
        let _ = client::SMOKE.set(r.particle_key("minecraft:large_smoke"));
        let _ = ITEMS.set(Items {
            car: r.item_key("vehicles:car"),
            minibus: r.item_key("vehicles:minibus"),
            key: r.item_key("vehicles:key"),
        });
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        for id in [proto::INPUT, proto::ACT] {
            channels.play_to_server(PayloadId(id.into()), Arc::new(ToServer(id)));
        }
    }

    // ---- Server ----

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            server().level_ticked(host, event.level);
        }
    }

    fn server_tick(&self, _: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            server().tick();
        }
    }

    fn entity_join_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        server::joined(&*host, event.entity, event.kind, event.dimension);
        Flow::Continue
    }

    fn entity_leave_level(&self, _: &mut dyn ServerHost, event: &mut EntityLeaveLevelEvent<'_>) {
        if ours(event.kind) {
            server::left(event.entity);
        }
    }

    /// Only seats ride a vehicle, and only players sit on a seat; a player
    /// getting off is set down by their door.
    fn entity_mount(&self, _: &mut dyn ServerHost, event: &mut EntityMountEvent<'_>) -> Flow {
        if !event.mounting {
            if event.vehicle_kind == SEAT && event.kind == "minecraft:player" {
                server::got_off(event.entity, event.vehicle);
            }
            return Flow::Continue;
        }
        let refused = (Kind::from_id(event.vehicle_kind).is_some() && event.kind != SEAT)
            || (event.vehicle_kind == SEAT && event.kind != "minecraft:player");
        if refused {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// A right click on a vehicle, with the point clicked.
    fn entity_interact_specific(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityInteractSpecificEvent<'_>,
    ) -> Flow {
        if !ours(event.kind) {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else {
            return Flow::Cancel;
        };
        let Some(entity) = host.entity(event.entity as u32) else {
            return Flow::Cancel;
        };
        let point = entity.position(&*host).map(|p| {
            [
                p[0] + event.location[0],
                p[1] + event.location[1],
                p[2] + event.location[2],
            ]
        });
        let stack = event.stack.cloned();
        server().clicked(host, player, entity, point, stack.as_ref());
        Flow::Cancel
    }

    /// The same click without its point, when the game sends no other: on
    /// the client, it swings the hand and asks nothing of the cat the
    /// vehicle is underneath.
    fn entity_interact(
        &self,
        host: HostSide,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        if !ours(event.kind) {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        if event.hand == mod_api::Hand::Main
            && let Some(player) = host.players().acting_player()
            && let Some(entity) = host.entity(event.entity as u32)
        {
            let stack = event.stack.cloned();
            server().clicked(host, player, entity, None, stack.as_ref());
        }
        Some(InteractionResult::Consume)
    }

    /// A vehicle's item on a block places it; a key used on a block works
    /// as in the air.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let click = event.click;
        let Some(items) = items() else {
            return Flow::Continue;
        };
        let Some(stack) = click.stack else {
            return Flow::Continue;
        };
        let kind = items.kind_of(stack.item());
        let key = stack.item() == items.key;
        if kind.is_none() && !key {
            return Flow::Continue;
        }
        if let HostSide::Server(host) = host
            && let Some(player) = host.player(click.player)
        {
            match kind {
                Some(kind) => server().place(host, player, click, kind),
                None => server().key_used(host, player, stack),
            }
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let click = event.click;
        if items().is_none_or(|i| click.stack.item() != i.key) {
            return Flow::Continue;
        }
        if let HostSide::Server(host) = host
            && let Some(player) = host.player(click.player)
        {
            server().key_used(host, player, click.stack);
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    /// Nothing hurts a vehicle or its seats...
    fn living_incoming_damage(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if ours(event.kind) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// ...nobody hits them...
    fn attack_entity(&self, _: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        if ours(event.kind) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// ...and one killed with a command drops nothing but what its boot held.
    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        if ours(event.kind) {
            if let Some(kind) = Kind::from_id(event.kind)
                && let Some(vehicle) = host.entity(event.entity)
            {
                boot::empty_out(host, vehicle, kind);
            }
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn living_experience_drop(
        &self,
        _: &mut dyn ServerHost,
        event: &mut LivingExperienceDropEvent<'_>,
    ) -> Flow {
        if ours(event.kind) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn menu_closed(&self, _: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        boot::viewers().closed(event.uuid, event.window);
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        server().logged_out(host, event.player);
    }

    /// A key and an iron ingot make two copies of the key.
    fn prepare_item_craft(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PrepareItemCraftEvent<'_>,
    ) -> Option<mod_api::ItemStack> {
        server::key_copy(&*host, event.player)
    }

    // ---- Client ----

    fn register_entity_renderers(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEntityRenderersEvent<'_>,
    ) {
        for kind in Kind::ALL {
            event.renderers.register(
                kind.spec().id.to_owned(),
                Arc::new(render::VehicleRenderer(kind)),
            );
        }
        event
            .renderers
            .register(SEAT.to_owned(), Arc::new(render::Nothing));
    }

    /// The parts' models, for the vehicles the game leaves out (`far.rs`).
    fn standalone_models(&self, _: &RegistrationContext, event: &mut StandaloneModelsEvent<'_>) {
        event.models.extend(far::model_ids());
    }

    fn model_baking_completed(&self, host: &mut dyn ClientHost, _: &mut ModelBakingCompletedEvent) {
        far::resolve(&*host);
    }

    fn set_player_pose(&self, host: &dyn ClientHost, event: &mut SetPlayerPoseEvent<'_>) {
        client().pose_rider(host, event);
    }

    /// The window's own player, right after its move.
    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        if let HostSide::Client(host) = host
            && host.local_player() == Some(event.player)
        {
            client().walk(host, event.player.entity());
        }
    }

    /// Sneaking on a vehicle, one still walks: asked in the middle of a
    /// move, with the client already locked.
    fn player_stays_on_ground_surface(
        &self,
        _: &dyn LoopContext,
        event: &mut PlayerStaysOnGroundSurfaceEvent,
    ) {
        event.staying &= !afoot::stands(event.entity);
    }

    /// The boost's gauge, at the wheel.
    fn render_gui_post(&self, _: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        client().hud(&mut *event.draw, event.corners);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        client().tick(host);
    }

    /// Seated, the view turns with the vehicle, a little each frame.
    fn render_frame_pre(&self, host: &mut dyn ClientHost, event: &mut RenderFramePreEvent) {
        client().turn_view(host, event.world_partial_tick);
    }

    fn client_disconnecting(&self, host: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        client().disconnected(host);
    }

    /// A right click on the door or place outlined, or seated, is the
    /// vehicle's (sent to the server): the game doesn't use the item in
    /// hand nor the block behind. It swings the hand on the click only.
    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        if event.key != InteractionKey::Use || event.hand != mod_api::Hand::Main {
            return Flow::Continue;
        }
        let press = event.attempt == InteractionAttempt::Press;
        if client().use_key(host, press) {
            event.swing_hand = press;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn key_mapping_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut KeyMappingPreEvent<'_>,
    ) -> Flow {
        if client().key(host, event.mapping, event.pressed) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// The vehicles the game left out, and the place or door looked at,
    /// outlined.
    fn submit_custom_geometry(
        &self,
        host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        client().draw(host, event.view, event.draw);
    }

    /// Behind or in front of the vehicle sat in, far enough to see it whole.
    fn camera_distance(&self, _: &dyn ClientHost, event: &mut CameraDistanceEvent<'_>) {
        if let Some(d) = client().camera_distance(event.partial, event.mirrored, event.entity) {
            event.distance = d;
        }
    }

    fn item_tooltip(&self, _: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        client::tooltip(event.stack, event.lines);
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
        // A malformed message is ignored: failing would end the player's session.
        match self.0 {
            proto::INPUT => {
                if let Some(controls) = proto::read_input(&payload.0) {
                    server().input(player.uuid(), controls);
                }
            }
            _ => {
                if let Some(act) = proto::read_act(&payload.0) {
                    server().act(player.uuid(), act);
                }
            }
        }
        Ok(())
    }
}
