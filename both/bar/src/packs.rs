//! The packs of Kro, blocks emptied one bottle at a time. How many are left
//! is in the block's own state (`left`, 1 to the pack's size): the world
//! saves it and sends it to everyone, two players on the same tick are
//! served one after the other, and the broken pack's item carries it
//! (`minecraft:block_state`; its loot table) back to where it is put down.
use crate::{give, now_playing};
use mod_api::{
    BlockClick, BlockKey, BlockPart, BlockState, BlockUpdateFlags, ClientHost, Host,
    HostBlockStates, ItemStack, LevelHost, LevelRef, PlayerRef, ServerHost, SoundSource,
    StateForPlacementEvent, Tag,
};
use std::sync::OnceLock;

pub const SIZES: [u32; 5] = [6, 12, 24, 48, 144];
const LEFT: &str = "left";

static BLOCKS: OnceLock<Vec<(BlockKey, u32)>> = OnceLock::new();

pub fn register(r: &mut dyn mod_api::Registrar) {
    let blocks: Vec<(BlockKey, u32)> = SIZES
        .map(|size| (r.block_key(&format!("bar:pack_{size}")), size))
        .to_vec();
    for (block, _) in &blocks {
        r.block_part(*block, Pack);
    }
    let _ = BLOCKS.set(blocks);
}

/// What a pack of `left` becomes once a Kro is taken: the new count, None
/// for no pack at all.
fn after(left: u32) -> Option<u32> {
    left.checked_sub(1).filter(|n| *n > 0)
}

/// The pack at the click and what is left in it.
fn pack_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(BlockState, u32)> {
    let state = level.block_state(host, pos)?;
    let states = host.block_states();
    let blocks = BLOCKS.get()?;
    blocks.iter().find(|(block, _)| *block == state.block())?;
    let left = state.property(&states, LEFT).ok()??.parse().ok()?;
    Some((state, left))
}

/// Whether the click takes a Kro: sneaking, whatever is in the hand is used
/// or placed, a pack on another among them.
fn takes(host: &dyn Host, player: PlayerRef, click: &BlockClick<'_>) -> bool {
    let sneaking = player.entity().is_shift_key_down(host) == Some(true);
    now_playing(host, player) && !(sneaking && click.stack.is_some())
}

/// On the client: the arm swings, the server does the rest.
pub fn would_take(host: &dyn ClientHost, click: &BlockClick<'_>) -> bool {
    let Some(level) = host.level(click.dimension.key().id()) else {
        return false;
    };
    pack_at(host, level, click.pos).is_some()
        && host
            .local_player()
            .is_some_and(|player| takes(host, player, click))
}

/// A Kro out of the pack that was clicked, into the player's inventory. True
/// when the click was for that.
pub fn take(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let (Some(level), Some(player)) = (
        host.level(click.dimension.key().id()),
        host.player(click.player),
    ) else {
        return false;
    };
    let Some((state, left)) = pack_at(&*host, level, click.pos) else {
        return false;
    };
    if !takes(&*host, player, click) {
        return false;
    }
    let Some(beer) = crate::item(&*host, "instruments:beer").map(ItemStack::of) else {
        return true;
    };
    // The bottle leaves the pack before anyone holds it.
    let taken = match after(left) {
        Some(n) => state
            .with(&host.block_states(), LEFT, &n.to_string())
            .is_ok_and(|state| {
                level.set_block(
                    host,
                    click.pos,
                    state,
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                ) == Ok(true)
            }),
        None => level.remove_block(host, click.pos, false),
    };
    if taken {
        give(host, player, beer);
        let at = click.pos.map(|c| f64::from(c) + 0.5);
        let sound = "minecraft:block.decorated_pot.insert";
        level.play_sound(host, sound, at, SoundSource::Blocks, 0.7, 1.4);
    }
    true
}

/// How many are left in a pack's item, and its size.
pub fn count(host: &dyn Host, stack: &ItemStack) -> Option<(u32, u32)> {
    let block = host.item_block(stack.item())?;
    let (_, size) = *BLOCKS.get()?.iter().find(|(pack, _)| *pack == block)?;
    let left = stack.components().and_then(|c| {
        let Some(Tag::Compound(state)) = c.as_nbt().get(&"minecraft:block_state".into()) else {
            return None;
        };
        match state.get(&LEFT.into()) {
            Some(Tag::String(n)) => n.to_string_lossy().parse().ok(),
            _ => None,
        }
    });
    Some((left.unwrap_or(size), size))
}

struct Pack;

#[mod_api::horizon_part]
impl BlockPart for Pack {
    /// Its front to who puts it down.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let front = front(event.context.yaw);
        Some(Some(level.state_with_property(
            event.state,
            "facing",
            front,
        )?))
    }
}

/// The side that looks at a player turned `yaw`.
fn front(yaw: f32) -> &'static str {
    let turns = (yaw / 90.0).round().rem_euclid(4.0) as usize;
    ["north", "east", "south", "west"][turns % 4]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_gives_as_many_as_it_holds() {
        for size in SIZES {
            let (mut left, mut taken) = (Some(size), 0);
            while let Some(n) = left {
                left = after(n);
                taken += 1;
            }
            assert_eq!(taken, size);
        }
        assert_eq!(after(0), None);
    }

    /// The files `scripts/dessiner-bar.py` made say the same sizes.
    #[test]
    fn every_count_has_its_state_and_its_model() {
        for size in SIZES {
            let root = env!("CARGO_MANIFEST_DIR");
            let read = |path: String| std::fs::read_to_string(format!("{root}/{path}")).unwrap();
            let block = read(format!("data/bar/horizon/block/pack_{size}.json"));
            let states = read(format!("assets/bar/blockstates/pack_{size}.json"));
            for left in 1..=size {
                assert!(block.contains(&format!("\"{left}\"")), "{size}: {left}");
                for facing in ["north", "east", "south", "west"] {
                    let state = format!("\"facing={facing},left={left}\"");
                    assert!(states.contains(&state), "{size}: {state}");
                }
            }
            assert!(!block.contains(&format!("\"{}\"", size + 1)));
            assert!(block.contains(&format!("\"left\": \"{size}\"")), "full");
            let loot = read(format!("data/bar/loot_table/blocks/pack_{size}.json"));
            assert!(loot.contains("minecraft:copy_state"));
            assert!(loot.contains(&format!("\"left\": \"{size}\"")));
        }
    }

    #[test]
    fn the_front_looks_at_the_player() {
        // Turned south (0), they see the block's north side.
        assert_eq!(front(0.0), "north");
        assert_eq!(front(90.0), "east");
        assert_eq!(front(-90.0), "west");
        assert_eq!(front(178.0), "south");
    }
}
