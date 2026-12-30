//! The chest of each house: a loot table of the mod
//! (`data/villages/loot_table/chests/house.json`), given with its seed when
//! the house is built and rolled by the game when the chest is first opened,
//! once. The instruments mod adds its old scores to that table.
use mod_api::{Compound, Tag};

pub const HOUSE: &str = "villages:chests/house";

/// What a chest waiting for its loot keeps: its table and the seed it is
/// rolled with (never 0, which would roll it anew).
pub fn waiting(table: &str, seed: u64) -> Compound {
    Compound::from([
        ("LootTable".into(), Tag::String(table.into())),
        ("LootTableSeed".into(), Tag::Long(seed.max(1) as i64)),
    ])
}

/// A chest's block entity at `pos`, waiting for its loot, as a structure
/// writes it.
pub fn chest(pos: [i32; 3], table: &str, seed: u64) -> Compound {
    let mut nbt = waiting(table, seed);
    nbt.insert("id".into(), Tag::String("minecraft:chest".into()));
    for (key, v) in ["x", "y", "z"].into_iter().zip(pos) {
        nbt.insert(key.into(), Tag::Int(v));
    }
    nbt
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{self, Value};

    fn table() -> Value {
        let text = include_str!("../data/villages/loot_table/chests/house.json");
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_chest_waits_with_its_table_and_seed() {
        let nbt = chest([1, 64, -3], HOUSE, 0);
        assert_eq!(
            nbt.get(&"id".into()),
            Some(&Tag::String("minecraft:chest".into()))
        );
        assert_eq!(nbt.get(&"z".into()), Some(&Tag::Int(-3)));
        assert_eq!(
            nbt.get(&"LootTable".into()),
            Some(&Tag::String(HOUSE.into()))
        );
        // A seed of 0 would be a new roll: never written.
        assert_eq!(nbt.get(&"LootTableSeed".into()), Some(&Tag::Long(1)));
        let seed = waiting(HOUSE, u64::MAX);
        assert_eq!(seed.get(&"LootTableSeed".into()), Some(&Tag::Long(-1)));
    }

    #[test]
    fn a_house_keeps_the_games_things_and_few_emeralds() {
        let table = table();
        assert_eq!(table["type"], "minecraft:chest");
        assert_eq!(table["random_sequence"], HOUSE);
        let pools = table["pools"].as_array().unwrap();
        let mut emerald = None;
        for pool in pools {
            let entries = pool["entries"].as_array().unwrap();
            let total: f64 = entries.iter().map(|e| e["weight"].as_f64().unwrap()).sum();
            for e in entries {
                if e["type"] == "minecraft:empty" {
                    continue;
                }
                let name = e["name"].as_str().unwrap();
                // Nothing of another mod: the table loads without them.
                assert!(name.starts_with("minecraft:"), "{name}");
                if name == "minecraft:emerald" {
                    emerald = Some(e["weight"].as_f64().unwrap() / total);
                }
            }
        }
        // In about one chest in six.
        let emerald = emerald.unwrap();
        assert!(emerald > 0.1 && emerald < 0.25, "{emerald}");
    }
}
