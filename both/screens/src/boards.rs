//! The leaderboards a screen can show: the game's own stats (`scores`),
//! those other mods register (`crate::register_board`), and the trial
//! ones of `/screens essai`.

use crate::screen::{MAX_ROWS, Row};
use mod_api::ServerHost;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// What a leaderboard gives: one row per player, as
/// `(name, value, what to show)`, in any order; the highest values rank first.
pub type Rows = fn(&dyn ServerHost) -> Vec<(String, u64, String)>;

struct Board {
    id: String,
    title: String,
    rows: Rows,
}

static BOARDS: Mutex<Vec<Board>> = Mutex::new(Vec::new());

/// Adds a leaderboard, or replaces the one with the same id.
pub fn register(id: &str, title: &str, rows: Rows) {
    let mut boards = BOARDS.lock().unwrap_or_else(|e| e.into_inner());
    let board = Board {
        id: id.to_owned(),
        title: title.to_owned(),
        rows,
    };
    match boards.iter_mut().find(|b| b.id == id) {
        Some(old) => *old = board,
        None => boards.push(board),
    }
}

pub fn unregister(id: &str) {
    let mut boards = BOARDS.lock().unwrap_or_else(|e| e.into_inner());
    boards.retain(|b| b.id != id);
}

/// Every leaderboard's id and title: the game's stats first, then the
/// others in the order they came.
pub fn list() -> Vec<(String, String)> {
    let mut list: Vec<(String, String)> = crate::scores::STATS
        .iter()
        .map(|s| (s.id.to_owned(), s.title.to_owned()))
        .collect();
    let boards = BOARDS.lock().unwrap_or_else(|e| e.into_inner());
    list.extend(boards.iter().map(|b| (b.id.clone(), b.title.clone())));
    list
}

/// A leaderboard's title and its best rows; None for one nobody registered.
pub fn top(host: &dyn ServerHost, id: &str) -> Option<(String, Vec<Row>)> {
    if let Some(stat) = crate::scores::STATS.iter().find(|s| s.id == id) {
        let rows = crate::scores::rows(host, stat);
        return Some((stat.title.to_owned(), rank(rows)));
    }
    // Not called under the lock: a board's function may well register another.
    let (title, rows) = {
        let boards = BOARDS.lock().unwrap_or_else(|e| e.into_inner());
        let board = boards.iter().find(|b| b.id == id)?;
        (board.title.clone(), board.rows)
    };
    Some((title, rank(rows(host))))
}

/// The best `MAX_ROWS` rows, highest value first, then by name.
pub fn rank(rows: Vec<(String, u64, String)>) -> Vec<Row> {
    let mut rows: Vec<Row> = rows
        .into_iter()
        .map(|(name, value, text)| Row { name, text, value })
        .collect();
    rows.sort_by(|a, b| {
        b.value
            .cmp(&a.value)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    rows.truncate(MAX_ROWS);
    rows
}

/// "45 s", "12 min", "3 h 05".
pub fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min", seconds / 60),
        _ => format!("{} h {:02}", seconds / 3600, seconds / 60 % 60),
    }
}

/// "12 345": thousands apart, as French writes them.
pub fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

// ---- Trial boards (`/screens essai`) ----

static TRIAL: AtomicBool = AtomicBool::new(false);
static TRIAL_START: Mutex<Option<Instant>> = Mutex::new(None);

const TRIAL_BOARDS: [(&str, &str, Rows); 3] = [
    ("essai:musique", "Temps de musique (essai)", trial_music),
    ("essai:trompette", "Trompette (essai)", trial_trumpet),
    ("essai:bieres", "Bières bues (essai)", trial_beers),
];

const TRIAL_NAMES: [&str; 8] = [
    "Alice", "Bruno", "Chloé", "David", "Emma", "Farid", "Gaëlle", "Hugo",
];

/// Turns the trial boards on or off; true when they are now on.
pub fn toggle_trial() -> bool {
    let on = !TRIAL.fetch_xor(true, Ordering::Relaxed);
    if on {
        *TRIAL_START.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        for (id, title, rows) in TRIAL_BOARDS {
            register(id, title, rows);
        }
    } else {
        for (id, _, _) in TRIAL_BOARDS {
            unregister(id);
        }
    }
    on
}

/// Seconds since the trial boards came on: some of their players keep
/// playing, so the boards change as they are watched.
fn trial_seconds() -> u64 {
    TRIAL_START
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .map_or(0, |at| at.elapsed().as_secs())
}

fn trial_music(_: &dyn ServerHost) -> Vec<(String, u64, String)> {
    let t = trial_seconds();
    let base = [5400, 7300, 600, 3100, 2900, 45, 7000, 1200];
    TRIAL_NAMES
        .iter()
        .zip(base)
        .enumerate()
        .map(|(i, (name, s))| {
            // Alice and Emma are playing right now.
            let s = if i == 0 || i == 4 { s + t * 3 } else { s };
            (name.to_string(), s, duration(s))
        })
        .collect()
}

fn trial_trumpet(_: &dyn ServerHost) -> Vec<(String, u64, String)> {
    let t = trial_seconds();
    [("Alice", 1800 + t), ("Hugo", 2400), ("Chloé", 300)]
        .into_iter()
        .map(|(name, s)| (name.to_owned(), s, duration(s)))
        .collect()
}

fn trial_beers(_: &dyn ServerHost) -> Vec<(String, u64, String)> {
    let t = trial_seconds();
    TRIAL_NAMES
        .iter()
        .zip([12, 3, 27, 8, 15, 1, 9, 30])
        .map(|(name, n)| {
            let n = if *name == "Bruno" { n + t / 20 } else { n };
            (name.to_string(), n, count(n))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_like_a_person_would_say_them() {
        assert_eq!(duration(0), "0 s");
        assert_eq!(duration(59), "59 s");
        assert_eq!(duration(60), "1 min");
        assert_eq!(duration(3599), "59 min");
        assert_eq!(duration(3600), "1 h 00");
        assert_eq!(duration(3 * 3600 + 5 * 60 + 40), "3 h 05");
    }

    #[test]
    fn counts_keep_thousands_apart() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1000), "1 000");
        assert_eq!(count(1234567), "1 234 567");
    }

    #[test]
    fn rank_puts_the_best_first_and_keeps_ten() {
        let mut rows: Vec<(String, u64, String)> = (0..15)
            .map(|i| (format!("p{i:02}"), i % 7, String::new()))
            .collect();
        rows.push(("Zoé".into(), 6, String::new()));
        let top = rank(rows);
        assert_eq!(top.len(), MAX_ROWS);
        assert_eq!(top[0].value, 6);
        assert!(top.windows(2).all(|w| w[0].value >= w[1].value));
        // Same value: by name, whatever its case.
        assert_eq!(top[0].name, "p06");
        assert_eq!(top[2].name, "Zoé");
    }

    #[test]
    fn a_board_registered_again_is_replaced() {
        fn none(_: &dyn ServerHost) -> Vec<(String, u64, String)> {
            Vec::new()
        }
        register("test:a", "A", none);
        register("test:a", "A bis", none);
        let list = list();
        let a: Vec<_> = list.iter().filter(|(id, _)| id == "test:a").collect();
        assert_eq!(a, vec![&("test:a".to_owned(), "A bis".to_owned())]);
        unregister("test:a");
        assert!(!super::list().iter().any(|(id, _)| id == "test:a"));
    }
}
