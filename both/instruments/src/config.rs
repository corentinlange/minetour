//! `config/instruments.toml`, beside `server.properties`: the audience and
//! its tips, and the tunes the players know. Only flat `key = value` lines, as the other mods of this
//! repository read theirs.
use std::path::Path;

pub const FILE: &str = "config/instruments.toml";

pub const DEFAULT: &str = "\
# Instruments: the audience that comes to hear players play, and its tips
# (bottle caps). `/instruments regler` changes a value at once.

# Whether people come to listen at all.
audience = true
# The most people around one group of players.
audience_max = 16
# Seconds of playing before the first ones come.
warmup_seconds = 12
# How far away they appear, in blocks.
arrival_distance = 28
# Seconds between two arrivals, for the best of bands (longer for the others).
arrival_seconds = 4
# Players this close to each other play as one group, in blocks.
group_distance = 16
# A player who played nothing for this long stops counting, in seconds.
quiet_seconds = 6
# How fast more players make a better show: the size at which a group reaches
# 63 % of the most interest it can have.
size_scale = 3.0
# The rate of wrong notes at which an instrument interests nobody.
wrong_tolerance = 0.2
# The interest a band of bad instruments keeps anyway, 0 to 1.
accuracy_floor = 0.3
# How much the wrong notes actually played in the last seconds put people off.
slip_weight = 1.5
# The chance someone stays is the interest to this power: higher, fewer stay.
stay_exponent = 1.0
# How long someone who stops to watch stays, in seconds.
watch_min_seconds = 30
watch_max_seconds = 90

# Tips: bottle caps tossed to the players who play. Caps an hour one player
# earns at most interest (the most players, the best instruments, no slip).
tips_peak_per_hour = 80
# Caps a player can get in an hour, whatever happens.
tips_max_per_hour = 60
# A player who played nothing for this long gets none, in seconds.
tip_active_seconds = 5
# Playing in the same place: full tips for this many hours, then halved
# each `farm_halving_hours`, down to `farm_floor` of them.
farm_free_hours = 1.0
farm_halving_hours = 1.0
farm_floor = 0.1
# What a tip box close to a group adds to its tips, caps put in the box
# (0.2: 20 % more; 0: nothing). As much of tips_max_per_hour too.
box_bonus = 0.2

# The hat (a right click on someone of the audience, once each): the chance
# they give one cap, and two. Counted in tips_max_per_hour.
hat_one = 0.1
hat_two = 0.05
# Held out in the same place, the hat brings someone with a cap about every
# this many seconds (0: nobody). Counted in tips_max_per_hour too.
hat_wait_seconds = 240

# Tunes: the ones every player knows on every instrument (the others are
# learned from a score, or by reading them with a band), by id, between
# spaces. The built-in ones: appel charge marche saints riff.
known_tunes = appel charge marche saints riff
# Whether a player can join a band playing a tune they don't know, reading
# it (many more wrong notes, fewer and fewer), and how many minutes of playing
# it takes to know it. It goes faster with several players who know it.
learn_by_reading = true
reading_minutes = 6
";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub audience: bool,
    pub audience_max: usize,
    pub warmup_seconds: u32,
    pub arrival_distance: f64,
    pub arrival_seconds: f64,
    pub group_distance: f64,
    pub quiet_seconds: u32,
    pub size_scale: f64,
    pub wrong_tolerance: f64,
    pub accuracy_floor: f64,
    pub slip_weight: f64,
    pub stay_exponent: f64,
    pub watch_min_seconds: u32,
    pub watch_max_seconds: u32,
    pub tips_peak_per_hour: f64,
    pub tips_max_per_hour: u32,
    pub tip_active_seconds: u32,
    pub farm_free_hours: f64,
    pub farm_halving_hours: f64,
    pub farm_floor: f64,
    pub box_bonus: f64,
    pub hat_one: f64,
    pub hat_two: f64,
    pub hat_wait_seconds: u32,
    pub known_tunes: Vec<String>,
    pub learn_by_reading: bool,
    pub reading_minutes: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            audience: true,
            audience_max: 16,
            warmup_seconds: 12,
            arrival_distance: 28.0,
            arrival_seconds: 4.0,
            group_distance: 16.0,
            quiet_seconds: 6,
            size_scale: 3.0,
            wrong_tolerance: 0.2,
            accuracy_floor: 0.3,
            slip_weight: 1.5,
            stay_exponent: 1.0,
            watch_min_seconds: 30,
            watch_max_seconds: 90,
            tips_peak_per_hour: 80.0,
            tips_max_per_hour: 60,
            tip_active_seconds: 5,
            farm_free_hours: 1.0,
            farm_halving_hours: 1.0,
            farm_floor: 0.1,
            box_bonus: 0.2,
            hat_one: 0.1,
            hat_two: 0.05,
            hat_wait_seconds: 240,
            known_tunes: crate::tunes::built_in_ids()
                .into_iter()
                .map(str::to_owned)
                .collect(),
            learn_by_reading: true,
            reading_minutes: 6.0,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut c = Self::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = |what: &str| format!("{FILE} line {}: {what}", n + 1);
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| bad("expected key = value"))?;
            let (key, value) = (key.trim(), value.trim());
            let number = |low: f64, high: f64| {
                value
                    .parse::<f64>()
                    .ok()
                    .filter(|v| (low..=high).contains(v))
                    .ok_or_else(|| bad(&format!("{key}: {low} to {high}")))
            };
            match key {
                "audience" => {
                    c.audience = value.parse().map_err(|_| bad("audience: true or false"))?
                }
                "audience_max" => c.audience_max = number(0.0, 32.0)? as usize,
                "warmup_seconds" => c.warmup_seconds = number(0.0, 600.0)? as u32,
                "arrival_distance" => c.arrival_distance = number(12.0, 64.0)?,
                "arrival_seconds" => c.arrival_seconds = number(1.0, 600.0)?,
                "group_distance" => c.group_distance = number(4.0, 64.0)?,
                "quiet_seconds" => c.quiet_seconds = number(1.0, 60.0)? as u32,
                "size_scale" => c.size_scale = number(0.5, 32.0)?,
                "wrong_tolerance" => c.wrong_tolerance = number(0.01, 1.0)?,
                "accuracy_floor" => c.accuracy_floor = number(0.0, 1.0)?,
                "slip_weight" => c.slip_weight = number(0.0, 10.0)?,
                "stay_exponent" => c.stay_exponent = number(0.1, 10.0)?,
                "watch_min_seconds" => c.watch_min_seconds = number(1.0, 3600.0)? as u32,
                "watch_max_seconds" => c.watch_max_seconds = number(1.0, 3600.0)? as u32,
                "tips_peak_per_hour" => c.tips_peak_per_hour = number(0.0, 3600.0)?,
                "tips_max_per_hour" => c.tips_max_per_hour = number(0.0, 3600.0)? as u32,
                "tip_active_seconds" => c.tip_active_seconds = number(1.0, 60.0)? as u32,
                "farm_free_hours" => c.farm_free_hours = number(0.0, 1000.0)?,
                "farm_halving_hours" => c.farm_halving_hours = number(0.01, 1000.0)?,
                "farm_floor" => c.farm_floor = number(0.0, 1.0)?,
                "box_bonus" => c.box_bonus = number(0.0, 1.0)?,
                "hat_one" => c.hat_one = number(0.0, 1.0)?,
                "hat_two" => c.hat_two = number(0.0, 1.0)?,
                "hat_wait_seconds" => c.hat_wait_seconds = number(0.0, 86400.0)? as u32,
                "known_tunes" => {
                    c.known_tunes = value.split_whitespace().map(str::to_owned).collect()
                }
                "learn_by_reading" => {
                    c.learn_by_reading = value
                        .parse()
                        .map_err(|_| bad("learn_by_reading: true or false"))?
                }
                "reading_minutes" => c.reading_minutes = number(0.1, 600.0)?,
                // Up to 0.1.34: times through the tune.
                "reading_times" => {}
                other => return Err(bad(&format!("unknown key {other}"))),
            }
        }
        if c.watch_max_seconds < c.watch_min_seconds {
            return Err(format!("{FILE}: watch_max_seconds below watch_min_seconds"));
        }
        Ok(c)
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
    fn a_file_from_before_the_tip_box_still_reads() {
        let old = DEFAULT.replace("box_bonus = 0.2\n", "");
        assert_ne!(old, DEFAULT);
        assert_eq!(Config::parse(&old).unwrap(), Config::default());
        assert!(Config::parse("box_bonus = 2").is_err());
    }

    #[test]
    fn reads_values_and_names_mistakes() {
        let c = Config::parse("audience = false\naudience_max = 4\nfarm_floor = 0.5").unwrap();
        assert_eq!((c.audience, c.audience_max, c.farm_floor), (false, 4, 0.5));
        let c =
            Config::parse("known_tunes = marche  saints\nreading_times = 5\nreading_minutes = 7.5")
                .unwrap();
        assert_eq!(
            (c.known_tunes, c.reading_minutes),
            (vec!["marche".into(), "saints".into()], 7.5)
        );
        assert!(
            Config::parse("known_tunes =")
                .unwrap()
                .known_tunes
                .is_empty()
        );
        assert!(Config::parse("public = 3").unwrap_err().contains("line 1"));
        assert!(Config::parse("audience = oui").is_err());
        assert!(Config::parse("audience_max = 100").is_err());
        assert!(Config::parse("watch_min_seconds = 50\nwatch_max_seconds = 10").is_err());
    }
}
