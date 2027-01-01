//! `config/spawn_guard.toml`, beside `server.properties`.
use std::path::Path;

pub const FILE: &str = "config/spawn_guard.toml";

pub const DEFAULT: &str = "\
# Spawn Guard: explosions break nothing around the world spawn. Restart to apply.

# How far from the spawn, in blocks to the north, south, east and west, at any height. 0 turns it off.
radius = 80
";

pub const RADIUS: i32 = 80;

pub fn parse(text: &str) -> Result<i32, String> {
    let mut radius = RADIUS;
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = |what: &str| format!("{FILE} line {}: {what}", n + 1);
        match line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) {
            Some(("radius", value)) => {
                radius = value
                    .parse()
                    .ok()
                    .filter(|r| (0..=10_000).contains(r))
                    .ok_or_else(|| bad("radius: 0 to 10000"))?
            }
            _ => return Err(bad("expected radius = blocks")),
        }
    }
    Ok(radius)
}

/// The server's radius, writing the default file the first time.
pub fn load(dir: &Path) -> Result<i32, String> {
    let path = dir.join(FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, DEFAULT);
            Ok(RADIUS)
        }
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_radius_and_names_mistakes() {
        assert_eq!(parse(DEFAULT), Ok(RADIUS));
        assert_eq!(parse("radius = 12"), Ok(12));
        assert_eq!(parse("radius = 0"), Ok(0));
        assert!(parse("radius = -1").unwrap_err().contains("line 1"));
        assert!(parse("\nsize = 3").unwrap_err().contains("line 2"));
    }
}
