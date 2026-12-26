//! This mod's own blocks when a player puts them down: the French village's
//! shutters, signs, chairs and the rest (`scripts/dessiner-bourg.py`).
use mod_api::{BlockPart, BlockState, LevelHost, StateForPlacementEvent};

/// Those that have a front.
const TURNED: [&str; 28] = [
    "awning_blue",
    "awning_green",
    "awning_red",
    "beer_tap",
    "bistro_chair",
    "cash_register",
    "clock",
    "flag",
    "fridge",
    "fruit_crate",
    "geraniums",
    "rooster",
    "shelf_bread",
    "shelf_drinks",
    "shelf_food",
    "shutter_blue",
    "shutter_green",
    "shutter_grey",
    "shutter_red",
    "sign_boulangerie",
    "sign_epicerie",
    "sign_mairie",
    "sign_pmu",
    "sign_police",
    "sign_superette",
    "sign_tabac",
    "street_lamp",
    "zinc_counter",
];

pub fn register(r: &mut dyn mod_api::Registrar) {
    for name in TURNED {
        let block = r.block_key(&format!("villages:{name}"));
        r.block_part(block, Turned);
    }
}

struct Turned;

#[mod_api::horizon_part]
impl BlockPart for Turned {
    /// Its front to who puts it down. A sign is three blocks wide: put them
    /// down from left to right.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let front = front(event.context.yaw);
        let state = level.state_with_property(event.state, "facing", front.0)?;
        if level.state_property(state, "part").is_none() {
            return Some(Some(state));
        }
        let pos = event.context.pos;
        let [dx, dz] = front.1;
        let beside = level
            .block_state([pos.x - dz, pos.y, pos.z + dx])
            .filter(|beside| {
                level.state_block(*beside) == level.state_block(state)
                    && level.state_property(*beside, "facing") == Some(front.0)
            });
        let part = next_part(beside.and_then(|b| level.state_property(b, "part")));
        Some(level.state_with_property(state, "part", part))
    }
}

/// The side that looks at a player turned `yaw`, and its step.
fn front(yaw: f32) -> (&'static str, [i32; 2]) {
    let sides = [
        ("north", [0, -1]),
        ("east", [1, 0]),
        ("south", [0, 1]),
        ("west", [-1, 0]),
    ];
    sides[(yaw / 90.0).round().rem_euclid(4.0) as usize % 4]
}

/// A sign's part from the one on its left.
fn next_part(left: Option<&str>) -> &'static str {
    match left {
        Some("left") => "middle",
        Some("middle") => "right",
        _ => "left",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_block_with_a_front_turns() {
        let blocks = concat!(env!("CARGO_MANIFEST_DIR"), "/data/villages/horizon/block");
        let mut turned: Vec<String> = Vec::new();
        for file in std::fs::read_dir(blocks).unwrap() {
            let path = file.unwrap().path();
            if std::fs::read_to_string(&path)
                .unwrap()
                .contains("\"facing\"")
            {
                turned.push(path.file_stem().unwrap().to_string_lossy().into_owned());
            }
        }
        turned.sort();
        assert_eq!(turned, TURNED);
    }

    #[test]
    fn a_sign_goes_from_left_to_right() {
        assert_eq!(next_part(None), "left");
        assert_eq!(next_part(Some("left")), "middle");
        assert_eq!(next_part(Some("middle")), "right");
        assert_eq!(next_part(Some("right")), "left");
        assert_eq!(front(0.0).0, "north");
        assert_eq!(front(-90.0).0, "west");
    }
}
