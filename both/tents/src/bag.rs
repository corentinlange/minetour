//! The folded tent as an item: its colour (the game's own
//! `minecraft:dyed_color`, so its dyeing recipe works) and its owner, the
//! first who threw it.
use mod_api::{Compound, ItemKey, ItemStack, Tag};

/// The classic green, for a tent never dyed.
pub const GREEN: u32 = 0x3F_7F4A;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    pub uuid: u128,
    pub name: String,
}

pub fn colour(patch: Option<&Compound>) -> u32 {
    match patch.and_then(|p| p.get(&"minecraft:dyed_color".into())) {
        Some(Tag::Int(rgb)) => *rgb as u32 & 0xFF_FFFF,
        _ => GREEN,
    }
}

pub fn owner(patch: Option<&Compound>) -> Option<Owner> {
    let Some(Tag::Compound(data)) = patch?.get(&"minecraft:custom_data".into()) else {
        return None;
    };
    let Some(Tag::Compound(owner)) = data.get(&"owner".into()) else {
        return None;
    };
    let Some(Tag::String(name)) = owner.get(&"name".into()) else {
        return None;
    };
    Some(Owner {
        uuid: uuid(owner.get(&"uuid".into())?)?,
        name: name.to_string_lossy(),
    })
}

/// A player's UUID, as the game writes one.
pub fn uuid(tag: &Tag) -> Option<u128> {
    let Tag::IntArray(parts) = tag else {
        return None;
    };
    let parts = <[i32; 4]>::try_from(parts.as_slice()).ok()?;
    let join = |all: u128, part: &i32| all << 32 | u128::from(*part as u32);
    Some(parts.iter().fold(0, join))
}

pub fn uuid_tag(uuid: u128) -> Tag {
    Tag::IntArray((0..4).rev().map(|i| (uuid >> (32 * i)) as i32).collect())
}

/// `patch` with `owner` written in, whatever else the item carries kept.
fn owned(patch: Option<&Compound>, owner: &Owner) -> Compound {
    let mut patch = patch.cloned().unwrap_or_default();
    let mut data = match patch.remove(&"minecraft:custom_data".into()) {
        Some(Tag::Compound(data)) => data,
        _ => Compound::new(),
    };
    let owner = Compound::from([
        ("uuid".into(), uuid_tag(owner.uuid)),
        ("name".into(), Tag::String(owner.name.as_str().into())),
    ]);
    data.insert("owner".into(), Tag::Compound(owner));
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    patch
}

pub fn patch(stack: &ItemStack) -> Option<&Compound> {
    stack.components().map(|c| c.as_nbt())
}

/// One bag as `stack` is, `owner`'s unless it already is someone's.
pub fn thrown(stack: &ItemStack, new_owner: &Owner) -> Option<ItemStack> {
    let patch = match owner(patch(stack)) {
        Some(_) => patch(stack).cloned().unwrap_or_default(),
        None => owned(patch(stack), new_owner),
    };
    with(stack.item(), patch)
}

fn with(item: ItemKey, patch: Compound) -> Option<ItemStack> {
    let mut stack = ItemStack::new(item, 1)?;
    stack.set_components(patch).ok()?;
    Some(stack)
}

/// The components of an item as the game writes it, `{id, count, components}`.
pub fn saved_patch(item: &Compound) -> Option<&Compound> {
    match item.get(&"components".into()) {
        Some(Tag::Compound(patch)) => Some(patch),
        _ => None,
    }
}

/// The bag, from an item the game or a tent saved.
pub fn read(key: ItemKey, item: &Compound) -> Option<ItemStack> {
    with(key, saved_patch(item).cloned().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alex() -> Owner {
        Owner {
            uuid: 0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210,
            name: "Alex".into(),
        }
    }

    #[test]
    fn an_owner_goes_in_and_out() {
        let patch = owned(None, &alex());
        assert_eq!(owner(Some(&patch)), Some(alex()));
        assert_eq!(owner(None), None);
        assert_eq!(owner(Some(&Compound::new())), None);
    }

    #[test]
    fn owning_it_keeps_the_rest() {
        let name = Tag::String("La guitoune".into());
        let other = Compound::from([("other:mod".into(), Tag::Int(3))]);
        let before = Compound::from([
            ("minecraft:dyed_color".into(), Tag::Int(0xB0_2E26)),
            ("minecraft:custom_name".into(), name.clone()),
            ("minecraft:custom_data".into(), Tag::Compound(other)),
        ]);
        let after = owned(Some(&before), &alex());
        assert_eq!(colour(Some(&after)), 0xB0_2E26);
        assert_eq!(after.get(&"minecraft:custom_name".into()), Some(&name));
        assert_eq!(owner(Some(&after)), Some(alex()));
        let Some(Tag::Compound(data)) = after.get(&"minecraft:custom_data".into()) else {
            panic!("no data");
        };
        assert_eq!(data.get(&"other:mod".into()), Some(&Tag::Int(3)));
    }

    #[test]
    fn never_dyed_it_is_green() {
        assert_eq!(colour(None), GREEN);
        assert_eq!(colour(Some(&Compound::new())), GREEN);
    }
}
