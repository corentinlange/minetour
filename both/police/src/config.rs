//! `config/police.toml`, beside `server.properties`. Only flat `key = value`
//! lines, as the other mods of this repository read theirs.
use crate::fanfares;
use crate::tour::Times;
use std::path::Path;

pub const FILE: &str = "config/police.toml";

pub const DEFAULT: &str = "\
# Police: officers who walk up to a player who called them, a delivery
# courier, a brass band, and the bands that pass through the towns.
# `/police regler` changes a value at once, and like `/fanfare recharger` it
# takes up what was changed here.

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
# The bands that pass through the towns (the villages mod's French ones and
# the hub mod's square): one every fanfare_days Minecraft days (0: never),
# plus 0 to fanfare_random_days drawn each time, around fanfare_hour (0 to
# 23), where a player is. It plays one tune and leaves. Needs the
# instruments mod.
fanfare_days = 7
fanfare_random_days = 3
fanfare_hour = 12
# What they play when the server has no band of its own in police/fanfares/:
# the id of one of the instruments mod's tunes, built-in or the server's.
happening_tune = \"saints\"
# The longest they play (a looping tune goes round until then), in seconds.
happening_seconds = 600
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
# Angry officers who have been after the same player for this long, in
# seconds, throw a smoke canister at them (0: never); then another every
# smoke_cooldown_seconds, one at a time.
smoke_seconds = 25
smoke_cooldown_seconds = 30
# They throw stones at a player they see but have had no way to for this
# long, in seconds: on a roof, a tree, a pillar, across a gap (0: never).
# What a stone takes, in half hearts, 0 to 2; it never kills.
stone_seconds = 4
stone_damage = 1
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
    /// When the bands pass through the towns.
    pub fanfare: Times,
    pub happening_tune: String,
    pub happening_seconds: u32,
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
    /// 0: no smoke.
    pub smoke_seconds: u32,
    pub smoke_cooldown_seconds: u32,
    /// 0: no stones.
    pub stone_seconds: u32,
    pub stone_damage: f32,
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
            fanfare: Times {
                days: 7,
                random_days: 3,
                hour: 12,
            },
            happening_tune: "saints".into(),
            happening_seconds: 600,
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
            smoke_seconds: 25,
            smoke_cooldown_seconds: 30,
            stone_seconds: 4,
            stone_damage: 1.0,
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
                // Until 0.2.17, players called the band with a number.
                "happening_number" | "happening_cooldown_seconds" => {}
                "fanfare_days" => {
                    config.fanfare.days = value
                        .parse()
                        .ok()
                        .filter(|v| *v <= 1000)
                        .ok_or_else(|| bad("fanfare_days: 0 to 1000"))?
                }
                "fanfare_random_days" => {
                    config.fanfare.random_days = value
                        .parse()
                        .ok()
                        .filter(|v| *v <= 1000)
                        .ok_or_else(|| bad("fanfare_random_days: 0 to 1000"))?
                }
                "fanfare_hour" => {
                    config.fanfare.hour = value
                        .parse()
                        .ok()
                        .filter(|v| *v <= 23)
                        .ok_or_else(|| bad("fanfare_hour: 0 to 23"))?
                }
                "happening_tune" => {
                    config.happening_tune = quoted(value)
                        .filter(|v| fanfares::is_tune_id(v))
                        .ok_or_else(|| bad("happening_tune: a quoted tune id, [a-z0-9_]"))?
                }
                "happening_seconds" => {
                    config.happening_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| (10..=3600).contains(v))
                        .ok_or_else(|| bad("happening_seconds: 10 to 3600"))?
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
                "smoke_seconds" => {
                    config.smoke_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| *v <= 600)
                        .ok_or_else(|| bad("smoke_seconds: 0 to 600"))?
                }
                "smoke_cooldown_seconds" => {
                    config.smoke_cooldown_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| *v <= 3600)
                        .ok_or_else(|| bad("smoke_cooldown_seconds: 0 to 3600"))?
                }
                "stone_seconds" => {
                    config.stone_seconds = value
                        .parse()
                        .ok()
                        .filter(|v| *v <= 600)
                        .ok_or_else(|| bad("stone_seconds: 0 to 600"))?
                }
                "stone_damage" => {
                    config.stone_damage = value
                        .parse()
                        .ok()
                        .filter(|v: &f32| (0.0..=2.0).contains(v))
                        .ok_or_else(|| bad("stone_damage: 0 to 2"))?
                }
                other => return Err(bad(&format!("unknown key {other}"))),
            }
        }
        // One number, one service: the first one would take every call.
        let numbers = [
            &config.police_number,
            &config.delivery_number,
            &config.band_number,
        ];
        for (n, number) in numbers.iter().enumerate() {
            if numbers[..n].contains(number) {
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
        let c = Config::default();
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
    fn smoke_and_stones_even_from_a_file_of_before() {
        let (before, _) = DEFAULT.split_once("# Angry officers").unwrap();
        assert_eq!(Config::parse(before), Ok(Config::default()));
        let c = Config::parse("smoke_seconds = 0\nstone_seconds = 0\nstone_damage = 1.5").unwrap();
        assert_eq!(
            (c.smoke_seconds, c.stone_seconds, c.stone_damage),
            (0, 0, 1.5)
        );
        for wrong in [
            "smoke_seconds = -1",
            "stone_damage = 3",
            "stone_seconds = x",
        ] {
            assert!(Config::parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_bands_days_and_tune() {
        let c = Config::default();
        let week = Times {
            days: 7,
            random_days: 3,
            hour: 12,
        };
        assert_eq!((c.fanfare, c.happening_tune.as_str()), (week, "saints"));
        let c = Config::parse(
            "fanfare_days = 1\nfanfare_random_days = 0\nfanfare_hour = 18\n\
             happening_tune = \"you_and_me\"\nhappening_seconds = 900",
        )
        .unwrap();
        let daily = Times {
            days: 1,
            random_days: 0,
            hour: 18,
        };
        assert_eq!((c.fanfare, c.happening_seconds), (daily, 900));
        assert_eq!(c.happening_tune, "you_and_me");
        for wrong in [
            "fanfare_days = -1",
            "fanfare_random_days = \"3\"",
            "fanfare_hour = 24",
            "happening_tune = \"You and Me\"",
            "happening_tune = \"\"",
            "happening_seconds = 5",
        ] {
            assert!(Config::parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_number_of_old_is_ignored_whatever_it_says() {
        for old in ["\"0000\"", "\"\"", "\"17\"", "0000"] {
            let text = format!("happening_number = {old}\nhappening_cooldown_seconds = 300");
            assert_eq!(Config::parse(&text), Ok(Config::default()));
        }
        let twice = Config::parse("band_number = \"17\"").unwrap_err();
        assert!(twice.contains("17"), "{twice}");
    }
}
