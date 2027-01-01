//! `config/spawn_guard.toml`, beside `server.properties`.
use std::path::Path;

pub const FILE: &str = "config/spawn_guard.toml";

pub const DEFAULT: &str = "\
# Spawn Guard: nobody breaks, places or blows up blocks at the world spawn. Restart to apply.

# How far from the spawn block, in blocks to the north, south, east and west. 48 is the hub's
# square to the block; the next block out is free to build on. 0 turns the guard off.
radius = 48
# How far below the spawn block (the hub's metro is 14 down). Everything above is guarded.
depth = 14
";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub radius: i32,
    pub depth: i32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            radius: 48,
            depth: 14,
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
            let blocks = value
                .trim()
                .parse()
                .ok()
                .filter(|v| (0..=10_000).contains(v));
            match key.trim() {
                "radius" => config.radius = blocks.ok_or_else(|| bad("radius: 0 to 10000"))?,
                "depth" => config.depth = blocks.ok_or_else(|| bad("depth: 0 to 10000"))?,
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
    fn reads_values_and_names_mistakes() {
        assert_eq!(Config::parse(DEFAULT), Ok(Config::default()));
        let c = Config::parse("radius = 0\ndepth = 3").unwrap();
        assert_eq!((c.radius, c.depth), (0, 3));
        assert!(Config::parse("radius = -1").unwrap_err().contains("line 1"));
        assert!(Config::parse("\nsize = 3").unwrap_err().contains("line 2"));
    }
}
