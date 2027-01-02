//! The tunes each player knows, instrument by instrument: learned from a
//! score at once, or by reading a tune with a band, bar by bar. Kept by
//! UUID in `instruments/repertoire.json` in the server's folder: written at
//! once when someone learns a tune, the reading's progress once a minute
//! and when the server stops.
use crate::instrument::Instrument;
use crate::stats::{parse_uuid, uuid_text, write_atomically};
use crate::tunes::Tune;
use mod_api::serde_json::{self, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SAVE_EVERY: Duration = Duration::from_secs(60);

/// A tune on an instrument.
type Piece = (String, Instrument);

#[derive(Clone, Debug, Default, PartialEq)]
struct Learner {
    known: BTreeSet<Piece>,
    /// Bars read in full of the tunes not known yet.
    bars: BTreeMap<Piece, u32>,
}

/// How far a player is with a tune on an instrument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Known,
    /// Times through read, of the ones it takes (`Repertoire::reading_times`).
    Reading(u32, u32),
}

pub struct Repertoire {
    file: PathBuf,
    players: HashMap<u128, Learner>,
    /// The tunes everyone knows on every instrument.
    pub everyone: Vec<String>,
    /// Times through a tune it takes to learn it by reading.
    pub reading_times: u32,
    changed: bool,
    saved: Instant,
}

impl Default for Repertoire {
    fn default() -> Self {
        Repertoire {
            file: PathBuf::new(),
            players: HashMap::new(),
            everyone: Vec::new(),
            reading_times: 3,
            changed: false,
            saved: Instant::now(),
        }
    }
}

impl Repertoire {
    pub fn load(dir: &Path) -> Repertoire {
        let file = dir.join("repertoire.json");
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
        Repertoire {
            file,
            players,
            ..Repertoire::default()
        }
    }

    pub fn knows(&self, uuid: u128, tune: &str, instrument: Instrument) -> bool {
        self.everyone.iter().any(|t| t == tune)
            || self
                .players
                .get(&uuid)
                .is_some_and(|l| l.known.contains(&(tune.to_owned(), instrument)))
    }

    /// `uuid` learns `tune` on `instrument`: false when they knew it.
    pub fn learn(&mut self, uuid: u128, tune: &str, instrument: Instrument) -> bool {
        if self.knows(uuid, tune, instrument) {
            return false;
        }
        let learner = self.players.entry(uuid).or_default();
        let piece = (tune.to_owned(), instrument);
        learner.bars.remove(&piece);
        learner.known.insert(piece);
        self.changed = true;
        self.save();
        true
    }

    /// `uuid` read a bar of `tune` in full on `instrument`: true when that
    /// was the last one it took to know it.
    pub fn read_bar(&mut self, uuid: u128, tune: &Tune, instrument: Instrument) -> bool {
        if self.knows(uuid, &tune.id, instrument) {
            return false;
        }
        let needed = self.reading_times.max(1) * tune.bar_count().max(1);
        let learner = self.players.entry(uuid).or_default();
        let bars = learner
            .bars
            .entry((tune.id.clone(), instrument))
            .or_insert(0);
        *bars += 1;
        self.changed = true;
        if *bars >= needed {
            self.learn(uuid, &tune.id, instrument)
        } else {
            false
        }
    }

    pub fn progress(&self, uuid: u128, tune: &Tune, instrument: Instrument) -> Progress {
        if self.knows(uuid, &tune.id, instrument) {
            return Progress::Known;
        }
        let bars = self
            .players
            .get(&uuid)
            .and_then(|l| l.bars.get(&(tune.id.clone(), instrument)))
            .copied()
            .unwrap_or(0);
        Progress::Reading(bars / tune.bar_count().max(1), self.reading_times.max(1))
    }

    /// What an old score turns into for `uuid`: one of `tunes`, but those
    /// everyone knows, and an instrument with a part in it, `held` when one of them has a part for
    /// it, else any; a tune they don't know on it if there is one. `roll`
    /// picks. None when no tune has anything to play.
    pub fn decipher(
        &self,
        uuid: u128,
        tunes: &[Arc<Tune>],
        held: Option<Instrument>,
        roll: u64,
    ) -> Option<(usize, Instrument)> {
        let mut pieces: Vec<(usize, Instrument)> = tunes
            .iter()
            .enumerate()
            .filter(|(_, tune)| !self.everyone.contains(&tune.id))
            .flat_map(|(n, tune)| {
                Instrument::ALL
                    .into_iter()
                    .filter(move |i| tune.has_part(*i))
                    .map(move |i| (n, i))
            })
            .collect();
        if pieces.iter().any(|&(_, i)| Some(i) == held) {
            pieces.retain(|&(_, i)| Some(i) == held);
        }
        let unknown: Vec<(usize, Instrument)> = pieces
            .iter()
            .copied()
            .filter(|&(n, i)| !self.knows(uuid, &tunes[n].id, i))
            .collect();
        let from = if unknown.is_empty() { pieces } else { unknown };
        if from.is_empty() {
            return None;
        }
        Some(from[(roll % from.len() as u64) as usize])
    }

    /// Writes the file when the reading's progress waited a minute.
    pub fn save_if_due(&mut self) {
        if self.saved.elapsed() >= SAVE_EVERY {
            self.save();
        }
    }

    pub fn save(&mut self) {
        if !self.changed || self.file.as_os_str().is_empty() {
            return;
        }
        match write_atomically(&self.file, &write(&self.players)) {
            Ok(()) => self.changed = false,
            Err(e) => log::error!("instruments: can't save {}: {e}", self.file.display()),
        }
        self.saved = Instant::now();
    }
}

fn write(players: &HashMap<u128, Learner>) -> String {
    let mut uuids: Vec<&u128> = players.keys().collect();
    uuids.sort();
    let list: Vec<Value> = uuids
        .into_iter()
        .map(|uuid| {
            let learner = &players[uuid];
            let mut known: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
            for (tune, instrument) in &learner.known {
                known.entry(instrument.id()).or_default().push(tune);
            }
            let mut reading: BTreeMap<&str, BTreeMap<&str, u32>> = BTreeMap::new();
            for ((tune, instrument), bars) in &learner.bars {
                reading
                    .entry(instrument.id())
                    .or_default()
                    .insert(tune, *bars);
            }
            json!({ "uuid": uuid_text(*uuid), "known": known, "reading_bars": reading })
        })
        .collect();
    serde_json::to_string_pretty(&json!({ "players": list })).unwrap_or_default() + "\n"
}

fn read(text: &str) -> Option<HashMap<u128, Learner>> {
    let all: Value = serde_json::from_str(text).ok()?;
    let mut players = HashMap::new();
    for p in all["players"].as_array()? {
        let Some(uuid) = p["uuid"].as_str().and_then(parse_uuid) else {
            continue;
        };
        let mut learner = Learner::default();
        for instrument in Instrument::ALL {
            for tune in p["known"][instrument.id()].as_array().into_iter().flatten() {
                if let Some(tune) = tune.as_str() {
                    learner.known.insert((tune.to_owned(), instrument));
                }
            }
            if let Some(bars) = p["reading_bars"][instrument.id()].as_object() {
                for (tune, n) in bars {
                    let n = n.as_u64().unwrap_or(0).min(u64::from(u32::MAX)) as u32;
                    learner.bars.insert((tune.clone(), instrument), n);
                }
            }
        }
        players.insert(uuid, learner);
    }
    Some(players)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tunes::Tunes;

    const ALICE: u128 = 0x59ec5a3b_1234_4abc_8def_0123456789ab;

    #[test]
    fn learned_from_a_score_or_by_reading() {
        let tunes = Tunes::default();
        let (_, call) = tunes.find("charge").unwrap();
        let mut r = Repertoire {
            everyone: vec!["marche".into()],
            ..Repertoire::default()
        };
        assert!(r.knows(ALICE, "marche", Instrument::Trumpet));
        assert!(!r.learn(ALICE, "marche", Instrument::Trumpet));
        assert!(!r.knows(ALICE, "charge", Instrument::Trumpet));
        // Three times through, bar by bar.
        let bars = call.bar_count();
        for n in 1..3 * bars {
            assert!(!r.read_bar(ALICE, call, Instrument::Trumpet), "bar {n}");
        }
        assert_eq!(
            r.progress(ALICE, call, Instrument::Trumpet),
            Progress::Reading(2, 3)
        );
        assert!(r.read_bar(ALICE, call, Instrument::Trumpet));
        assert_eq!(
            r.progress(ALICE, call, Instrument::Trumpet),
            Progress::Known
        );
        // Only on that instrument.
        assert!(!r.knows(ALICE, "charge", Instrument::Trombone));
        assert!(r.learn(ALICE, "charge", Instrument::Trombone));
    }

    /// The built-in tunes, standing for a server's own: each has a part for
    /// the band's first seven instruments, none for the flute.
    fn server_tunes() -> Vec<Arc<Tune>> {
        Tunes::default().iter().cloned().collect()
    }

    #[test]
    fn an_old_score_gives_a_tune_not_known_yet() {
        let tunes = server_tunes();
        let mut r = Repertoire::default();
        let last = tunes.len() - 1;
        for tune in &tunes[..last] {
            r.learn(ALICE, &tune.id, Instrument::Trumpet);
        }
        for roll in 0..50 {
            assert_eq!(
                r.decipher(ALICE, &tunes, Some(Instrument::Trumpet), roll),
                Some((last, Instrument::Trumpet))
            );
        }
        // Nothing in the other hand: any instrument, still a tune not known.
        let mut instruments = BTreeSet::new();
        for roll in 0..200 {
            let (n, i) = r.decipher(ALICE, &tunes, None, roll).unwrap();
            assert!(tunes[n].has_part(i));
            assert!(!r.knows(ALICE, &tunes[n].id, i));
            instruments.insert(i.id());
        }
        assert_eq!(instruments.len(), 7);
        // All known on the trumpet: one of them all the same.
        r.learn(ALICE, &tunes[last].id, Instrument::Trumpet);
        let (_, i) = r
            .decipher(ALICE, &tunes, Some(Instrument::Trumpet), 3)
            .unwrap();
        assert_eq!(i, Instrument::Trumpet);
    }

    #[test]
    fn an_old_score_with_no_tune_stays_unread() {
        let r = Repertoire::default();
        assert_eq!(r.decipher(ALICE, &[], Some(Instrument::Trumpet), 0), None);
        assert_eq!(r.decipher(ALICE, &[], None, 9), None);
    }

    #[test]
    fn an_old_score_is_never_what_everyone_knows() {
        let tunes = server_tunes();
        let r = Repertoire {
            everyone: vec![tunes[0].id.clone()],
            ..Repertoire::default()
        };
        for roll in 0..50 {
            let (n, _) = r.decipher(ALICE, &tunes, None, roll).unwrap();
            assert_ne!(n, 0);
        }
        assert_eq!(r.decipher(ALICE, &tunes[..1], None, 3), None);
    }

    #[test]
    fn an_old_score_with_one_tune_gives_that_one() {
        let one = vec![server_tunes()[2].clone()];
        let mut r = Repertoire::default();
        for roll in 0..20 {
            let (n, i) = r
                .decipher(ALICE, &one, Some(Instrument::Trombone), roll)
                .unwrap();
            assert_eq!((n, i), (0, Instrument::Trombone));
            // A flute has no part in it: another instrument, known or not.
            let (n, i) = r
                .decipher(ALICE, &one, Some(Instrument::Flute), roll)
                .unwrap();
            assert_eq!(n, 0);
            assert!(one[0].has_part(i));
        }
        // Learned on the trumpet only: on another instrument.
        r.learn(ALICE, &one[0].id, Instrument::Trumpet);
        for roll in 0..20 {
            let (_, i) = r.decipher(ALICE, &one, None, roll).unwrap();
            assert_ne!(i, Instrument::Trumpet);
        }
    }

    #[test]
    fn saved_and_read_back() {
        let dir =
            std::env::temp_dir().join(format!("instruments-repertoire-{}", std::process::id()));
        let tunes = Tunes::default();
        let (_, saints) = tunes.find("saints").unwrap();
        let mut r = Repertoire::load(&dir);
        r.read_bar(ALICE, saints, Instrument::AltoSax);
        r.learn(ALICE, "riff", Instrument::BassDrum);
        let again = Repertoire::load(&dir);
        assert!(again.knows(ALICE, "riff", Instrument::BassDrum));
        assert_eq!(again.players[&ALICE].bars.len(), 1);
        let text = std::fs::read_to_string(dir.join("repertoire.json")).unwrap();
        assert!(text.contains("\"bass_drum\": [\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
