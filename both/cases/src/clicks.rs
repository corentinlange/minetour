//! The clicks on a carried case that the engine leaves to the mod: number
//! keys, dropping, drags and double clicks (it does the plain clicks and the
//! shift clicks itself). Each is one transaction: everything moves, or
//! nothing does.
use crate::bag::{self, OFF_HAND, Open};
use mod_api::{
    HostTransaction, ItemPlace, ItemResource, MenuClickedEvent, MenuRef, PlayerRef, ServerHost,
};

// `ContainerInput`'s numbers.
const SWAP: i32 = 2;
const THROW: i32 = 4;
const DRAG: i32 = 5;
const COLLECT: i32 = 6;
/// The off hand's number in a swap.
const OFF_HAND_KEY: i32 = 40;

/// What a click asks for, the case's own slot left out of it.
#[derive(Debug, PartialEq)]
enum Ask {
    Swap(usize, Key),
    Throw(usize, bool),
    /// The held stack in equal parts, or one in each slot.
    Spread(Vec<usize>, bool),
    Collect,
}

#[derive(Debug, PartialEq)]
enum Key {
    Hotbar(usize),
    OffHand,
}

/// Reads a click in a menu of `size` slots before the inventory's 36. Drags
/// come in three parts: only the last asks for something.
fn read(open: &mut Open, size: usize, slot: i32, button: i32, mode: i32) -> Option<Ask> {
    let own = bag::menu_slot(size, open.slot);
    let slot = usize::try_from(slot)
        .ok()
        .filter(|slot| *slot < size + 36 && Some(*slot) != own);
    if mode != DRAG {
        open.drag = None;
    }
    match (mode, button) {
        (SWAP, 0..9) => {
            let key = size + 27 + button as usize;
            (Some(key) != own).then_some(Ask::Swap(slot?, Key::Hotbar(key)))
        }
        (SWAP, OFF_HAND_KEY) => (open.slot != OFF_HAND).then_some(Ask::Swap(slot?, Key::OffHand)),
        (THROW, 0 | 1) => Some(Ask::Throw(slot?, button == 1)),
        // The right and left buttons, not the creative mode's middle one.
        (DRAG, 0 | 4) => {
            open.drag = Some((button, Vec::new()));
            None
        }
        (DRAG, 1 | 5) => {
            let (started, slots) = open.drag.as_mut()?;
            if *started == button - 1 && !slots.contains(&slot?) {
                slots.push(slot?);
            }
            None
        }
        (DRAG, 2 | 6) => {
            let (started, slots) = open.drag.take()?;
            (started == button - 2 && !slots.is_empty()).then_some(Ask::Spread(slots, started == 4))
        }
        (COLLECT, _) => Some(Ask::Collect),
        _ => None,
    }
}

pub fn clicked(host: &mut dyn ServerHost, event: &MenuClickedEvent) {
    let (Some(menu), Some(player)) = (host.menu(event.uuid, event.window), host.player(event.uuid))
    else {
        return;
    };
    let Some(size) = menu.slot_count(&*host).and_then(|all| all.checked_sub(36)) else {
        return;
    };
    let ask = bag::with(event.uuid, event.window, |open| {
        let own = bag::menu_slot(size, open.slot);
        (read(open, size, event.slot, event.button, event.mode), own)
    });
    let Some((Some(ask), own)) = ask else {
        return;
    };
    let at = |slot| ItemPlace::MenuSlot { menu, slot };
    let cursor = menu.cursor();
    match ask {
        Ask::Swap(slot, Key::Hotbar(key)) => exchange(host, &at(slot), &at(key)),
        Ask::Swap(slot, Key::OffHand) => {
            let hand = ItemPlace::PlayerSlot {
                player: event.uuid,
                slot: OFF_HAND,
            };
            exchange(host, &at(slot), &hand);
        }
        Ask::Throw(slot, all) => {
            if cursor.resource(host).is_none() {
                throw(host, player, &at(slot), all);
            }
        }
        Ask::Spread(slots, one) => {
            let each = match one {
                true => 1,
                false => (cursor.amount(host) / slots.len() as u32).max(1),
            };
            for slot in slots {
                shift(host, &cursor, &at(slot), each);
            }
        }
        Ask::Collect => collect(host, menu, size + 36, own),
    }
}

/// Moves up to `most` of what is in `from` to `to`, as it fits.
fn shift(host: &mut dyn ServerHost, from: &ItemPlace, to: &ItemPlace, most: u32) {
    let _ = host.transaction(|host, tx| {
        let Some(what) = from.resource(host) else {
            return Ok(());
        };
        let most = most.min(from.amount(host));
        let put = to.insert(host, tx, &what, most);
        match from.extract(host, tx, &what, put) == put {
            true => Ok(()),
            false => Err(()),
        }
    });
}

/// Two whole stacks change places, if each may be where the other was.
fn exchange(host: &mut dyn ServerHost, a: &ItemPlace, b: &ItemPlace) {
    let _ = host.transaction(|host, tx| {
        let whole = |host: &mut dyn ServerHost, place: &ItemPlace| {
            let what: Option<ItemResource> = place.resource(host);
            what.map(|what| (what, place.amount(host)))
        };
        let (was_a, was_b) = (whole(host, a), whole(host, b));
        for (place, stack) in [(a, &was_a), (b, &was_b)] {
            if let Some((what, n)) = stack
                && place.extract(host, tx, what, *n) != *n
            {
                return Err(());
            }
        }
        for (place, stack) in [(a, &was_b), (b, &was_a)] {
            if let Some((what, n)) = stack
                && place.insert(host, tx, what, *n) != *n
            {
                return Err(());
            }
        }
        Ok(())
    });
}

/// Out of the slot and into the world, or still in the slot.
fn throw(host: &mut dyn ServerHost, player: PlayerRef, from: &ItemPlace, all: bool) {
    let _ = host.transaction(|host, tx| {
        let Some(mut stack) = from.stack(host) else {
            return Ok(());
        };
        if !all {
            stack.set_count(1).map_err(drop)?;
        }
        let what = ItemResource::of(&stack);
        if from.extract(host, tx, &what, stack.count()) != stack.count() {
            return Err(());
        }
        match player.drop_stack(host, stack, true) {
            Ok(None) => Ok(()),
            _ => Err(()),
        }
    });
}

/// A double click: the held stack is made up from the slots that have more
/// of it, those that are not full first.
fn collect(host: &mut dyn ServerHost, menu: MenuRef, slots: usize, own: Option<usize>) {
    let cursor = menu.cursor();
    let Some(held) = cursor.resource(host) else {
        return;
    };
    let full = host.max_stack_size(held.item()).unwrap_or(1);
    for whole in [false, true] {
        for slot in (0..slots).filter(|slot| Some(*slot) != own) {
            let from = ItemPlace::MenuSlot { menu, slot };
            if from.resource(host).as_ref() == Some(&held) && (from.amount(host) >= full) == whole {
                shift(host, &from, &cursor, u32::MAX);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{item, with_host};
    use mod_api::testing::FakeHost;

    /// A small case, 9 slots, held in the hotbar's third: slot 38.
    fn open() -> Open {
        Open::in_slot(2)
    }

    fn one(slot: i32, button: i32, mode: i32) -> Option<Ask> {
        read(&mut open(), 9, slot, button, mode)
    }

    #[test]
    fn nothing_moves_the_open_case() {
        assert_eq!(one(38, 1, THROW), None);
        assert_eq!(one(38, 0, SWAP), None, "its slot with another key");
        assert_eq!(one(0, 2, SWAP), None, "its key on another slot");
        assert_eq!(one(0, 3, SWAP), Some(Ask::Swap(0, Key::Hotbar(39))));
        let mut off_hand = Open::in_slot(OFF_HAND);
        assert_eq!(read(&mut off_hand, 9, 0, 40, SWAP), None);
        assert_eq!(one(0, 40, SWAP), Some(Ask::Swap(0, Key::OffHand)));
    }

    #[test]
    fn clicks_outside_the_menu_do_nothing() {
        for slot in [-999, -1, 45, i32::MAX] {
            assert_eq!(one(slot, 1, THROW), None, "{slot}");
            assert_eq!(one(slot, 0, SWAP), None, "{slot}");
        }
        assert_eq!(one(0, 9, SWAP), None, "no such key");
        assert_eq!(one(0, -1, SWAP), None);
        assert_eq!(one(0, 0, 3), None, "the creative copy");
    }

    #[test]
    fn a_drag_is_one_ask_at_its_end() {
        let mut open = open();
        let mut click = |slot, button, mode| read(&mut open, 9, slot, button, mode);
        assert_eq!(click(-999, 0, DRAG), None);
        for slot in [0, 1, 1, 38, 4] {
            assert_eq!(click(slot, 1, DRAG), None);
        }
        assert_eq!(
            click(-999, 2, DRAG),
            Some(Ask::Spread(vec![0, 1, 4], false))
        );
        assert_eq!(click(-999, 2, DRAG), None, "over");

        click(-999, 4, DRAG);
        click(3, 5, DRAG);
        assert_eq!(click(-999, 6, DRAG), Some(Ask::Spread(vec![3], true)));

        click(-999, 0, DRAG);
        click(3, 1, DRAG);
        assert_eq!(click(-999, 6, DRAG), None, "another button's end");

        click(-999, 0, DRAG);
        click(3, 1, DRAG);
        click(5, 0, THROW);
        assert_eq!(click(-999, 2, DRAG), None, "broken off by another click");

        click(-999, 8, DRAG);
        click(3, 9, DRAG);
        assert_eq!(click(-999, 10, DRAG), None, "the creative drag");
    }

    /// Two slots of a player's inventory stand for any two places.
    fn inventory(
        test: impl FnOnce(&mut FakeHost, &dyn Fn(i32) -> ItemPlace, &dyn Fn(&FakeHost) -> Vec<u32>),
    ) {
        with_host(|host| {
            let level = host.level.level();
            let slots = &mut host.players.join(1, 10, level).slots;
            slots.clear();
            let place = |slot| ItemPlace::PlayerSlot { player: 1, slot };
            let counts = |host: &FakeHost| {
                let slots = &host.players.get(1).unwrap().slots;
                (0..3)
                    .map(|n| slots.get(&n).map_or(0, |stack| stack.count()))
                    .collect()
            };
            test(host, &place, &counts);
        });
    }

    #[test]
    fn a_swap_moves_two_stacks_or_none() {
        inventory(|host, place, counts| {
            let (stone, bow) = (
                item(host, "minecraft:stone", 40),
                item(host, "minecraft:bow", 1),
            );
            let slots = &mut host.players.get_mut(1).unwrap().slots;
            slots.insert(0, stone);
            slots.insert(1, bow);
            exchange(host, &place(0), &place(1));
            assert_eq!(counts(host), [1, 40, 0]);
            exchange(host, &place(1), &place(2));
            assert_eq!(counts(host), [1, 0, 40], "into an empty slot");
            // A place that takes nothing: both stay.
            let nowhere = ItemPlace::PlayerSlot { player: 2, slot: 0 };
            exchange(host, &place(2), &nowhere);
            assert_eq!(counts(host), [1, 0, 40]);
        });
    }

    #[test]
    fn a_move_takes_no_more_than_there_is() {
        inventory(|host, place, counts| {
            let stone = item(host, "minecraft:stone", 10);
            host.players.get_mut(1).unwrap().slots.insert(0, stone);
            shift(host, &place(0), &place(1), 4);
            assert_eq!(counts(host), [6, 4, 0]);
            shift(host, &place(0), &place(1), u32::MAX);
            assert_eq!(counts(host), [0, 10, 0]);
            shift(host, &place(0), &place(1), 1);
            assert_eq!(counts(host), [0, 10, 0], "nothing left to move");
        });
    }
}
