//! What a bar and a corner shop sell: pints of beer and kombucha, packs of
//! Kro to put down and empty one by one, schmegs to smoke, and a bag for
//! the caps they are all paid with. Drinks are plain items
//! (`data/bar/horizon/item`), drawn with the rest by
//! `scripts/dessiner-bar.py`.
//!
//! - `packs`: the packs of 6 to 144.
//! - `smoke`: the schmegs and their packet, on the server; `client`: the arm
//!   to the mouth, the smoke of a lit one.
//! - `toast`: glasses clinked, on the server; `arms`: the arm that does it.
//!
//! Installed on the server and on every client (`side = "both"`).
mod arms;
mod client;
mod packs;
mod smoke;
mod toast;

use mod_api::{
    ArmPose, ArmPoseTransformEvent, ClientDisconnectingEvent, ClientHost, ClientTickPreEvent,
    CrosshairTarget, Flow, GetArmPoseEvent, Hand, Hooks, Host, HostSide, IPayloadContext,
    IPayloadHandler, Identifier, InteractionAttempt, InteractionKey,
    InteractionKeyMappingTriggeredEvent, InteractionResult, ItemKey, ItemStack, ItemTooltipEvent,
    LevelRandomHost, LivingEntityUseItemFinishEvent, LivingEntityUseItemStartEvent,
    LivingEntityUseItemTickEvent, LivingIncomingDamageEvent, PayloadBytes, PayloadHandleError,
    PayloadId, PlayerRef, Registrar, RegistrationContext, RenderHandEvent, RightClickBlockEvent,
    RightClickItemEvent, ServerHost, ServerStartedEvent, ServerTickEvent, ServerTickPhase,
    SoundSource, Text,
};
use smoke::Smokers;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use toast::Toasts;

/// Caps in a bag.
const BAG: u32 = 64;

static SMOKERS: LazyLock<Mutex<Smokers>> = LazyLock::new(Default::default);
static TOASTS: LazyLock<Mutex<Toasts>> = LazyLock::new(Default::default);

fn toasts() -> MutexGuard<'static, Toasts> {
    TOASTS.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct Bar;

/// An item's key, from its name.
fn item(host: &dyn Host, name: &str) -> Option<ItemKey> {
    host.item_key(&Identifier::parse(name).ok()?)
}

/// Whether the player is in the world to do things in it.
fn now_playing(host: &dyn Host, player: PlayerRef) -> bool {
    player.is_spectator(host) == Some(false)
}

/// Into the player's inventory, or at their feet when it is full.
fn give(host: &mut dyn ServerHost, player: PlayerRef, stack: ItemStack) {
    if player.give_stack(host, stack).is_err() {
        log::warn!("bar: an item could not be given");
    }
}

/// The caps out of the bag in `hand`.
fn open_bag(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) {
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let caps = item(&*host, "instruments:bottle_cap").and_then(|cap| ItemStack::new(cap, BAG));
    let (Some(bags), Some(caps)) = (living.hand_item(&*host, hand), caps) else {
        return;
    };
    if Some(bags.item()) != item(&*host, "bar:cap_bag") || !now_playing(&*host, player) {
        return;
    }
    if living.set_hand_item(host, hand, bags.shrink(1)) == Ok(true) {
        give(host, player, caps);
        if let (Some(level), Some(at)) = (player.level(&*host), player.entity().position(&*host)) {
            let sound = "minecraft:item.bundle.drop_contents";
            level.play_sound(host, sound, at, SoundSource::Players, 0.8, 1.0);
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Bar {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        packs::register(r);
        smoke::register(r);
        client::register(r);
        toast::register(r);
        arms::register(r);
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        channels.play_to_server(PayloadId(toast::CLINK.into()), Arc::new(Clink));
        channels.play_to_client(PayloadId(toast::MOVES.into()), Some(Arc::new(Moves)));
    }

    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        toasts().start();
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            toasts().tick(host);
        }
    }

    /// A toast's fireworks are for show.
    fn living_incoming_damage(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if event.source.damage_type == "minecraft:fireworks" && toast::is_ours(event.source.direct)
        {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let click = event.click;
        let took = match host {
            HostSide::Server(host) => packs::take(host, click),
            HostSide::Client(host) => packs::would_take(host, click),
        };
        if !took {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let click = event.click;
        let is = |host: &dyn Host, name| Some(click.stack.item()) == item(host, name);
        let (packet, bag) = match &host {
            HostSide::Server(host) => (is(&**host, "bar:schmeg_pack"), is(&**host, "bar:cap_bag")),
            HostSide::Client(host) => (is(&**host, "bar:schmeg_pack"), is(&**host, "bar:cap_bag")),
        };
        if !packet && !bag {
            return Flow::Continue;
        }
        if let HostSide::Server(host) = host
            && let Some(player) = host.player(click.player)
        {
            if packet {
                smoke::open(host, player, click.hand);
            } else {
                open_bag(host, player, click.hand);
            }
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    fn living_entity_use_item_start(
        &self,
        host: HostSide,
        event: &mut LivingEntityUseItemStartEvent<'_>,
    ) -> Flow {
        if let HostSide::Server(host) = host
            && event.entity.is_none()
            && Some(event.stack.item()) == item(&*host, "bar:schmeg")
            && let Some(player) = host.players().acting_player()
        {
            smoke::light(host, player, event.stack);
        }
        Flow::Continue
    }

    fn living_entity_use_item_tick(
        &self,
        host: HostSide,
        event: &mut LivingEntityUseItemTickEvent<'_>,
    ) -> Flow {
        if matches!(host, HostSide::Client(_)) && event.entity.is_none() {
            client::use_tick(event);
        }
        Flow::Continue
    }

    fn living_entity_use_item_finish(
        &self,
        host: HostSide,
        event: &mut LivingEntityUseItemFinishEvent<'_>,
    ) {
        let schmeg = match &host {
            HostSide::Server(host) => item(&**host, "bar:schmeg"),
            HostSide::Client(host) => item(&**host, "bar:schmeg"),
        };
        if Some(event.stack.item()) != schmeg {
            return;
        }
        *event.result = smoke::rest(event.stack);
        if let HostSide::Server(host) = host
            && event.entity.is_none()
            && let Some(player) = host.players().acting_player()
        {
            let mut smokers = SMOKERS.lock().unwrap_or_else(|e| e.into_inner());
            smoke::dragged(host, &mut smokers, player, event.result.is_none());
        }
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        if let Some((left, size)) = packs::count(host, event.stack) {
            if left < size {
                event
                    .lines
                    .push(grey(&format!("Reste {left} Kro sur {size}")));
            }
            event
                .lines
                .push(grey("Clic droit une fois posé : en prendre une"));
        } else if Some(event.stack.item()) == item(host, "bar:schmeg_pack") {
            let left = smoke::left(event.stack);
            let s = if left > 1 { "s" } else { "" };
            event.lines.push(grey(&format!(
                "Reste {left} schmeg{s} sur {}",
                smoke::PACKET
            )));
            event.lines.push(grey("Clic droit : en prendre une"));
        } else if Some(event.stack.item()) == item(host, "bar:schmeg") {
            let left = smoke::DRAGS - smoke::drags(event.stack);
            event
                .lines
                .push(grey(&format!("Taffes : {left} sur {}", smoke::DRAGS)));
        } else if Some(event.stack.item()) == item(host, "bar:cap_bag") {
            event
                .lines
                .push(grey(&format!("Clic droit : {BAG} capsules")));
        }
    }

    fn get_arm_pose(
        &self,
        host: &dyn ClientHost,
        event: &mut GetArmPoseEvent<'_>,
    ) -> Option<ArmPose> {
        client::arm_pose(event, item(host, "bar:schmeg")).or_else(|| arms::arm_pose(event))
    }

    fn arm_pose_transform(&self, _: &dyn ClientHost, event: &mut ArmPoseTransformEvent<'_>) {
        client::arm_angles(event);
        arms::arm_angles(event);
    }

    fn render_hand(&self, host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        client::hand(host, event.render, item(host, "bar:schmeg"));
        arms::hand(event.render);
        Flow::Continue
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        let schmeg = item(&*host, "bar:schmeg");
        client::tick(host, schmeg);
    }

    /// A glass against another player's: nothing is drunk, and the server is
    /// asked.
    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        if event.key != InteractionKey::Use {
            return Flow::Continue;
        }
        let Some(CrosshairTarget::Entity { entity, .. }) = host.crosshair_target() else {
            return Flow::Continue;
        };
        if toast::click(&*host, entity) != Some(event.hand) {
            return Flow::Continue;
        }
        if event.attempt == InteractionAttempt::Press {
            let bytes = PayloadBytes(entity.id().to_le_bytes().to_vec());
            let _ = host.send_payload_to_server(&PayloadId(toast::CLINK.into()), bytes);
        }
        event.swing_hand = false;
        Flow::Cancel
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        arms::forget();
    }
}

/// What a client asks: a toast with a player, by entity. The server checks it.
struct Clink;

impl IPayloadHandler for Clink {
    fn handle(
        &self,
        payload: PayloadBytes,
        cx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Ok(other) = payload.0.as_slice().try_into().map(u32::from_le_bytes) else {
            return Ok(());
        };
        let Ok(player) = cx.player() else {
            return Ok(());
        };
        if let Ok(host) = cx.server_host() {
            toasts().clink(host, player, other);
        }
        Ok(())
    }
}

/// What the server sends.
struct Moves;

impl IPayloadHandler for Moves {
    fn handle(
        &self,
        payload: PayloadBytes,
        cx: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if cx.client_host().is_ok() {
            arms::heard(&payload.0);
        }
        Ok(())
    }
}

fn grey(text: &str) -> (Text, u32) {
    let mut line = Text::literal(text);
    line.style.color = Some("gray".to_owned());
    (line, u32::MAX)
}
