//! A case opened where it is carried. The menu's slots are the stack's own
//! contents, live: each click writes the stack in the same transaction, so
//! nothing is left to save when the menu closes, the player dies or the
//! server stops. The engine closes the menu once the case leaves its slot.
use crate::{SIZES, size_of};
use mod_api::{
    Hand, Host, ItemPlace, ItemResource, ItemStack, MenuReplace, MenuSlotPlace, PlaceProvider,
    PlayerRef, ServerHost, Text, Transaction,
};
use std::sync::{Mutex, PoisonError};

/// The place provider: inventory slots, by the number of the opening.
pub const PLACE: &str = "cases:inventory";
/// The off hand, in `ItemPlace::PlayerSlot`'s numbers.
pub const OFF_HAND: i32 = -106;

/// A case open in someone's inventory.
#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    key: u64,
    pub player: u128,
    /// Where the case is, in `ItemPlace::PlayerSlot`'s numbers.
    pub slot: i32,
    window: Option<i32>,
    /// The drag under way: its button, and the slots passed over.
    pub drag: Option<(i32, Vec<usize>)>,
}

#[derive(Default)]
struct Opened {
    last: u64,
    all: Vec<Open>,
}

impl Opened {
    /// A player has one menu: what they had open before is over.
    fn add(&mut self, player: u128, slot: i32) -> u64 {
        self.all.retain(|open| open.player != player);
        self.last += 1;
        self.all.push(Open {
            key: self.last,
            player,
            slot,
            window: None,
            drag: None,
        });
        self.last
    }

    fn of(&mut self, player: u128, window: i32) -> Option<&mut Open> {
        self.all
            .iter_mut()
            .find(|open| open.player == player && open.window == Some(window))
    }
}

static OPENED: Mutex<Opened> = Mutex::new(Opened {
    last: 0,
    all: Vec::new(),
});

fn opened<T>(f: impl FnOnce(&mut Opened) -> T) -> T {
    f(&mut OPENED.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Changes the case `player` has open in `window`, if it is one of ours.
pub fn with<T>(player: u128, window: i32, f: impl FnOnce(&mut Open) -> T) -> Option<T> {
    opened(|all| all.of(player, window).map(f))
}

pub fn closed(player: u128, window: i32) {
    opened(|all| {
        all.all
            .retain(|open| open.player != player || open.window != Some(window))
    });
}

/// The slot of `ItemPlace::PlayerSlot` for an inventory index: the hotbar,
/// the rest of the inventory, the off hand. No one wears a case.
pub fn place_slot(index: u32) -> Option<i32> {
    match index {
        0..36 => Some(index as i32),
        40 => Some(OFF_HAND),
        _ => None,
    }
}

/// What a `PlayerSlot` number is in a menu of `size` slots of its own, which
/// shows the inventory's 27, then the hotbar. None for the off hand.
pub fn menu_slot(size: usize, slot: i32) -> Option<usize> {
    match usize::try_from(slot).ok()? {
        slot @ 0..9 => Some(size + 27 + slot),
        slot @ 9..36 => Some(size + slot - 9),
        _ => None,
    }
}

pub fn open_hand(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) {
    let slot = match hand {
        Hand::Main => player.selected_slot(&*host).map(|slot| slot as i32),
        Hand::Off => Some(OFF_HAND),
    };
    if let Some(slot) = slot {
        open(host, player, slot);
    }
}

/// Opens the case in `slot` of the player's inventory, if there is one.
pub fn open(host: &mut dyn ServerHost, player: PlayerRef, slot: i32) {
    let entity = player.entity();
    if entity.is_alive(&*host) != Some(true) || player.is_spectator(&*host) != Some(false) {
        return;
    }
    let uuid = player.uuid();
    let place = ItemPlace::PlayerSlot { player: uuid, slot };
    let Some(stack) = place.stack(host) else {
        return;
    };
    let Some(size) = size_of(stack.item()) else {
        return;
    };
    let (id, slots) = SIZES[size];
    let menu = host
        .menu_keys()
        .into_iter()
        .find(|menu| menu.id(&*host) == id);
    // Only a command makes a pile of cases: whose contents would these be?
    let (Some(menu), 1) = (menu, stack.count()) else {
        return;
    };
    let key = opened(|all| all.add(uuid, slot));
    let title = title(&*host, &stack, id);
    let window = match player.open_mod_menu(host, menu, title, vec![], None, MenuReplace::InPlace) {
        Ok(Some(window)) => window,
        // Another mod said no.
        Ok(None) => return,
        Err(e) => {
            log::warn!("cases: {id} did not open: {e:?}");
            return;
        }
    };
    opened(|all| {
        if let Some(open) = all.all.iter_mut().find(|open| open.key == key) {
            open.window = Some(window);
        }
    });
    let places = (0..slots).map(|slot| MenuSlotPlace::ModItem {
        provider: PLACE,
        key,
        slot,
    });
    if let Err(e) = player.back_mod_menu_slots(host, window, places.collect()) {
        log::warn!("cases: {id} has no slots: {e:?}");
        if let Some(menu) = host.menu(uuid, window) {
            menu.close_container(host);
        }
        return;
    }
    entity.play_sound(host, "minecraft:item.armor.equip_leather", 0.6, 0.9);
}

fn title(host: &dyn Host, stack: &ItemStack, id: &str) -> Text {
    let key = format!("block.{}", id.replace(':', "."));
    stack
        .display_name(host)
        .unwrap_or_else(|| Text::translate(key, vec![]))
}

#[cfg(test)]
impl Open {
    pub fn in_slot(slot: i32) -> Self {
        Self {
            key: 1,
            player: 1,
            slot,
            window: Some(1),
            drag: None,
        }
    }
}

/// The inventory slot of an opening, as the engine reaches it.
pub struct Inventory;

impl Inventory {
    fn place(key: u64) -> Option<ItemPlace> {
        opened(|all| {
            all.all
                .iter()
                .find(|open| open.key == key)
                .map(|open| ItemPlace::PlayerSlot {
                    player: open.player,
                    slot: open.slot,
                })
        })
    }
}

impl PlaceProvider for Inventory {
    fn stack(&self, host: &mut dyn ServerHost, key: u64) -> Option<ItemStack> {
        Self::place(key)?.stack(host)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        key: u64,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        Self::place(key).map_or(0, |place| place.insert(host, tx, resource, amount))
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        key: u64,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        Self::place(key).map_or(0, |place| place.extract(host, tx, resource, amount))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_another_case_ends_the_first() {
        let mut all = Opened::default();
        let first = all.add(1, 4);
        let other = all.add(2, 4);
        let second = all.add(1, OFF_HAND);
        assert!(first < other && other < second, "a key is never used again");
        let keys: Vec<u64> = all.all.iter().map(|open| open.key).collect();
        assert_eq!(keys, [other, second]);
    }

    #[test]
    fn a_window_is_its_player_s_only() {
        let mut all = Opened::default();
        all.add(1, 4);
        assert!(all.of(1, 7).is_none(), "not open yet");
        all.all[0].window = Some(7);
        assert!(all.of(1, 7).is_some());
        assert!(all.of(2, 7).is_none());
        assert!(all.of(1, 8).is_none());
    }

    #[test]
    fn the_slots_of_an_inventory() {
        assert_eq!(place_slot(0), Some(0));
        assert_eq!(place_slot(35), Some(35));
        assert_eq!(place_slot(36), None, "boots");
        assert_eq!(place_slot(40), Some(OFF_HAND));
        assert_eq!(place_slot(255), None);
        assert_eq!(menu_slot(9, 0), Some(36), "the hotbar comes last");
        assert_eq!(menu_slot(9, 9), Some(9));
        assert_eq!(menu_slot(9, 35), Some(35));
        assert_eq!(menu_slot(9, OFF_HAND), None);
    }
}
