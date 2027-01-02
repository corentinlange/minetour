//! Music from YouTube for other mods (the smartphone), played from a
//! [`Source`]: where the player stands by default, or where their phone lies.
//! They and everyone within `phone_distance` (10 blocks) hear it, fading
//! with distance faster than a voice. It needs `yt-dlp` and `ffmpeg` on the
//! server.
//!
//! One `yt-dlp` finds the track, prints what it is and streams its audio into
//! `ffmpeg`, which decodes it to 48 kHz mono; a thread per player sends a 20 ms
//! Opus frame every 20 ms through the voice port, on a channel of its own
//! beside the player's voice.
//!
//! [`search`] and [`play`] wait for `yt-dlp` (a second or more): call them
//! off the server's tick. The other functions return at once.
use crate::cache;
use crate::said::Said;
use crate::sound::{self, Pace};
use opus_rs::{Application, OpusEncoder};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

pub use crate::sound::Source;

/// 20 ms at 48 kHz, the frame Simple Voice Chat plays.
pub const FRAME: usize = 960;
/// The longest a track plays, in seconds, unless the caller says otherwise
/// ([`play_for`], [`play_file`]).
pub const MAX_SECONDS: u32 = 15 * 60;
/// The longest a caller may ask for: a film.
pub const LONGEST_SECONDS: u32 = 4 * 60 * 60;
/// The range a caller may give a sound ([`set_distance`]), in blocks.
pub const MAX_DISTANCE: f32 = 64.0;
const RESULTS: usize = 8;
/// How long `yt-dlp` may take to say what it found.
const FIND_TIME: Duration = Duration::from_secs(30);
/// What `yt-dlp` prints for each track: duration, title and address.
const TRACK_LINE: &str = "%(duration)s\t%(title)s\t%(webpage_url,url)s";

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub title: String,
    pub url: String,
    pub seconds: u32,
}

/// Up to 8 tracks YouTube finds for `query`.
pub fn search(query: &str) -> Result<Vec<Track>, String> {
    let tools = MUSIC.lock().unwrap().tools.clone().unwrap_or_default();
    let query = query.trim();
    if query.is_empty() {
        return Err("rien à chercher".into());
    }
    tracks(&tools, &format!("ytsearch{RESULTS}:{query}"))
}

/// Plays a YouTube link, or the first track found for a search, from
/// `player`'s source, in place of what they were playing. Returns once
/// `yt-dlp` says what it found; the audio starts as it streams in.
pub fn play(player: u128, query_or_url: &str) -> Result<Track, String> {
    play_at(player, query_or_url, 0.0)
}

/// As [`play`], from `start_seconds` into the track (to follow a video).
pub fn play_at(player: u128, query_or_url: &str, start_seconds: f64) -> Result<Track, String> {
    play_for(player, query_or_url, start_seconds, MAX_SECONDS)
}

const STOPPED: &str = "le serveur de voix est arrêté";

/// As [`play_at`], stopping after `max_seconds` (at most
/// [`LONGEST_SECONDS`]) rather than [`MAX_SECONDS`]: a film on a screen.
pub fn play_for(
    player: u128,
    query_or_url: &str,
    start_seconds: f64,
    max_seconds: u32,
) -> Result<Track, String> {
    let tools = MUSIC.lock().unwrap().tools.clone().ok_or(STOPPED)?;
    let (target, words) = match Query::of(query_or_url)? {
        Query::Link(url) => (url, None),
        Query::Search(words) => match cache::searched(&words) {
            Some(id) => (cache::watch_url(&id), Some(words)),
            None => (format!("ytsearch1:{words}"), Some(words)),
        },
    };
    // Played before: from the disk, at once.
    if let Some(id) = cache::video_id(&target)
        && let Some(cached) = cache::cached(&id)
    {
        let stream = Stream::file(&tools, &cached.audio, start_seconds, max_seconds)?;
        let track = Track {
            title: cached.title,
            url: cache::watch_url(&id),
            seconds: cached.seconds,
        };
        log::info!("music: {id} from the cache");
        return start(player, track, stream, tools);
    }
    let (track, stream) = Stream::open(&tools, &target, start_seconds, max_seconds)?;
    // Kept for the next time, while it plays: as long as it may play.
    if let Some(id) = cache::video_id(&track.url) {
        if let Some(words) = words {
            cache::found(&words, &id);
        }
        cache::fetch_up_to(&id, &track.title, track.seconds, max_seconds);
    }
    start(player, track, stream, tools)
}

/// Plays the sound of a file on the server's disk (a video another mod
/// downloaded), from `start_seconds` in, for `max_seconds` at most, as
/// [`play`] does a link. Nothing but the file is read: `ffmpeg` may open
/// no other file and no address.
pub fn play_file(
    player: u128,
    path: &Path,
    start_seconds: f64,
    max_seconds: u32,
) -> Result<Track, String> {
    let tools = MUSIC.lock().unwrap().tools.clone().ok_or(STOPPED)?;
    let stream = Stream::file(&tools, path, start_seconds, max_seconds)?;
    let track = Track {
        title: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        url: path.display().to_string(),
        seconds: 0,
    };
    start(player, track, stream, tools)
}

/// `stream` plays for `player`, in place of what they were playing.
fn start(player: u128, track: Track, mut stream: Stream, tools: Tools) -> Result<Track, String> {
    let mut music = MUSIC.lock().unwrap();
    if music.tools.is_none() {
        return Err(STOPPED.into());
    }
    let run = Arc::new(Run::default());
    let playing = Playing {
        track: track.clone(),
        run: run.clone(),
    };
    if let Some(old) = music.playing.insert(player, playing) {
        old.run.stop.store(true, Ordering::Relaxed);
    }
    music.cut.remove(&player);
    let settings = music.settings(player);
    let name = cache::video_id(&track.url).unwrap_or_else(|| track.title.clone());
    std::thread::Builder::new()
        .name("voice_server-music".into())
        .spawn(move || {
            let _ = stream.pcm.fill_buf();
            run.ready.store(true, Ordering::Relaxed);
            let mut frames = 0;
            play_frames(&mut stream.pcm, &run, &settings, tools.volume, |pcm| {
                frames += u32::from(pcm.is_some());
                send(player, &settings, pcm);
            });
            let seconds = frames / 50;
            let cut = (!run.stop.load(Ordering::Relaxed))
                .then(|| stream.cut(seconds))
                .flatten();
            if let Some(why) = &cut {
                log::warn!("music: {name} cut after {seconds} s: {why}");
            }
            drop(stream);
            MUSIC.lock().unwrap().finished(player, &run, cut.is_some());
        })
        .map_err(|e| format!("music thread: {e}"))?;
    Ok(track)
}

/// Stops `player`'s music.
pub fn stop(player: u128) {
    let mut music = MUSIC.lock().unwrap();
    music.cut.remove(&player);
    if let Some(playing) = music.playing.remove(&player) {
        playing.run.stop.store(true, Ordering::Relaxed);
    }
}

/// Waits for the first sound of `player`'s music, `limit` at most, to start
/// a picture with it: [`pause`] it first. Call it off the server's tick.
pub fn wait(player: u128, limit: Duration) {
    let run = MUSIC
        .lock()
        .unwrap()
        .playing
        .get(&player)
        .map(|p| p.run.clone());
    let deadline = Instant::now() + limit;
    while let Some(run) = &run
        && !run.ready.load(Ordering::Relaxed)
        && !run.stop.load(Ordering::Relaxed)
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Whether `player`'s last track was cut before its end: YouTube closed it,
/// or a program stopped. False once another plays.
pub fn cut(player: u128) -> bool {
    MUSIC.lock().unwrap().cut.contains(&player)
}

/// Pauses `player`'s music where it is. The download waits meanwhile: after
/// a long pause YouTube may have closed it, and the track ends.
pub fn pause(player: u128) {
    set_paused(player, true);
}

/// Goes on with `player`'s music after [`pause`].
pub fn resume(player: u128) {
    set_paused(player, false);
}

/// Whether `player`'s music is paused.
pub fn paused(player: u128) -> bool {
    let music = MUSIC.lock().unwrap();
    music
        .playing
        .get(&player)
        .is_some_and(|p| p.run.paused.load(Ordering::Relaxed))
}

/// How loud `player`'s music plays, from 0.0 to 1.0 (the default) of the
/// server's `music_volume`, for this track and the next.
pub fn set_volume(player: u128, volume: f32) {
    if volume.is_nan() {
        return;
    }
    let settings = MUSIC.lock().unwrap().settings(player);
    let volume = volume.clamp(0.0, 1.0);
    settings.volume.store(volume.to_bits(), Ordering::Relaxed);
}

/// How far `player`'s music is heard, in blocks (at most [`MAX_DISTANCE`]),
/// for this track and the next: a television's own range. 0 or less gives
/// back the server's `phone_distance`.
pub fn set_distance(player: u128, blocks: f32) {
    if blocks.is_nan() {
        return;
    }
    let blocks = if blocks <= 0.0 {
        0.0
    } else {
        blocks.clamp(1.0, MAX_DISTANCE)
    };
    let settings = MUSIC.lock().unwrap().settings(player);
    settings.distance.store(blocks.to_bits(), Ordering::Relaxed);
}

/// Where `player`'s music plays from, for this track and the next: the
/// player by default, or where their phone lies. Set it again as it moves.
pub fn set_source(player: u128, source: Source) {
    let settings = MUSIC.lock().unwrap().settings(player);
    *settings.source.lock().unwrap() = source;
}

/// What `player` is playing.
pub fn now_playing(player: u128) -> Option<Track> {
    let music = MUSIC.lock().unwrap();
    Some(music.playing.get(&player)?.track.clone())
}

/// Where the external programs are, and how loud the music plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Tools {
    pub yt_dlp: String,
    pub ffmpeg: String,
    /// 0.0 to 1.0.
    pub volume: f32,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            yt_dlp: "yt-dlp".into(),
            ffmpeg: "ffmpeg".into(),
            volume: 0.5,
        }
    }
}

/// Set up by the mod when the voice port opens, so music can play.
pub fn attach(tools: Tools) {
    MUSIC.lock().unwrap().tools = Some(tools);
}

/// Stops every track, when the server stops.
pub fn detach() {
    let mut music = MUSIC.lock().unwrap();
    music.tools = None;
    for (_, playing) in music.playing.drain() {
        playing.run.stop.store(true, Ordering::Relaxed);
    }
}

/// A player left: their music stops and their settings go.
pub(crate) fn forget(player: u128) {
    stop(player);
    MUSIC.lock().unwrap().settings.remove(&player);
}

static MUSIC: LazyLock<Mutex<Music>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Music {
    /// None while the voice port is closed.
    tools: Option<Tools>,
    playing: HashMap<u128, Playing>,
    /// Those whose last track was cut before its end.
    cut: HashSet<u128>,
    settings: HashMap<u128, Arc<Settings>>,
}

impl Music {
    fn settings(&mut self, player: u128) -> Arc<Settings> {
        let settings = self.settings.entry(player);
        settings
            .or_insert_with(|| Arc::new(Settings::new(player)))
            .clone()
    }

    /// A track ended by itself: forget it, unless another replaced it.
    fn finished(&mut self, player: u128, run: &Arc<Run>, cut: bool) {
        let current = self.playing.get(&player);
        if current.is_some_and(|p| Arc::ptr_eq(&p.run, run)) {
            self.playing.remove(&player);
            if cut {
                self.cut.insert(player);
            }
        }
    }
}

fn set_paused(player: u128, paused: bool) {
    if let Some(playing) = MUSIC.lock().unwrap().playing.get(&player) {
        playing.run.paused.store(paused, Ordering::Relaxed);
    }
}

struct Playing {
    track: Track,
    run: Arc<Run>,
}

/// What the other functions tell a playing track.
#[derive(Default)]
struct Run {
    stop: AtomicBool,
    paused: AtomicBool,
    /// Its first sound came, or it has none.
    ready: AtomicBool,
}

/// A player's choices, kept from one track to the next.
struct Settings {
    /// An f32's bits.
    volume: AtomicU32,
    source: Mutex<Source>,
    /// An f32's bits: blocks, 0 for the server's `phone_distance`.
    distance: AtomicU32,
}

impl Settings {
    fn new(player: u128) -> Self {
        Self {
            volume: AtomicU32::new(1.0f32.to_bits()),
            source: Mutex::new(Source::Player(player)),
            distance: AtomicU32::new(0.0f32.to_bits()),
        }
    }

    fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }

    /// The range set for the sound, if any.
    fn distance(&self) -> Option<f64> {
        let blocks = f32::from_bits(self.distance.load(Ordering::Relaxed));
        (blocks > 0.0).then_some(f64::from(blocks))
    }
}

/// What a player typed: a YouTube link, or words to search for.
#[derive(Debug, PartialEq)]
pub enum Query {
    Link(String),
    Search(String),
}

impl Query {
    pub fn of(text: &str) -> Result<Query, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("ni lien ni recherche".into());
        }
        let Some(rest) = text
            .strip_prefix("https://")
            .or_else(|| text.strip_prefix("http://"))
        else {
            return Ok(Query::Search(text.into()));
        };
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = host.strip_prefix("www.").unwrap_or(host);
        let youtube = [
            "youtube.com",
            "m.youtube.com",
            "music.youtube.com",
            "youtu.be",
        ];
        if youtube.contains(&host) {
            Ok(Query::Link(text.into()))
        } else {
            Err("seuls les liens YouTube sont lus".into())
        }
    }
}

/// The tracks `yt-dlp` lists for a link or a `ytsearchN:` search.
fn tracks(tools: &Tools, target: &str) -> Result<Vec<Track>, String> {
    let output = Command::new(&tools.yt_dlp)
        .args([
            "--no-cache-dir",
            "--no-playlist",
            "--flat-playlist",
            "--no-warnings",
            "--print",
            TRACK_LINE,
            "--",
            target,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| missing(&tools.yt_dlp, e))?;
    if !output.status.success() {
        return Err("YouTube n'a rien renvoyé".into());
    }
    Ok(parse_tracks(&String::from_utf8_lossy(&output.stdout)))
}

/// Tracks as `yt-dlp` prints them, one a line: duration, title and address,
/// separated by tabs. Other lines are skipped.
pub fn parse_tracks(text: &str) -> Vec<Track> {
    text.lines()
        .filter_map(|line| {
            let (seconds, rest) = line.split_once('\t')?;
            let (title, url) = rest.rsplit_once('\t')?;
            if !url.starts_with("http") {
                return None;
            }
            Some(Track {
                title: title.trim().into(),
                url: url.trim().into(),
                // "NA" for a live stream; a fraction for some videos.
                seconds: seconds.parse::<f64>().map_or(0, |s| s.max(0.0) as u32),
            })
        })
        .collect()
}

fn missing(program: &str, e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        format!("{program} n'est pas installé sur le serveur")
    } else {
        format!("{program}: {e}")
    }
}

/// `yt-dlp`'s arguments to stream the first track `target` names to its
/// output. With the audio on stdout, `yt-dlp` prints the track on stderr.
fn download_args(target: &str) -> Vec<String> {
    let print = format!("before_dl:{TRACK_LINE}");
    let args = [
        "--no-cache-dir",
        "--no-playlist",
        "--playlist-items",
        "1",
        "--no-part",
        "--quiet",
        "--no-warnings",
        "--no-simulate",
        "--print",
        &print,
        "-f",
        "bestaudio/best",
        "-o",
        "-",
        target,
    ];
    args.map(String::from).to_vec()
}

/// `ffmpeg`'s arguments to decode the stream from `start` seconds in, to
/// 48 kHz mono 16 bit PCM, at most `max_seconds` of it.
fn decode_args(start: f64, max_seconds: u32) -> Vec<String> {
    let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-i", "pipe:0"]
        .map(String::from)
        .to_vec();
    if start > 0.0 && start.is_finite() {
        // After the input: decoded up to there and dropped, as a pipe can't seek.
        args.extend(["-ss".into(), format!("{start:.3}")]);
    }
    args.extend(pcm_output(max_seconds));
    args
}

/// `ffmpeg`'s arguments to decode the sound of the file at `path` from
/// `start` seconds in: before the input, a file seeks at once. Only that
/// file is read (`-protocol_whitelist file`), so a playlist in it can't
/// send `ffmpeg` elsewhere.
fn file_args(path: &Path, start: f64, max_seconds: u32) -> Vec<String> {
    let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostdin"]
        .map(String::from)
        .to_vec();
    args.extend(["-protocol_whitelist".into(), "file".into()]);
    if start > 0.0 && start.is_finite() {
        args.extend(["-ss".into(), format!("{start:.3}")]);
    }
    args.extend(["-i".into(), path.display().to_string(), "-vn".into()]);
    args.extend(pcm_output(max_seconds));
    args
}

/// 48 kHz mono 16 bit PCM on stdout, `max_seconds` at most.
fn pcm_output(max_seconds: u32) -> Vec<String> {
    let seconds = max_seconds.clamp(1, LONGEST_SECONDS);
    let mut args = vec!["-t".to_owned(), seconds.to_string()];
    let output = ["-f", "s16le", "-ac", "1", "-ar", "48000", "pipe:1"];
    args.extend(output.map(String::from));
    args
}

/// `yt-dlp` streaming into `ffmpeg`, or `ffmpeg` reading a file; they end
/// when this is dropped.
struct Stream {
    download: Option<(Child, Said)>,
    decode: Child,
    decoder_said: Said,
    pcm: BufReader<ChildStdout>,
    max_seconds: u32,
}

impl Stream {
    /// `ffmpeg` decoding the file at `path`.
    fn file(tools: &Tools, path: &Path, start: f64, max_seconds: u32) -> Result<Stream, String> {
        if !path.is_file() {
            return Err("le fichier n'existe pas".into());
        }
        let mut decode = Command::new(&tools.ffmpeg)
            .args(file_args(path, start, max_seconds))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| missing(&tools.ffmpeg, e))?;
        let pcm = BufReader::new(decode.stdout.take().expect("piped"));
        Ok(Stream {
            download: None,
            decoder_said: Said::listen(decode.stderr.take(), |_| {}),
            decode,
            pcm,
            max_seconds,
        })
    }

    /// Starts both programs and waits for the track `yt-dlp` found.
    fn open(
        tools: &Tools,
        target: &str,
        start: f64,
        max_seconds: u32,
    ) -> Result<(Track, Stream), String> {
        let mut download = Command::new(&tools.yt_dlp)
            .args(download_args(target))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| missing(&tools.yt_dlp, e))?;
        let audio = download.stdout.take().expect("piped");
        let decode = Command::new(&tools.ffmpeg)
            .args(decode_args(start, max_seconds))
            .stdin(audio)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let mut decode = match decode {
            Ok(child) => child,
            Err(e) => {
                end(&mut download);
                return Err(missing(&tools.ffmpeg, e));
            }
        };
        let pcm = BufReader::new(decode.stdout.take().expect("piped"));
        let (found, track) = mpsc::channel();
        let said = Said::listen(download.stderr.take(), move |line| {
            if let Some(track) = parse_tracks(line).pop() {
                let _ = found.send(track);
            }
        });
        let mut stream = Stream {
            download: Some((download, said)),
            decoder_said: Said::listen(decode.stderr.take(), |_| {}),
            decode,
            pcm,
            max_seconds,
        };
        match track.recv_timeout(FIND_TIME) {
            Ok(track) => Ok((track, stream)),
            Err(mpsc::RecvTimeoutError::Timeout) => Err("YouTube ne répond pas".into()),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(why) = stream.cut(0) {
                    log::warn!("music: nothing found: {why}");
                }
                Err("YouTube n'a rien renvoyé".into())
            }
        }
    }

    /// Why it ended, once its sound did after `seconds`, if that was before
    /// the track's end: a program that failed or was stopped.
    fn cut(&mut self, seconds: u32) -> Option<String> {
        if seconds + 1 >= self.max_seconds {
            return None;
        }
        // Both: ffmpeg takes a download cut short for a short one, and
        // yt-dlp fails too once ffmpeg is gone.
        let mut failed = Vec::new();
        if let Some(status) = ended(&mut self.decode).filter(|s| !s.success()) {
            failed.push(format!("ffmpeg: {}", self.decoder_said.why(status)));
        }
        if let Some((download, said)) = &mut self.download
            && let Some(status) = ended(download).filter(|s| !s.success())
        {
            failed.push(format!("yt-dlp: {}", said.why(status)));
        }
        (!failed.is_empty()).then(|| failed.join("; "))
    }
}

/// How `child` ended: its output did, so it does too, a moment later.
fn ended(child: &mut Child) -> Option<ExitStatus> {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match child.try_wait() {
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            status => return status.ok().flatten(),
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        end(&mut self.decode);
        if let Some((download, _)) = &mut self.download {
            end(download);
        }
    }
}

fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Plays `pcm` until it ends or `run` stops it, 20 ms at a time in real time,
/// at `volume` times the player's own: `frame` gets each frame, and None when
/// the music pauses or ends.
fn play_frames(
    pcm: &mut impl Read,
    run: &Run,
    settings: &Settings,
    volume: f32,
    mut frame: impl FnMut(Option<&[i16; FRAME]>),
) {
    let mut pace = Pace::new(Instant::now());
    let mut bytes = [0u8; FRAME * 2];
    let mut was_paused = false;
    while !run.stop.load(Ordering::Relaxed) {
        if run.paused.load(Ordering::Relaxed) {
            if !was_paused {
                frame(None);
                was_paused = true;
            }
            std::thread::sleep(sound::FRAME_TIME);
            continue;
        }
        if was_paused {
            was_paused = false;
            pace = Pace::new(Instant::now());
        }
        if !read_frame(pcm, &mut bytes) {
            break;
        }
        let gain = volume * settings.volume();
        let mut samples = [0i16; FRAME];
        for (s, b) in samples.iter_mut().zip(bytes.as_chunks::<2>().0) {
            let v = f32::from(i16::from_le_bytes(*b)) * gain;
            *s = v.clamp(-32768.0, 32767.0) as i16;
        }
        std::thread::sleep(pace.wait(Instant::now()));
        frame(Some(&samples));
    }
    if !was_paused {
        frame(None);
    }
}

/// A whole frame, or false at the end of the stream (a partial last frame is
/// dropped: 20 ms at most).
fn read_frame(pcm: &mut impl Read, bytes: &mut [u8]) -> bool {
    pcm.read_exact(bytes).is_ok()
}

/// The channel a player's music plays on: a UUID of its own, so the client
/// keeps it apart from their voice and doesn't show them as talking.
pub fn channel_of(player: u128) -> u128 {
    player ^ 0x6d75_7369_6300_0000_6d75_7369_6300_0000
}

thread_local! {
    static ENCODER: std::cell::RefCell<Option<OpusEncoder>> = const { std::cell::RefCell::new(None) };
}

/// Music's bit rate: 96 kbit/s (12 KB/s) for mono, past the 64 kbit/s
/// default where Opus still smears cymbals and strings.
pub const BITRATE: i32 = 96_000;

/// Opus for a 20 ms frame of music, at most 1000 bytes: CELT, full band
/// (20 kHz), as `Application::Audio` picks at this rate.
pub fn encode(samples: &[i16; FRAME]) -> Option<Vec<u8>> {
    ENCODER.with_borrow_mut(|encoder| {
        if encoder.is_none() {
            *encoder = self::encoder();
        }
        encode_with(encoder.as_mut()?, samples)
    })
}

/// A new encoder, set as music is sent.
pub(crate) fn encoder() -> Option<OpusEncoder> {
    let mut encoder = OpusEncoder::new(48_000, 1, Application::Audio).ok()?;
    encoder.bitrate_bps = BITRATE;
    Some(encoder)
}

pub(crate) fn encode_with(encoder: &mut OpusEncoder, samples: &[i16; FRAME]) -> Option<Vec<u8>> {
    let mut out = [0u8; 1000];
    let n = encoder.encode_i16(samples, FRAME, &mut out).ok()?;
    Some(out[..n].to_vec())
}

/// A frame of `player`'s music from where it plays now, or its end.
fn send(player: u128, settings: &Settings, pcm: Option<&[i16; FRAME]>) {
    let source = settings.source.lock().unwrap().clone();
    let range = settings.distance();
    match pcm {
        Some(pcm) => {
            if let Some(data) = encode(pcm) {
                sound::send_within(&source, channel_of(player), &data, range);
            }
        }
        None => sound::end_within(&source, channel_of(player), range),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that attach programs, one at a time.
    static TOOLS: Mutex<()> = Mutex::new(());

    /// Stand-ins for the programs, in `fixtures/`: the fake `yt-dlp` prints a
    /// track and five frames of PCM, every byte 1; the fake `ffmpeg` passes
    /// them on.
    fn fixtures() -> Tools {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures");
        Tools {
            yt_dlp: format!("{dir}/yt-dlp"),
            ffmpeg: format!("{dir}/ffmpeg"),
            volume: 0.5,
        }
    }

    #[test]
    fn youtube_links_play_as_links_and_anything_else_is_a_search() {
        let link = |s: &str| Query::Link(s.into());
        for url in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=abc",
            " http://m.youtube.com/watch?v=abc ",
        ] {
            assert_eq!(Query::of(url).unwrap(), link(url.trim()));
        }
        assert_eq!(
            Query::of("daft punk one more time").unwrap(),
            Query::Search("daft punk one more time".into())
        );
        assert!(Query::of("https://example.com/youtube.com").is_err());
        assert!(Query::of("https://youtube.com.evil.example/x").is_err());
        assert!(Query::of("   ").is_err());
    }

    #[test]
    fn reads_the_tracks_yt_dlp_prints() {
        let printed = "\
212\tRick Astley - Never Gonna Give You Up (Official Video)\thttps://www.youtube.com/watch?v=dQw4w9WgXcQ
320.5\tDaft Punk - One More Time\twith a tab\thttps://www.youtube.com/watch?v=FGBhQbmPwH8
NA\tLofi radio (live)\thttps://www.youtube.com/watch?v=jfKfPfyJRdk
not a track line
";
        let tracks = parse_tracks(printed);
        assert_eq!(tracks.len(), 3);
        assert_eq!(tracks[0].seconds, 212);
        assert_eq!(tracks[0].url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(tracks[1].title, "Daft Punk - One More Time\twith a tab");
        assert_eq!(tracks[1].seconds, 320);
        assert_eq!(
            (tracks[2].seconds, tracks[2].title.as_str()),
            (0, "Lofi radio (live)")
        );
    }

    #[test]
    fn one_yt_dlp_prints_the_track_beside_the_audio() {
        let args = download_args("ytsearch1:daft punk");
        let print = args.iter().position(|a| a == "--print").unwrap();
        assert_eq!(args[print + 1], format!("before_dl:{TRACK_LINE}"));
        assert!(args.contains(&"--no-simulate".into()));
        assert_eq!(args[args.len() - 3..], ["-o", "-", "ytsearch1:daft punk"]);
    }

    #[test]
    fn ffmpeg_starts_where_asked() {
        let args = decode_args(0.0, MAX_SECONDS);
        assert!(!args.contains(&"-ss".into()));
        assert_eq!(decode_args(-3.0, MAX_SECONDS), args);
        assert_eq!(decode_args(f64::NAN, MAX_SECONDS), args);
        let args = decode_args(83.25, MAX_SECONDS);
        let ss = args.iter().position(|a| a == "-ss").unwrap();
        assert_eq!(args[ss + 1], "83.250");
        let input = args.iter().position(|a| a == "pipe:0").unwrap();
        assert!(ss > input, "a pipe can't seek: -ss goes after the input");
        assert_eq!(args.last().unwrap(), "pipe:1");
    }

    #[test]
    fn the_track_comes_before_its_audio_and_the_audio_streams() {
        let started = Instant::now();
        let (track, mut stream) =
            Stream::open(&fixtures(), "ytsearch1:slow", 0.0, MAX_SECONDS).unwrap();
        assert!(
            started.elapsed() < Duration::from_millis(1500),
            "the fake yt-dlp waits 2 s before its audio"
        );
        let expected = Track {
            title: "Fixture track".into(),
            url: "https://www.youtube.com/watch?v=fixture".into(),
            seconds: 12,
        };
        assert_eq!(track, expected);
        let mut frames = Vec::new();
        let settings = Settings::new(1);
        play_frames(&mut stream.pcm, &Run::default(), &settings, 0.5, |pcm| {
            frames.push(pcm.map(|p| p[0]));
        });
        // Every sample is 0x0101 = 257, at half volume.
        let mut expected = vec![Some(128); 5];
        expected.push(None);
        assert_eq!(frames, expected);
    }

    /// Plays `target` to its end, paused until its first sound came; whether
    /// it was cut.
    fn cut_at_its_end(player: u128, tools: &Tools, target: &str) -> bool {
        let (track, stream) = Stream::open(tools, target, 0.0, MAX_SECONDS).unwrap();
        MUSIC.lock().unwrap().tools = Some(tools.clone());
        start(player, track, stream, tools.clone()).unwrap();
        pause(player);
        wait(player, Duration::from_secs(5));
        assert!(now_playing(player).is_some(), "it waits, paused");
        resume(player);
        let since = Instant::now();
        while now_playing(player).is_some() {
            assert!(since.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        cut(player)
    }

    #[test]
    fn a_track_cut_is_told_from_one_that_ended() {
        let _one = TOOLS.lock().unwrap();
        const SCREEN: u128 = 0x3002;
        assert!(!cut_at_its_end(SCREEN, &fixtures(), "ytsearch1:whole"));
        assert!(cut_at_its_end(SCREEN, &fixtures(), "ytsearch1:broken"));
        assert!(!cut_at_its_end(SCREEN, &fixtures(), "ytsearch1:whole"));
        assert!(cut_at_its_end(SCREEN, &fixtures(), "ytsearch1:broken"));
        stop(SCREEN);
        assert!(!cut(SCREEN));
        detach();
    }

    #[test]
    fn nothing_found_is_an_error() {
        let error = Stream::open(&fixtures(), "ytsearch1:nothing", 0.0, MAX_SECONDS).err();
        assert_eq!(error.as_deref(), Some("YouTube n'a rien renvoyé"));
    }

    #[test]
    fn music_pauses_and_follows_the_players_volume() {
        // Three frames of 10000.
        let pcm = 10000i16.to_le_bytes().repeat(FRAME * 3);
        let run = Run::default();
        let settings = Settings::new(1);
        settings.volume.store(0.25f32.to_bits(), Ordering::Relaxed);
        let mut got = Vec::new();
        play_frames(&mut pcm.as_slice(), &run, &settings, 0.8, |pcm| {
            got.push(pcm.map(|p| p[0]));
            if got.len() == 1 {
                run.paused.store(true, Ordering::Relaxed);
            } else if got.len() == 2 {
                settings.volume.store(1.0f32.to_bits(), Ordering::Relaxed);
                run.paused.store(false, Ordering::Relaxed);
            }
        });
        assert_eq!(got, [Some(2000), None, Some(8000), Some(8000), None]);
    }

    #[test]
    fn a_stopped_track_ends_at_once() {
        let pcm = vec![0u8; FRAME * 2 * 50];
        let run = Run::default();
        let mut got = Vec::new();
        play_frames(&mut pcm.as_slice(), &run, &Settings::new(1), 1.0, |pcm| {
            got.push(pcm.is_some());
            run.stop.store(true, Ordering::Relaxed);
        });
        assert_eq!(got, [true, false]);
    }

    #[test]
    fn players_change_their_music_through_the_functions() {
        let _one = TOOLS.lock().unwrap();
        const ALEX: u128 = 0x3001;
        let stopped = "le serveur de voix est arrêté";
        assert_eq!(play(ALEX, "daft punk").unwrap_err(), stopped);
        attach(fixtures());
        let track = play_at(ALEX, "slow song", 30.0).unwrap();
        assert_eq!(now_playing(ALEX), Some(track));
        pause(ALEX);
        assert!(paused(ALEX));
        resume(ALEX);
        assert!(!paused(ALEX));
        set_volume(ALEX, 3.0);
        let phone = Source::At {
            dimension: "minecraft:overworld".into(),
            pos: [1.0, 2.0, 3.0],
        };
        set_source(ALEX, phone.clone());
        let settings = MUSIC.lock().unwrap().settings(ALEX);
        assert_eq!(settings.volume(), 1.0);
        assert_eq!(*settings.source.lock().unwrap(), phone);
        stop(ALEX);
        assert_eq!(now_playing(ALEX), None);
        forget(ALEX);
        let settings = MUSIC.lock().unwrap().settings(ALEX);
        assert_eq!(*settings.source.lock().unwrap(), Source::Player(ALEX));
        detach();
    }

    /// How much of `freq` a block of samples holds (Goertzel), whatever its
    /// phase.
    fn strength(samples: &[f32], freq: f32) -> f32 {
        let w = std::f32::consts::TAU * freq / 48_000.0;
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &x in samples {
            let s0 = x + 2.0 * w.cos() * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        (s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2).sqrt() / samples.len() as f32
    }

    #[test]
    fn music_is_full_band_celt_at_its_bit_rate() {
        // Two seconds of a chord with a 15 kHz partial, and some noise.
        let mut seed = 1u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 65_536.0 - 0.5
        };
        let mut decoder = opus_rs::OpusDecoder::new(48_000, 1).unwrap();
        let (mut bytes, mut sent, mut heard) = (0, Vec::new(), Vec::new());
        for f in 0..100 {
            let pcm: [i16; FRAME] = std::array::from_fn(|i| {
                let t = (f * FRAME + i) as f32 / 48_000.0;
                let chord: f32 = [220.0, 277.2, 329.6, 440.0, 15_000.0]
                    .iter()
                    .map(|hz| (t * hz * std::f32::consts::TAU).sin())
                    .sum();
                ((chord * 0.15 + noise() * 0.05) * 32_767.0) as i16
            });
            let packet = encode(&pcm).unwrap();
            // TOC config 31: CELT only, full band, 20 ms.
            assert_eq!(packet[0] >> 3, 31, "frame {f}");
            bytes += packet.len();
            let mut out = vec![0.0f32; FRAME];
            decoder.decode(&packet, FRAME, &mut out).unwrap();
            if f >= 50 {
                sent.extend(pcm.iter().map(|&s| f32::from(s) / 32_768.0));
                heard.extend(out);
            }
        }
        let kbits = bytes as f32 * 8.0 / 2.0 / 1000.0;
        eprintln!("music: {kbits:.1} kbit/s, {:.1} KB/s", kbits / 8.0);
        assert!((70.0..130.0).contains(&kbits), "{kbits} kbit/s");
        // The 15 kHz partial comes through: nothing cuts the top off.
        let kept = strength(&heard, 15_000.0) / strength(&sent, 15_000.0);
        assert!(kept > 0.7, "15 kHz kept at {kept}");
    }

    #[test]
    fn a_frame_of_music_encodes_small_enough_for_one_datagram() {
        let mut tone = [0i16; FRAME];
        for (i, s) in tone.iter_mut().enumerate() {
            *s = ((i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 12_000.0) as i16;
        }
        let packet = encode(&tone).unwrap();
        assert!(!packet.is_empty() && packet.len() <= 1000);
        let mut decoder = opus_rs::OpusDecoder::new(48_000, 1).unwrap();
        let mut out = vec![0.0f32; FRAME];
        let n = decoder.decode(&packet, FRAME, &mut out).unwrap();
        assert_eq!(n, FRAME);
    }

    #[test]
    fn the_music_channel_is_stable_and_not_the_voice() {
        assert_eq!(channel_of(7), channel_of(7));
        assert_ne!(channel_of(7), 7);
        assert_ne!(channel_of(7), channel_of(8));
    }

    #[test]
    fn a_missing_program_says_so() {
        let tools = Tools {
            yt_dlp: "/nowhere/yt-dlp".into(),
            ..Tools::default()
        };
        let said = "/nowhere/yt-dlp n'est pas installé sur le serveur";
        assert_eq!(tracks(&tools, "ytsearch8:x").unwrap_err(), said);
        assert_eq!(
            Stream::open(&tools, "u", 0.0, 60).err().as_deref(),
            Some(said)
        );
        let tools = Tools {
            ffmpeg: "/nowhere/ffmpeg".into(),
            ..fixtures()
        };
        let said = "/nowhere/ffmpeg n'est pas installé sur le serveur";
        assert_eq!(
            Stream::open(&tools, "u", 0.0, 60).err().as_deref(),
            Some(said)
        );
    }

    #[test]
    fn a_file_is_read_alone_and_seeks_before_its_input() {
        let path = Path::new("/srv/cache/abc.mp4");
        let args = file_args(path, 61.5, 3600);
        let at = |a: &str| args.iter().position(|x| x == a).unwrap();
        assert_eq!(args[at("-protocol_whitelist") + 1], "file");
        assert_eq!(args[at("-i") + 1], "/srv/cache/abc.mp4");
        assert_eq!(args[at("-ss") + 1], "61.500");
        assert!(at("-ss") < at("-i"), "a file seeks at once");
        assert!(args.contains(&"-vn".into()));
        assert_eq!(args[at("-t") + 1], "3600");
        assert!(!file_args(path, 0.0, 60).contains(&"-ss".into()));
        // Never longer than a film, never nothing.
        let t = |max| {
            let args = file_args(path, 0.0, max);
            args[args.iter().position(|x| x == "-t").unwrap() + 1].clone()
        };
        assert_eq!(t(0), "1");
        assert_eq!(t(u32::MAX), LONGEST_SECONDS.to_string());
    }

    #[test]
    fn a_file_plays_through_the_fake_ffmpeg() {
        // The fake ffmpeg passes its stdin on: here nothing, so the track
        // ends at once, but the file must exist first.
        let tools = fixtures();
        let missing = Path::new("/nowhere/video.mp4");
        assert!(Stream::file(&tools, missing, 0.0, 60).is_err());
        let here = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/ffmpeg"));
        let mut stream = Stream::file(&tools, here, 0.0, 60).unwrap();
        let mut frames = 0;
        play_frames(
            &mut stream.pcm,
            &Run::default(),
            &Settings::new(1),
            1.0,
            |pcm| {
                frames += usize::from(pcm.is_some());
            },
        );
        assert_eq!(frames, 0);
    }

    #[test]
    fn a_sound_keeps_the_range_it_was_given() {
        const SCREEN: u128 = 0x7e1e;
        let settings = || MUSIC.lock().unwrap().settings(SCREEN);
        assert_eq!(settings().distance(), None, "phone_distance by default");
        set_distance(SCREEN, 24.0);
        assert_eq!(settings().distance(), Some(24.0));
        set_distance(SCREEN, 500.0);
        assert_eq!(settings().distance(), Some(f64::from(MAX_DISTANCE)));
        set_distance(SCREEN, 0.2);
        assert_eq!(settings().distance(), Some(1.0));
        set_distance(SCREEN, f32::NAN);
        assert_eq!(settings().distance(), Some(1.0), "NaN changes nothing");
        set_distance(SCREEN, 0.0);
        assert_eq!(settings().distance(), None);
    }

    #[test]
    fn whole_frames_are_read_and_a_partial_end_is_dropped() {
        let mut bytes = [0u8; FRAME * 2];
        let mut pcm = std::io::Cursor::new(vec![1u8; FRAME * 2 + 10]);
        assert!(read_frame(&mut pcm, &mut bytes));
        assert!(!read_frame(&mut pcm, &mut bytes));
    }
}
