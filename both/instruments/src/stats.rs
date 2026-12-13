//! What each player did with the instruments: how long they played each one
//! and how many beers they drank. Kept by UUID with the last name seen, in
//! `instruments/stats.json` in the server's folder, which other programs read
//! too (its format doesn't change): written once a minute when it changed,
//! and when the server stops.
use crate::instrument::Instrument;
use mod_api::serde_json::{self, Value, json};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// How often the file is written, at most.
const SAVE_EVERY: Duration = Duration::from_secs(60);
const TICKS_PER_SECOND: u64 = 20;

/// One player's stats, for other mods.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerStats {
    pub uuid: u128,
    /// The last name they were seen with.
    pub name: String,
    /// Seconds spent playing, all instruments together.
    pub play_seconds: u64,
    /// Seconds spent playing each instrument, by its id (`trumpet`…); the
    /// ones never played are left out.
    pub instruments: Vec<(&'static str, u64)>,
    pub beers: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Entry {
    name: String,
    /// Ticks played, by instrument (`Instrument::ALL`'s order).
    ticks: [u64; 7],
    beers: u64,
}

#[derive(Default)]
pub struct Stats {
    file: PathBuf,
    players: HashMap<u128, Entry>,
    changed: bool,
    saved: Option<Instant>,
}

impl Stats {
    /// Reads the stats kept in `dir`.
    pub fn load(dir: &Path) -> Stats {
        let file = dir.join("stats.json");
        let players = match std::fs::read_to_string(&file) {
            Ok(text) => read(&text).unwrap_or_else(|| {
                log::error!(
                    "instruments: {} can't be read; starting afresh",
                    file.display()
                );
                HashMap::new()
            }),
            Err(_) => HashMap::new(),
        };
        Stats {
            file,
            players,
            changed: false,
            saved: Some(Instant::now()),
        }
    }

    /// One more tick of `instrument` for player `uuid`.
    pub fn played(&mut self, uuid: u128, instrument: Instrument) {
        let entry = self.players.entry(uuid).or_default();
        entry.ticks[usize::from(instrument.index())] += 1;
        self.changed = true;
    }

    pub fn drank(&mut self, uuid: u128, name: Option<String>) {
        let entry = self.players.entry(uuid).or_default();
        entry.beers += 1;
        if let Some(name) = name {
            entry.name = name;
        }
        self.changed = true;
    }

    /// Notes `uuid`'s name, if they have stats.
    pub fn seen(&mut self, uuid: u128, name: String) {
        if let Some(entry) = self.players.get_mut(&uuid)
            && entry.name != name
        {
            entry.name = name;
            self.changed = true;
        }
    }

    /// Whether a minute went by since the last save.
    pub fn due(&self) -> bool {
        self.changed && self.saved.is_none_or(|t| t.elapsed() >= SAVE_EVERY)
    }

    /// Writes the file if anything changed.
    pub fn save(&mut self) {
        if !self.changed || self.file.as_os_str().is_empty() {
            return;
        }
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let text = write(&self.players, now);
        match write_atomically(&self.file, &text) {
            Ok(()) => self.changed = false,
            Err(e) => log::error!("instruments: can't save {}: {e}", self.file.display()),
        }
        self.saved = Some(Instant::now());
    }

    /// Everyone's stats, the most played first.
    pub fn all(&self) -> Vec<PlayerStats> {
        let mut all: Vec<PlayerStats> = self
            .players
            .iter()
            .map(|(uuid, entry)| public(*uuid, entry))
            .collect();
        all.sort_by(|a, b| {
            b.play_seconds
                .cmp(&a.play_seconds)
                .then_with(|| a.name.cmp(&b.name))
        });
        all
    }

    /// The stats of whoever last went by `name` (any case).
    pub fn named(&self, name: &str) -> Option<PlayerStats> {
        self.all()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    pub fn of(&self, uuid: u128) -> Option<PlayerStats> {
        self.players.get(&uuid).map(|entry| public(uuid, entry))
    }
}

fn public(uuid: u128, entry: &Entry) -> PlayerStats {
    let instruments = Instrument::ALL
        .iter()
        .zip(entry.ticks)
        .filter(|(_, ticks)| *ticks >= TICKS_PER_SECOND)
        .map(|(i, ticks)| (i.id(), ticks / TICKS_PER_SECOND))
        .collect();
    PlayerStats {
        uuid,
        name: entry.name.clone(),
        play_seconds: entry.ticks.iter().sum::<u64>() / TICKS_PER_SECOND,
        instruments,
        beers: entry.beers,
    }
}

/// What `/instruments stats` says, in French.
pub fn describe(stats: &PlayerStats) -> String {
    let mut lines = vec![format!(
        "{} : {} de musique, {} bière{}.",
        stats.name,
        duration(stats.play_seconds),
        stats.beers,
        if stats.beers > 1 { "s" } else { "" }
    )];
    let mut played = stats.instruments.clone();
    played.sort_by_key(|p| std::cmp::Reverse(p.1));
    for (id, seconds) in played {
        let name = Instrument::from_id(id).map_or(id, |i| i.name());
        lines.push(format!("  {name} : {}", duration(seconds)));
    }
    lines.join("\n")
}

/// "45 s", "12 min", "3 h 05".
fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min", seconds / 60),
        _ => format!("{} h {:02}", seconds / 3600, seconds / 60 % 60),
    }
}

pub fn uuid_text(uuid: u128) -> String {
    let h = format!("{uuid:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

fn parse_uuid(text: &str) -> Option<u128> {
    let hex: String = text.chars().filter(|c| *c != '-').collect();
    (hex.len() == 32)
        .then(|| u128::from_str_radix(&hex, 16).ok())
        .flatten()
}

fn write(players: &HashMap<u128, Entry>, now: u64) -> String {
    let mut uuids: Vec<&u128> = players.keys().collect();
    uuids.sort();
    let list: Vec<Value> = uuids
        .into_iter()
        .map(|uuid| {
            let stats = public(*uuid, &players[uuid]);
            let instruments: serde_json::Map<String, Value> = stats
                .instruments
                .iter()
                .map(|(id, seconds)| (id.to_string(), json!(seconds)))
                .collect();
            json!({
                "uuid": uuid_text(*uuid),
                "name": stats.name,
                "play_seconds": stats.play_seconds,
                "instruments": instruments,
                "beers": stats.beers,
            })
        })
        .collect();
    let all = json!({ "updated": now, "players": list });
    serde_json::to_string_pretty(&all).unwrap_or_default() + "\n"
}

fn read(text: &str) -> Option<HashMap<u128, Entry>> {
    let all: Value = serde_json::from_str(text).ok()?;
    let mut players = HashMap::new();
    for p in all["players"].as_array()? {
        let Some(uuid) = p["uuid"].as_str().and_then(parse_uuid) else {
            continue;
        };
        let mut entry = Entry {
            name: p["name"].as_str().unwrap_or_default().to_owned(),
            beers: p["beers"].as_u64().unwrap_or(0),
            ..Entry::default()
        };
        for (n, instrument) in Instrument::ALL.iter().enumerate() {
            let seconds = p["instruments"][instrument.id()].as_u64().unwrap_or(0);
            entry.ticks[n] = seconds * TICKS_PER_SECOND;
        }
        players.insert(uuid, entry);
    }
    Some(players)
}

/// Writes `file` whole or not at all, readable by all: a reader never sees
/// half of it.
fn write_atomically(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temporary = file.with_extension("json.tmp");
    let mut f = std::fs::File::create(&temporary)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    drop(f);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o644))?;
    }
    std::fs::rename(&temporary, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALICE: u128 = 0x59ec5a3b_1234_4abc_8def_0123456789ab;

    #[test]
    fn uuids_read_back() {
        let text = uuid_text(ALICE);
        assert_eq!(text, "59ec5a3b-1234-4abc-8def-0123456789ab");
        assert_eq!(parse_uuid(&text), Some(ALICE));
        assert_eq!(parse_uuid("nope"), None);
    }

    #[test]
    fn the_file_has_its_fixed_format_and_reads_back() {
        let mut stats = Stats::default();
        for _ in 0..(600 * 20 + 7) {
            stats.played(ALICE, Instrument::Trumpet);
        }
        for _ in 0..(634 * 20) {
            stats.played(ALICE, Instrument::Trombone);
        }
        stats.drank(ALICE, Some("JackMacGaloche".into()));
        stats.drank(ALICE, None);
        let text = write(&stats.players, 1_797_150_000);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["updated"], 1_797_150_000);
        let p = &v["players"][0];
        assert_eq!(p["uuid"], "59ec5a3b-1234-4abc-8def-0123456789ab");
        assert_eq!(p["name"], "JackMacGaloche");
        assert_eq!(p["play_seconds"], 1234);
        assert_eq!(p["instruments"], json!({"trumpet": 600, "trombone": 634}));
        assert_eq!(p["beers"], 2);
        let back = read(&text).unwrap();
        assert_eq!(public(ALICE, &back[&ALICE]), stats.of(ALICE).unwrap());
    }

    #[test]
    fn saved_atomically_and_found_again() {
        let dir = std::env::temp_dir().join(format!("instruments-stats-{}", std::process::id()));
        let mut stats = Stats::load(&dir);
        assert!(!stats.due());
        stats.played(ALICE, Instrument::SnareDrum);
        stats.seen(ALICE, "Alice".into());
        stats.save();
        assert!(!stats.changed);
        assert!(!dir.join("stats.json.tmp").exists());
        let again = Stats::load(&dir);
        assert_eq!(again.named("alice").map(|p| p.uuid), Some(ALICE));
        // Less than a second played: not shown yet.
        assert!(again.of(ALICE).unwrap().instruments.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn described_in_french() {
        let stats = PlayerStats {
            uuid: ALICE,
            name: "Alice".into(),
            play_seconds: 3900,
            instruments: vec![("trumpet", 300), ("snare_drum", 3600)],
            beers: 1,
        };
        assert_eq!(
            describe(&stats),
            "Alice : 1 h 05 de musique, 1 bière.\n  Caisse claire : 1 h 00\n  Trompette : 5 min"
        );
    }
}
