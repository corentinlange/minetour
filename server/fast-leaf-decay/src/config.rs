//! `config/fast_leaf_decay.toml`, beside `server.properties`. Only flat
//! `key = value` lines, as the other mods of this repository read theirs.
use std::path::Path;

pub const FILE: &str = "config/fast_leaf_decay.toml";

pub const DEFAULT: &str = "\
# Fast Leaf Decay: leaves fall soon after their tree's trunk is cut. Restart to apply.

# A leaf cut off from every log falls between these many ticks later (20 ticks = 1 second).
min_delay_ticks = 10
max_delay_ticks = 80
# At most this many leaves fall in one level each tick; the rest wait for the next.
per_tick = 256
";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub min_delay_ticks: u32,
    pub max_delay_ticks: u32,
    pub per_tick: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            min_delay_ticks: 10,
            max_delay_ticks: 80,
            per_tick: 256,
        }
    }
}

impl Config {
    pub fn delay(&self) -> (u32, u32) {
        (self.min_delay_ticks, self.max_delay_ticks)
    }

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
                "min_delay_ticks" => {
                    config.min_delay_ticks = value
                        .parse()
                        .ok()
                        .filter(|v| (1..=1200).contains(v))
                        .ok_or_else(|| bad("min_delay_ticks: 1 to 1200"))?
                }
                "max_delay_ticks" => {
                    config.max_delay_ticks = value
                        .parse()
                        .ok()
                        .filter(|v| (1..=1200).contains(v))
                        .ok_or_else(|| bad("max_delay_ticks: 1 to 1200"))?
                }
                "per_tick" => {
                    config.per_tick = value
                        .parse()
                        .ok()
                        .filter(|v| (1..=4096).contains(v))
                        .ok_or_else(|| bad("per_tick: 1 to 4096"))?
                }
                other => return Err(bad(&format!("unknown key {other}"))),
            }
        }
        if config.min_delay_ticks > config.max_delay_ticks {
            return Err(format!(
                "{FILE}: min_delay_ticks is more than max_delay_ticks"
            ));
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
        let c = Config::parse("min_delay_ticks = 1\nmax_delay_ticks = 5\nper_tick = 64").unwrap();
        assert_eq!(c.delay(), (1, 5));
        assert_eq!(c.per_tick, 64);
        assert!(Config::parse("delay = 1").unwrap_err().contains("line 1"));
        assert!(Config::parse("min_delay_ticks = 0").is_err());
        assert!(Config::parse("max_delay_ticks = 5000").is_err());
        assert!(Config::parse("per_tick = 0").is_err());
        assert!(Config::parse("min_delay_ticks = 10\nmax_delay_ticks = 5").is_err());
    }
}
