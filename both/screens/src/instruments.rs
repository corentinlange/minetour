//! The leaderboards of the optional `instruments` mod: time played, all
//! instruments together and each one, beers drunk, and the teuf records, by
//! player and by tune. Without it, there are none of them.
//!
//! What screens calls, from `instruments` (0.1.24 or later):
//! `player_stats(host: &dyn ServerHost) -> Vec<PlayerStats>`, everybody's,
//! with `name`, `play_seconds`, `instruments: Vec<(&'static str, u64)>`
//! (seconds by instrument id, those never played left out), `beers` and
//! `best_teuf`; and `tune_records(host)`, each tune's name, teuf and players.
use crate::boards::{count, duration, register};
use mod_api::ServerHost;

/// The instruments' ids, as `instruments` names them, and their names.
const INSTRUMENTS: [(&str, &str); 13] = [
    ("trumpet", "Trompette"),
    ("trombone", "Trombone"),
    ("euphonium", "Euphonium"),
    ("sousaphone", "Soubassophone"),
    ("alto_sax", "Saxophone alto"),
    ("snare_drum", "Caisse claire"),
    ("bass_drum", "Grosse caisse"),
    ("tenor_sax", "Saxophone ténor"),
    ("baritone_sax", "Saxophone baryton"),
    ("mellophone", "Mellophone"),
    ("flute", "Flûte"),
    ("clarinet", "Clarinette"),
    ("marimba", "Marimba"),
];

/// One player's stats, as `instruments` gives them.
struct Stats {
    name: String,
    play_seconds: u64,
    instruments: Vec<(&'static str, u64)>,
    beers: u64,
    best_teuf: u32,
}

#[cfg_attr(not(feature = "instruments"), allow(unused_variables))]
fn stats(host: &dyn ServerHost) -> Vec<Stats> {
    #[allow(unused_mut)]
    let mut all = Vec::new();
    mod_api::if_installed!(host, instruments, {
        all = instruments::player_stats(host)
            .into_iter()
            .map(|p| Stats {
                name: p.name,
                play_seconds: p.play_seconds,
                instruments: p.instruments,
                beers: p.beers,
                best_teuf: p.best_teuf,
            })
            .collect();
    });
    all
}

/// A row for each player with some of `value`.
fn rows(
    all: Vec<Stats>,
    value: impl Fn(&Stats) -> u64,
    show: fn(u64) -> String,
) -> Vec<(String, u64, String)> {
    all.into_iter()
        .filter_map(|p| {
            let n = value(&p);
            (n > 0).then(|| (p.name, n, show(n)))
        })
        .collect()
}

fn seconds_of(p: &Stats, instrument: &str) -> u64 {
    p.instruments
        .iter()
        .find(|(id, _)| *id == instrument)
        .map_or(0, |(_, s)| *s)
}

fn played(host: &dyn ServerHost) -> Vec<(String, u64, String)> {
    rows(stats(host), |p| p.play_seconds, duration)
}

fn beers(host: &dyn ServerHost) -> Vec<(String, u64, String)> {
    rows(stats(host), |p| p.beers, count)
}

fn best_teuf(host: &dyn ServerHost) -> Vec<(String, u64, String)> {
    rows(stats(host), |p| u64::from(p.best_teuf), count)
}

#[cfg_attr(not(feature = "instruments"), allow(unused_variables))]
fn tune_records(host: &dyn ServerHost) -> Vec<(String, u64, String)> {
    #[allow(unused_mut)]
    let mut records = Vec::new();
    mod_api::if_installed!(host, instruments, {
        records = instruments::tune_records(host);
    });
    records.into_iter().filter_map(tune_record).collect()
}

/// A tune's row: « Les Saints », « 87 (Alice +2) ».
fn tune_record((tune, teuf, players): (String, u32, Vec<String>)) -> Option<(String, u64, String)> {
    let by = match players.as_slice() {
        [] => return None,
        [one] => one.clone(),
        [first, others @ ..] => format!("{first} +{}", others.len()),
    };
    (teuf > 0).then(|| (tune, u64::from(teuf), format!("{teuf} ({by})")))
}

/// A board is a plain function: one for each instrument.
fn instrument<const I: usize>(host: &dyn ServerHost) -> Vec<(String, u64, String)> {
    let id = INSTRUMENTS[I].0;
    rows(stats(host), |p| seconds_of(p, id), duration)
}

/// Adds the boards when `instruments` is installed.
pub fn register_boards(host: &dyn ServerHost) {
    #[allow(unused_mut)]
    let mut installed = false;
    mod_api::if_installed!(host, instruments, {
        installed = true;
    });
    if !installed {
        return;
    }
    register("instruments:play_time", "Temps de musique", played);
    register("instruments:teuf", "Record de teuf", best_teuf);
    register("instruments:tunes", "Records par morceau", tune_records);
    let each: [crate::boards::Rows; 13] = [
        instrument::<0>,
        instrument::<1>,
        instrument::<2>,
        instrument::<3>,
        instrument::<4>,
        instrument::<5>,
        instrument::<6>,
        instrument::<7>,
        instrument::<8>,
        instrument::<9>,
        instrument::<10>,
        instrument::<11>,
        instrument::<12>,
    ];
    for ((id, name), rows) in INSTRUMENTS.iter().zip(each) {
        register(&format!("instruments:{id}"), name, rows);
    }
    register("instruments:beers", "Bières bues", beers);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(name: &str, play: u64, trumpet: u64, beers: u64) -> Stats {
        Stats {
            name: name.into(),
            play_seconds: play,
            instruments: if trumpet > 0 {
                vec![("trumpet", trumpet)]
            } else {
                Vec::new()
            },
            beers,
            best_teuf: 0,
        }
    }

    #[test]
    fn players_without_any_are_left_out() {
        let all = vec![player("Alice", 4000, 4000, 0), player("Bob", 90, 0, 3)];
        let trumpet = rows(all, |p| seconds_of(p, "trumpet"), duration);
        assert_eq!(trumpet, vec![("Alice".into(), 4000, "1 h 06".into())]);
        let all = vec![player("Alice", 4000, 4000, 0), player("Bob", 90, 0, 3)];
        let drunk = rows(all, |p| p.beers, count);
        assert_eq!(drunk, vec![("Bob".into(), 3, "3".into())]);
    }

    #[test]
    fn a_tune_shows_its_teuf_and_who_made_it() {
        let row = |players: &[&str]| {
            let players = players.iter().map(|p| p.to_string()).collect();
            tune_record(("Marche".into(), 87, players)).map(|r| r.2)
        };
        assert_eq!(row(&["Alice"]).as_deref(), Some("87 (Alice)"));
        assert_eq!(
            row(&["Alice", "Bob", "Emma"]).as_deref(),
            Some("87 (Alice +2)")
        );
        assert_eq!(row(&[]), None);
    }
}
