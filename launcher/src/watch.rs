//! While the window is open, it looks on GitHub for new mods and a new launcher: every 2 minutes
//! for the test version, whose mods change several times a day, every 10 minutes otherwise.
//! Never through the API and its 60 requests an hour per address, which a household shares: the
//! test version's commit comes from git's list of refs (~3 kB), the latest release from the
//! redirect of its page (no body), at most every 10 minutes.
//!
//! New mods are installed at once when the game isn't running, else as soon as it ends: nothing
//! the game uses is replaced under it. A new launcher is put in place at once and started once
//! nothing runs (update.rs).

use crate::flow::{Event, Out};
use crate::{github, update};
use std::time::{Duration, Instant};

const TEST_EVERY: Duration = Duration::from_secs(2 * 60);
const EVERY: Duration = Duration::from_secs(10 * 60);
/// After GitHub answered 403 or 429.
const LIMITED: Duration = Duration::from_secs(15 * 60);
const LONGEST: Duration = Duration::from_secs(60 * 60);

/// How long until the next look: the version's interval, doubled at each failure in a row, and
/// at least a quarter of an hour while GitHub limits the requests.
pub fn wait(test: bool, failures: u32, limited: bool) -> Duration {
    let every = if test { TEST_EVERY } else { EVERY };
    let wait = every.saturating_mul(1 << failures.min(6)).min(LONGEST);
    if limited { wait.max(LIMITED) } else { wait }
}

/// What a look asks GitHub.
#[derive(Debug, PartialEq)]
pub struct Look {
    pub test: bool,
    /// The latest release: the mods of Minetour, and the launcher.
    pub release: bool,
    /// Update the launcher if that release is newer.
    pub launcher: bool,
}

/// What a look found.
#[derive(Debug, Default)]
pub struct Found {
    pub test: bool,
    /// Where that version's mods come from now: the latest release's tag, or the test version's
    /// commit.
    pub mods: Option<String>,
    pub error: Option<String>,
    pub launcher_failed: bool,
}

/// What to do about the mods.
#[derive(Debug, PartialEq)]
pub enum Action {
    Nothing,
    /// Tell the player: the game runs.
    Tell,
    /// Install them from this tag or commit.
    Update(String),
}

pub struct Watch {
    next: Instant,
    looking: bool,
    failures: u32,
    release_asked: Option<Instant>,
    launcher_failed: bool,
    /// Where the chosen version's mods come from on GitHub, as last seen.
    seen: Option<String>,
    /// Installing this one failed: only "Jouer" tries it again.
    failed: Option<String>,
    /// The player was told about this one during the game.
    told: Option<String>,
}

impl Watch {
    pub fn new(now: Instant) -> Watch {
        Watch {
            next: now,
            looking: false,
            failures: 0,
            release_asked: None,
            launcher_failed: false,
            seen: None,
            failed: None,
            told: None,
        }
    }

    /// When to come back, unless a look is under way.
    pub fn next(&self) -> Option<Instant> {
        (!self.looking).then_some(self.next)
    }

    /// The look to make now, if it is time. `launcher`: the launcher may update itself.
    pub fn look(&mut self, now: Instant, test: bool, launcher: bool) -> Option<Look> {
        if self.looking || now < self.next {
            return None;
        }
        self.looking = true;
        let due = self
            .release_asked
            .is_none_or(|at| now.duration_since(at) >= EVERY);
        let launcher = launcher && due && !self.launcher_failed;
        let release = !test || launcher;
        if release {
            self.release_asked = Some(now);
        }
        Some(Look {
            test,
            release,
            launcher,
        })
    }

    pub fn found(&mut self, now: Instant, test: bool, found: Found) {
        self.looking = false;
        self.launcher_failed |= found.launcher_failed;
        let limited = found.error.as_deref() == Some(github::RATE_LIMIT);
        if found.error.is_some() {
            self.failures += 1;
        } else {
            self.failures = 0;
        }
        self.next = now + wait(test, self.failures, limited);
        // A look made before a switch to the other version saw the other's mods.
        if found.test == test && (found.error.is_none() || found.mods.is_some()) {
            self.seen = found.mods;
        }
    }

    /// The player switched versions: look again at once.
    pub fn switched(&mut self, now: Instant) {
        self.seen = None;
        self.failed = None;
        self.told = None;
        self.soon(now);
    }

    /// Look again at once (after a game), unless GitHub is being given time.
    pub fn soon(&mut self, now: Instant) {
        if self.failures == 0 {
            self.next = self.next.min(now);
        }
    }

    /// "Jouer" just installed the mods from there: the latest known, until the next look.
    pub fn installed(&mut self, from: String) {
        self.seen = Some(from);
    }

    pub fn update_failed(&mut self, from: String) {
        self.failed = Some(from);
    }

    /// `installed`: where the instance's mods were installed from, if by this launcher.
    pub fn action(&mut self, installed: Option<&str>, playing: bool, busy: bool) -> Action {
        let Some(seen) = self.seen.clone() else {
            return Action::Nothing;
        };
        // Never installed (the first "Jouer" does it), up to date, or already failed.
        if installed.is_none_or(|i| i == seen) || self.failed.as_ref() == Some(&seen) {
            return Action::Nothing;
        }
        if playing {
            if self.told.as_ref() == Some(&seen) {
                return Action::Nothing;
            }
            self.told = Some(seen);
            return Action::Tell;
        }
        if busy {
            return Action::Nothing;
        }
        Action::Update(seen)
    }
}

/// Asks GitHub in the background, and sends what it found as [`Event::Looked`]. `args` go to a
/// new launcher.
pub fn ask(look: Look, args: Vec<String>, out: Out) {
    std::thread::spawn(move || {
        let mut found = Found {
            test: look.test,
            ..Found::default()
        };
        if look.test {
            match github::dev_commit() {
                Ok(commit) => found.mods = commit,
                Err(e) => found.error = Some(e),
            }
        }
        if look.release {
            match github::latest_tag() {
                Ok(tag) => {
                    if look.launcher {
                        found.launcher_failed = !update_launcher(&args, tag.clone(), &out);
                    }
                    if !look.test {
                        found.mods = tag;
                    }
                }
                Err(e) => {
                    found.error.get_or_insert(e);
                }
            }
        }
        out.send(Event::Looked(found));
    });
}

fn update_launcher(args: &[String], tag: Option<String>, out: &Out) -> bool {
    let status = |line: String| {
        out.send(Event::Log(line.clone()));
        out.send(Event::Status(line));
    };
    match update::run(args, || Ok(tag), &status) {
        Ok(Some(restart)) => {
            out.send(Event::Updated(restart));
            true
        }
        Ok(None) => true,
        Err(e) => {
            out.send(Event::Log(format!("Mise à jour du launcher impossible : {e}")));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    fn found(test: bool, mods: &str) -> Found {
        Found {
            test,
            mods: Some(mods.into()),
            ..Found::default()
        }
    }

    #[test]
    fn waits() {
        assert_eq!(wait(true, 0, false), 2 * MIN);
        assert_eq!(wait(false, 0, false), 10 * MIN);
        assert_eq!(wait(true, 1, false), 4 * MIN);
        assert_eq!(wait(true, 3, false), 16 * MIN);
        assert_eq!(wait(false, 2, false), 40 * MIN);
        assert_eq!(wait(false, 9, false), 60 * MIN);
        assert_eq!(wait(true, 40, false), 60 * MIN);
        // GitHub said 403 or 429: a quarter of an hour at least, then longer.
        assert_eq!(wait(true, 1, true), 15 * MIN);
        assert_eq!(wait(false, 1, true), 20 * MIN);
        assert_eq!(wait(false, 5, true), 60 * MIN);
    }

    #[test]
    fn looks_on_time() {
        let t0 = Instant::now();
        let mut watch = Watch::new(t0);
        let first = watch.look(t0, true, true).unwrap();
        assert_eq!(
            first,
            Look {
                test: true,
                release: true,
                launcher: true
            }
        );
        // One look at a time.
        assert!(watch.look(t0, true, true).is_none());
        assert_eq!(watch.next(), None);
        watch.found(t0, true, found(true, "a"));
        assert_eq!(watch.next(), Some(t0 + 2 * MIN));
        assert!(watch.look(t0 + MIN, true, true).is_none());
        // The test version's commit every 2 minutes, the latest release every 10.
        let second = watch.look(t0 + 2 * MIN, true, true).unwrap();
        assert!(!second.release && !second.launcher);
        watch.found(t0 + 2 * MIN, true, found(true, "a"));
        let later = watch.look(t0 + 10 * MIN, true, true).unwrap();
        assert!(later.release && later.launcher);
        watch.found(t0 + 10 * MIN, true, found(true, "a"));

        // Minetour: the latest release every time, which says where its mods come from.
        let mut watch = Watch::new(t0);
        let look = watch.look(t0, false, false).unwrap();
        assert!(look.release && !look.launcher);
        watch.found(t0, false, found(false, "v1.0.0"));
        assert_eq!(watch.next(), Some(t0 + 10 * MIN));
    }

    #[test]
    fn backs_off() {
        let t0 = Instant::now();
        let mut watch = Watch::new(t0);
        watch.look(t0, true, false).unwrap();
        watch.found(
            t0,
            true,
            Found {
                test: true,
                error: Some(github::RATE_LIMIT.into()),
                ..Found::default()
            },
        );
        assert_eq!(watch.next(), Some(t0 + 15 * MIN));
        // Not even after a game.
        watch.soon(t0 + MIN);
        assert_eq!(watch.next(), Some(t0 + 15 * MIN));
        let t1 = t0 + 15 * MIN;
        watch.look(t1, true, false).unwrap();
        watch.found(
            t1,
            true,
            Found {
                test: true,
                error: Some("GitHub injoignable".into()),
                ..Found::default()
            },
        );
        assert_eq!(watch.next(), Some(t1 + 8 * MIN));
        let t2 = t1 + 8 * MIN;
        watch.look(t2, true, false).unwrap();
        watch.found(t2, true, found(true, "a"));
        assert_eq!(watch.next(), Some(t2 + 2 * MIN));
        watch.soon(t2 + MIN);
        assert_eq!(watch.next(), Some(t2 + MIN));
    }

    #[test]
    fn a_failed_launcher_update_is_not_tried_again() {
        let t0 = Instant::now();
        let mut watch = Watch::new(t0);
        assert!(watch.look(t0, false, true).unwrap().launcher);
        watch.found(
            t0,
            false,
            Found {
                launcher_failed: true,
                ..found(false, "v1.0.0")
            },
        );
        let look = watch.look(t0 + 10 * MIN, false, true).unwrap();
        assert!(look.release && !look.launcher);
    }

    #[test]
    fn what_to_do() {
        let t0 = Instant::now();
        let mut watch = Watch::new(t0);
        // Nothing seen yet.
        assert_eq!(watch.action(Some("a"), false, false), Action::Nothing);
        watch.look(t0, true, false);
        watch.found(t0, true, found(true, "b"));
        // Up to date, or never installed by this launcher.
        assert_eq!(watch.action(Some("b"), false, false), Action::Nothing);
        assert_eq!(watch.action(None, false, false), Action::Nothing);
        // The game runs: told once, nothing replaced.
        assert_eq!(watch.action(Some("a"), true, true), Action::Tell);
        assert_eq!(watch.action(Some("a"), true, true), Action::Nothing);
        // Another step runs ("Jouer", or an update): later.
        assert_eq!(watch.action(Some("a"), false, true), Action::Nothing);
        // Game over, nothing runs: install.
        assert_eq!(watch.action(Some("a"), false, false), Action::Update("b".into()));
        // It failed: not again by itself, until there is another.
        watch.update_failed("b".into());
        assert_eq!(watch.action(Some("a"), false, false), Action::Nothing);
        watch.look(t0 + 2 * MIN, true, false);
        watch.found(t0 + 2 * MIN, true, found(true, "c"));
        assert_eq!(watch.action(Some("a"), false, false), Action::Update("c".into()));
        // "Jouer" installed a later one than the last look saw: nothing to do after the game.
        watch.installed("d".into());
        assert_eq!(watch.action(Some("d"), false, false), Action::Nothing);
    }

    #[test]
    fn a_switch_forgets_the_other_version() {
        let t0 = Instant::now();
        let mut watch = Watch::new(t0);
        watch.look(t0, true, false);
        watch.found(t0, true, found(true, "b"));
        watch.switched(t0 + MIN);
        assert_eq!(watch.next(), Some(t0 + MIN));
        assert_eq!(watch.action(Some("v1.0.0"), false, false), Action::Nothing);
        // A look begun before the switch.
        watch.look(t0 + MIN, false, false);
        watch.found(t0 + MIN, false, found(true, "c"));
        assert_eq!(watch.action(Some("v1.0.0"), false, false), Action::Nothing);
        // A failed look keeps what was seen.
        watch.look(t0 + 11 * MIN, false, false);
        watch.found(t0 + 11 * MIN, false, found(false, "v1.1.0"));
        watch.look(t0 + 21 * MIN, false, false);
        watch.found(
            t0 + 21 * MIN,
            false,
            Found {
                error: Some("GitHub injoignable".into()),
                ..Found::default()
            },
        );
        assert_eq!(
            watch.action(Some("v1.0.0"), false, false),
            Action::Update("v1.1.0".into())
        );
    }
}
