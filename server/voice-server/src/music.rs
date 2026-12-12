//! Music from YouTube, played where a player stands: they and everyone in
//! voice range hear it, fading with distance like a voice. Other mods (the
//! smartphone) call this module; it needs `yt-dlp` and `ffmpeg` on the server.
//!
//! `yt-dlp` finds the track and streams its audio, `ffmpeg` decodes it to
//! 48 kHz mono, and a thread per player sends a 20 ms Opus frame every 20 ms
//! through the voice port, on a channel of its own beside the player's voice.
//!
//! [`search`] and [`play`] wait for `yt-dlp` (a second or more): call them
//! off the server's tick.
use crate::hub::Hub;
use opus_rs::{Application, OpusEncoder};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::net::UdpSocket;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 20 ms at 48 kHz, the frame Simple Voice Chat plays.
pub const FRAME: usize = 960;
const FRAME_TIME: Duration = Duration::from_millis(20);
/// The longest a track plays, in seconds.
pub const MAX_SECONDS: u32 = 15 * 60;
const RESULTS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub title: String,
    pub url: String,
    pub seconds: u32,
}

/// Up to 8 tracks YouTube finds for `query`.
pub fn search(query: &str) -> Result<Vec<Track>, String> {
    let tools = MUSIC.tools();
    let query = query.trim();
    if query.is_empty() {
        return Err("rien à chercher".into());
    }
    tracks(&tools, &format!("ytsearch{RESULTS}:{query}"))
}

/// Plays a YouTube link, or the first track found for a search, where
/// `player` stands, in place of what they were playing.
pub fn play(player: u128, query_or_url: &str) -> Result<Track, String> {
    MUSIC.play(player, query_or_url)
}

/// Stops `player`'s music.
pub fn stop(player: u128) {
    MUSIC.stop(player);
}

/// What `player` is playing.
pub fn now_playing(player: u128) -> Option<Track> {
    MUSIC.now_playing(player)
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

static MUSIC: Music = Music(Mutex::new(None));

/// Set up by the mod when the voice port opens, so music can go out.
pub fn attach(hub: Arc<Mutex<Hub>>, socket: UdpSocket, tools: Tools) {
    *MUSIC.0.lock().unwrap() = Some(State {
        tools,
        out: Arc::new(Output { hub, socket }),
        playing: HashMap::new(),
        sequences: HashMap::new(),
    });
}

/// Stops every track, when the server stops.
pub fn detach() {
    if let Some(state) = MUSIC.0.lock().unwrap().take() {
        for playing in state.playing.values() {
            playing.stop.store(true, Ordering::Relaxed);
        }
    }
}

struct Music(Mutex<Option<State>>);

struct State {
    tools: Tools,
    out: Arc<Output>,
    playing: HashMap<u128, Playing>,
    /// Each player's next frame number: the client drops a frame whose number
    /// is not past the last it played on that channel, so a new track goes on
    /// counting from the previous one.
    sequences: HashMap<u128, Arc<AtomicI64>>,
}

struct Output {
    hub: Arc<Mutex<Hub>>,
    socket: UdpSocket,
}

struct Playing {
    track: Track,
    stop: Arc<AtomicBool>,
}

impl Music {
    fn tools(&self) -> Tools {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .map_or_else(Tools::default, |s| s.tools.clone())
    }

    fn play(&self, player: u128, query: &str) -> Result<Track, String> {
        let tools = {
            let state = self.0.lock().unwrap();
            let state = state.as_ref().ok_or("le serveur de voix est arrêté")?;
            state.tools.clone()
        };
        let source = match Source::of(query)? {
            Source::Link(url) => url,
            Source::Search(words) => format!("ytsearch1:{words}"),
        };
        let track = tracks(&tools, &source)?
            .into_iter()
            .next()
            .ok_or("aucun résultat")?;

        let mut state = self.0.lock().unwrap();
        let state = state.as_mut().ok_or("le serveur de voix est arrêté")?;
        if let Some(old) = state.playing.remove(&player) {
            old.stop.store(true, Ordering::Relaxed);
        }
        let stop = Arc::new(AtomicBool::new(false));
        let sequence = state.sequences.entry(player).or_default().clone();
        state.playing.insert(
            player,
            Playing {
                track: track.clone(),
                stop: stop.clone(),
            },
        );
        let out = state.out.clone();
        let url = track.url.clone();
        std::thread::Builder::new()
            .name("voice_server-music".into())
            .spawn(move || {
                if let Err(e) = stream(&tools, &url, &stop, |pcm| {
                    send(&out, player, pcm, &sequence);
                }) {
                    log::warn!("voice server: music: {e}");
                }
                MUSIC.finished(player, &stop);
            })
            .map_err(|e| format!("music thread: {e}"))?;
        Ok(track)
    }

    fn stop(&self, player: u128) {
        if let Some(state) = self.0.lock().unwrap().as_mut()
            && let Some(playing) = state.playing.remove(&player)
        {
            playing.stop.store(true, Ordering::Relaxed);
        }
    }

    /// A track ended by itself: forget it, unless another replaced it.
    fn finished(&self, player: u128, stop: &Arc<AtomicBool>) {
        if let Some(state) = self.0.lock().unwrap().as_mut()
            && state
                .playing
                .get(&player)
                .is_some_and(|p| Arc::ptr_eq(&p.stop, stop))
        {
            state.playing.remove(&player);
        }
    }

    fn now_playing(&self, player: u128) -> Option<Track> {
        let state = self.0.lock().unwrap();
        Some(state.as_ref()?.playing.get(&player)?.track.clone())
    }
}

/// What a player typed: a YouTube link, or words to search for.
#[derive(Debug, PartialEq)]
pub enum Source {
    Link(String),
    Search(String),
}

impl Source {
    pub fn of(text: &str) -> Result<Source, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("ni lien ni recherche".into());
        }
        let Some(rest) = text
            .strip_prefix("https://")
            .or_else(|| text.strip_prefix("http://"))
        else {
            return Ok(Source::Search(text.into()));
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
            Ok(Source::Link(text.into()))
        } else {
            Err("seuls les liens YouTube sont lus".into())
        }
    }
}

/// The tracks `yt-dlp` lists for a link or a `ytsearchN:` search, one line
/// each: duration, title and address, separated by tabs.
fn tracks(tools: &Tools, source: &str) -> Result<Vec<Track>, String> {
    let output = Command::new(&tools.yt_dlp)
        .args([
            "--no-cache-dir",
            "--no-playlist",
            "--flat-playlist",
            "--no-warnings",
            "--print",
            "%(duration)s\t%(title)s\t%(webpage_url,url)s",
            source,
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

/// Plays `url` until it ends, `stop` is set, or the length cap: `yt-dlp`
/// streams the audio into `ffmpeg`, whose PCM goes to `frame` 20 ms at a
/// time, in real time.
fn stream(
    tools: &Tools,
    url: &str,
    stop: &AtomicBool,
    mut frame: impl FnMut(&[i16; FRAME]),
) -> Result<(), String> {
    let mut download = Command::new(&tools.yt_dlp)
        .args([
            "--no-cache-dir",
            "--no-playlist",
            "--no-part",
            "--quiet",
            "--no-warnings",
            "-f",
            "bestaudio/best",
            "-o",
            "-",
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| missing(&tools.yt_dlp, e))?;
    let audio = download.stdout.take().expect("piped");
    let decode = Command::new(&tools.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-i", "pipe:0", "-t"])
        .arg(MAX_SECONDS.to_string())
        .args(["-f", "s16le", "-ac", "1", "-ar", "48000", "pipe:1"])
        .stdin(audio)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut decode = match decode {
        Ok(child) => child,
        Err(e) => {
            end(&mut download);
            return Err(missing(&tools.ffmpeg, e));
        }
    };
    let mut pcm = BufReader::new(decode.stdout.take().expect("piped"));
    let mut pace = Pace::new(Instant::now());
    let mut bytes = [0u8; FRAME * 2];
    while !stop.load(Ordering::Relaxed) && read_frame(&mut pcm, &mut bytes) {
        let mut samples = [0i16; FRAME];
        for (s, b) in samples.iter_mut().zip(bytes.as_chunks::<2>().0) {
            let v = f32::from(i16::from_le_bytes(*b)) * tools.volume;
            *s = v.clamp(-32768.0, 32767.0) as i16;
        }
        std::thread::sleep(pace.wait(Instant::now()));
        frame(&samples);
    }
    end(&mut decode);
    end(&mut download);
    Ok(())
}

/// A whole frame, or false at the end of the stream (a partial last frame is
/// dropped: 20 ms at most).
fn read_frame(pcm: &mut impl BufRead, bytes: &mut [u8]) -> bool {
    pcm.read_exact(bytes).is_ok()
}

fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// One frame every 20 ms from the start, without drift: a late frame is
/// sent at once and the next ones catch up.
pub struct Pace {
    start: Instant,
    sent: u32,
}

impl Pace {
    pub fn new(start: Instant) -> Self {
        Self { start, sent: 0 }
    }

    /// How long to wait before sending the next frame.
    pub fn wait(&mut self, now: Instant) -> Duration {
        let due = self.start + FRAME_TIME * self.sent;
        self.sent += 1;
        due.saturating_duration_since(now)
    }
}

/// The channel a player's music plays on: a UUID of its own, so the client
/// keeps it apart from their voice and doesn't show them as talking.
pub fn source_of(player: u128) -> u128 {
    player ^ 0x6d75_7369_6300_0000_6d75_7369_6300_0000
}

thread_local! {
    static ENCODER: std::cell::RefCell<Option<OpusEncoder>> = const { std::cell::RefCell::new(None) };
}

/// Opus for a 20 ms frame of music, at most 1000 bytes.
pub fn encode(samples: &[i16; FRAME]) -> Option<Vec<u8>> {
    ENCODER.with_borrow_mut(|encoder| {
        if encoder.is_none() {
            *encoder = OpusEncoder::new(48_000, 1, Application::Audio).ok();
        }
        let encoder = encoder.as_mut()?;
        let mut out = [0u8; 1000];
        let n = encoder.encode_i16(samples, FRAME, &mut out).ok()?;
        Some(out[..n].to_vec())
    })
}

fn send(out: &Output, player: u128, samples: &[i16; FRAME], sequence: &AtomicI64) {
    let Some(data) = encode(samples) else {
        return;
    };
    let n = sequence.fetch_add(1, Ordering::Relaxed);
    let datagrams = out
        .hub
        .lock()
        .unwrap()
        .music(player, source_of(player), &data, n);
    for (to, bytes) in datagrams {
        let _ = out.socket.send_to(&bytes, to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_links_play_as_links_and_anything_else_is_a_search() {
        let link = |s: &str| Source::Link(s.into());
        for url in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=abc",
            " http://m.youtube.com/watch?v=abc ",
        ] {
            assert_eq!(Source::of(url).unwrap(), link(url.trim()));
        }
        assert_eq!(
            Source::of("daft punk one more time").unwrap(),
            Source::Search("daft punk one more time".into())
        );
        assert!(Source::of("https://example.com/youtube.com").is_err());
        assert!(Source::of("https://youtube.com.evil.example/x").is_err());
        assert!(Source::of("   ").is_err());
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
    fn frames_leave_every_20_ms_without_drift() {
        let start = Instant::now();
        let mut pace = Pace::new(start);
        assert_eq!(pace.wait(start), Duration::ZERO);
        assert_eq!(pace.wait(start), Duration::from_millis(20));
        // At 70 ms, frames 2 and 3 (due at 40 and 60 ms) go at once, frame 4 waits.
        let late = start + Duration::from_millis(70);
        assert_eq!(pace.wait(late), Duration::ZERO);
        assert_eq!(pace.wait(late), Duration::ZERO);
        assert_eq!(pace.wait(late), Duration::from_millis(10));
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
        assert_eq!(source_of(7), source_of(7));
        assert_ne!(source_of(7), 7);
        assert_ne!(source_of(7), source_of(8));
    }

    #[test]
    fn a_missing_program_says_so() {
        let tools = Tools {
            yt_dlp: "/nowhere/yt-dlp".into(),
            ..Tools::default()
        };
        let stop = AtomicBool::new(false);
        let said = "/nowhere/yt-dlp n'est pas installé sur le serveur";
        assert_eq!(tracks(&tools, "ytsearch8:x").unwrap_err(), said);
        assert_eq!(stream(&tools, "u", &stop, |_| {}).unwrap_err(), said);
    }

    #[test]
    fn whole_frames_are_read_and_a_partial_end_is_dropped() {
        let mut bytes = [0u8; FRAME * 2];
        let mut pcm = std::io::Cursor::new(vec![1u8; FRAME * 2 + 10]);
        assert!(read_frame(&mut pcm, &mut bytes));
        assert!(!read_frame(&mut pcm, &mut bytes));
    }
}
