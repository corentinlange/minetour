//! The picture of a YouTube video, for the phone's player (its sound is
//! the voice server's music): `yt-dlp` finds a small video stream (or the
//! voice server's cache has it on disk), `ffmpeg` decodes it into frames of
//! [`video::TUBE`] at [`video::TUBE_FPS`], read up to [`PRELOAD`] ahead, and
//! a thread hands them out on time, numbered. Players show each frame
//! [`video::TUBE_DELAY`] after it comes, to smooth the network out: the
//! sound starts that much after the picture. Server side only.
use crate::png::Image;
use crate::video;
use std::io::Read;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long `yt-dlp` may take to find the stream.
const FIND_TIME: Duration = Duration::from_secs(30);
/// The longest video, as the music's.
const MAX_SECONDS: u32 = 15 * 60;
/// Frames decoded ahead, should YouTube slow down: 5 s.
pub const PRELOAD: usize = 50;
/// Frames waiting for the server's tick, at most.
const WAITING: usize = 64;

type Sound = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct Control {
    started: AtomicBool,
    paused: AtomicBool,
    stop: AtomicBool,
    /// What starts the sound, [`video::TUBE_DELAY`] after the first frame.
    sound: Mutex<Option<Sound>>,
}

/// A video on its way. Dropping it stops it.
pub struct Tube {
    frames: Receiver<(u32, Vec<u8>)>,
    control: Arc<Control>,
}

impl Tube {
    /// Finds the video of `url` and decodes its first frame, waiting for
    /// `yt-dlp` (seconds): call it off the server's tick. Frames come once
    /// [`Tube::start`] is called.
    pub fn open(yt_dlp: &str, ffmpeg: &str, url: &str) -> Result<Tube, String> {
        let since = Instant::now();
        let stream = find_stream(yt_dlp, url)?;
        log::info!(
            "smartphone: video stream found in {:.1} s",
            since.elapsed().as_secs_f32()
        );
        Tube::decode(ffmpeg, &stream, false, since)
    }

    /// As [`Tube::open`], from a video file on the server's disk.
    pub fn open_file(ffmpeg: &str, path: &Path) -> Result<Tube, String> {
        Tube::decode(ffmpeg, &path.display().to_string(), true, Instant::now())
    }

    /// `ffmpeg` decoding `input`: a file (only that file is read) or an
    /// address.
    fn decode(ffmpeg: &str, input: &str, file: bool, since: Instant) -> Result<Tube, String> {
        let (w, h) = video::TUBE;
        let filter = format!(
            "fps={},scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2",
            video::TUBE_FPS
        );
        let mut command = Command::new(ffmpeg);
        command.args(["-loglevel", "error", "-nostdin"]);
        if file {
            command.args(["-protocol_whitelist", "file"]);
        }
        let mut child = command
            .args(["-i", input])
            .args(["-t", &MAX_SECONDS.to_string(), "-an", "-vf", &filter])
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("ffmpeg ne démarre pas : {e}"))?;
        let mut first = vec![0; (w * h * 3) as usize];
        let Some(mut stdout) = child.stdout.take() else {
            end(&mut child);
            return Err("ffmpeg ne répond pas".into());
        };
        if stdout.read_exact(&mut first).is_err() {
            end(&mut child);
            return Err("la vidéo ne se lit pas".into());
        }
        log::info!(
            "smartphone: first video frame decoded after {:.1} s",
            since.elapsed().as_secs_f32()
        );
        let control = Arc::new(Control::default());
        let (sender, frames) = mpsc::sync_channel(WAITING);
        let (preloaded, ready) = mpsc::sync_channel(PRELOAD);
        let _ = preloaded.send(encode(&first));
        std::thread::Builder::new()
            .name("smartphone video decode".into())
            .spawn(move || preload(stdout, &preloaded))
            .map_err(|e| format!("pas de thread pour la vidéo : {e}"))?;
        let thread_control = control.clone();
        std::thread::Builder::new()
            .name("smartphone video".into())
            .spawn(move || run(child, &ready, &thread_control, &sender))
            .map_err(|e| format!("pas de thread pour la vidéo : {e}"))?;
        Ok(Tube { frames, control })
    }

    /// The first frame goes now, the others on time from it; `sound` is
    /// called [`video::TUBE_DELAY`] later, as players show the frames that
    /// much late.
    pub fn start(&self, sound: impl FnOnce() + Send + 'static) {
        *self.control.sound.lock().unwrap() = Some(Box::new(sound));
        self.control.started.store(true, Ordering::Relaxed);
    }

    pub fn pause(&self, paused: bool) {
        self.control.paused.store(paused, Ordering::Relaxed);
    }

    /// The frames due since last time, with their numbers.
    pub fn ready(&self) -> Vec<(u32, Vec<u8>)> {
        self.frames.try_iter().collect()
    }
}

impl Drop for Tube {
    fn drop(&mut self) {
        self.control.stop.store(true, Ordering::Relaxed);
    }
}

fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// A decoded frame, as sent: None when it won't fit.
fn encode(frame: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = video::TUBE;
    let image = Image {
        width: w,
        height: h,
        rgba: frame
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|[r, g, b]| [*r, *g, *b, 255])
            .collect(),
    };
    video::encode(&image, video::MAX_SENT)
}

/// Reads and encodes the frames ahead, as far as `preloaded` takes them,
/// until the video ends or nobody waits for them.
fn preload(mut stdout: ChildStdout, preloaded: &SyncSender<Option<Vec<u8>>>) {
    let (w, h) = video::TUBE;
    let mut frame = vec![0; (w * h * 3) as usize];
    while stdout.read_exact(&mut frame).is_ok() {
        if preloaded.send(encode(&frame)).is_err() {
            break;
        }
    }
}

/// The address of `url`'s smallest decent video stream.
fn find_stream(yt_dlp: &str, url: &str) -> Result<String, String> {
    let mut child = Command::new(yt_dlp)
        .args([
            "--no-cache-dir",
            "--no-playlist",
            "--no-warnings",
            "-g",
            "-f",
        ])
        .arg("bv*[height<=240]/wv*/b[height<=360]/b")
        .arg("--")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("yt-dlp ne démarre pas : {e}"))?;
    let deadline = Instant::now() + FIND_TIME;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("YouTube ne répond pas".into());
            }
        }
    }
    let mut out = String::new();
    if let Some(stdout) = child.stdout.as_mut() {
        let _ = stdout.read_to_string(&mut out);
    }
    out.lines()
        .map(str::trim)
        .find(|line| line.starts_with("http"))
        .map(str::to_owned)
        .ok_or_else(|| "pas de vidéo pour ce lien".into())
}

/// Sends each preloaded frame at its time, paused when asked, and starts
/// the sound when due.
fn run(
    mut child: Child,
    ready: &Receiver<Option<Vec<u8>>>,
    control: &Control,
    sender: &SyncSender<(u32, Vec<u8>)>,
) {
    let step = Duration::from_secs(1) / video::TUBE_FPS;
    let mut number = 0;
    let mut due: Option<Instant> = None;
    let mut sound_at: Option<Instant> = None;
    let mut frame = None;
    loop {
        if control.stop.load(Ordering::Relaxed) {
            break;
        }
        let waiting = !control.started.load(Ordering::Relaxed);
        if waiting || control.paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
            // Time paused doesn't count.
            let now = Instant::now();
            for at in [&mut due, &mut sound_at].into_iter().flatten() {
                *at = (*at).max(now);
            }
            continue;
        }
        let now = Instant::now();
        if sound_at.is_some_and(|at| at <= now)
            && let Some(sound) = control.sound.lock().unwrap().take()
        {
            sound();
        }
        if frame.is_none() {
            match ready.recv_timeout(Duration::from_millis(20)) {
                Ok(next) => frame = Some(next),
                Err(RecvTimeoutError::Timeout) => {
                    if due.is_some_and(|at| at + step < now) {
                        // Late: the next frame goes when it comes.
                        due = Some(now);
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        let at = *due.get_or_insert(now);
        if at > now {
            std::thread::sleep((at - now).min(Duration::from_millis(20)));
            continue;
        }
        if number == 0 {
            sound_at = Some(now + video::TUBE_DELAY);
        }
        if let Some(bytes) = frame.take().flatten() {
            if number == 0 {
                log::info!(
                    "smartphone: video's first frame goes, {} bytes",
                    bytes.len()
                );
            }
            // A server that doesn't keep up misses frames, not time.
            let _ = sender.try_send((number, bytes));
        }
        number += 1;
        due = Some(at + step);
    }
    // The video ended: the sound starts all the same, if it hasn't.
    if !control.stop.load(Ordering::Relaxed)
        && let Some(sound) = control.sound.lock().unwrap().take()
    {
        sound();
    }
    end(&mut child);
}
