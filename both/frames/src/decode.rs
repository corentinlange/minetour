//! What the server asks `ffmpeg` and `yt-dlp`: a picture out of a file,
//! what a video file holds, and a video's frames as it plays.
//!
//! `ffmpeg` only ever reads a file this mod downloaded, or the address
//! `yt-dlp` gave for a YouTube video, and is told so
//! (`-protocol_whitelist`): a file can't send it to read another file or
//! an address of the home network.

use crate::fetch::Failure;
use crate::picture::{self, Image};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

/// The programs, by name on the `PATH` or full path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tools {
    pub ffmpeg: String,
    pub yt_dlp: String,
}

/// How long `ffmpeg` may take over a picture, and `yt-dlp` to find a video.
const PICTURE_TIME: Duration = Duration::from_secs(15);
const FIND_TIME: Duration = Duration::from_secs(30);
/// How often a file playing is marked as used, so no cache forgets it.
const TOUCH: Duration = Duration::from_secs(60);

/// `ffmpeg`'s arguments to write the first two frames of the picture in
/// `path` as PNG, no side past `side`: two frames, to tell an animated
/// GIF from a still one.
pub fn picture_args(path: &Path, side: u32) -> Vec<String> {
    let mut args = quiet();
    args.extend(["-protocol_whitelist".into(), "file".into()]);
    args.extend(["-i".into(), path.display().to_string()]);
    let scale =
        format!("scale='min({side},iw)':'min({side},ih)':force_original_aspect_ratio=decrease");
    args.extend(["-frames:v".into(), "2".into(), "-vf".into(), scale]);
    let output = [
        "-f",
        "image2pipe",
        "-c:v",
        "png",
        "-pix_fmt",
        "rgba",
        "pipe:1",
    ];
    args.extend(output.map(String::from));
    args
}

fn quiet() -> Vec<String> {
    ["-hide_banner", "-loglevel", "error", "-nostdin"]
        .map(String::from)
        .to_vec()
}

/// A picture file decoded: still, or the first frame of one that moves.
#[derive(Debug, PartialEq)]
pub enum Decoded {
    Still(Image),
    Moving(Image),
}

/// The picture in `path`, at most `side` pixels a side.
pub fn picture(tools: &Tools, path: &Path, side: u32) -> Result<Decoded, String> {
    let (out, _) =
        run(&tools.ffmpeg, &picture_args(path, side), PICTURE_TIME).map_err(|e| e.message())?;
    let files = picture::split_pngs(&out);
    let first = files
        .first()
        .and_then(|f| picture::read_png(f))
        .ok_or("L'image ne se lit pas")?;
    Ok(if files.len() > 1 {
        Decoded::Moving(first)
    } else {
        Decoded::Still(first)
    })
}

/// What a video file holds, as `ffmpeg` says it reading it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    pub duration_ms: u64,
    pub sound: bool,
    pub picture: bool,
    /// The picture's own size.
    pub size: [u16; 2],
}

/// What `ffmpeg -i <file>` prints about it: `Duration: 00:03:12.48`, and
/// a line for each stream (`Stream #0:0: Video: h264 ..., 1920x1080 ...`).
pub fn read_probe(said: &str) -> Probe {
    let mut probe = Probe::default();
    for line in said.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Duration: ") {
            let time = rest.split(',').next().unwrap_or_default();
            let parts: Vec<f64> = time.split(':').filter_map(|p| p.parse().ok()).collect();
            if let [h, m, s] = parts[..] {
                probe.duration_ms = ((h * 3600.0 + m * 60.0 + s) * 1000.0) as u64;
            }
        }
        if !line.starts_with("Stream #") {
            continue;
        }
        if line.contains(": Audio: ") {
            probe.sound = true;
        }
        if line.contains(": Video: ") && !probe.picture {
            probe.picture = true;
            let size = line.split([',', ' ']).find_map(|word| {
                let (w, h) = word.split_once('x')?;
                Some([w.parse().ok()?, h.parse().ok()?])
            });
            if let Some(size) = size {
                probe.size = size;
            }
        }
    }
    probe
}

/// What the video file at `path` holds.
pub fn probe(tools: &Tools, path: &Path) -> Probe {
    let mut args = vec!["-hide_banner".to_owned(), "-nostdin".into()];
    args.extend(["-protocol_whitelist".into(), "file".into()]);
    args.extend(["-i".into(), path.display().to_string()]);
    let output = Command::new(&tools.ffmpeg)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    match output {
        Ok(out) => read_probe(&String::from_utf8_lossy(&out.stderr)),
        Err(_) => Probe::default(),
    }
}

/// Where a video's frames come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    /// A file downloaded, on the server's disk.
    File(PathBuf),
    /// The address of a YouTube video's picture, as `yt-dlp` gave it.
    Stream(String),
}

/// How a video plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    pub input: Input,
    /// From this far in, in seconds.
    pub start: f64,
    /// Each frame's size: the screen's shape.
    pub size: [u32; 2],
    pub fps: u32,
    pub max_seconds: u32,
    /// Over and over (an animated GIF): it never ends.
    pub repeat: bool,
}

/// `ffmpeg`'s arguments to play `play`: raw RGB frames, each the size
/// asked, the picture fitted in it on black.
pub fn video_args(play: &Play) -> Vec<String> {
    let mut args = quiet();
    let protocols = match &play.input {
        Input::File(_) => "file",
        Input::Stream(_) => "https,tls,tcp,http,crypto",
    };
    args.extend(["-protocol_whitelist".into(), protocols.into()]);
    if matches!(play.input, Input::Stream(_)) {
        // A connection lost is taken up again, one that hangs is given up.
        let network = ["-reconnect", "1", "-reconnect_delay_max", "10"];
        args.extend(network.map(String::from));
        args.extend(["-rw_timeout".into(), "20000000".into()]);
    }
    if play.repeat {
        args.extend(["-stream_loop".into(), "-1".into()]);
    }
    if play.start > 0.0 && play.start.is_finite() {
        // Before the input: a file or an address seeks there at once.
        args.extend(["-ss".into(), format!("{:.3}", play.start)]);
    }
    let input = match &play.input {
        Input::File(path) => path.display().to_string(),
        Input::Stream(url) => url.clone(),
    };
    args.extend(["-i".into(), input]);
    let [w, h] = play.size;
    let filter = format!(
        "fps={},scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2",
        play.fps
    );
    args.extend(["-t".into(), play.max_seconds.max(1).to_string()]);
    args.extend(["-an".into(), "-vf".into(), filter]);
    let output = ["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"];
    args.extend(output.map(String::from));
    args
}

/// What `yt-dlp` finds of a YouTube video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// 0 for a live.
    pub duration_ms: u64,
    pub title: String,
    /// The address of a small picture stream of it.
    pub stream: String,
}

/// What `yt-dlp` prints with [`find_args`].
pub fn read_found(said: &str) -> Option<Found> {
    let mut lines = said.lines().map(str::trim).filter(|l| !l.is_empty());
    let duration = lines.next()?;
    let duration_ms = duration
        .parse::<f64>()
        .map_or(0, |s| (s.max(0.0) * 1000.0) as u64);
    let title = lines.next()?.to_owned();
    let stream = lines.find(|l| l.starts_with("https://") || l.starts_with("http://"))?;
    Some(Found {
        duration_ms,
        title,
        stream: stream.to_owned(),
    })
}

/// `yt-dlp`'s arguments to find `url`'s picture stream, 480 lines at most.
pub fn find_args(url: &str) -> Vec<String> {
    let args = [
        "--no-cache-dir",
        "--no-playlist",
        "--no-warnings",
        "--print",
        "duration",
        "--print",
        "title",
        "--print",
        "urls",
        "-f",
        "bv*[height<=480][vcodec!*=av01]/bv*[height<=480]/wv*/b[height<=480]/b",
        "--",
        url,
    ];
    args.map(String::from).to_vec()
}

/// A YouTube video's length, title and picture stream.
pub fn find(tools: &Tools, url: &str) -> Result<Found, Failure> {
    let (out, said) = run(&tools.yt_dlp, &find_args(url), FIND_TIME)?;
    read_found(&String::from_utf8_lossy(&out)).ok_or_else(|| {
        log::warn!("frames: yt-dlp: {}", hide_addresses(&said));
        refusal(&said)
    })
}

/// Why YouTube gave no video, from what `yt-dlp` said: gone or closed for
/// good, or a refusal that may pass.
pub fn refusal(said: &str) -> Failure {
    let said = said.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| said.contains(w));
    // Before the others: YouTube also says « unavailable » when it is asked
    // too often.
    if has(&["try again later", "not a bot", "error 429"]) {
        return Failure::Passing("YouTube refuse pour l'instant".into());
    }
    let last: [(&[&str], &str); 7] = [
        (&["private video"], "Vidéo privée"),
        (
            &["members-only", "join this channel"],
            "Vidéo réservée aux membres de la chaîne",
        ),
        (
            &["confirm your age", "age-restricted"],
            "Vidéo réservée aux adultes",
        ),
        (
            &["in your country", "not available from your location"],
            "Vidéo bloquée dans ce pays",
        ),
        (&["live event has ended"], "Ce direct est terminé"),
        (
            &[
                "video unavailable",
                "video is unavailable",
                "has been removed",
                "been terminated",
                "no longer available",
                "does not exist",
            ],
            "Vidéo supprimée ou introuvable",
        ),
        (
            &[
                "incomplete youtube id",
                "not a valid url",
                "unsupported url",
            ],
            "Pas de vidéo à ce lien",
        ),
    ];
    match last.iter().find(|(words, _)| has(words)) {
        Some((_, why)) => Failure::Final((*why).into()),
        None if said.contains("[youtube]") => {
            Failure::Passing("YouTube ne donne pas cette vidéo".into())
        }
        None => Failure::Passing("YouTube ne répond pas".into()),
    }
}

/// Runs `program` to its end, `limit` at most: its output, and the last
/// line of its errors.
fn run(program: &str, args: &[String], limit: Duration) -> Result<(Vec<u8>, String), Failure> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Failure::Final(missing(program, &e)))?;
    let said = last_line(child.stderr.take().expect("piped"));
    let mut stdout = child.stdout.take().expect("piped");
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.read_to_end(&mut out);
        out
    });
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                let why = format!("{} ne répond pas", short(program));
                return Err(Failure::Passing(why));
            }
        }
    }
    let said = said.join().unwrap_or_default();
    Ok((reader.join().unwrap_or_default(), said))
}

/// The last line of `stderr`, read to its end: a full pipe would stop the
/// program.
fn last_line(stderr: impl Read + Send + 'static) -> JoinHandle<String> {
    std::thread::spawn(move || {
        let lines = BufReader::new(stderr).split(b'\n').map_while(Result::ok);
        let last = lines.filter(|l| !l.trim_ascii().is_empty()).last();
        String::from_utf8_lossy(&last.unwrap_or_default()).into_owned()
    })
}

/// `line` with its addresses cut after the site: a stream's is long, and
/// opens it to whoever reads the log.
fn hide_addresses(line: &str) -> String {
    let words = line.split(' ').map(|word| {
        let Some((scheme, rest)) = word.split_once("://") else {
            return word.to_owned();
        };
        let site = rest.split(['/', '?', ':']).next().unwrap_or_default();
        format!("{scheme}://{site}/…")
    });
    let line = words.collect::<Vec<_>>().join(" ");
    line.trim().chars().take(300).collect()
}

fn short(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
}

pub fn missing(program: &str, e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        format!("{} n'est pas installé sur le serveur", short(program))
    } else {
        format!("{} : {e}", short(program))
    }
}

/// A frame as the server sends it: in each of the sizes clients ask for,
/// largest first ([`crate::slots::LEVELS`]).
pub type Frame = Vec<Vec<u8>>;

/// The largest frame sent.
pub const MAX_FRAME: usize = 400_000;

#[derive(Default)]
struct Control {
    stop: AtomicBool,
    /// Set once it stopped by itself: how `ffmpeg` failed, if it did.
    ended: OnceLock<Option<String>>,
    /// Milliseconds of the video shown.
    shown_ms: AtomicU64,
}

/// A video playing: `ffmpeg` decoding it, a thread handing its frames out
/// on time. Dropping it stops it.
pub struct Player {
    frames: Receiver<Frame>,
    control: Arc<Control>,
    start_ms: u64,
    /// It reads a file, not the network.
    file: bool,
}

/// Why a video didn't start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoStart {
    /// The file has nothing left past where it was to start.
    Over,
    Failed(Failure),
}

/// How `ffmpeg` failed, once its output ended; None when it didn't.
fn failure(child: &mut Child, said: JoinHandle<String>) -> Option<String> {
    let status = child.wait().ok()?;
    let said = hide_addresses(&said.join().unwrap_or_default());
    (!status.success()).then(|| format!("ffmpeg: {said} ({status})"))
}

impl Player {
    /// Starts `play`, waiting for its first frame (seconds for a YouTube
    /// video): call it off the server's tick. `levels` are the frame sizes
    /// to send, each made from the frame `play` decodes.
    pub fn start(ffmpeg: &str, play: &Play, levels: Vec<[u32; 2]>) -> Result<Player, NoStart> {
        let [w, h] = play.size;
        let mut child = Command::new(ffmpeg)
            .args(video_args(play))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| NoStart::Failed(Failure::Final(missing(ffmpeg, &e))))?;
        let said = last_line(child.stderr.take().expect("piped"));
        let file = match &play.input {
            Input::File(path) => Some(path.clone()),
            Input::Stream(_) => None,
        };
        let from_file = file.is_some();
        let mut first = vec![0; (w * h * 3) as usize];
        let read = child.stdout.as_mut().map(|out| out.read_exact(&mut first));
        if !matches!(read, Some(Ok(()))) {
            drop(child.stdout.take());
            let why = failure(&mut child, said);
            if why.is_none() && from_file && play.start > 0.0 {
                return Err(NoStart::Over);
            }
            log::warn!(
                "frames: {}",
                why.as_deref().unwrap_or("ffmpeg gave no picture")
            );
            let why = Failure::Passing("La vidéo ne se lit pas".into());
            return Err(NoStart::Failed(why));
        }
        let control = Arc::new(Control::default());
        let (sender, frames) = mpsc::sync_channel(2);
        let thread_control = control.clone();
        let fps = play.fps.max(1);
        std::thread::Builder::new()
            .name("frames video".into())
            .spawn(move || {
                let size = [w, h];
                run_video(
                    &mut child,
                    first,
                    size,
                    fps,
                    &levels,
                    &thread_control,
                    &sender,
                    file,
                );
                let _ = thread_control.ended.set(failure(&mut child, said));
            })
            .map_err(|e| {
                let why = format!("pas de fil pour la vidéo : {e}");
                NoStart::Failed(Failure::Passing(why))
            })?;
        Ok(Player {
            frames,
            control,
            start_ms: (play.start.max(0.0) * 1000.0) as u64,
            file: from_file,
        })
    }

    /// The latest frame since last time.
    pub fn latest(&self) -> Option<Frame> {
        self.frames.try_iter().last()
    }

    /// Where the video is, in milliseconds from its start.
    pub fn position(&self) -> u64 {
        self.start_ms + self.control.shown_ms.load(Ordering::Relaxed)
    }

    /// Once its last frame went: how `ffmpeg` failed, if it did.
    pub fn ended(&self) -> Option<Option<&str>> {
        self.control.ended.get().map(Option::as_deref)
    }

    /// How long it played, in milliseconds.
    pub fn played(&self) -> u64 {
        self.control.shown_ms.load(Ordering::Relaxed)
    }

    pub fn reads_file(&self) -> bool {
        self.file
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.control.stop.store(true, Ordering::Relaxed);
    }
}

/// Reads the frames and hands each out at its time, in every size asked;
/// `file`, where they come from, stays marked as used.
#[allow(clippy::too_many_arguments)]
fn run_video(
    child: &mut Child,
    first: Vec<u8>,
    [w, h]: [u32; 2],
    fps: u32,
    levels: &[[u32; 2]],
    control: &Control,
    sender: &SyncSender<Frame>,
    file: Option<PathBuf>,
) {
    let step = Duration::from_secs(1) / fps;
    let mut rgb = first;
    let mut due = Instant::now();
    let mut shown = 0u64;
    let mut touched = Instant::now();
    while !control.stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        if due > now {
            std::thread::sleep((due - now).min(Duration::from_millis(20)));
            continue;
        }
        let image = Image::from_rgb(w, h, &rgb);
        let frame: Frame = levels
            .iter()
            .map(|&[lw, lh]| {
                let sized = picture::scale(&image, lw, lh);
                picture::encode_frame(&sized, MAX_FRAME).unwrap_or_default()
            })
            .collect();
        // A server that doesn't keep up misses frames, not time.
        let _ = sender.try_send(frame);
        shown += 1;
        control
            .shown_ms
            .store(shown * 1000 / u64::from(fps), Ordering::Relaxed);
        due += step;
        if let Some(path) = &file
            && touched.elapsed() >= TOUCH
        {
            touched = Instant::now();
            if let Ok(file) = std::fs::File::options().append(true).open(path) {
                let _ = file.set_modified(SystemTime::now());
            }
        }
        let Some(out) = child.stdout.as_mut() else {
            break;
        };
        if out.read_exact(&mut rgb).is_err() {
            return;
        }
    }
    let _ = child.kill();
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn at<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        let i = args.iter().position(|a| a == flag)?;
        args.get(i + 1).map(String::as_str)
    }

    #[test]
    fn a_picture_is_read_from_its_file_alone() {
        let args = picture_args(Path::new("/srv/frames/cache/ab.bin"), 512);
        assert_eq!(at(&args, "-protocol_whitelist"), Some("file"));
        assert_eq!(at(&args, "-i"), Some("/srv/frames/cache/ab.bin"));
        assert_eq!(at(&args, "-frames:v"), Some("2"));
        assert!(at(&args, "-vf").unwrap().contains("min(512,iw)"));
        assert_eq!(args.last().unwrap(), "pipe:1");
    }

    #[test]
    fn a_video_seeks_before_its_input_and_fits_the_screen() {
        let play = Play {
            input: Input::File("/srv/v.bin".into()),
            start: 90.5,
            size: [384, 216],
            fps: 10,
            max_seconds: 3600,
            repeat: false,
        };
        let args = video_args(&play);
        let index = |a: &str| args.iter().position(|x| x == a).unwrap();
        assert!(index("-ss") < index("-i"));
        assert_eq!(at(&args, "-ss"), Some("90.500"));
        assert_eq!(at(&args, "-protocol_whitelist"), Some("file"));
        assert!(
            at(&args, "-vf")
                .unwrap()
                .starts_with("fps=10,scale=384:216")
        );
        assert!(!args.contains(&"-stream_loop".to_owned()));
        // A GIF loops; a YouTube stream may be read over the network only.
        let gif = Play {
            repeat: true,
            start: 0.0,
            ..play.clone()
        };
        let args = video_args(&gif);
        assert_eq!(at(&args, "-stream_loop"), Some("-1"));
        assert!(!args.contains(&"-ss".to_owned()));
        let tube = Play {
            input: Input::Stream("https://rr1.googlevideo.com/v".into()),
            ..play
        };
        let args = video_args(&tube);
        assert_eq!(
            at(&args, "-protocol_whitelist"),
            Some("https,tls,tcp,http,crypto")
        );
        assert!(!at(&args, "-protocol_whitelist").unwrap().contains("file"));
        assert_eq!(at(&args, "-reconnect"), Some("1"));
    }

    #[test]
    fn what_ffmpeg_says_of_a_file_is_read() {
        let said = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'x.bin':
  Duration: 00:03:12.48, start: 0.000000, bitrate: 1205 kb/s
  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 1072 kb/s, 25 fps
  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 44100 Hz, stereo, fltp, 128 kb/s
At least one output file must be specified";
        let probe = read_probe(said);
        assert_eq!(probe.duration_ms, 192_480);
        assert!(probe.sound && probe.picture);
        assert_eq!(probe.size, [1920, 1080]);
        let silent =
            read_probe("  Duration: N/A\n  Stream #0:0: Video: gif, bgra, 320x240, 10 fps");
        assert_eq!(silent.duration_ms, 0);
        assert!(!silent.sound);
        assert_eq!(silent.size, [320, 240]);
    }

    #[test]
    fn yt_dlp_says_how_long_and_where() {
        let said = "212\nA film\nhttps://rr3---sn.googlevideo.com/videoplayback?a=1\n";
        let found = Found {
            duration_ms: 212_000,
            title: "A film".into(),
            stream: "https://rr3---sn.googlevideo.com/videoplayback?a=1".into(),
        };
        assert_eq!(read_found(said), Some(found));
        let live = read_found("NA\nA live\nhttps://x.example/v\n").unwrap();
        assert_eq!(live.duration_ms, 0);
        assert_eq!(read_found("212\nA film\n"), None);
        let args = find_args("https://youtu.be/x");
        assert_eq!(args[args.len() - 2..], ["--", "https://youtu.be/x"]);
        assert!(args.contains(&"--no-playlist".to_owned()));
    }

    /// A stand-in for a program, the shell script `text`.
    /// Written by a child `sh`: a file this process had open for writing
    /// could leak into another test's fork, and running it would then fail
    /// with "Text file busy".
    pub fn script(name: &str, text: &str) -> String {
        let dir = std::env::temp_dir().join(format!("frames-ffmpeg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let written = std::process::Command::new("sh")
            .args([
                "-c",
                "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"",
                "sh",
            ])
            .arg(text)
            .arg(&path)
            .status()
            .unwrap();
        assert!(written.success());
        path.display().to_string()
    }

    /// A stand-in for `ffmpeg` that writes `frames` black frames of 4 x 2.
    fn fake_ffmpeg(name: &str, frames: usize) -> String {
        let bytes = frames * 4 * 2 * 3;
        script(name, &format!("#!/bin/sh\nhead -c {bytes} /dev/zero\n"))
    }

    #[test]
    fn a_video_s_position_follows_the_frames_shown() {
        let ffmpeg = fake_ffmpeg("ten", 10);
        let play = Play {
            input: Input::File("/srv/v.bin".into()),
            start: 60.0,
            size: [4, 2],
            fps: 20,
            max_seconds: 60,
            repeat: false,
        };
        let player = Player::start(&ffmpeg, &play, vec![[4, 2], [2, 1]]).unwrap();
        assert!(player.position() >= 60_000, "from where it started");
        let since = Instant::now();
        let mut frames = 0;
        while player.ended().is_none() && since.elapsed() < Duration::from_secs(5) {
            if let Some(frame) = player.latest() {
                assert_eq!(frame.len(), 2, "in both sizes");
                assert_eq!(picture::decode_frame(&frame[1]).map(|f| f.width), Some(2));
                frames += 1;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(player.ended(), Some(None), "ffmpeg went well");
        // 10 frames at 20 a second: half a second on, and it took as long.
        assert_eq!(player.position(), 60_500);
        assert!(since.elapsed() >= Duration::from_millis(400));
        assert!(frames >= 5, "handed out as they came, {frames}");
    }

    #[test]
    fn a_video_that_gives_nothing_fails_to_start() {
        let ffmpeg = fake_ffmpeg("none", 0);
        let play = Play {
            input: Input::File("/srv/v.bin".into()),
            start: 0.0,
            size: [4, 2],
            fps: 10,
            max_seconds: 60,
            repeat: false,
        };
        let failed = Player::start(&ffmpeg, &play, vec![[4, 2]]);
        let why = Failure::Passing("La vidéo ne se lit pas".into());
        assert_eq!(failed.err().unwrap(), NoStart::Failed(why));
    }

    #[test]
    fn a_video_gone_is_told_from_a_refusal_that_may_pass() {
        let last = |why: &str| Failure::Final(why.into());
        for (said, why) in [
            (
                "Private video. Sign in if you've been granted access",
                "Vidéo privée",
            ),
            (
                "Video unavailable. This video has been removed by the uploader",
                "Vidéo supprimée ou introuvable",
            ),
            (
                "This video is unavailable",
                "Vidéo supprimée ou introuvable",
            ),
            ("Video unavailable", "Vidéo supprimée ou introuvable"),
            (
                "Sign in to confirm your age. This video may be inappropriate",
                "Vidéo réservée aux adultes",
            ),
            (
                "The uploader has not made this video available in your country",
                "Vidéo bloquée dans ce pays",
            ),
        ] {
            let said = format!("ERROR: [youtube] dQw4w9WgXcQ: {said}");
            assert_eq!(refusal(&said), last(why), "{said}");
        }
        for said in [
            "ERROR: [youtube] x: Video unavailable. This content isn't available, try again later",
            "ERROR: [youtube] x: Sign in to confirm you’re not a bot",
            "ERROR: unable to download video data: HTTP Error 403: Forbidden",
            "ERROR: Unable to download API page: The read operation timed out",
            "",
        ] {
            assert!(matches!(refusal(said), Failure::Passing(_)), "{said}");
        }
    }

    #[test]
    fn youtube_refusing_then_answering_is_found() {
        let answer = "printf '95.5\\nA film\\nhttps://a.example/v\\n'";
        let yes = script("yt-dlp-yes", &format!("#!/bin/sh\n{answer}\n"));
        let no = script(
            "yt-dlp-no",
            "#!/bin/sh\necho 'ERROR: [youtube] x: Private video' >&2\nexit 1\n",
        );
        let tools = |yt_dlp| Tools {
            ffmpeg: "ffmpeg".into(),
            yt_dlp,
        };
        let found = find(&tools(yes), "https://youtu.be/x").unwrap();
        assert_eq!(
            (found.duration_ms, found.title.as_str()),
            (95_500, "A film")
        );
        let why = Failure::Final("Vidéo privée".into());
        assert_eq!(find(&tools(no), "https://youtu.be/x"), Err(why));
    }

    #[test]
    fn a_missing_program_says_so() {
        let tools = Tools {
            ffmpeg: "/nowhere/ffmpeg".into(),
            yt_dlp: "/nowhere/yt-dlp".into(),
        };
        let path = Path::new("/nowhere/x.png");
        assert_eq!(
            picture(&tools, path, 64).unwrap_err(),
            "ffmpeg n'est pas installé sur le serveur"
        );
        assert_eq!(
            find(&tools, "https://youtu.be/x").unwrap_err(),
            Failure::Final("yt-dlp n'est pas installé sur le serveur".into())
        );
    }
}
