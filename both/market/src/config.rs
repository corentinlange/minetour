//! `config/market.toml`, beside `server.properties`. Only flat `key = value`
//! lines, as the other mods of this repository read theirs.
use std::path::Path;

pub const FILE: &str = "config/market.toml";

pub const DEFAULT: &str = "\
# Market: what players sell each other at the bandstand, for bottle caps.
# `/marche regler` changes a value at once.

# How many listings a player may have at once, 1 to 200.
max_listings = 20
# The highest price, in caps, 1 to 2304: an inventory full of caps, so nobody
# could pay more.
max_price = 2304
";

/// 36 slots of 64 caps.
const FULL_OF_CAPS: u32 = 2304;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub max_listings: usize,
    pub max_price: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_listings: 20,
            max_price: FULL_OF_CAPS,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut config = Self::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = |what: &str| format!("{FILE} line {}: {what}", n + 1);
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| bad("expected key = value"))?;
            let value = value.trim();
            match key.trim() {
                "max_listings" => {
                    config.max_listings = value
                        .parse()
                        .ok()
                        .filter(|v| (1..=200).contains(v))
                        .ok_or_else(|| bad("max_listings: 1 to 200"))?
                }
                "max_price" => {
                    config.max_price = value
                        .parse()
                        .ok()
                        .filter(|v| (1..=FULL_OF_CAPS).contains(v))
                        .ok_or_else(|| bad("max_price: 1 to 2304"))?
                }
                other => return Err(bad(&format!("unknown key {other}"))),
            }
        }
        Ok(config)
    }

    /// The server's config, writing the default file the first time.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let path = dir.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&path, DEFAULT);
                Ok(Self::default())
            }
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_file_is_the_default_config() {
        assert_eq!(Config::parse(DEFAULT).unwrap(), Config::default());
    }

    #[test]
    fn reads_values_and_names_mistakes() {
        let c = Config::parse("max_listings = 5\nmax_price = 100").unwrap();
        assert_eq!((c.max_listings, c.max_price), (5, 100));
        assert!(Config::parse("max_price = 2305").is_err());
        assert!(Config::parse("max_listings = 0").is_err());
        assert!(
            Config::parse("\nprix = 3")
                .unwrap_err()
                .contains("line 2: unknown key prix")
        );
    }
}
