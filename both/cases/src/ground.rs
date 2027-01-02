//! A case on the ground: its contents are the block's slots while it stands,
//! and go back into the stack when it goes.
use crate::{SIZES, item_of, size_of};
use mod_api::{
    BlockEntityRef, Compound, Host, HostTransaction, InventoryMoveItemEvent, ItemKey, ItemStack,
    LevelRef, ModContainerViewersEvent, ServerHost, SoundSource, Tag,
};
use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};

const CONTAINER: &str = "minecraft:container";
/// What the block remembers of the stack it was: its components, the
/// contents apart.
const CASE: &str = "case";

/// Each item's id. The hook that gives the drops has no host to ask.
static IDS: RwLock<Option<HashMap<ItemKey, String>>> = RwLock::new(None);

pub fn learn_ids(host: &dyn Host) {
    let ids = host.item_keys().into_iter().map(|key| (key, key.id(host)));
    *IDS.write().unwrap_or_else(PoisonError::into_inner) = Some(ids.collect());
}

/// The side that looks at a player turned `yaw`.
pub fn front(yaw: f32) -> &'static str {
    let turns = (yaw / 90.0).round().rem_euclid(4.0) as usize;
    ["north", "east", "south", "west"][turns % 4]
}

/// The case was put down: what was in the stack goes to the block's slots.
pub fn unpack(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stack: &ItemStack) {
    let Some(entity) = host.block_entity(level, pos) else {
        log::error!("cases: nothing holds the contents of the case at {pos:?}");
        return;
    };
    let (case, contents) = unpacked(&*host, stack);
    if fill(host, entity, case, contents).is_err() {
        log::error!("cases: the case at {pos:?} could not be unpacked");
        if let Err(e) = entity.replace_data(host, saved(components(stack))) {
            log::error!("cases: nor kept: {e:?}");
        }
    }
    // For the menu's title. The name itself, with its colours, is in `case`.
    if let Some(name) = stack.display_name_plain(&*host) {
        let _ = entity.set_name(host, Some(&name));
    }
}

fn components(stack: &ItemStack) -> Compound {
    stack.components().map(Compound::from).unwrap_or_default()
}

fn saved(case: Compound) -> Compound {
    [(CASE.into(), Tag::Compound(case))].into()
}

/// What the block remembers of a stack, and what goes to its slots. When
/// any of it can't be read, the block keeps it all and gives it back as it
/// came when it is broken.
fn unpacked(host: &dyn Host, stack: &ItemStack) -> (Compound, Vec<(u32, ItemStack)>) {
    let whole = components(stack);
    let slots = size_of(stack.item()).map_or(0, |size| SIZES[size].1);
    let mut case = whole.clone();
    match contents(host, case.remove(&CONTAINER.into()), slots) {
        Some(contents) => (case, contents),
        None => {
            log::error!("cases: a case's contents can't be read, it stays packed");
            (whole, Vec::new())
        }
    }
}

/// What a stack's `minecraft:container` holds, by slot.
fn contents(
    host: &dyn Host,
    container: Option<Tag>,
    slots: usize,
) -> Option<Vec<(u32, ItemStack)>> {
    let entries = match container {
        Some(Tag::List(entries)) => entries,
        Some(_) => return None,
        None => Vec::new(),
    };
    let read = |entry: &Tag| {
        let Tag::Compound(entry) = entry else {
            return None;
        };
        let (Some(Tag::Int(slot)), Some(Tag::Compound(item))) =
            (entry.get(&"slot".into()), entry.get(&"item".into()))
        else {
            return None;
        };
        let slot = u32::try_from(*slot).ok().filter(|n| (*n as usize) < slots);
        Some((slot?, ItemStack::from_nbt(host, item)?))
    };
    entries.iter().map(read).collect()
}

fn fill(
    host: &mut dyn ServerHost,
    entity: BlockEntityRef,
    case: Compound,
    contents: Vec<(u32, ItemStack)>,
) -> Result<(), ()> {
    host.transaction(|host, tx| {
        entity.replace_data(host, saved(case)).map_err(drop)?;
        for (slot, stack) in contents {
            if entity.set_item_slot(host, tx, slot, Some(stack)) != Ok(true) {
                return Err(());
            }
        }
        Ok(())
    })
}

/// What the case `id` drops, from its saved data and its slots: itself with
/// its contents, then whatever could not be put back in it.
pub fn packed(id: &str, saved: &Compound, slots: Vec<Option<ItemStack>>) -> Vec<ItemStack> {
    let size = SIZES.iter().position(|(case, _)| *case == id);
    let Some(item) = size.and_then(item_of) else {
        return slots.into_iter().flatten().collect();
    };
    let case = match saved.get(&CASE.into()) {
        Some(Tag::Compound(case)) => case.clone(),
        _ => Compound::new(),
    };
    let ids = IDS.read().unwrap_or_else(PoisonError::into_inner);
    pack(item, case, slots, |item| ids.as_ref()?.get(&item).cloned())
}

fn pack(
    item: ItemKey,
    mut case: Compound,
    slots: Vec<Option<ItemStack>>,
    id: impl Fn(ItemKey) -> Option<String>,
) -> Vec<ItemStack> {
    let mut contents = Vec::new();
    let mut loose = Vec::new();
    // Never unpacked, it still has all it came with: the slots are extra.
    let whole = case.contains_key(&CONTAINER.into());
    for (slot, stack) in slots.iter().enumerate() {
        let Some(stack) = stack else {
            continue;
        };
        match id(stack.item()) {
            Some(id) if !whole => contents.push(Tag::Compound(
                [
                    ("slot".into(), Tag::Int(slot as i32)),
                    ("item".into(), Tag::Compound(written(stack, &id))),
                ]
                .into(),
            )),
            _ => loose.push(stack.clone()),
        }
    }
    if !contents.is_empty() {
        case.insert(CONTAINER.into(), Tag::List(contents));
    }
    let mut stack = ItemStack::of(item);
    if !case.is_empty()
        && let Err(e) = stack.set_components(case)
    {
        log::error!("cases: a case could not be packed, its contents are on the ground: {e:?}");
        stack = ItemStack::of(item);
        loose = slots.into_iter().flatten().collect();
    }
    loose.insert(0, stack);
    loose
}

/// `ItemStack::to_nbt`, without a host.
fn written(stack: &ItemStack, id: &str) -> Compound {
    let mut item: Compound = [
        ("id".into(), Tag::String(id.into())),
        ("count".into(), Tag::Int(stack.count() as i32)),
    ]
    .into();
    let mut patch = components(stack);
    if let Some(damage) = stack.damage_component() {
        patch.insert("minecraft:damage".into(), Tag::Int(damage as i32));
    }
    if !patch.is_empty() {
        item.insert("components".into(), Tag::Compound(patch));
    }
    item
}

/// Whether a hopper is moving this case into a shulker box.
pub fn into_shulker(host: &dyn Host, event: &InventoryMoveItemEvent<'_>) -> bool {
    host.level(host.dimension())
        .and_then(|level| level.block_state(host, event.destination))
        .is_some_and(|state| state.block().id(host).ends_with("shulker_box"))
}

/// The first to open it and the last to close it are heard.
pub fn viewers(host: &mut dyn ServerHost, event: &ModContainerViewersEvent<'_>) {
    let sound = match (event.previous, event.viewers) {
        (0, 1..) => "minecraft:block.barrel.open",
        (1.., 0) => "minecraft:block.barrel.close",
        _ => return,
    };
    let Some(level) = host.level(event.dimension) else {
        return;
    };
    let case = level
        .block_state(&*host, event.pos)
        .map(|state| state.block().id(&*host));
    if SIZES.iter().any(|(id, _)| case.as_deref() == Some(*id)) {
        let at = event.pos.map(|n| f64::from(n) + 0.5);
        level.play_sound(host, sound, at, SoundSource::Blocks, 0.5, 1.2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{case, item, with_host};
    use mod_api::testing::FakeHost;

    const SMALL: &str = "cases:small_case";

    /// A case's block: what it saves, and its slots.
    type Block = (Compound, Vec<Option<ItemStack>>);

    fn put_down(host: &FakeHost, stack: &ItemStack) -> Block {
        let (case, contents) = unpacked(host, stack);
        let mut slots = vec![None; 9];
        for (slot, stack) in contents {
            slots[slot as usize] = Some(stack);
        }
        (saved(case), slots)
    }

    /// Every removal, by a player, a creeper or a command, asks this.
    fn broken(host: &FakeHost, (saved, slots): &Block) -> Vec<ItemStack> {
        let ids = ["minecraft:stone", "minecraft:bow"];
        let ids = ids.map(|id| (item(host, id, 1).item(), id.to_owned()));
        *IDS.write().unwrap() = Some(ids.into());
        packed(SMALL, saved, slots.clone())
    }

    fn bow(host: &FakeHost) -> ItemStack {
        let mut bow = item(host, "minecraft:bow", 1);
        bow.set_damage(37);
        bow
    }

    #[test]
    fn put_down_and_broken_a_case_is_as_it_was() {
        with_host(|host| {
            let (stone, bow) = (item(host, "minecraft:stone", 64), bow(host));
            let mut before = case(host, SMALL, &[(0, &stone), (8, &bow)]);
            let mut patch = components(&before);
            patch.insert("minecraft:custom_name".into(), Tag::String("Cors".into()));
            before.set_components(patch).unwrap();

            let block = put_down(host, &before);
            assert_eq!(block.1[0], Some(stone));
            assert_eq!(block.1[8], Some(bow));
            assert_eq!(block.1.iter().flatten().count(), 2);
            let kept = format!("{:?}", block.0);
            assert!(
                !kept.contains("List"),
                "the contents are in one place: {kept}"
            );
            assert_eq!(broken(host, &block), [before]);
        });
    }

    #[test]
    fn an_empty_case_stays_as_new() {
        with_host(|host| {
            let before = item(host, SMALL, 1);
            assert_eq!(broken(host, &put_down(host, &before)), [before]);
        });
    }

    #[test]
    fn what_was_added_on_the_ground_goes_with_it() {
        with_host(|host| {
            let stone = item(host, "minecraft:stone", 3);
            let mut block = put_down(host, &item(host, SMALL, 1));
            block.1[4] = Some(stone.clone());
            assert_eq!(broken(host, &block), [case(host, SMALL, &[(4, &stone)])]);
        });
    }

    /// An item of a mod since removed, or more slots than the case has: the
    /// block keeps the whole stack, and nothing is in its slots.
    #[test]
    fn a_case_that_cannot_be_unpacked_comes_back_whole() {
        with_host(|host| {
            let stone = item(host, "minecraft:stone", 64);
            let mut unknown = case(host, SMALL, &[(0, &stone), (1, &stone)]);
            let mut patch = components(&unknown);
            let Some(Tag::List(entries)) = patch.get_mut(&CONTAINER.into()) else {
                panic!("no container");
            };
            let Tag::Compound(last) = &mut entries[1] else {
                panic!("no entry");
            };
            let gone = [("id".into(), Tag::String("gone:horn".into()))];
            last.insert("item".into(), Tag::Compound(gone.into()));
            unknown.set_components(patch).unwrap();

            let too_many = case(host, SMALL, &[(0, &stone), (20, &stone)]);
            for whole in [unknown, too_many] {
                let mut block = put_down(host, &whole);
                assert!(block.1.iter().all(Option::is_none));
                assert_eq!(broken(host, &block), std::slice::from_ref(&whole));

                // Something put in it since comes out beside it.
                block.1[2] = Some(stone.clone());
                assert_eq!(broken(host, &block), [whole, stone.clone()]);
            }
        });
    }

    #[test]
    fn an_item_without_a_name_drops_by_itself() {
        with_host(|host| {
            let (stone, bow) = (item(host, "minecraft:stone", 5), bow(host));
            let slots = vec![Some(stone.clone()), None, Some(bow.clone())];
            let id = |item| (item == stone.item()).then(|| "minecraft:stone".into());
            let key = item_of(0).unwrap();
            let drops = pack(key, Compound::new(), slots, id);
            assert_eq!(drops, [case(host, SMALL, &[(0, &stone)]), bow]);
        });
    }

    /// `/setblock` and structures: no one's stack.
    #[test]
    fn a_case_from_nowhere_drops_a_new_one() {
        with_host(|host| {
            let block = (Compound::new(), vec![None; 9]);
            assert_eq!(broken(host, &block), [item(host, SMALL, 1)]);
        });
    }

    #[test]
    fn an_item_is_written_as_the_game_writes_it() {
        with_host(|host| {
            for stack in [item(host, "minecraft:stone", 64), bow(host)] {
                let id = stack.item().id(host);
                assert_eq!(written(&stack, &id), stack.to_nbt(host).unwrap());
            }
        });
    }

    #[test]
    fn its_front_is_to_who_puts_it_down() {
        assert_eq!(front(0.0), "north", "they look south");
        assert_eq!(front(90.0), "east");
        assert_eq!(front(-90.0), "west");
        assert_eq!(front(179.0), "south");
        assert_eq!(front(-181.0), "south");
    }

    #[test]
    fn no_case_nor_shulker_box_goes_in() {
        with_host(|host| {
            for (id, _) in crate::SIZES {
                assert!(!crate::may_hold(item(host, id, 1).item()), "{id}");
            }
            for id in ["minecraft:shulker_box", "minecraft:black_shulker_box"] {
                assert!(!crate::may_hold(item(host, id, 1).item()), "{id}");
            }
            assert!(crate::may_hold(item(host, "minecraft:bow", 1).item()));
        });
    }
}
