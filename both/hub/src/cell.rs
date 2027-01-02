//! The police station's cell: nobody breaks it or builds in it, and its door
//! opens by itself for whoever did their time.
use mod_api::{
    BlockUpdateFlags, HostBlockStates, LevelRef, PlayerRef, ServerHost, SoundSource, Text,
};
use std::collections::HashMap;

/// How long someone stays, in ticks.
pub const TIME: i64 = 20 * 20;

// Blocks from where someone put in the cell stands.
const WALLS: ([i32; 3], [i32; 3]) = ([-3, -1, -2], [3, 4, 3]);
const INSIDE: ([i32; 3], [i32; 3]) = ([-2, 0, -1], [2, 3, 2]);
const DOOR: [i32; 3] = [0, 0, -2];
const BUTTON_INSIDE: [i32; 3] = [-1, 1, -1];
const BUTTON_OUTSIDE: [i32; 3] = [-1, 1, -3];

fn within((low, high): ([i32; 3], [i32; 3]), at: [i32; 3]) -> bool {
    (0..3).all(|i| (low[i]..=high[i]).contains(&at[i]))
}

fn from(spot: [i32; 3], pos: [i32; 3]) -> [i32; 3] {
    [0, 1, 2].map(|i| pos[i] - spot[i])
}

/// Whether the block at `pos` is the cell's, for the cell at `spot`.
pub fn guarded(spot: [i32; 3], pos: [i32; 3]) -> bool {
    let at = from(spot, pos);
    within(WALLS, at) || at == BUTTON_OUTSIDE
}

pub fn is_button_inside(spot: [i32; 3], pos: [i32; 3]) -> bool {
    from(spot, pos) == BUTTON_INSIDE
}

/// Who is in the cell, since when.
#[derive(Default)]
pub struct Inmates(HashMap<u128, i64>);

impl Inmates {
    /// `player` is in the cell at `now`: the ticks they have left.
    fn left(&mut self, player: u128, now: i64) -> i64 {
        let since = self.0.entry(player).or_insert(now);
        // The clock went back.
        *since = (*since).min(now);
        (TIME - (now - *since)).max(0)
    }

    /// Whether `player` may use the button.
    pub fn done(&self, player: u128, now: i64) -> bool {
        self.0.get(&player).is_some_and(|t| now - t >= TIME)
    }

    /// Twice a second: the seconds left said to each of them, the door open
    /// while someone who did their time is there.
    pub fn tick(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        spot: [i32; 3],
        players: &[(PlayerRef, [f64; 3])],
        now: i64,
    ) {
        let mut here = Vec::new();
        for (player, at) in players {
            let at = from(spot, at.map(|c| c.floor() as i32));
            if (within(INSIDE, at) || at == DOOR) && player.is_spectator(&*host) != Some(true) {
                here.push((*player, player.uuid()));
            }
        }
        self.0.retain(|who, _| here.iter().any(|(_, p)| p == who));
        let mut open = false;
        for (player, uuid) in here {
            let left = self.left(uuid, now);
            open |= left == 0;
            let line = match left {
                0 => "La porte est ouverte, tu peux sortir. Et moins fort, la prochaine fois !"
                    .into(),
                _ => format!("En cellule : encore {} s", (left + 19) / 20),
            };
            let _ = player.action_bar(host, Text::literal(line));
        }
        set_door(host, level, [0, 1, 2].map(|i| spot[i] + DOOR[i]), open);
    }
}

/// Opens or closes the door whose lower half is at `pos`. One held open by
/// its button stays so.
fn set_door(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], open: bool) {
    let is = |host: &dyn ServerHost, key| level.block_property(host, pos, key);
    if !level.is_loaded(&*host, pos)
        || is(&*host, "half").as_deref() != Some("lower")
        || is(&*host, "powered").as_deref() == Some("true")
    {
        return;
    }
    let value = if open { "true" } else { "false" };
    if is(&*host, "open").is_none_or(|now| now == value) {
        return;
    }
    for pos in [pos, [pos[0], pos[1] + 1, pos[2]]] {
        let state = level
            .block_state(&*host, pos)
            .and_then(|s| s.with(&host.block_states(), "open", value).ok());
        if let Some(state) = state {
            let _ = level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS);
        }
    }
    let sound = if open {
        "minecraft:block.iron_door.open"
    } else {
        "minecraft:block.iron_door.close"
    };
    let at = pos.map(|c| f64::from(c) + 0.5);
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, 1.0, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPOT: [i32; 3] = [46, 64, 11];

    #[test]
    fn the_cell_is_guarded_not_the_room_before_it() {
        for pos in [
            [43, 64, 9],
            [49, 68, 14],
            [47, 64, 9],
            [46, 63, 11],
            [45, 65, 8],
        ] {
            assert!(guarded(SPOT, pos), "{pos:?}");
        }
        for pos in [
            [46, 64, 8],
            [42, 64, 11],
            [50, 65, 11],
            [46, 64, 15],
            [46, 69, 11],
        ] {
            assert!(!guarded(SPOT, pos), "{pos:?}");
        }
        assert!(is_button_inside(SPOT, [45, 65, 10]));
    }

    #[test]
    fn twenty_seconds_each() {
        let mut inmates = Inmates::default();
        assert_eq!(inmates.left(1, 1000), TIME);
        assert_eq!(inmates.left(2, 1200), TIME);
        assert!(!inmates.done(1, 1399));
        assert_eq!(inmates.left(1, 1400), 0);
        assert!(inmates.done(1, 1400) && !inmates.done(2, 1400));
        assert!(!inmates.done(3, 1400));
        assert_eq!(inmates.left(2, 50), TIME);
    }
}
