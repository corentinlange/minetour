//! `config/police.toml`, beside `server.properties`. Only flat `key = value`
//! lines, as the other mods of this repository read theirs.
use std::path::Path;

pub const FILE: &str = "config/police.toml";

pub const DEFAULT: &str = "\
# Police: officers who walk up to a player who called them. Restart to apply.

# The number to dial on the smartphone.
number = \"17\"
# Officers sent on each call, 1 to 8.
officers = 4
# How far from the caller they appear, in blocks (closer when nothing fits there).
distance = 30
# How long they stay with the caller once there, in seconds.
stay_seconds = 120
# How long a player waits, once the officers have left, before calling again.
cooldown_seconds = 60
";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub number: String,
    pub officers: usize,
    pub distance: f64,
    pub stay_seconds: u32,
    pub cooldown_seconds: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            number: "17".into(),
            officers: 4,
            distance: 30.0,
            stay_seconds: 120,
            cooldown_seconds: 60,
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
                "number" => {
                    config.number = quoted(value)
                        .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()))
                        .ok_or_else(|| bad("number: quoted digits"))?
                }
                "officers" => {
                    config.officers = value
                        .parse()
                        .ok()
                        .filter(|v| (1..=8).contains(v))
                        .ok_or_else(|| bad("officers: 1 to 8"))?
                }
                "distance" => {
                    config.distance = value
                        .parse()
                        .ok()
                        .filter(|v: &f64| (8.0..=64.0).contains(v))
                        .ok_or_else(|| bad("distance: 8 to 64"))?
                }
                "stay_seconds" => {
                    config.stay_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (10..=3600).contains(v))
                        .ok_or_else(|| bad("stay_seconds: 10 to 3600"))?
                }
                "cooldown_seconds" => {
                    config.cooldown_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| *v <= 86400)
                        .ok_or_else(|| bad("cooldown_seconds: 0 to 86400"))?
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

fn quoted(value: &str) -> Option<String> {
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_file_is_the_default_config() {
        assert_eq!(Config::parse(DEFAULT).unwrap(), Config::default());
        assert_eq!(Config::default().number, "17");
    }

    #[test]
    fn reads_values_and_names_mistakes() {
        let c =
            Config::parse("number = \"112\"\nofficers = 2\ndistance = 20\ncooldown_seconds = 0")
                .unwrap();
        assert_eq!(
            (
                c.number.as_str(),
                c.officers,
                c.distance,
                c.cooldown_seconds
            ),
            ("112", 2, 20.0, 0)
        );
        assert_eq!(c.stay_seconds, 120);
        assert!(Config::parse("nombre = 1").unwrap_err().contains("line 1"));
        assert!(Config::parse("number = 17").is_err());
        assert!(Config::parse("number = \"1a\"").is_err());
        assert!(Config::parse("officers = 0").is_err());
        assert!(Config::parse("officers = 9").is_err());
        assert!(Config::parse("distance = 2").is_err());
        assert!(Config::parse("stay_seconds = -1").is_err());
    }
}
