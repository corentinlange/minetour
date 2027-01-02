//! A disk cache of YouTube videos, for every mod that plays them: the first
//! time a video plays, its small video stream and its sound are downloaded
//! once (`yt-dlp`) into `media-cache/` beside `server.properties`, while it
//! plays from YouTube as usual; the next times, by anyone, they are read
//! from there: no wait for YouTube, and a file can seek.
//!
//! A video is known by its id (`dQw4w9WgXcQ`, [`video_id`]). Its files are
//! `<id>.video` (240 lines at most, no sound), `<id>.audio` and `<id>.txt`
//! (its length and title). They are written under other names and renamed
//! once whole: a file of those names is always complete. Two download at
//! once, the others wait; one that fails is tried again later. The cache
//! keeps at most `media_cache_mb` and forgets what wasn't played for
//! `media_cache_days`, the least lately played first, never what plays; a
//! video longer than `media_cache_longest` seconds (or live) only streams,
//! unless a mod asks for it ([`fetch_up_to`]).
//!
//! ```ignore
//! if let Some(id) = voice_server::cache::video_id(url) {
//!     match voice_server::cache::cached(&id) {
//!         Some(files) => { /* play files.video / files.audio */ }
//!         None => voice_server::cache::fetch(&id, &title, seconds),
//!     }
//! }
//! ```
use crate::said::Said;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// The video stream kept: the smallest decent one, as the phone plays it.
pub const VIDEO_FORMAT: &str = "bv*[height<=240]/wv*/b[height<=360]/b";
pub const AUDIO_FORMAT: &str = "bestaudio/best";
/// The longest a download may take, past the video's own length.
const FETCH_TIME: Duration = Duration::from_secs(15 * 60);
/// Downloads at once, at most.
const FETCHING_AT_ONCE: usize = 2;
/// How long a failed download waits before each new try, in seconds.
const RETRY_WAITS: [u64; 3] = [30, 120, 600];
/// How long a video that failed every try is left alone.
const GIVEN_UP: Duration = Duration::from_secs(30 * 60);
/// A video played this lately (seconds) may still play: it stays.
const IN_USE: u64 = 15 * 60;
/// Searches remembered, at most.
const SEARCHES: usize = 1000;

/// How much the cache keeps.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub bytes: u64,
    pub days: u32,
    /// The longest video kept, in seconds.
    pub longest: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            bytes: 8192 << 20,
            days: 30,
            longest: 20 * 60,
        }
    }
}

/// A video in the cache: its files (the video may be missing: some have
/// none), its title and length.
#[derive(Clone, Debug, PartialEq)]
pub struct Cached {
    pub video: Option<PathBuf>,
    pub audio: PathBuf,
    pub title: String,
    pub seconds: u32,
}

/// The id of the YouTube video `url` is: `youtu.be/<id>`,
/// `youtube.com/watch?v=<id>` (`m.`, `music.`), `/shorts/<id>`,
/// `/embed/<id>`, `/live/<id>`. None for anything else.
pub fn video_id(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.strip_prefix("www.").unwrap_or(host);
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let path = path.split('#').next().unwrap_or_default();
    let id = match host {
        "youtu.be" => path.split('/').next()?,
        "youtube.com" | "m.youtube.com" | "music.youtube.com" => {
            match path.split('/').collect::<Vec<_>>().as_slice() {
                ["watch"] => query
                    .split(['&', '#'])
                    .find_map(|pair| pair.strip_prefix("v="))?,
                ["shorts" | "embed" | "live", id, ..] => id,
                _ => return None,
            }
        }
        _ => return None,
    };
    let ok = id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then(|| id.to_owned())
}

/// The video `id` if the cache has it whole; it counts as played now.
pub fn cached(id: &str) -> Option<Cached> {
    let dir = CACHE.lock().unwrap().dir.clone()?;
    let found = read(&dir, id)?;
    touch(&found.audio);
    if let Some(video) = &found.video {
        touch(video);
    }
    Some(found)
}

/// Downloads the video `id` into the cache, on a thread of its own, unless
/// it is there, on its way, too long (`seconds` past the limit, or 0 for a
/// live), or failed every try lately.
pub fn fetch(id: &str, title: &str, seconds: u32) {
    fetch_up_to(id, title, seconds, 0);
}

/// As [`fetch`], for a video up to `longest` seconds when that is more than
/// the cache's own limit: a film on a screen.
pub fn fetch_up_to(id: &str, title: &str, seconds: u32, longest: u32) {
    let mut cache = CACHE.lock().unwrap();
    let Some(dir) = cache.dir.clone() else {
        return;
    };
    cache.gave_up.retain(|_, at| at.elapsed() < GIVEN_UP);
    if seconds == 0
        || seconds > cache.limits.longest.max(longest)
        || video_id(&watch_url(id)).as_deref() != Some(id)
        || cache.fetching.contains(id)
        || cache.gave_up.contains_key(id)
        || read(&dir, id).is_some()
    {
        return;
    }
    cache.fetching.insert(id.to_owned());
    cache.waiting.push_back(Wanted {
        id: id.to_owned(),
        title: title.to_owned(),
        seconds,
        tries: 0,
        after: Instant::now(),
    });
    if cache.workers < FETCHING_AT_ONCE {
        let spawned = std::thread::Builder::new()
            .name("voice_server-cache".into())
            .spawn(work);
        match spawned {
            Ok(_) => cache.workers += 1,
            Err(e) => log::warn!("media cache: no thread: {e}"),
        }
    }
}

/// Downloads what waits, one video after the other, until nothing does.
fn work() {
    loop {
        let mut cache = CACHE.lock().unwrap();
        let now = Instant::now();
        let next = cache.waiting.iter().position(|w| w.after <= now);
        let (Some(mut wanted), Some(dir)) = (
            next.and_then(|i| cache.waiting.remove(i)),
            cache.dir.clone(),
        ) else {
            if cache.waiting.is_empty() {
                cache.workers -= 1;
                return;
            }
            drop(cache);
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        let (limits, yt_dlp) = (cache.limits.clone(), cache.yt_dlp.clone());
        drop(cache);
        let id = wanted.id.clone();
        let got = download(&dir, &yt_dlp, &id, &wanted.title, wanted.seconds);
        let mut cache = CACHE.lock().unwrap();
        match got {
            Ok(()) => {
                log::info!(
                    "media cache: {id} kept in {:.0} s",
                    now.elapsed().as_secs_f32()
                );
                cache.fetching.remove(&id);
            }
            Err(e) => match RETRY_WAITS.get(wanted.tries) {
                Some(&wait) => {
                    log::warn!("media cache: {id} not kept: {e}; again in {wait} s");
                    wanted.tries += 1;
                    wanted.after = Instant::now() + Duration::from_secs(wait);
                    cache.waiting.push_back(wanted);
                }
                None => {
                    log::warn!("media cache: {id} given up: {e}");
                    cache.fetching.remove(&id);
                    cache.gave_up.insert(id, Instant::now());
                }
            },
        }
        drop(cache);
        clean(&dir, &limits);
    }
}

/// Forgets the video `id`, and that it failed: it may be downloaded again.
pub fn forget(id: &str) {
    let mut cache = CACHE.lock().unwrap();
    cache.gave_up.remove(id);
    if let Some(dir) = cache.dir.clone()
        && video_id(&watch_url(id)).as_deref() == Some(id)
    {
        remove(&dir, id);
    }
}

/// Removes `id`'s files, first the text that says they are there.
fn remove(dir: &Path, id: &str) {
    for kind in ["txt", "video", "audio"] {
        let _ = fs::remove_file(dir.join(format!("{id}.{kind}")));
    }
}

/// The video words found last time, if they were searched for before
/// (since the server started).
pub fn searched(words: &str) -> Option<String> {
    let searches = &CACHE.lock().unwrap().searches;
    searches.get(&search_key(words)).cloned()
}

/// Searching for `words` found the video `id`.
pub fn found(words: &str, id: &str) {
    let mut cache = CACHE.lock().unwrap();
    if cache.searches.len() >= SEARCHES {
        cache.searches.clear();
    }
    cache.searches.insert(search_key(words), id.to_owned());
}

/// Searches alike: the same words, whatever their case and spaces.
fn search_key(words: &str) -> String {
    let words = words.to_lowercase();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The address of the video `id`.
pub fn watch_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// The cache is in `dir` (made if needed), its downloads by `yt_dlp`.
/// What a stopped server left half written goes first, before any download
/// may start, then what is too old or too much, on a thread.
pub fn attach(dir: PathBuf, limits: Limits, yt_dlp: String) {
    if let Err(e) = fs::create_dir_all(&dir) {
        log::warn!("media cache off: {}: {e}", dir.display());
        return;
    }
    remove_unfinished(&dir);
    {
        let mut cache = CACHE.lock().unwrap();
        cache.dir = Some(dir.clone());
        cache.limits = limits.clone();
        cache.yt_dlp = yt_dlp;
    }
    let _ = std::thread::Builder::new()
        .name("voice_server-cache".into())
        .spawn(move || clean(&dir, &limits));
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Cache {
    dir: Option<PathBuf>,
    limits: Limits,
    yt_dlp: String,
    /// The videos on their way, or waiting for it.
    fetching: HashSet<String>,
    waiting: VecDeque<Wanted>,
    /// Threads downloading.
    workers: usize,
    /// The videos that failed every try, and when.
    gave_up: HashMap<String, Instant>,
    /// Words searched for, and the video they found.
    searches: HashMap<String, String>,
}

/// A video to download.
struct Wanted {
    id: String,
    title: String,
    seconds: u32,
    tries: usize,
    /// Not before.
    after: Instant,
}

/// The video `id` in `dir`, when its sound and its length are there.
fn read(dir: &Path, id: &str) -> Option<Cached> {
    let audio = dir.join(format!("{id}.audio"));
    let text = fs::read_to_string(dir.join(format!("{id}.txt"))).ok()?;
    if !audio.is_file() {
        return None;
    }
    let (seconds, title) = text.trim_end().split_once('\t')?;
    let video = dir.join(format!("{id}.video"));
    Some(Cached {
        video: video.is_file().then_some(video),
        audio,
        title: title.to_owned(),
        seconds: seconds.parse().ok()?,
    })
}

/// Played now: its date is the last time it was played.
fn touch(path: &Path) {
    if let Ok(file) = fs::File::options().append(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// Downloads `id`'s video and sound, each to a name of its own that
/// becomes its own once whole; the text last, as it says they are there.
/// One that came whole in an earlier try isn't downloaded again.
fn download(dir: &Path, yt_dlp: &str, id: &str, title: &str, seconds: u32) -> Result<(), String> {
    let url = watch_url(id);
    let limit = FETCH_TIME + Duration::from_secs(seconds.into());
    let keep = |kind: &str, write: &dyn Fn(&Path) -> Result<(), String>| {
        let (part, done) = (format!("{id}.{kind}.part"), format!("{id}.{kind}"));
        let part = dir.join(part);
        write(&part)
            .and_then(|()| fs::rename(&part, dir.join(done)).map_err(|e| e.to_string()))
            .inspect_err(|_| {
                let _ = fs::remove_file(&part);
            })
    };
    for (kind, format) in [("video", VIDEO_FORMAT), ("audio", AUDIO_FORMAT)] {
        if !dir.join(format!("{id}.{kind}")).is_file() {
            keep(kind, &|part| run(yt_dlp, format, part, &url, limit))?;
        }
    }
    let title: String = title.chars().filter(|c| !c.is_control()).collect();
    keep("txt", &|part| {
        fs::write(part, format!("{seconds}\t{title}\n")).map_err(|e| e.to_string())
    })
}

/// `yt-dlp` sending the stream `format` of `url` into the file `to`.
fn run(yt_dlp: &str, format: &str, to: &Path, url: &str, limit: Duration) -> Result<(), String> {
    let file = fs::File::create(to).map_err(|e| e.to_string())?;
    let mut child = Command::new(yt_dlp)
        .args([
            "--no-cache-dir",
            "--no-playlist",
            "--quiet",
            "--no-warnings",
            "-f",
            format,
            "-o",
            "-",
            "--",
            url,
        ])
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{yt_dlp}: {e}"))?;
    let said = Said::listen(child.stderr.take(), |_| {});
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() && fs::metadata(to).is_ok_and(|m| m.len() > 0) => {
                return Ok(());
            }
            Ok(Some(status)) => return Err(format!("yt-dlp: {}", said.why(status))),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(200)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("too long".into());
            }
        }
    }
}

/// A cached video's files in all: bytes, and when last played (seconds
/// since 1970).
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    id: String,
    bytes: u64,
    played: u64,
}

/// Removes, from `dir`, the half-written files.
fn remove_unfinished(dir: &Path) {
    for file in fs::read_dir(dir).into_iter().flatten().flatten() {
        if file.file_name().to_string_lossy().ends_with(".part") {
            let _ = fs::remove_file(file.path());
        }
    }
}

/// Removes, from `dir`, the videos [`to_forget`] says. Half-written files
/// stay: they may be on their way.
fn clean(dir: &Path, limits: &Limits) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: HashMap<String, Entry> = HashMap::new();
    for file in read.flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        let Some((id, kind)) = name.split_once('.') else {
            continue;
        };
        let Ok(meta) = file.metadata() else {
            continue;
        };
        if !["video", "audio", "txt"].contains(&kind) {
            continue;
        }
        let played = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let entry = entries.entry(id.to_owned()).or_insert(Entry {
            id: id.to_owned(),
            bytes: 0,
            played: 0,
        });
        entry.bytes += meta.len();
        entry.played = entry.played.max(played);
    }
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let entries: Vec<Entry> = entries.into_values().collect();
    for id in to_forget(&entries, limits, now) {
        log::info!("media cache: {id} forgotten");
        remove(dir, &id);
    }
}

/// The videos to forget: those not played for `limits.days`, then the
/// least lately played until the rest fits in `limits.bytes`, but for those
/// that may be playing ([`IN_USE`]).
fn to_forget(entries: &[Entry], limits: &Limits, now: u64) -> Vec<String> {
    let oldest = now.saturating_sub(u64::from(limits.days) * 24 * 3600);
    let mut kept: Vec<&Entry> = entries.iter().filter(|e| e.played >= oldest).collect();
    let mut forget: Vec<String> = entries
        .iter()
        .filter(|e| e.played < oldest)
        .map(|e| e.id.clone())
        .collect();
    kept.sort_by_key(|e| std::cmp::Reverse(e.played));
    let mut total = 0;
    for entry in kept {
        total += entry.bytes;
        if total > limits.bytes && entry.played + IN_USE < now {
            forget.push(entry.id.clone());
        }
    }
    forget
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_is_known_by_its_id_whatever_its_link() {
        let id = Some("dQw4w9WgXcQ".to_owned());
        for url in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?feature=share&v=dQw4w9WgXcQ&t=42",
            "http://m.youtube.com/watch?v=dQw4w9WgXcQ#t=3",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RD",
            "https://youtu.be/dQw4w9WgXcQ?si=abc",
            " https://www.youtube.com/shorts/dQw4w9WgXcQ ",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "https://www.youtube.com/live/dQw4w9WgXcQ?feature=x",
            "youtu.be/dQw4w9WgXcQ",
        ] {
            assert_eq!(video_id(url), id, "{url}");
        }
        for url in [
            "https://example.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=../../etc/pa",
            "https://www.youtube.com/playlist?list=PL0123456789",
            "https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ",
            "daft punk",
        ] {
            assert_eq!(video_id(url), None, "{url}");
        }
        assert_eq!(video_id(&watch_url("dQw4w9WgXcQ")), id);
    }

    #[test]
    fn words_searched_again_find_the_same_video() {
        found("Daft Punk  One more time", "FGBhQbmPwH8");
        let id = Some("FGBhQbmPwH8".to_owned());
        assert_eq!(searched(" daft punk one MORE time"), id);
        assert_eq!(searched("daft punk"), None);
    }

    fn entry(id: &str, mb: u64, days_ago: u64) -> Entry {
        Entry {
            id: id.into(),
            bytes: mb << 20,
            played: 100 * 24 * 3600 - days_ago * 24 * 3600,
        }
    }

    #[test]
    fn the_least_lately_played_go_first_and_the_old_ones_go() {
        let limits = Limits {
            bytes: 100 << 20,
            days: 30,
            longest: 1200,
        };
        let now = 100 * 24 * 3600;
        let entries = [
            entry("new", 40, 0),
            entry("older", 40, 2),
            entry("oldest", 40, 5),
            entry("forgotten", 1, 31),
        ];
        let mut forget = to_forget(&entries, &limits, now);
        forget.sort();
        assert_eq!(forget, ["forgotten", "oldest"]);
        let fits = [entry("a", 50, 1), entry("b", 50, 2)];
        assert!(to_forget(&fits, &limits, now).is_empty());
        assert_eq!(to_forget(&[entry("huge", 101, 1)], &limits, now), ["huge"]);
        // What plays now stays, whatever it weighs.
        assert!(to_forget(&[entry("huge", 101, 0)], &limits, now).is_empty());
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("voice-cache-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_half_written_video_is_never_served_and_goes_at_start() {
        let dir = scratch("partial");
        let id = "dQw4w9WgXcQ";
        fs::write(dir.join(format!("{id}.audio.part")), b"half").unwrap();
        fs::write(dir.join(format!("{id}.txt.part")), "212\tRick\n").unwrap();
        assert_eq!(read(&dir, id), None);
        // The sound and the text whole: it plays, without a video.
        fs::write(dir.join(format!("{id}.audio")), b"sound").unwrap();
        assert_eq!(read(&dir, id), None, "no text yet");
        fs::write(dir.join(format!("{id}.txt")), "212\tRick Astley\n").unwrap();
        let found = read(&dir, id).unwrap();
        assert_eq!((found.title.as_str(), found.seconds), ("Rick Astley", 212));
        assert_eq!(found.video, None);
        clean(&dir, &Limits::default());
        assert!(dir.join(format!("{id}.audio.part")).exists(), "on its way");
        remove_unfinished(&dir);
        assert!(!dir.join(format!("{id}.audio.part")).exists());
        assert!(dir.join(format!("{id}.audio")).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    /// A stand-in for `yt-dlp` that fails its first `failures` runs, as
    /// YouTube refusing for a while. Written by a child `sh`: a file this
    /// process had open could leak into another test's fork, and running it
    /// would then fail with "Text file busy".
    fn unsteady(dir: &Path, failures: usize) -> String {
        let (path, runs) = (dir.join("yt-dlp"), dir.join("runs"));
        let script = format!(
            "#!/bin/sh\necho x >> '{0}'\n[ $(wc -l < '{0}') -gt {failures} ] && exec printf data\n\
             printf half\necho 'ERROR: HTTP Error 403: https://a.example/v?key=1' >&2\nexit 1\n",
            runs.display()
        );
        let written = Command::new("sh")
            .args([
                "-c",
                "printf '%s' \"$1\" > \"$2\" && chmod 755 \"$2\"",
                "sh",
            ])
            .arg(script)
            .arg(&path)
            .status()
            .unwrap();
        assert!(written.success());
        path.display().to_string()
    }

    #[test]
    fn a_failed_download_says_why_and_the_next_try_goes_on() {
        let (dir, tools) = (scratch("retry"), scratch("retry-tools"));
        let id = "dQw4w9WgXcQ";
        let yt_dlp = unsteady(&tools, 1);
        let why = download(&dir, &yt_dlp, id, "x", 10).unwrap_err();
        assert!(why.contains("HTTP Error 403"), "{why}");
        assert!(!why.contains("key=1"), "no whole address: {why}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "nothing half done");
        // The video came whole the time before: only the sound is fetched.
        fs::write(dir.join(format!("{id}.video")), b"whole").unwrap();
        assert_eq!(read(&dir, id), None, "not without its text");
        download(&dir, &yt_dlp, id, "x", 10).unwrap();
        assert_eq!(fs::read(dir.join(format!("{id}.video"))).unwrap(), b"whole");
        assert_eq!(fs::read(dir.join(format!("{id}.audio"))).unwrap(), b"data");
        assert!(read(&dir, id).is_some());
        remove(&dir, id);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&tools);
    }

    #[test]
    fn every_video_asked_for_is_fetched_even_long_ones() {
        let dir = scratch("queue");
        let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/yt-dlp");
        attach(dir.clone(), Limits::default(), fake.into());
        let ids: Vec<String> = (0..5).map(|i| format!("aaaaaaaaaa{i}")).collect();
        for id in &ids {
            fetch_up_to(id, "a film", 3 * 3600, 3 * 3600);
        }
        // Longer than the cache keeps by itself, and a live.
        fetch("bbbbbbbbbb0", "a film", 3 * 3600);
        fetch_up_to("bbbbbbbbbb1", "a live", 0, 3 * 3600);
        let since = Instant::now();
        while ids.iter().any(|id| cached(id).is_none()) {
            assert!(since.elapsed() < Duration::from_secs(20), "not all came");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(cached(&ids[4]).unwrap().seconds, 3 * 3600);
        assert!(cached("bbbbbbbbbb0").is_none() && cached("bbbbbbbbbb1").is_none());
        forget(&ids[4]);
        assert!(cached(&ids[4]).is_none());
        CACHE.lock().unwrap().dir = None;
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_download_is_whole_or_leaves_nothing() {
        let dir = scratch("download");
        let id = "dQw4w9WgXcQ";
        assert!(download(&dir, "/nowhere/yt-dlp", id, "x", 10).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        // The fake yt-dlp sends some bytes: both files and the text, no part.
        let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/yt-dlp");
        download(&dir, fake, id, "Rick\tAstley", 212).unwrap();
        let mut names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|f| f.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                format!("{id}.audio"),
                format!("{id}.txt"),
                format!("{id}.video")
            ]
        );
        let found = read(&dir, id).unwrap();
        assert_eq!((found.title.as_str(), found.seconds), ("RickAstley", 212));
        assert!(found.video.is_some());
        let _ = fs::remove_dir_all(&dir);
    }
}
