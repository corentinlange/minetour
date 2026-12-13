//! Dice to throw and pick up. A cup holds up to five; hold the left click
//! with it and let go to throw them the way you look (the longer you hold,
//! the harder, never further than six blocks); a right click takes the
//! last one out. They roll and bounce on the terrain, bounce off walls and
//! run down stairs. A right click on a die with the cup picks it up, with
//! a dye colours it: the sides its body, the top and bottom its pips.
//!
//! Installed on the server and on every client (`side = "both"`): the
//! server holds all the logic (the throw, the physics, picking up, dyeing);
//! each client only draws the dice and sends how long the click was held.
mod client;
mod colors;
mod cup;
mod dye;
mod orient;
mod physics;
mod proto;
mod render;
mod server;
mod state;

use client::Client;
use mod_api::{
    AttackEntityEvent, ClientDisconnectingEvent, ClientHost, ClientTickPostEvent,
    ComputeFovModifierEvent, EntityInteractEvent, EntityInteractSpecificEvent,
    EntityJoinLevelEvent, EntityLeaveLevelEvent, Flow, Hand, HearsProjectileImpactsEvent, Hooks,
    HostSide, IPayloadContext, IPayloadHandler, InteractionKey,
    InteractionKeyMappingTriggeredEvent, InteractionResult, ItemKey, ItemModelRangePropertyEvent,
    ItemStackedOnOtherEvent, ItemTintSourceEvent, ItemTooltipEvent, LevelTickPostEvent,
    LoopContext, PayloadBytes, PayloadHandleError, PayloadId, ProjectileImpactEvent,
    RegisterEntityRenderersEvent, RegisterItemTintSourcesEvent,
    RegisterRangeSelectItemModelPropertyEvent, Registrar, RegistrationContext,
    RightClickBlockEvent, RightClickItemEvent, ServerHost, ServerTickEvent, ServerTickPhase, Tag,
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
    pub die: ItemKey,
    pub cup: ItemKey,
    /// The sixteen dyes, in `colors::DYES`' order.
    pub dyes: [ItemKey; 16],
    /// Still and flowing water, then lava: what the dice feel.
    pub water: [mod_api::FluidKey; 2],
    pub lava: [mod_api::FluidKey; 2],
}

static ITEMS: OnceLock<Items> = OnceLock::new();

pub(crate) fn items() -> Option<&'static Items> {
    ITEMS.get()
}

#[derive(Default)]
struct Dice;

#[mod_api::horizon_mod]
impl Hooks for Dice {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let _ = ITEMS.set(Items {
            die: r.item_key("dice:die"),
            cup: r.item_key("dice:cup"),
            dyes: colors::DYES.map(|(id, _)| r.item_key(id)),
            water: ["minecraft:water", "minecraft:flowing_water"].map(|id| r.fluid_key(id)),
            lava: ["minecraft:lava", "minecraft:flowing_lava"].map(|id| r.fluid_key(id)),
        });
        // A die and dyes in a crafting grid (`data/dice/recipe/dye.json`).
        r.register_crafting_recipe_serializer("dice:dye", server::DyeRecipe);
        let mut events = r.payload_handlers();
        let mut channels = events.registrar("1");
        channels.play_to_server(PayloadId(proto::THROW.into()), Arc::new(ToServer));
    }

    // ---- Server ----

    /// The dice are thrown items moved by this mod: they never hit anything themselves.
    fn hears_projectile_impacts(
        &self,
        _: &dyn mod_api::Host,
        event: &mut HearsProjectileImpactsEvent,
    ) {
        event.hears = true;
    }

    fn projectile_impact(
        &self,
        _: &mut dyn ServerHost,
        event: &mut ProjectileImpactEvent<'_>,
    ) -> Flow {
        if event.kind == server::KIND {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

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
        if event.kind == server::KIND {
            server::left(event.entity);
        }
    }

    /// A right click on a die, with the point clicked.
    fn entity_interact_specific(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityInteractSpecificEvent<'_>,
    ) -> Flow {
        if event.kind != server::KIND {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else {
            return Flow::Cancel;
        };
        let Some(die) = host.entity(event.entity as u32) else {
            return Flow::Cancel;
        };
        server().clicked(host, player, die);
        Flow::Cancel
    }

    /// The same click without its point, where the game sends no other: on
    /// the client it only swings the hand.
    fn entity_interact(
        &self,
        host: HostSide,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        if event.kind != server::KIND {
            return None;
        }
        if let HostSide::Server(host) = host
            && event.hand == Hand::Main
            && let Some(player) = host.players().acting_player()
            && let Some(die) = host.entity(event.entity as u32)
        {
            server().clicked(host, player, die);
        }
        Some(InteractionResult::Consume)
    }

    /// Nobody hits a die.
    fn attack_entity(&self, _: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        if event.kind == server::KIND {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// The cup used on a block does what it does in the air.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let click = event.click;
        let Some(stack) = click.stack else {
            return Flow::Continue;
        };
        if items().is_none_or(|i| stack.item() != i.cup) {
            return Flow::Continue;
        }
        if let HostSide::Server(host) = host
            && let Some(player) = host.player(click.player)
        {
            server().right_clicked(host, player, click.hand);
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    /// A right click with the cup: its last die comes out.
    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let click = event.click;
        if items().is_none_or(|i| click.stack.item() != i.cup) {
            return Flow::Continue;
        }
        if let HostSide::Server(host) = host
            && let Some(player) = host.player(click.player)
        {
            server().right_clicked(host, player, click.hand);
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    /// In the inventory, a stack of dice dropped on the cup, or the cup on
    /// a stack of dice, puts them in, as a bundle takes what is dropped on it.
    fn item_stacked_on_other(
        &self,
        _: &dyn LoopContext,
        event: &mut ItemStackedOnOtherEvent<'_, '_>,
    ) -> Flow {
        if server::stacked(event.event) {
            event.event.cancellation_result = true;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    // ---- Client ----

    fn register_entity_renderers(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEntityRenderersEvent<'_>,
    ) {
        event
            .renderers
            .register(server::KIND.to_owned(), Arc::new(render::DieRenderer));
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        client().tick(host);
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        client().disconnected();
    }

    /// The left click, with dice in the cup, throws instead of hitting or digging.
    /// The key stays held for the game, so the client can see how long.
    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        if event.key == InteractionKey::Attack && client().attack(&*host) {
            event.swing_hand = false;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn register_item_tint_sources(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterItemTintSourcesEvent<'_>,
    ) {
        event.sources.push("dice:paint".into());
    }

    /// The die's icon: its body (tint 0) and its pips (tint 1).
    fn item_tint_source(&self, _: &dyn ClientHost, event: &mut ItemTintSourceEvent<'_>) {
        if event.source != "dice:paint" {
            return;
        }
        let paint = cup::die_paint(server::custom_data(event.stack).as_ref());
        let pips = matches!(event.config.get("part"), Some(Tag::String(p)) if *p == "pips".into());
        let rgb = if pips {
            colors::pips_rgb(paint.pips)
        } else {
            colors::body_rgb(paint.back)
        };
        event.color = 0xFF00_0000 | rgb;
    }

    fn register_range_select_item_model_property(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterRangeSelectItemModelPropertyEvent<'_>,
    ) {
        event.properties.push("dice:charge".into());
    }

    /// How far the throw is charged, for the cup drawn back like a bow.
    fn item_model_range_property(
        &self,
        _: &dyn ClientHost,
        event: &mut ItemModelRangePropertyEvent<'_>,
    ) {
        if event.property == "dice:charge" {
            event.value = client::charge();
        }
    }

    /// The view narrows a little as the throw charges, as with a bow.
    fn compute_fov_modifier(&self, _: &dyn ClientHost, event: &mut ComputeFovModifierEvent<'_>) {
        event.modifier *= 1.0 - 0.12 * client::charge();
    }

    fn item_tooltip(&self, _: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        client::tooltip(event.stack, event.lines);
    }
}

/// What a client sends: how long the left click was held.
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
        // A malformed message is ignored: failing would end the player's session.
        if let Some(ticks) = proto::read_throw(&payload.0) {
            server().throw_asked(player.uuid(), ticks);
        }
        Ok(())
    }
}
