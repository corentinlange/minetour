//! The dances each player knows, by UUID, in `emotes.txt` in the world's
//! folder: a line each, the UUID then the dances' names. Written as soon as
//! one is learned.
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

const FILE: &str = "emotes.txt";
/// The one everybody knows.
pub const FIRST: &str = "balancement";

#[derive(Default)]
pub struct Known {
    file: PathBuf,
    players: HashMap<u128, BTreeSet<String>>,
}

impl Known {
    pub fn load(world: &Path) -> Self {
        let file = world.join(FILE);
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        Self {
            file,
            players: read(&text),
        }
    }

    pub fn knows(&self, player: u128, dance: &str) -> bool {
        dance == FIRST || self.players.get(&player).is_some_and(|d| d.contains(dance))
    }

    /// Whether it is new to them.
    pub fn learn(&mut self, player: u128, dance: &str) -> bool {
        if self.knows(player, dance) {
            return false;
        }
        self.players
            .entry(player)
            .or_default()
            .insert(dance.to_owned());
        self.save();
        true
    }

    pub fn forget(&mut self, player: u128) {
        self.players.remove(&player);
        self.save();
    }

    fn save(&self) {
        let partial = self.file.with_extension("tmp");
        let written = std::fs::write(&partial, write(&self.players))
            .and_then(|()| std::fs::rename(&partial, &self.file));
        if let Err(e) = written {
            log::error!("emotes: {}: {e}", self.file.display());
        }
    }
}

fn read(text: &str) -> HashMap<u128, BTreeSet<String>> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let player = u128::from_str_radix(words.next()?, 16).ok()?;
            Some((player, words.map(str::to_owned).collect()))
        })
        .collect()
}

fn write(players: &HashMap<u128, BTreeSet<String>>) -> String {
    let mut lines: Vec<String> = players
        .iter()
        .map(|(player, dances)| {
            let dances: Vec<&str> = dances.iter().map(String::as_str).collect();
            format!("{player:032x} {}\n", dances.join(" "))
        })
        .collect();
    lines.sort();
    lines.concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learned_once_and_found_again() {
        let dir = std::env::temp_dir().join(format!("emotes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut known = Known::load(&dir);
        assert!(known.knows(7, FIRST) && !known.learn(7, FIRST));
        assert!(!known.knows(7, "disco"));
        assert!(known.learn(7, "disco") && !known.learn(7, "disco"));
        assert!(known.learn(7, "robot") && known.learn(8, "disco"));
        known.forget(8);
        let again = Known::load(&dir);
        assert_eq!(
            again.players,
            HashMap::from([(7, known.players[&7].clone())])
        );
        assert!(again.knows(7, "robot") && !again.knows(8, "disco"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
