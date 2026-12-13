//! The game's own stats as leaderboards. The game only tells the stats of
//! players who are online, so the last ones seen of everybody are kept in
//! `screens/scores.tsv` beside the world, for the boards to rank those who
//! left too.

use crate::boards::{count, duration};
use mod_api::{ServerHost, StatType};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard};

pub struct Stat {
    /// The board's id: the stat's own (`minecraft:custom`'s).
    pub id: &'static str,
    pub title: &'static str,
    show: fn(u64) -> String,
}

pub const STATS: [Stat; 5] = [
    Stat {
        id: "minecraft:play_time",
        title: "Temps de jeu",
        show: |ticks| duration(ticks / 20),
    },
    Stat {
        id: "minecraft:deaths",
        title: "Morts",
        show: count,
    },
    Stat {
        id: "minecraft:mob_kills",
        title: "Monstres tués",
        show: count,
    },
    Stat {
        id: "minecraft:jump",
        title: "Sauts",
        show: count,
    },
    Stat {
        id: "minecraft:walk_one_cm",
        title: "Distance à pied",
        show: distance,
    },
];

/// "850 m", "12,3 km".
pub fn distance(cm: u64) -> String {
    if cm < 100_000 {
        format!("{} m", cm / 100)
    } else {
        format!("{},{} km", count(cm / 100_000), cm / 10_000 % 10)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    name: String,
    values: [u64; STATS.len()],
}

#[derive(Default)]
struct Scores {
    players: HashMap<u128, Seen>,
    file: Option<PathBuf>,
    changed: bool,
}

static SCORES: LazyLock<Mutex<Scores>> = LazyLock::new(Default::default);

fn scores() -> MutexGuard<'static, Scores> {
    SCORES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reads what was kept in `dir`.
pub fn load(dir: PathBuf) {
    let file = dir.join("scores.tsv");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let mut scores = scores();
    scores.players = parse(&text);
    scores.file = Some(file);
    scores.changed = false;
}

/// Writes what changed since it was read.
pub fn save() {
    let mut scores = scores();
    if !scores.changed {
        return;
    }
    let Some(file) = scores.file.clone() else {
        return;
    };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match std::fs::write(&file, format(&scores.players)) {
        Ok(()) => scores.changed = false,
        Err(e) => log::warn!("screens: writing {}: {e}", file.display()),
    }
}

/// Takes the online players' stats as they are now.
pub fn update(host: &dyn ServerHost) {
    let mut seen = Vec::new();
    for player in host.players().server_players() {
        if player.is_fake(host) == Some(true) {
            continue;
        }
        let Some(name) = player.name(host) else {
            continue;
        };
        let mut values = [0; STATS.len()];
        for (value, stat) in values.iter_mut().zip(&STATS) {
            let n = player.stat(host, StatType::Custom, stat.id).unwrap_or(0);
            *value = n.max(0) as u64;
        }
        seen.push((player.uuid(), Seen { name, values }));
    }
    let mut scores = scores();
    for (uuid, now) in seen {
        if scores.players.get(&uuid) != Some(&now) {
            scores.players.insert(uuid, now);
            scores.changed = true;
        }
    }
}

/// Everybody's value of `stat`, those online as they are now.
pub fn rows(host: &dyn ServerHost, stat: &Stat) -> Vec<(String, u64, String)> {
    update(host);
    let Some(i) = STATS.iter().position(|s| s.id == stat.id) else {
        return Vec::new();
    };
    scores()
        .players
        .values()
        .map(|p| (p.name.clone(), p.values[i], (stat.show)(p.values[i])))
        .collect()
}

/// One line a player: their UUID in hexadecimal, their name, then their
/// values in the order of `STATS`.
fn format(players: &HashMap<u128, Seen>) -> String {
    let mut lines: Vec<String> = players
        .iter()
        .map(|(uuid, p)| {
            let values: Vec<String> = p.values.iter().map(u64::to_string).collect();
            format!("{uuid:032x}\t{}\t{}", p.name, values.join("\t"))
        })
        .collect();
    lines.sort();
    lines.iter().map(|l| format!("{l}\n")).collect()
}

fn parse(text: &str) -> HashMap<u128, Seen> {
    let mut players = HashMap::new();
    for line in text.lines() {
        let mut fields = line.split('\t');
        let (Some(uuid), Some(name)) = (fields.next(), fields.next()) else {
            continue;
        };
        let Ok(uuid) = u128::from_str_radix(uuid, 16) else {
            continue;
        };
        let mut values = [0; STATS.len()];
        for (value, field) in values.iter_mut().zip(fields) {
            *value = field.parse().unwrap_or(0);
        }
        let name = name.to_owned();
        players.insert(uuid, Seen { name, values });
    }
    players
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_in_metres_then_kilometres() {
        assert_eq!(distance(85_000), "850 m");
        assert_eq!(distance(1_234_567), "12,3 km");
        assert_eq!(distance(123_400_000), "1 234,0 km");
    }

    #[test]
    fn the_file_reads_back() {
        let mut players = HashMap::new();
        players.insert(
            0x1234_5678_9abc_def0_1234_5678_9abc_def0,
            Seen {
                name: "Alice".into(),
                values: [72_000, 3, 120, 4000, 1_500_000],
            },
        );
        players.insert(
            7,
            Seen {
                name: "Bob".into(),
                values: [1, 2, 3, 4, 5],
            },
        );
        assert_eq!(parse(&format(&players)), players);
    }

    #[test]
    fn an_older_or_damaged_file_still_reads() {
        // Fewer values than stats (an older file), and a line that isn't one.
        let players = parse("00000000000000000000000000000007\tBob\t20\t1\nnonsense\n");
        assert_eq!(players.len(), 1);
        assert_eq!(players[&7].values, [20, 1, 0, 0, 0]);
    }
}
