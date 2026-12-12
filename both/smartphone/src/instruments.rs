//! What the optional `instruments` mod gives the phone: the instruments Le
//! leboncoin sells, and the bottle caps they are paid with. Without it, the
//! app shows its offers but sells nothing, and no cap drops anywhere.
//!
//! What the phone calls, from `instruments`:
//! - `instrument_stack(host: &dyn ServerHost, kind: &str, rarity: u8, wear: u8) -> Option<ItemStack>`:
//!   one instrument, `kind` as in `le-bon-plan.json` (`trumpet`), rarity 0
//!   (Normal) to 4 (Légendaire), wear 0 (neuf) to 2 (très poqué);
//! - `count_caps(host: &dyn ServerHost, player: PlayerRef) -> u32`;
//! - `take_caps(host: &mut dyn ServerHost, player: PlayerRef, count: u32) -> bool`:
//!   all of them or none.
use crate::server::item;
use mod_api::{ItemStack, PlayerRef, ServerHost};

/// The caps' item, from the instruments mod.
pub const CAP: &str = "instruments:bottle_cap";

pub fn installed(host: &dyn ServerHost) -> bool {
    #[allow(unused_mut)]
    let mut installed = false;
    mod_api::if_installed!(host, instruments, {
        installed = true;
    });
    installed
}

#[cfg_attr(not(feature = "instruments"), allow(unused_variables))]
pub fn stack(host: &dyn ServerHost, kind: &str, rarity: u8, wear: u8) -> Option<ItemStack> {
    #[allow(unused_mut)]
    let mut stack = None;
    mod_api::if_installed!(host, instruments, {
        stack = instruments::instrument_stack(host, kind, rarity, wear);
    });
    stack
}

#[cfg_attr(not(feature = "instruments"), allow(unused_variables))]
pub fn caps(host: &dyn ServerHost, player: PlayerRef) -> u32 {
    #[allow(unused_mut)]
    let mut caps = 0;
    mod_api::if_installed!(host, instruments, {
        caps = instruments::count_caps(host, player);
    });
    caps
}

#[cfg_attr(not(feature = "instruments"), allow(unused_variables))]
pub fn take_caps(host: &mut dyn ServerHost, player: PlayerRef, count: u32) -> bool {
    #[allow(unused_mut)]
    let mut taken = false;
    mod_api::if_installed!(host, instruments, {
        taken = instruments::take_caps(host, player, count);
    });
    taken
}

/// `count` caps, in stacks of 64; none when the game has no caps.
pub fn cap_stacks(host: &dyn ServerHost, count: u32) -> Vec<ItemStack> {
    let Some(key) = item(host, CAP) else {
        return Vec::new();
    };
    let mut stacks = Vec::new();
    let mut left = count;
    while left > 0 {
        let n = left.min(64);
        stacks.extend(ItemStack::new(key, n));
        left -= n;
    }
    stacks
}
