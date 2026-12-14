//! Beto: an orange concrete mixer full of Jacqueline, a cocktail of white
//! wine and grenadine that never runs dry. A right click on it with an
//! ecocup fills the cup; drinking it gives the nausea, and each Jacqueline
//! more adds a level and twenty seconds to it. Past the first level the
//! view sways too, more with each one. Ecocups are crafted from glass
//! panes and dyed in a crafting table like leather; a cup keeps its colour
//! full and empty. The mixer can't be crafted.
//!
//! Installed on the server and on every client (`side = "both"`): the
//! server fills the cups and gives the nausea; each client draws the
//! blocks and items and sways its own view.

mod drink;

use mod_api::{
    BlockKey, BlockPart, BlockState, CameraShakeEvent, ClientHost, ClientTickPostEvent, EffectKey,
    Flow, Hooks, Host, HostSide, InteractionResult, ItemKey, ItemStack, LevelHost,
    LivingEntityUseItemFinishEvent, LivingRef, PlayerRef, Registrar, RegistrationContext,
    RightClickBlockEvent, ServerHost, SoundSource, StateForPlacementEvent,
};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// The component that holds an ecocup's colour, as leather's.
const DYED: &str = "minecraft:dyed_color";

/// What the mod reads and makes.
struct Keys {
    mixer: BlockKey,
    ecocup: ItemKey,
    jacqueline: ItemKey,
    nausea: EffectKey,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

fn keys() -> Option<&'static Keys> {
    KEYS.get()
}

/// The client's ticks, for the sway's rhythm.
static TICKS: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
struct Beto;

#[mod_api::horizon_mod]
impl Hooks for Beto {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let mixer = r.block_key("beto:concrete_mixer");
        let _ = KEYS.set(Keys {
            mixer,
            ecocup: r.item_key("beto:ecocup"),
            jacqueline: r.item_key("beto:jacqueline"),
            nausea: r.effect_key("minecraft:nausea"),
        });
        r.block_part(mixer, Mixer);
    }

    // ---- Both sides ----

    /// An ecocup on the mixer: filled with Jacqueline. The client only
    /// swings the hand; the server fills it.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let click = event.click;
        let Some(keys) = keys() else {
            return Flow::Continue;
        };
        if click.stack.is_none_or(|s| s.item() != keys.ecocup) {
            return Flow::Continue;
        }
        let dimension = click.dimension.key().id();
        let mixer_at = |host: &dyn Host| {
            host.level(dimension)
                .and_then(|level| level.block(host, click.pos))
                == Some(keys.mixer)
        };
        match host {
            HostSide::Server(host) => {
                if !mixer_at(&*host) {
                    return Flow::Continue;
                }
                if let Some(player) = host.player(click.player) {
                    fill(host, player, click.hand, click.pos, dimension, keys);
                }
            }
            HostSide::Client(host) => {
                if !mixer_at(&*host) {
                    return Flow::Continue;
                }
            }
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    /// A Jacqueline drunk: the cup comes back in its colour, and the nausea
    /// grows.
    fn living_entity_use_item_finish(
        &self,
        host: HostSide,
        event: &mut LivingEntityUseItemFinishEvent<'_>,
    ) {
        let Some(keys) = keys() else {
            return;
        };
        if event.entity.is_some() || event.stack.item() != keys.jacqueline {
            return;
        }
        // The game gave back a plain ecocup (its use remainder): this one's colour.
        if let Some(cup) = event.result.as_mut()
            && cup.item() == keys.ecocup
        {
            cup.copy_component_from(event.stack, DYED);
        }
        if let HostSide::Server(host) = host
            && let Some(player) = host.players().acting_player()
        {
            drunk(host, player, keys.nausea);
        }
    }

    // ---- Client ----

    fn client_tick_post(&self, _: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        TICKS.fetch_add(1, Ordering::Relaxed);
    }

    /// Past the first level of nausea, the view sways, more at each level
    /// (scaled by the player's Distortion Effects, as the game's own).
    fn camera_shake(&self, host: &dyn ClientHost, event: &mut CameraShakeEvent<'_>) {
        let Some(keys) = keys() else {
            return;
        };
        let Some(player) = host.local_player() else {
            return;
        };
        let living = LivingRef::new(player.entity());
        let Some(nausea) = living.effect(host, keys.nausea) else {
            return;
        };
        let blend = living
            .effect_blend_factor(host, keys.nausea, event.partial)
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        let time = TICKS.load(Ordering::Relaxed) as f64 + f64::from(event.partial);
        let [pitch, yaw, roll] = drink::sway(nausea.amplifier, time);
        event.shake.pitch += pitch * blend;
        event.shake.yaw += yaw * blend;
        event.shake.roll += roll * blend;
    }
}

/// The mixer set down facing whoever puts it there.
struct Mixer;

#[mod_api::horizon_part]
impl BlockPart for Mixer {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = drink::facing(event.context.yaw);
        Some(Some(level.state_with_property(
            event.state,
            "facing",
            facing,
        )?))
    }
}

/// `player`'s ecocup in `hand`, held to the mixer at `pos`, filled: a cup
/// alone turns into a Jacqueline, one of a stack comes out full beside the
/// rest. In creative mode the empty cups stay.
fn fill(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: mod_api::Hand,
    pos: [i32; 3],
    dimension: &str,
    keys: &Keys,
) {
    let living = LivingRef::new(player.entity());
    let Some(cup) = living.hand_item(&*host, hand) else {
        return;
    };
    let Some(mut full) = ItemStack::new(keys.jacqueline, 1) else {
        return;
    };
    full.copy_component_from(&cup, DYED);
    let creative = player.is_creative(&*host).unwrap_or(false);
    if cup.count() == 1 && !creative {
        let _ = living.set_hand_item(host, hand, Some(full));
    } else {
        if !creative {
            let _ = living.set_hand_item(host, hand, cup.shrink(1));
        }
        if let Err(e) = player.give_stack(host, full.clone()) {
            log::debug!("beto: the inventory is full ({e:?}): the Jacqueline drops");
            if let (Some(level), Some(at)) = (
                player.entity().level(&*host),
                player.entity().position(&*host),
            ) {
                let _ = level.spawn_item(host, at[0], at[1] + 0.5, at[2], full, 10);
            }
        }
    }
    if let Some(level) = host.level(dimension) {
        let at = pos.map(|c| f64::from(c) + 0.5);
        let _ = level.play_sound(
            host,
            "minecraft:item.bottle.fill",
            at,
            SoundSource::Blocks,
            1.0,
            1.0,
        );
    }
}

/// `player` drank a Jacqueline: one more level of nausea, and longer.
fn drunk(host: &mut dyn ServerHost, player: PlayerRef, nausea: EffectKey) {
    let living = LivingRef::new(player.entity());
    let now = living
        .effect(&*host, nausea)
        .map(|e| (e.duration, e.amplifier));
    let (ticks, level) = drink::stacked(now);
    let effect = mod_api::ActiveEffect::new(nausea, ticks, level, false, true, true);
    let _ = living.add_effect(host, &effect);
}
