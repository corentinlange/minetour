//! What each player did with the instruments: how long they played each one,
//! how many notes, the best teuf they played in, and how many beers they
//! drank; and each tune's best teuf, with who played it. Kept by UUID with the last name seen, in
//! `instruments/stats.json` in the server's folder, which other programs read
//! too (its format doesn't change): written once a minute when it changed,
//! and when the server stops.
use crate::instrument::Instrument;
use crate::proto::Mine;
use mod_api::serde_json::{self, Value, json};
use std::collections::{BTreeMap, HashMap};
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
    /// Notes played, all instruments together.
    pub notes: u64,
    /// The best teuf of a band they played in (no top).
    pub best_teuf: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Entry {
    name: String,
    /// Ticks played, by instrument (`Instrument::ALL`'s order).
    ticks: [u64; Instrument::COUNT],
    /// Notes played, by instrument.
    notes: [u64; Instrument::COUNT],
    /// The best teuf played in, by instrument.
    best: [u32; Instrument::COUNT],
    beers: u64,
    /// Times the police took them in (the police mod counts them).
    arrests: u64,
}

/// A tune's best teuf and the players who made it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Record {
    name: String,
    teuf: u32,
    players: Vec<String>,
}

#[derive(Default)]
pub struct Stats {
    file: PathBuf,
    players: HashMap<u128, Entry>,
    tunes: BTreeMap<String, Record>,
    changed: bool,
    saved: Option<Instant>,
}

impl Stats {
    /// Reads the stats kept in `dir`.
    pub fn load(dir: &Path) -> Stats {
        let file = dir.join("stats.json");
        let (players, tunes) = match std::fs::read_to_string(&file) {
            Ok(text) => read(&text).unwrap_or_else(|| {
                log::error!(
                    "instruments: {} can't be read; starting afresh",
                    file.display()
                );
                Default::default()
            }),
            Err(_) => Default::default(),
        };
        Stats {
            file,
            players,
            tunes,
            changed: false,
            saved: Some(Instant::now()),
        }
    }

    /// One more note of `instrument` for player `uuid`.
    pub fn noted(&mut self, uuid: u128, instrument: Instrument) {
        let entry = self.players.entry(uuid).or_default();
        entry.notes[usize::from(instrument.index())] += 1;
        self.changed = true;
    }

    /// Player `uuid` plays `instrument` in a band at `teuf`.
    pub fn teuf(&mut self, uuid: u128, instrument: Instrument, teuf: u32) {
        let entry = self.players.entry(uuid).or_default();
        let best = &mut entry.best[usize::from(instrument.index())];
        if teuf > *best {
            *best = teuf;
            self.changed = true;
        }
    }

    /// A band plays tune `id` at `teuf`: its record if none was better.
    pub fn tune_teuf(&mut self, id: &str, name: &str, teuf: u32, players: Vec<String>) {
        let record = self.tunes.entry(id.to_owned()).or_default();
        if teuf > record.teuf || record.name != name {
            if teuf > record.teuf {
                record.teuf = teuf;
                record.players = players;
            }
            record.name = name.to_owned();
            self.changed = true;
        }
    }

    /// `uuid`'s stats on each instrument, for their panel.
    pub fn mine(&self, uuid: u128) -> [Mine; Instrument::COUNT] {
        let mut all = [Mine::default(); Instrument::COUNT];
        if let Some(entry) = self.players.get(&uuid) {
            for (n, m) in all.iter_mut().enumerate() {
                *m = Mine {
                    seconds: (entry.ticks[n] / TICKS_PER_SECOND).min(u64::from(u32::MAX)) as u32,
                    notes: entry.notes[n].min(u64::from(u32::MAX)) as u32,
                    best_teuf: entry.best[n],
                };
            }
        }
        all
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

    pub fn arrested(&mut self, uuid: u128, name: Option<String>) {
        let entry = self.players.entry(uuid).or_default();
        entry.arrests += 1;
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
        let text = write(&self.players, &self.tunes, now);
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

    /// `uuid`'s best teuf, all instruments together.
    pub fn best_teuf(&self, uuid: u128) -> u32 {
        self.players
            .get(&uuid)
            .map_or(0, |e| e.best.iter().copied().max().unwrap_or(0))
    }

    /// Tune `id`'s record: its name, teuf and who played it.
    pub fn tune_record(&self, id: &str) -> Option<(&str, u32, &[String])> {
        let r = self.tunes.get(id)?;
        Some((&r.name, r.teuf, &r.players))
    }

    /// Every tune's record: its name, teuf and who played it.
    pub fn tune_records(&self) -> Vec<(String, u32, Vec<String>)> {
        self.tunes
            .values()
            .map(|r| (r.name.clone(), r.teuf, r.players.clone()))
            .collect()
    }

    /// Everyone who has some of `measure` (on `instrument`, or on all), the
    /// most first: their UUID, name and how much.
    pub fn ranking(
        &self,
        measure: Measure,
        instrument: Option<Instrument>,
    ) -> Vec<(u128, &str, u64)> {
        let mut all: Vec<(u128, &str, u64)> = self
            .players
            .iter()
            .map(|(uuid, e)| {
                let pick = |values: &[u64]| match instrument {
                    Some(i) => values[usize::from(i.index())],
                    None => match measure {
                        Measure::Teuf => values.iter().copied().max().unwrap_or(0),
                        _ => values.iter().sum(),
                    },
                };
                let value = match measure {
                    Measure::Teuf => pick(&e.best.map(u64::from)),
                    Measure::Notes => pick(&e.notes),
                    Measure::Time => pick(&e.ticks) / TICKS_PER_SECOND,
                };
                (*uuid, e.name.as_str(), value)
            })
            .filter(|(_, _, value)| *value > 0)
            .collect();
        all.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(b.1)));
        all
    }
}

/// What a ranking counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// The best teuf.
    Teuf,
    Notes,
    /// Seconds played.
    Time,
}

/// How many a ranking shows.
const TOP: usize = 10;

/// What `/instruments classement` says: the first ten of `measure` (on
/// `instrument`, or on all), and where `me` stands if lower.
pub fn ranking_text(
    stats: &Stats,
    measure: Measure,
    instrument: Option<Instrument>,
    me: Option<u128>,
) -> String {
    let what = match measure {
        Measure::Teuf => "meilleure teuf",
        Measure::Notes => "notes jouées",
        Measure::Time => "temps de jeu",
    };
    let of = instrument.map_or(String::new(), |i| format!(" {}", i.on_it()));
    let mut lines = vec![format!("Classement, {what}{of} :")];
    let all = stats.ranking(measure, instrument);
    if all.is_empty() {
        lines.push("  personne pour l'instant.".to_owned());
    }
    let said = |value: u64| match measure {
        Measure::Teuf => format!("teuf {value}"),
        Measure::Notes => format!("{value} notes"),
        Measure::Time => duration(value),
    };
    for (n, (uuid, name, value)) in all.iter().enumerate().take(TOP) {
        let you = if Some(*uuid) == me { " (toi)" } else { "" };
        let name = if name.is_empty() { "?" } else { name };
        lines.push(format!("  {}. {name} — {}{you}", n + 1, said(*value)));
    }
    if let Some(me) = me {
        match all.iter().position(|(uuid, _, _)| *uuid == me) {
            Some(n) if n >= TOP => lines.push(format!("  Toi : {}e — {}", n + 1, said(all[n].2))),
            Some(_) => {}
            None => lines.push("  Toi : pas encore classé.".to_owned()),
        }
    }
    lines.join("\n")
}

/// What `/instruments classement teuf <morceau>` says: its record.
pub fn tune_record_text(stats: &Stats, id: &str) -> Option<String> {
    let (name, teuf, players) = stats.tune_record(id)?;
    Some(format!(
        "Record de « {name} » : teuf {teuf}, par {}.",
        names(players)
    ))
}

/// "A", "A et B", "A, B et C".
pub fn names(names: &[String]) -> String {
    match names {
        [] => "personne".to_owned(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} et {last}", rest.join(", ")),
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
        notes: entry.notes.iter().sum(),
        best_teuf: entry.best.iter().copied().max().unwrap_or(0),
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

pub fn parse_uuid(text: &str) -> Option<u128> {
    let hex: String = text.chars().filter(|c| *c != '-').collect();
    (hex.len() == 32)
        .then(|| u128::from_str_radix(&hex, 16).ok())
        .flatten()
}

fn write(players: &HashMap<u128, Entry>, tunes: &BTreeMap<String, Record>, now: u64) -> String {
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
            let by_instrument =
                |values: [u64; Instrument::COUNT]| -> serde_json::Map<String, Value> {
                    Instrument::ALL
                        .iter()
                        .zip(values)
                        .filter(|(_, v)| *v > 0)
                        .map(|(i, v)| (i.id().to_string(), json!(v)))
                        .collect()
                };
            let entry = &players[uuid];
            json!({
                "uuid": uuid_text(*uuid),
                "name": stats.name,
                "play_seconds": stats.play_seconds,
                "instruments": instruments,
                "beers": stats.beers,
                "arrests": entry.arrests,
                "notes": by_instrument(entry.notes),
                "best_teuf": stats.best_teuf,
                "best_teuf_by_instrument": by_instrument(entry.best.map(u64::from)),
            })
        })
        .collect();
    let tunes: serde_json::Map<String, Value> = tunes
        .iter()
        .map(|(id, r)| {
            let record = json!({ "name": r.name, "best_teuf": r.teuf, "players": r.players });
            (id.clone(), record)
        })
        .collect();
    let all = json!({ "updated": now, "players": list, "tunes": tunes });
    serde_json::to_string_pretty(&all).unwrap_or_default() + "\n"
}

type Read = (HashMap<u128, Entry>, BTreeMap<String, Record>);

fn read(text: &str) -> Option<Read> {
    let all: Value = serde_json::from_str(text).ok()?;
    let mut players = HashMap::new();
    for p in all["players"].as_array()? {
        let Some(uuid) = p["uuid"].as_str().and_then(parse_uuid) else {
            continue;
        };
        let mut entry = Entry {
            name: p["name"].as_str().unwrap_or_default().to_owned(),
            beers: p["beers"].as_u64().unwrap_or(0),
            arrests: p["arrests"].as_u64().unwrap_or(0),
            ..Entry::default()
        };
        for (n, instrument) in Instrument::ALL.iter().enumerate() {
            let seconds = p["instruments"][instrument.id()].as_u64().unwrap_or(0);
            entry.ticks[n] = seconds * TICKS_PER_SECOND;
            entry.notes[n] = p["notes"][instrument.id()].as_u64().unwrap_or(0);
            let best = p["best_teuf_by_instrument"][instrument.id()].as_u64();
            entry.best[n] = best.unwrap_or(0).min(u64::from(u32::MAX)) as u32;
        }
        players.insert(uuid, entry);
    }
    let mut tunes = BTreeMap::new();
    for (id, r) in all["tunes"].as_object().into_iter().flatten() {
        let players = r["players"].as_array().into_iter().flatten();
        tunes.insert(
            id.clone(),
            Record {
                name: r["name"].as_str().unwrap_or_default().to_owned(),
                teuf: r["best_teuf"]
                    .as_u64()
                    .unwrap_or(0)
                    .min(u64::from(u32::MAX)) as u32,
                players: players
                    .filter_map(|p| p.as_str().map(str::to_owned))
                    .collect(),
            },
        );
    }
    Some((players, tunes))
}

/// Writes `file` whole or not at all, readable by all: a reader never sees
/// half of it.
pub fn write_atomically(file: &Path, text: &str) -> std::io::Result<()> {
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
        stats.arrested(ALICE, None);
        for _ in 0..12 {
            stats.noted(ALICE, Instrument::Trumpet);
        }
        stats.teuf(ALICE, Instrument::Trumpet, 64);
        stats.teuf(ALICE, Instrument::Trumpet, 30);
        stats.tune_teuf("marche", "La Marche", 64, vec!["JackMacGaloche".into()]);
        let text = write(&stats.players, &stats.tunes, 1_797_150_000);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["updated"], 1_797_150_000);
        let p = &v["players"][0];
        assert_eq!(p["uuid"], "59ec5a3b-1234-4abc-8def-0123456789ab");
        assert_eq!(p["name"], "JackMacGaloche");
        assert_eq!(p["play_seconds"], 1234);
        assert_eq!(p["instruments"], json!({"trumpet": 600, "trombone": 634}));
        assert_eq!(p["beers"], 2);
        assert_eq!(p["arrests"], 1);
        assert_eq!(p["notes"], json!({"trumpet": 12}));
        assert_eq!(p["best_teuf"], 64);
        assert_eq!(v["tunes"]["marche"]["best_teuf"], 64);
        assert_eq!(v["tunes"]["marche"]["players"][0], "JackMacGaloche");
        let (back, tunes) = read(&text).unwrap();
        assert_eq!(public(ALICE, &back[&ALICE]), stats.of(ALICE).unwrap());
        assert_eq!(back[&ALICE].notes, stats.players[&ALICE].notes);
        assert_eq!(back[&ALICE].best, stats.players[&ALICE].best);
        assert_eq!(back[&ALICE].arrests, 1);
        assert_eq!(tunes, stats.tunes);
        assert_eq!(stats.mine(ALICE)[0].notes, 12);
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
    fn rankings_show_the_ten_first_and_my_place() {
        let mut stats = Stats::default();
        for n in 0..12u128 {
            let entry = stats.players.entry(n).or_default();
            entry.name = format!("P{n}");
            entry.best[0] = 10 + n as u32;
            entry.notes[1] = 100 * n as u64;
        }
        let text = ranking_text(&stats, Measure::Teuf, None, Some(0));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "Classement, meilleure teuf :");
        assert_eq!(lines[1], "  1. P11 — teuf 21");
        assert_eq!(lines.len(), 12);
        assert_eq!(lines[11], "  Toi : 12e — teuf 10");
        let text = ranking_text(&stats, Measure::Notes, Some(Instrument::Trombone), Some(11));
        assert!(text.starts_with("Classement, notes jouées au trombone :"));
        assert!(text.contains("  1. P11 — 1100 notes (toi)"));
        // No notes on the trombone for P0: not ranked.
        assert_eq!(
            stats
                .ranking(Measure::Notes, Some(Instrument::Trombone))
                .len(),
            11
        );
        let text = ranking_text(&stats, Measure::Time, None, Some(3));
        assert!(text.contains("personne pour l'instant"));
        assert!(text.contains("Toi : pas encore classé."));
        stats.tune_teuf(
            "marche",
            "La Marche",
            64,
            vec!["A".into(), "B".into(), "C".into()],
        );
        assert_eq!(
            tune_record_text(&stats, "marche").unwrap(),
            "Record de « La Marche » : teuf 64, par A, B et C."
        );
        assert_eq!(stats.best_teuf(5), 15);
    }

    #[test]
    fn described_in_french() {
        let stats = PlayerStats {
            uuid: ALICE,
            name: "Alice".into(),
            play_seconds: 3900,
            instruments: vec![("trumpet", 300), ("snare_drum", 3600)],
            beers: 1,
            notes: 0,
            best_teuf: 0,
        };
        assert_eq!(
            describe(&stats),
            "Alice : 1 h 05 de musique, 1 bière.\n  Caisse claire : 1 h 00\n  Trompette : 5 min"
        );
    }
}
