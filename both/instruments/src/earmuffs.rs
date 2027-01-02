//! The ear defenders (`instruments:earmuffs`), worn on the head: every
//! instrument, one's own too, is heard a quarter as loud by who wears them.
//!
//! The quieting is the sound's own gain, not its volume, which also says how
//! far it carries. The game asks about each note as it starts and again each
//! tick it sounds, so a note playing when they go on or off follows.
use mod_api::{ClientHost, EquipmentSlot, Identifier, ItemStack, LivingRef};
use std::sync::atomic::{AtomicBool, Ordering};

pub const ITEM: &str = "instruments:earmuffs";
/// The gain of an instrument's sound with them on.
const QUIET: f32 = 0.25;

/// Whether the local player wears them: the sound engine, which asks, sees
/// nothing of the game.
static WORN: AtomicBool = AtomicBool::new(false);

/// The gain `sound`, now at `gain`, should have: instruments' sounds only, the
/// rest (and another mod's edit of theirs) left as it is.
fn gain(sound: &str, gain: f32, worn: bool) -> f32 {
    match sound.starts_with("instruments:") {
        true if worn => QUIET,
        // Ours from when they were on.
        true if gain == QUIET => 1.0,
        _ => gain,
    }
}

pub fn heard(sound: &str, current: f32) -> f32 {
    gain(sound, current, WORN.load(Ordering::Relaxed))
}

pub fn tick(host: &dyn ClientHost) {
    let head = host
        .local_player()
        .and_then(|p| LivingRef::new(p.entity()).equipment(host, EquipmentSlot::Head));
    let worn = head.is_some_and(|stack| is_earmuffs(host, &stack));
    WORN.store(worn, Ordering::Relaxed);
}

pub fn is_earmuffs(host: &dyn mod_api::Host, stack: &ItemStack) -> bool {
    Identifier::parse(ITEM)
        .ok()
        .and_then(|id| host.item_key(&id))
        == Some(stack.item())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_instruments_are_quieter_and_come_back() {
        let note = "instruments:trumpet.g2.67";
        assert_eq!(gain(note, 1.0, true), QUIET);
        assert_eq!(gain(note, QUIET, true), QUIET);
        assert_eq!(gain(note, QUIET, false), 1.0);
        assert_eq!(gain(note, 0.6, false), 0.6);
        for other in ["minecraft:block.note_block.bell", "voicechat:voice"] {
            assert_eq!(gain(other, 1.0, true), 1.0);
            assert_eq!(gain(other, QUIET, false), QUIET);
        }
    }
}
