//! Each player's link to the voice page: a random token that stays the same
//! across restarts, so a bookmarked or still open page keeps working.
//! Stored as `uuid token` lines in `config/voice_web_tokens.txt`.
use crate::crypt::random;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = "config/voice_web_tokens.txt";

#[derive(Default)]
pub struct Tokens {
    path: Option<PathBuf>,
    by_player: HashMap<u128, String>,
    by_token: HashMap<String, u128>,
}

impl Tokens {
    /// The tokens saved in `dir`, or none yet.
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut tokens = Self::parse(&text);
        tokens.path = Some(path);
        tokens
    }

    fn parse(text: &str) -> Self {
        let mut tokens = Self::default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let (Some(uuid), Some(token)) = (words.next(), words.next()) else {
                continue;
            };
            if let Ok(uuid) = u128::from_str_radix(uuid, 16) {
                tokens.insert(uuid, token.to_owned());
            }
        }
        tokens
    }

    fn insert(&mut self, uuid: u128, token: String) {
        self.by_token.insert(token.clone(), uuid);
        self.by_player.insert(uuid, token);
    }

    /// The player's token, made and saved the first time.
    pub fn of(&mut self, uuid: u128) -> String {
        if let Some(token) = self.by_player.get(&uuid) {
            return token.clone();
        }
        let token = hex(&random::<16>());
        self.insert(uuid, token.clone());
        self.save();
        token
    }

    pub fn player(&self, token: &str) -> Option<u128> {
        self.by_token.get(token).copied()
    }

    fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let mut lines: Vec<String> = self
            .by_player
            .iter()
            .map(|(uuid, token)| format!("{uuid:032x} {token}\n"))
            .collect();
        lines.sort();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(path, lines.concat()) {
            log::warn!("voice links not saved: {}: {e}", path.display());
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_keeps_their_token() {
        let mut tokens = Tokens::default();
        let first = tokens.of(7);
        assert_eq!(first.len(), 32);
        assert_eq!(tokens.of(7), first);
        assert_ne!(tokens.of(8), first);
        assert_eq!(tokens.player(&first), Some(7));
        assert_eq!(tokens.player("nope"), None);
    }

    #[test]
    fn tokens_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("voice-tokens-{}", std::process::id()));
        let token = Tokens::load(&dir).of(0xABC);
        assert_eq!(Tokens::load(&dir).player(&token), Some(0xABC));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bad_lines_are_skipped() {
        let tokens = Tokens::parse("zz tok\n\nabc\n00000000000000000000000000000001 tok1\n");
        assert_eq!(tokens.player("tok1"), Some(1));
        assert_eq!(tokens.player("tok"), None);
    }
}
