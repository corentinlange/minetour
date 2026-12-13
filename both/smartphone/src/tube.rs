//! The picture of a YouTube video, for the phone's player (its sound is
//! the voice server's music): `yt-dlp` finds a small video stream,
//! `ffmpeg` decodes it into frames of [`video::TUBE`] at [`video::TUBE_FPS`],
//! and a thread hands them out on time. Server side only.
use crate::png::Image;
use crate::video;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{Duration, Instant};

/// How long `yt-dlp` may take to find the stream.
const FIND_TIME: Duration = Duration::from_secs(30);
/// The longest video, as the music's.
const MAX_SECONDS: u32 = 15 * 60;

#[derive(Default)]
struct Control {
    started: AtomicBool,
    paused: AtomicBool,
    stop: AtomicBool,
}

/// A video on its way. Dropping it stops it.
pub struct Tube {
    frames: Receiver<Vec<u8>>,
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
        let (w, h) = video::TUBE;
        let filter = format!(
            "fps={},scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2",
            video::TUBE_FPS
        );
        let mut child = Command::new(ffmpeg)
            .args(["-loglevel", "error", "-nostdin", "-i", &stream])
            .args(["-t", &MAX_SECONDS.to_string(), "-an", "-vf", &filter])
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("ffmpeg ne démarre pas : {e}"))?;
        let mut first = vec![0; (w * h * 3) as usize];
        let read = child.stdout.as_mut().map(|out| out.read_exact(&mut first));
        if !matches!(read, Some(Ok(()))) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("la vidéo ne se lit pas".into());
        }
        log::info!(
            "smartphone: first video frame decoded after {:.1} s",
            since.elapsed().as_secs_f32()
        );
        let control = Arc::new(Control::default());
        let (sender, frames) = mpsc::sync_channel(4);
        let thread_control = control.clone();
        std::thread::Builder::new()
            .name("smartphone video".into())
            .spawn(move || run(child, first, &thread_control, &sender))
            .map_err(|e| format!("pas de thread pour la vidéo : {e}"))?;
        Ok(Tube { frames, control })
    }

    /// The first frame goes now, the others on time from it.
    pub fn start(&self) {
        self.control.started.store(true, Ordering::Relaxed);
    }

    pub fn pause(&self, paused: bool) {
        self.control.paused.store(paused, Ordering::Relaxed);
    }

    /// The latest frame since last time.
    pub fn latest(&self) -> Option<Vec<u8>> {
        self.frames.try_iter().last()
    }
}

impl Drop for Tube {
    fn drop(&mut self) {
        self.control.stop.store(true, Ordering::Relaxed);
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

/// Reads the frames and sends each at its time, paused when asked.
fn run(mut child: Child, first: Vec<u8>, control: &Control, sender: &SyncSender<Vec<u8>>) {
    let (w, h) = video::TUBE;
    let step = Duration::from_secs(1) / video::TUBE_FPS;
    let mut frame = first;
    let mut due: Option<Instant> = None;
    let mut sent = false;
    loop {
        if control.stop.load(Ordering::Relaxed) {
            break;
        }
        let waiting = !control.started.load(Ordering::Relaxed);
        if waiting || control.paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
            // Time paused doesn't count.
            if let Some(due) = &mut due {
                *due = (*due).max(Instant::now());
            }
            continue;
        }
        let now = Instant::now();
        let at = *due.get_or_insert(now);
        if at > now {
            std::thread::sleep((at - now).min(Duration::from_millis(20)));
            continue;
        }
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
        if let Some(bytes) = video::encode(&image, video::MAX_SENT) {
            if !sent {
                sent = true;
                log::info!(
                    "smartphone: video's first frame goes, {} bytes",
                    bytes.len()
                );
            }
            // A player that doesn't keep up misses frames, not time.
            let _ = sender.try_send(bytes);
        }
        due = Some(at + step);
        let Some(out) = child.stdout.as_mut() else {
            break;
        };
        if out.read_exact(&mut frame).is_err() {
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}
