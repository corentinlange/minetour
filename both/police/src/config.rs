//! `config/police.toml`, beside `server.properties`. Only flat `key = value`
//! lines, as the other mods of this repository read theirs.
use std::path::Path;

pub const FILE: &str = "config/police.toml";

pub const DEFAULT: &str = "\
# Police: officers who walk up to a player who called them, a delivery
# courier, a brass band and the happening. `/police regler` changes a value at
# once; it also takes up what was changed here.

# The numbers to dial on the smartphone.
police_number = \"17\"
delivery_number = \"420\"
band_number = \"6139\"
# Officers sent on each call, 1 to 8.
officers = 4
# How far from the caller they appear, in blocks (closer when nothing fits there).
distance = 30
# How long they stay with the caller once there, in seconds.
stay_seconds = 120
# How long a player waits, once the officers have left, before calling again.
cooldown_seconds = 60
# Each officer's health, in half hearts.
health = 30
# Whether hitting an officer turns the patrol, and any officer nearby, against the attacker.
retaliate = true
# What a baton blow takes, in half hearts.
damage = 3
# How long they stay angry after the last hit they took, in seconds.
anger_seconds = 30
# After this many blows in a row the player is taken to the hub's police
# station (0: never), and as many more for each wave of reinforcements called. Needs the hub mod, and its square in the world.
arrest_blows = 5
# Blows further apart than this, in seconds, are not in a row.
arrest_seconds = 8
# What the courier brings: one of these items, this many of it.
delivery_items = \"minecraft:bone_meal, minecraft:lime_dye, minecraft:green_dye\"
delivery_count = 1
# How long a player waits, once the courier has left, before ordering again.
delivery_cooldown_seconds = 60
# How long the band plays for the caller, in seconds.
band_seconds = 40
# How long a player waits, once the band has left, before calling it again.
band_cooldown_seconds = 120
# The happening: a band in red that comes and plays one of the instruments
# mod's tunes (its id: a built-in one, or one of the server's own), then
# leaves. Its number, \"\" for none: it is for those who know it.
happening_number = \"\"
happening_tune = \"saints\"
# The longest it plays (a looping tune goes round until then), in seconds.
happening_seconds = 600
# How long a player waits, once it has left, before calling it again.
happening_cooldown_seconds = 300
# Music played by players at night, anywhere in the Overworld: after
# noise_warn_seconds a neighbor complains, and noise_patrol_seconds later, if
# it goes on, a patrol comes (needs the instruments mod).
night_noise = true
noise_warn_seconds = 20
noise_patrol_seconds = 10
# At night, they hit whoever still plays this long after they spoke (0:
# never; nor with `retaliate = false`).
noise_strike_seconds = 5
# By day too, for those who play this long without a pause.
day_noise = true
day_noise_seconds = 600
# A silence shorter than this doesn't start the count over.
noise_silence_seconds = 30
# How long that patrol stays, if the music goes on.
noise_stay_seconds = 120
# At most one such patrol every this many seconds.
noise_cooldown_seconds = 240
# Whether a player who keeps hitting officers gets waves of reinforcements
# (none when `retaliate` is false), and the most officers around one player.
waves = true
waves_most = 16
# The riot police (CRS), who come in vans after the first waves: their
# health, and what their blows take, in half hearts.
riot_health = 50
riot_damage = 5
";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub police_number: String,
    pub delivery_number: String,
    pub band_number: String,
    pub officers: usize,
    pub distance: f64,
    pub stay_seconds: u32,
    pub cooldown_seconds: u32,
    pub health: f32,
    pub retaliate: bool,
    pub damage: f32,
    pub riot_health: f32,
    pub riot_damage: f32,
    pub anger_seconds: u32,
    /// 0: nobody is arrested.
    pub arrest_blows: u32,
    pub arrest_seconds: u32,
    pub delivery_items: Vec<String>,
    pub delivery_count: u32,
    pub delivery_cooldown_seconds: u32,
    pub band_seconds: u32,
    pub band_cooldown_seconds: u32,
    /// Empty: no happening.
    pub happening_number: String,
    pub happening_tune: String,
    pub happening_seconds: u32,
    pub happening_cooldown_seconds: u32,
    pub night_noise: bool,
    pub day_noise: bool,
    pub day_noise_seconds: u32,
    pub noise_warn_seconds: u32,
    pub noise_patrol_seconds: u32,
    pub noise_strike_seconds: u32,
    pub noise_silence_seconds: u32,
    pub noise_stay_seconds: u32,
    pub noise_cooldown_seconds: u32,
    pub waves: bool,
    pub waves_most: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            police_number: "17".into(),
            delivery_number: "420".into(),
            band_number: "6139".into(),
            officers: 4,
            distance: 30.0,
            stay_seconds: 120,
            cooldown_seconds: 60,
            health: 30.0,
            retaliate: true,
            damage: 3.0,
            riot_health: 50.0,
            riot_damage: 5.0,
            anger_seconds: 30,
            arrest_blows: 5,
            arrest_seconds: 8,
            delivery_items: ["bone_meal", "lime_dye", "green_dye"]
                .map(|i| format!("minecraft:{i}"))
                .to_vec(),
            delivery_count: 1,
            delivery_cooldown_seconds: 60,
            band_seconds: 40,
            band_cooldown_seconds: 120,
            happening_number: String::new(),
            happening_tune: "saints".into(),
            happening_seconds: 600,
            happening_cooldown_seconds: 300,
            night_noise: true,
            day_noise: true,
            day_noise_seconds: 600,
            noise_warn_seconds: 20,
            noise_patrol_seconds: 10,
            noise_strike_seconds: 5,
            noise_silence_seconds: 30,
            noise_stay_seconds: 120,
            noise_cooldown_seconds: 240,
            waves: true,
            waves_most: 16,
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
                // `number` is what 0.1 called the police's.
                "police_number" | "number" => {
                    config.police_number =
                        digits(value).ok_or_else(|| bad("number: quoted digits"))?
                }
                "delivery_number" => {
                    config.delivery_number =
                        digits(value).ok_or_else(|| bad("delivery_number: quoted digits"))?
                }
                "band_number" => {
                    config.band_number =
                        digits(value).ok_or_else(|| bad("band_number: quoted digits"))?
                }
                "band_seconds" => {
                    config.band_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (5..=600).contains(v))
                        .ok_or_else(|| bad("band_seconds: 5 to 600"))?
                }
                "band_cooldown_seconds" => {
                    config.band_cooldown_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| *v <= 86400)
                        .ok_or_else(|| bad("band_cooldown_seconds: 0 to 86400"))?
                }
                "delivery_items" => {
                    config.delivery_items = quoted(value)
                        .map(|v| {
                            v.split(',')
                                .map(|i| i.trim().to_owned())
                                .filter(|i| !i.is_empty())
                                .collect::<Vec<_>>()
                        })
                        .filter(|items| !items.is_empty() && items.iter().all(|i| i.contains(':')))
                        .ok_or_else(|| bad("delivery_items: quoted item ids, comma separated"))?
                }
                "delivery_count" => {
                    config.delivery_count = value
                        .parse()
                        .ok()
                        .filter(|v| (1..=64).contains(v))
                        .ok_or_else(|| bad("delivery_count: 1 to 64"))?
                }
                "delivery_cooldown_seconds" => {
                    config.delivery_cooldown_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| *v <= 86400)
                        .ok_or_else(|| bad("delivery_cooldown_seconds: 0 to 86400"))?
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
                "health" => {
                    config.health = value
                        .parse()
                        .ok()
                        .filter(|v: &f32| (1.0..=1024.0).contains(v))
                        .ok_or_else(|| bad("health: 1 to 1024"))?
                }
                "retaliate" => {
                    config.retaliate = value.parse().map_err(|_| bad("retaliate: true or false"))?
                }
                "damage" => {
                    config.damage = value
                        .parse()
                        .ok()
                        .filter(|v: &f32| (0.0..=100.0).contains(v))
                        .ok_or_else(|| bad("damage: 0 to 100"))?
                }
                "riot_health" => {
                    config.riot_health = value
                        .parse()
                        .ok()
                        .filter(|v: &f32| (1.0..=1024.0).contains(v))
                        .ok_or_else(|| bad("riot_health: 1 to 1024"))?
                }
                "riot_damage" => {
                    config.riot_damage = value
                        .parse()
                        .ok()
                        .filter(|v: &f32| (0.0..=100.0).contains(v))
                        .ok_or_else(|| bad("riot_damage: 0 to 100"))?
                }
                "anger_seconds" => {
                    config.anger_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (1..=600).contains(v))
                        .ok_or_else(|| bad("anger_seconds: 1 to 600"))?
                }
                "arrest_blows" => {
                    config.arrest_blows = value
                        .parse()
                        .ok()
                        .filter(|v| *v <= 100)
                        .ok_or_else(|| bad("arrest_blows: 0 to 100"))?
                }
                "arrest_seconds" => {
                    config.arrest_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (1..=600).contains(v))
                        .ok_or_else(|| bad("arrest_seconds: 1 to 600"))?
                }
                "happening_number" => {
                    config.happening_number = quoted(value)
                        .filter(|v| v.chars().all(|c| c.is_ascii_digit()))
                        .ok_or_else(|| bad("happening_number: quoted digits, or \"\""))?
                }
                "happening_tune" => {
                    config.happening_tune = quoted(value)
                        .filter(|v| {
                            (1..=32).contains(&v.len())
                                && v.chars().all(|c| {
                                    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'
                                })
                        })
                        .ok_or_else(|| bad("happening_tune: a quoted tune id, [a-z0-9_]"))?
                }
                "happening_seconds" => {
                    config.happening_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (10..=3600).contains(v))
                        .ok_or_else(|| bad("happening_seconds: 10 to 3600"))?
                }
                "happening_cooldown_seconds" => {
                    config.happening_cooldown_seconds =
                        value
                            .parse()
                            .ok()
                            .filter(|v| *v <= 86400)
                            .ok_or_else(|| bad("happening_cooldown_seconds: 0 to 86400"))?
                }
                "night_noise" => {
                    config.night_noise = value
                        .parse()
                        .map_err(|_| bad("night_noise: true or false"))?
                }
                "day_noise" => {
                    config.day_noise = value.parse().map_err(|_| bad("day_noise: true or false"))?
                }
                "day_noise_seconds" => {
                    config.day_noise_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (10..=86400).contains(v))
                        .ok_or_else(|| bad("day_noise_seconds: 10 to 86400"))?
                }
                "noise_warn_seconds" => {
                    config.noise_warn_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (1..=3600).contains(v))
                        .ok_or_else(|| bad("noise_warn_seconds: 1 to 3600"))?
                }
                "noise_patrol_seconds" => {
                    config.noise_patrol_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (1..=3600).contains(v))
                        .ok_or_else(|| bad("noise_patrol_seconds: 1 to 3600"))?
                }
                "noise_strike_seconds" => {
                    config.noise_strike_seconds = value
                        .parse()
                        .ok()
                        .filter(|&s| s <= 3600)
                        .ok_or_else(|| bad("noise_strike_seconds: 0 to 3600"))?
                }
                "noise_silence_seconds" => {
                    config.noise_silence_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (3..=600).contains(v))
                        .ok_or_else(|| bad("noise_silence_seconds: 3 to 600"))?
                }
                "noise_stay_seconds" => {
                    config.noise_stay_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (10..=3600).contains(v))
                        .ok_or_else(|| bad("noise_stay_seconds: 10 to 3600"))?
                }
                "noise_cooldown_seconds" => {
                    config.noise_cooldown_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (0..=86400).contains(v))
                        .ok_or_else(|| bad("noise_cooldown_seconds: 0 to 86400"))?
                }
                "waves" => config.waves = value.parse().map_err(|_| bad("waves: true or false"))?,
                "waves_most" => {
                    config.waves_most = value
                        .parse()
                        .ok()
                        .filter(|v| *v <= 48)
                        .ok_or_else(|| bad("waves_most: 0 to 48"))?
                }
                other => return Err(bad(&format!("unknown key {other}"))),
            }
        }
        // One number, one service: the first one would take every call.
        let numbers = [
            &config.police_number,
            &config.delivery_number,
            &config.band_number,
            &config.happening_number,
        ];
        for (n, number) in numbers.iter().enumerate() {
            if !number.is_empty() && numbers[..n].contains(number) {
                return Err(format!("{FILE}: two services have the number {number}"));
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

fn digits(value: &str) -> Option<String> {
    quoted(value).filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()))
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
        let c = Config::default();
        assert_eq!(
            (c.police_number.as_str(), c.delivery_number.as_str()),
            ("17", "420")
        );
        assert_eq!(c.delivery_items.len(), 3);
    }

    #[test]
    fn reads_values_and_names_mistakes() {
        let c =
            Config::parse("number = \"112\"\nofficers = 2\ndistance = 20\ncooldown_seconds = 0")
                .unwrap();
        assert_eq!(
            (
                c.police_number.as_str(),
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
        let c = Config::parse("retaliate = false\nhealth = 40\ndamage = 4.5\nanger_seconds = 10")
            .unwrap();
        assert_eq!(
            (c.retaliate, c.health, c.damage, c.anger_seconds),
            (false, 40.0, 4.5, 10)
        );
        assert!(Config::parse("retaliate = oui").is_err());
        assert!(Config::parse("health = 0").is_err());
        assert!(Config::parse("damage = -1").is_err());
        assert!(Config::parse("anger_seconds = 0").is_err());
        let c = Config::parse("arrest_blows = 0\narrest_seconds = 20").unwrap();
        assert_eq!((c.arrest_blows, c.arrest_seconds), (0, 20));
        assert!(Config::parse("arrest_blows = 101").is_err());
        let c = Config::parse(
            "police_number = \"18\"\ndelivery_number = \"99\"\n\
             delivery_items = \"minecraft:cake , minecraft:apple\"\ndelivery_count = 3",
        )
        .unwrap();
        assert_eq!(
            (c.police_number.as_str(), c.delivery_number.as_str()),
            ("18", "99")
        );
        assert_eq!(c.delivery_items, ["minecraft:cake", "minecraft:apple"]);
        assert_eq!(c.delivery_count, 3);
        assert!(Config::parse("delivery_items = \"\"").is_err());
        assert!(Config::parse("delivery_items = \"cake\"").is_err());
        assert!(Config::parse("delivery_count = 0").is_err());
        let c = Config::parse("band_number = \"1\"\nband_seconds = 60\nband_cooldown_seconds = 0")
            .unwrap();
        assert_eq!(
            (
                c.band_number.as_str(),
                c.band_seconds,
                c.band_cooldown_seconds
            ),
            ("1", 60, 0)
        );
        assert_eq!(Config::default().band_number, "6139");
        assert!(Config::parse("band_seconds = 1").is_err());
    }

    #[test]
    fn night_noise_keys_and_their_defaults() {
        let c = Config::parse("happening_number = \"0000\"").unwrap();
        assert!(c.night_noise);
        assert_eq!((c.noise_warn_seconds, c.noise_cooldown_seconds), (20, 240));
        let c = Config::parse("night_noise = false\nnoise_warn_seconds = 5").unwrap();
        assert_eq!((c.night_noise, c.noise_warn_seconds), (false, 5));
        assert!(Config::parse("night_noise = non").is_err());
        assert_eq!((c.day_noise, c.day_noise_seconds), (true, 600));
        let c = Config::parse("day_noise = false\nday_noise_seconds = 60").unwrap();
        assert_eq!((c.day_noise, c.day_noise_seconds), (false, 60));
        assert!(Config::parse("day_noise_seconds = 2").is_err());
        assert_eq!((c.waves, c.waves_most), (true, 16));
        let c = Config::parse("waves = false\nwaves_most = 4").unwrap();
        assert_eq!((c.waves, c.waves_most), (false, 4));
        assert!(Config::parse("waves_most = 100").is_err());
        assert!(Config::parse("noise_silence_seconds = 0").is_err());
    }

    #[test]
    fn the_happening_has_no_number_until_given_one_with_its_zeros() {
        let c = Config::default();
        assert_eq!(
            (c.happening_number.as_str(), c.happening_tune.as_str()),
            ("", "saints")
        );
        let c = Config::parse(
            "happening_number = \"0000\"\nhappening_tune = \"you_and_me\"\n\
             happening_seconds = 900\nhappening_cooldown_seconds = 0",
        )
        .unwrap();
        assert_eq!(c.happening_number, "0000");
        assert_eq!(c.happening_tune, "you_and_me");
        assert_eq!(
            (c.happening_seconds, c.happening_cooldown_seconds),
            (900, 0)
        );
        assert!(Config::parse("happening_number = \"\"").is_ok());
        assert!(Config::parse("happening_number = 0000").is_err());
        assert!(Config::parse("happening_number = \"00a0\"").is_err());
        assert!(Config::parse("happening_tune = \"You and Me\"").is_err());
        assert!(Config::parse("happening_tune = \"\"").is_err());
        assert!(Config::parse("happening_seconds = 5").is_err());
        // Two services can't share a number.
        let twice = Config::parse("happening_number = \"6139\"").unwrap_err();
        assert!(twice.contains("6139"), "{twice}");
        assert!(Config::parse("delivery_number = \"17\"").is_err());
    }
}
