//! What the optional `voice_server` mod does for the phone: the voice of
//! calls, music and the sound of videos, played from the phone (where the
//! player is, or where their phone lies), and the sound of video messages.
//! Without it, calls ring and connect silently, and the music app says it
//! can't play.
//!
//! Its music functions wait for `yt-dlp` (a second or more): they run on a
//! thread of their own, and [`Jukebox::done`] hands their answers back to
//! the server's tick.
use crate::proto::Track;
use crate::tube::Tube;
use mod_api::ServerHost;
use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

/// The programs videos need on the server, found on its `PATH`, as the
/// voice server finds them by default.
const YT_DLP: &str = "yt-dlp";
const FFMPEG: &str = "ffmpeg";

/// Where a player's music, video or video message plays from.
#[derive(Clone, Debug, PartialEq)]
pub enum From {
    /// The player: the phone is on them.
    Player(u128),
    /// Where their phone lies.
    At { dimension: String, pos: [f64; 3] },
}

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

pub fn pause_music(host: &dyn ServerHost, player: u128, paused: bool) {
    if installed(host) {
        with::pause(player, paused);
    }
}

/// `volume` from 0 to 100.
pub fn music_volume(host: &dyn ServerHost, player: u128, volume: u8) {
    if installed(host) {
        with::volume(player, f32::from(volume.min(100)) / 100.0);
    }
}

/// Where `player`'s music plays from now on.
pub fn play_from(host: &dyn ServerHost, player: u128, from: From) {
    if installed(host) {
        with::source(player, from);
    }
}

pub fn now_playing(host: &dyn ServerHost, player: u128) -> Option<Track> {
    installed(host).then(|| with::now_playing(player)).flatten()
}

/// The sound of a video message, to make on a thread: 20 ms Opus frames.
pub type Mix = Box<dyn FnOnce() -> Vec<Vec<u8>> + Send>;

/// Starts keeping what `player` says and hears for a video message.
pub fn record_scene(host: &dyn ServerHost, player: u128) {
    if installed(host) {
        with::record_scene(player);
    }
}

/// What was kept since [`record_scene`].
pub fn recorded_scene(host: &dyn ServerHost, player: u128) -> Option<Mix> {
    installed(host)
        .then(|| with::recorded_scene(player))
        .flatten()
}

/// Starts keeping `player`'s voice for a voice message.
pub fn record(host: &dyn ServerHost, player: u128) {
    if installed(host) {
        with::record(player);
    }
}

/// The voice kept since [`record`], as 20 ms Opus frames.
pub fn recorded(host: &dyn ServerHost, player: u128) -> Vec<Vec<u8>> {
    if installed(host) {
        with::recorded(player)
    } else {
        Vec::new()
    }
}

/// Plays a video message's voice for `owner`, from `from`.
pub fn play_clip(host: &dyn ServerHost, owner: u128, voice: Vec<Vec<u8>>, from: From) {
    if installed(host) && !voice.is_empty() {
        with::play_clip(owner, voice, from);
    }
}

pub fn stop_clip(host: &dyn ServerHost, owner: u128) {
    if installed(host) {
        with::stop_clip(owner);
    }
}

pub enum Job {
    Search(String),
    Play(String),
    /// Play with its video.
    PlayVideo(String),
}

// Only `voice_server` finds and plays tracks.
#[cfg_attr(not(feature = "voice_server"), allow(dead_code))]
pub enum Done {
    Found(Vec<Track>),
    Playing(Track),
    PlayingVideo(Track, Tube),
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
        Job::PlayVideo(query) => play_video(player, &query),
    };
    result.unwrap_or_else(Done::Failed)
}

/// Finds the video, then starts its sound and its picture together. A
/// link: its sound and its picture are looked for at once. Words: the
/// sound finds the video (`ytsearch1`), then its picture is looked for.
/// Either comes from the voice server's cache when it has the video. The
/// sound waits, paused, for the picture's first frame, and starts
/// [`crate::video::TUBE_DELAY`] after it.
fn play_video(player: u128, query: &str) -> Result<Done, String> {
    let since = Instant::now();
    log::info!("smartphone: video for {player:032x}: {query}");
    let tube_of = |url: &str| match with::cached_video(url) {
        Some(path) => {
            log::info!("smartphone: video for {player:032x} from the cache");
            Tube::open_file(FFMPEG, &path)
        }
        None => Tube::open(YT_DLP, FFMPEG, url),
    };
    let (track, tube) = if query.starts_with("http") {
        std::thread::scope(|s| {
            let tube = s.spawn(|| tube_of(query));
            let track = with::play_at(player, query).inspect(|_| with::pause(player, true));
            let tube = tube
                .join()
                .unwrap_or_else(|_| Err("la vidéo a planté".into()));
            (track, tube)
        })
    } else {
        let track = with::play_at(player, query)?;
        with::pause(player, true);
        log::info!(
            "smartphone: video for {player:032x}: found « {} » in {:.1} s",
            track.title,
            since.elapsed().as_secs_f32()
        );
        let tube = tube_of(&track.url);
        (Ok(track), tube)
    };
    let (track, tube) = match (track, tube) {
        (Ok(track), Ok(tube)) => (track, tube),
        (track, tube) => {
            with::stop(player);
            let error = tube.err().or(track.err()).unwrap_or_default();
            log::warn!("smartphone: video for {player:032x} failed: {error}");
            return Err(format!("Vidéo impossible : {error}"));
        }
    };
    tube.start(move || with::pause(player, false));
    log::info!(
        "smartphone: video for {player:032x} starts after {:.1} s: « {} »",
        since.elapsed().as_secs_f32(),
        track.title
    );
    Ok(Done::PlayingVideo(track, tube))
}

/// `voice_server`'s functions, called only once [`installed`] said yes.
#[cfg(feature = "voice_server")]
mod with {
    use super::{From, Mix};
    use crate::proto::Track;
    use voice_server::{Source, calls, clip, music, record};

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

    pub fn play_at(player: u128, url: &str) -> Result<Track, String> {
        music::play_at(player, url, 0.0).map(track)
    }

    /// The picture of the YouTube video at `url`, if the cache has it.
    pub fn cached_video(url: &str) -> Option<std::path::PathBuf> {
        let id = voice_server::cache::video_id(url)?;
        voice_server::cache::cached(&id)?.video
    }

    pub fn stop(player: u128) {
        music::stop(player);
    }

    pub fn pause(player: u128, paused: bool) {
        if paused {
            music::pause(player);
        } else {
            music::resume(player);
        }
    }

    pub fn volume(player: u128, volume: f32) {
        music::set_volume(player, volume);
    }

    pub fn source(player: u128, from: From) {
        music::set_source(player, to_source(from));
    }

    pub fn now_playing(player: u128) -> Option<Track> {
        music::now_playing(player).map(track)
    }

    pub fn record_scene(player: u128) {
        record::start_scene(player);
    }

    pub fn recorded_scene(player: u128) -> Option<Mix> {
        let scene = record::stop_scene(player)?;
        Some(Box::new(|| scene.mix()))
    }

    pub fn record(player: u128) {
        record::start(player);
    }

    pub fn recorded(player: u128) -> Vec<Vec<u8>> {
        record::stop(player)
    }

    pub fn play_clip(owner: u128, voice: Vec<Vec<u8>>, from: From) {
        clip::play(owner, voice, to_source(from));
    }

    pub fn stop_clip(owner: u128) {
        clip::stop(owner);
    }

    fn to_source(from: From) -> Source {
        match from {
            From::Player(player) => Source::Player(player),
            From::At { dimension, pos } => Source::At { dimension, pos },
        }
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
    use super::{From, Mix};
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

    pub fn play_at(_: u128, _: &str) -> Result<Track, String> {
        Err(ABSENT.into())
    }

    pub fn cached_video(_: &str) -> Option<std::path::PathBuf> {
        None
    }

    pub fn stop(_: u128) {}

    pub fn pause(_: u128, _: bool) {}

    pub fn volume(_: u128, _: f32) {}

    pub fn source(_: u128, _: From) {}

    pub fn now_playing(_: u128) -> Option<Track> {
        None
    }

    pub fn record_scene(_: u128) {}

    pub fn recorded_scene(_: u128) -> Option<Mix> {
        None
    }

    pub fn record(_: u128) {}

    pub fn recorded(_: u128) -> Vec<Vec<u8>> {
        Vec::new()
    }

    pub fn play_clip(_: u128, _: Vec<Vec<u8>>, _: From) {}

    pub fn stop_clip(_: u128) {}
}
