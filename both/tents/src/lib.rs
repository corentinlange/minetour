//! Pop-up tents. The folded bag, a flat disc, is thrown the way you look;
//! where it lands it springs open into a tent for two, a real bed to the
//! game: the night is skipped, the others see you lie in it. Sneak and right
//! click it with an empty hand, or hit it, and it is a bag again.
//!
//! Installed on the server and on every client (`side = "both"`): the
//! server holds all the logic; each client draws the tents and the bags.
mod bag;
mod client;
mod flight;
mod opening;
mod server;
mod shape;
mod site;
mod tent;

use mod_api::{
    BlockEntityEvent, BlockEntityPart, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent,
    BlockEntityUpdateTagEvent, BlockEntityViewDistanceEvent, BlockKey, BlockPart, BlockState,
    BreakBlockEvent, ClientHost, ClientTickPostEvent, Compound, EntityJoinLevelEvent,
    EntityLeaveLevelEvent, Flow, HearsProjectileImpactsEvent, Hooks, Host, HostSide,
    InteractionResult, ItemKey, ItemPart, ItemTooltipEvent, LevelRandomHost, LevelSide,
    LevelTickPostEvent, LevelTicksHost, ParticleKey, PlayerSetSpawnEvent,
    PreRemoveSideEffectsEvent, ProjectileImpactEvent, RegisterEntityRenderersEvent, Registrar,
    RegistrationContext, RightClickBlockEvent, ServerHost, StatefulBlockEntityEvent,
    UpdateShapeEvent, UseItemEvent,
};
use site::{Facing, Side};
use std::sync::{Arc, OnceLock};

/// The folded tent.
pub(crate) const ITEM: &str = "tents:tent";
/// The bag in the air.
pub(crate) const FLYING: &str = "tents:flying_tent";
/// One of the four blocks of an open tent, a bed to the game.
pub(crate) const BLOCK: &str = "tents:open_tent";

pub(crate) struct Keys {
    pub item: ItemKey,
    pub block: BlockKey,
    pub puff: ParticleKey,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

pub(crate) fn keys() -> Option<&'static Keys> {
    KEYS.get()
}

#[derive(Default)]
struct Tents;

#[mod_api::horizon_mod]
impl Hooks for Tents {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let keys = KEYS.get_or_init(|| Keys {
            item: r.item_key(ITEM),
            block: r.block_key(BLOCK),
            puff: r.particle_key("minecraft:poof"),
        });
        r.item_part(keys.item, BagPart);
        // On the block as well: once is enough.
        let kind = r.block_entity_type("open_tent").blocks(&[BLOCK]).build();
        r.block_entity_part(&kind, TentPart)
            .expect("tents: the tent's part attaches to its own type");
    }

    // ---- Server ----

    fn hears_projectile_impacts(&self, _: &dyn Host, event: &mut HearsProjectileImpactsEvent) {
        event.hears = true;
    }

    fn projectile_impact(
        &self,
        _: &mut dyn ServerHost,
        event: &mut ProjectileImpactEvent<'_>,
    ) -> Flow {
        if event.kind != FLYING {
            return Flow::Continue;
        }
        server::impact(event);
        Flow::Cancel
    }

    fn entity_join_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if event.kind == FLYING {
            server::joined(&*host, event.entity, event.dimension);
        }
        Flow::Continue
    }

    fn entity_leave_level(&self, _: &mut dyn ServerHost, event: &mut EntityLeaveLevelEvent<'_>) {
        if event.kind == FLYING {
            server::left(event.entity);
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            server::level_ticked(host, event.level);
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        if let HostSide::Server(host) = host
            && server::clicked(host, event.click)
        {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// Hitting a tent folds it, instead of breaking it.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        let Some(level) = player.level(&*host) else {
            return Flow::Continue;
        };
        if !server::is_tent(&*host, level, event.pos) {
            return Flow::Continue;
        }
        server::fold(host, level, event.pos, player);
        Flow::Cancel
    }

    /// One night in a tent: home stays home.
    fn player_set_spawn(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerSetSpawnEvent<'_>,
    ) -> Flow {
        let level = host.level(event.dimension);
        match (level, event.pos) {
            (Some(level), Some(pos)) if server::is_tent(&*host, level, pos) => Flow::Cancel,
            _ => Flow::Continue,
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
            .register(FLYING.to_owned(), Arc::new(client::Flying));
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        client::tick(host);
    }

    fn item_tooltip(&self, _: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        client::tooltip(event.stack, event.lines);
    }
}

/// The bag in the hand.
struct BagPart;

#[mod_api::horizon_part]
impl ItemPart for BagPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host
            && let Some(player) = host.player(event.player)
        {
            server::throw(host, player, event.hand);
        }
        Some(InteractionResult::Success)
    }
}

/// The four blocks, and the block entity of the first.
struct TentPart;

#[mod_api::horizon_part]
impl BlockPart for TentPart {
    /// The two beds of a tent stand and go together.
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let property = |state, key| level.state_property(state, key);
        let facing = Facing::parse(property(event.state, "facing")?)?;
        let side = Side::parse(property(event.state, "side")?)?;
        let (pos, from) = (event.pos, event.neighbour_pos);
        let towards = [from.x - pos.x, from.y - pos.y, from.z - pos.z];
        if towards != tent::neighbour(facing, side) {
            return None;
        }
        let same = |key| property(event.state, key) == property(event.neighbour, key);
        let whole = level.state_block(event.neighbour) == Some(BLOCK)
            && same("facing")
            && same("part")
            && !same("side");
        if whole {
            None
        } else {
            level.block_state_id("minecraft:air")
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for TentPart {
    fn stateful_block_entity(&self, _: &dyn Host, event: &mut StatefulBlockEntityEvent<'_>) {
        event.stateful = true;
    }

    /// Only the first block has one: it keeps the bag.
    fn block_entity(&self, level: LevelSide, event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        let level = match level {
            LevelSide::Server(level) | LevelSide::Client(level) => level,
        };
        let is = |key, value| level.state_property(event.state, key) == Some(value);
        (is("part", "foot") && is("side", "left")).then(Compound::new)
    }

    /// Gone without anyone folding it: the bag drops.
    fn pre_remove_side_effects(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        event.drops.extend(server::bag_in(&event.entity.nbt));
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
        *event.bounds = client::bounds(client::facing(host, event.state));
    }

    fn block_entity_view_distance(
        &self,
        _: &dyn ClientHost,
        event: &mut BlockEntityViewDistanceEvent<'_>,
    ) {
        event.distance = event.distance.max(96.0);
    }
}
