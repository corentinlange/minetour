//! What the optional `voice_server` mod does for the phone: the voice of
//! calls, and music. Without it, calls ring and connect silently, and the
//! music app says it can't play.
//!
//! Its music functions wait for `yt-dlp` (a second or more): they run on a
//! thread of their own, and [`Jukebox::done`] hands their answers back to
//! the server's tick.
use crate::proto::Track;
use mod_api::ServerHost;
use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender};

/// Whether the server has the `voice_server` mod.
pub fn installed(host: &dyn ServerHost) -> bool {
    // Only set where the mod can be there: the plain build never changes it.
    #[allow(unused_mut)]
    let mut installed = false;
    mod_api::if_installed!(host, voice_server, {
        installed = true;
    });
    installed
}

/// The first two on a call hear each other.
pub fn started(host: &dyn ServerHost, a: u128, b: u128) {
    log::info!("smartphone: call between {a:032x} and {b:032x}");
    if installed(host) && !with::start(a, b) {
        log::warn!("smartphone: voice_server refused the call");
    }
}

/// `new` joins the voice of `member`'s call.
pub fn joined(host: &dyn ServerHost, member: u128, new: u128) {
    log::info!("smartphone: {new:032x} joins {member:032x}'s call");
    if installed(host) && !with::add(member, new) {
        log::warn!("smartphone: voice_server refused to add a player to a call");
    }
}

/// `who` hears their call no more.
pub fn left(host: &dyn ServerHost, who: u128) {
    if installed(host) {
        with::leave(who);
    }
}

pub fn stop_music(host: &dyn ServerHost, player: u128) {
    if installed(host) {
        with::stop(player);
    }
}

pub fn now_playing(host: &dyn ServerHost, player: u128) -> Option<Track> {
    installed(host).then(|| with::now_playing(player)).flatten()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    Search(String),
    Play(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
// Only `voice_server` finds and plays tracks.
#[cfg_attr(not(feature = "voice_server"), allow(dead_code))]
pub enum Done {
    Found(Vec<Track>),
    Playing(Track),
    Failed(String),
}

/// The music searches and tracks on their way, one per player at most.
pub struct Jukebox {
    sender: Sender<(u128, Done)>,
    answers: Receiver<(u128, Done)>,
    busy: HashSet<u128>,
}

impl Default for Jukebox {
    fn default() -> Self {
        let (sender, answers) = mpsc::channel();
        Jukebox {
            sender,
            answers,
            busy: HashSet::new(),
        }
    }
}

impl Jukebox {
    pub fn is_busy(&self, player: u128) -> bool {
        self.busy.contains(&player)
    }

    /// Starts `job` for `player`, unless one of theirs is on its way.
    pub fn start(&mut self, player: u128, job: Job) -> bool {
        if !self.busy.insert(player) {
            return false;
        }
        let sender = self.sender.clone();
        let spawned = std::thread::Builder::new()
            .name("smartphone music".into())
            .spawn(move || {
                let _ = sender.send((player, run(player, job)));
            });
        if let Err(e) = spawned {
            log::warn!("smartphone: no thread for the music: {e}");
            self.busy.remove(&player);
            return false;
        }
        true
    }

    /// The jobs done since last time.
    pub fn done(&mut self) -> Vec<(u128, Done)> {
        let done: Vec<(u128, Done)> = self.answers.try_iter().collect();
        for (player, _) in &done {
            self.busy.remove(player);
        }
        done
    }
}

fn run(player: u128, job: Job) -> Done {
    let result = match job {
        Job::Search(query) => with::search(&query).map(Done::Found),
        Job::Play(query) => with::play(player, &query).map(Done::Playing),
    };
    result.unwrap_or_else(Done::Failed)
}

/// `voice_server`'s functions, called only once [`installed`] said yes.
#[cfg(feature = "voice_server")]
mod with {
    use crate::proto::Track;
    use voice_server::{calls, music};

    pub fn start(a: u128, b: u128) -> bool {
        calls::start(a, b)
    }

    pub fn add(member: u128, new: u128) -> bool {
        calls::add(member, new)
    }

    pub fn leave(who: u128) {
        calls::leave(who);
    }

    pub fn search(query: &str) -> Result<Vec<Track>, String> {
        music::search(query).map(|tracks| tracks.into_iter().map(track).collect())
    }

    pub fn play(player: u128, query: &str) -> Result<Track, String> {
        music::play(player, query).map(track)
    }

    pub fn stop(player: u128) {
        music::stop(player);
    }

    pub fn now_playing(player: u128) -> Option<Track> {
        music::now_playing(player).map(track)
    }

    fn track(t: music::Track) -> Track {
        Track {
            title: t.title,
            url: t.url,
            seconds: t.seconds,
        }
    }
}

/// Without `voice_server` in the build: never called, as it is never
/// installed.
#[cfg(not(feature = "voice_server"))]
mod with {
    use crate::proto::Track;

    const ABSENT: &str = "le serveur n'a pas le mod voice_server";

    pub fn start(_: u128, _: u128) -> bool {
        false
    }

    pub fn add(_: u128, _: u128) -> bool {
        false
    }

    pub fn leave(_: u128) {}

    pub fn search(_: &str) -> Result<Vec<Track>, String> {
        Err(ABSENT.into())
    }

    pub fn play(_: u128, _: &str) -> Result<Track, String> {
        Err(ABSENT.into())
    }

    pub fn stop(_: u128) {}

    pub fn now_playing(_: u128) -> Option<Track> {
        None
    }
}
