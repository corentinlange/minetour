//! A disk cache of YouTube videos, for every mod that plays them: the first
//! time a video plays, its small video stream and its sound are downloaded
//! once (`yt-dlp`) into `media-cache/` beside `server.properties`, while it
//! plays from YouTube as usual; the next times, by anyone, they are read
//! from there: no wait for YouTube, and a file can seek.
//!
//! A video is known by its id (`dQw4w9WgXcQ`, [`video_id`]). Its files are
//! `<id>.video` (240 lines at most, no sound), `<id>.audio` and `<id>.txt`
//! (its length and title). They are written under other names and renamed
//! once whole: a file of those names is always complete. The cache keeps
//! at most `media_cache_mb` and forgets what wasn't played for
//! `media_cache_days`, the least lately played first; a video longer than
//! `media_cache_longest` seconds (or live) only streams.
//!
//! ```ignore
//! if let Some(id) = voice_server::cache::video_id(url) {
//!     match voice_server::cache::cached(&id) {
//!         Some(files) => { /* play files.video / files.audio */ }
//!         None => voice_server::cache::fetch(&id, &title, seconds),
//!     }
//! }
//! ```
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// The video stream kept: the smallest decent one, as the phone plays it.
pub const VIDEO_FORMAT: &str = "bv*[height<=240]/wv*/b[height<=360]/b";
pub const AUDIO_FORMAT: &str = "bestaudio/best";
/// The longest a download may take.
const FETCH_TIME: Duration = Duration::from_secs(15 * 60);
/// Downloads at once, at most.
const FETCHING_AT_ONCE: usize = 2;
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
            bytes: 2048 << 20,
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
/// live), or two others are on their way.
pub fn fetch(id: &str, title: &str, seconds: u32) {
    let (dir, limits, yt_dlp) = {
        let mut cache = CACHE.lock().unwrap();
        let Some(dir) = cache.dir.clone() else {
            return;
        };
        if seconds == 0
            || seconds > cache.limits.longest
            || video_id(&watch_url(id)).as_deref() != Some(id)
            || cache.fetching.contains(id)
            || cache.fetching.len() >= FETCHING_AT_ONCE
            || read(&dir, id).is_some()
        {
            return;
        }
        cache.fetching.insert(id.to_owned());
        (dir, cache.limits.clone(), cache.yt_dlp.clone())
    };
    let key = id.to_owned();
    let (id, title) = (id.to_owned(), title.to_owned());
    let spawned = std::thread::Builder::new()
        .name("voice_server-cache".into())
        .spawn(move || {
            let since = Instant::now();
            match download(&dir, &yt_dlp, &id, &title, seconds) {
                Ok(()) => log::info!(
                    "media cache: {id} kept in {:.0} s",
                    since.elapsed().as_secs_f32()
                ),
                Err(e) => log::warn!("media cache: {id} not kept: {e}"),
            }
            CACHE.lock().unwrap().fetching.remove(&id);
            clean(&dir, &limits, false);
        });
    if spawned.is_err() {
        CACHE.lock().unwrap().fetching.remove(&key);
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
/// What a stopped server left half written goes, then what is too old or
/// too much, on a thread.
pub fn attach(dir: PathBuf, limits: Limits, yt_dlp: String) {
    if let Err(e) = fs::create_dir_all(&dir) {
        log::warn!("media cache off: {}: {e}", dir.display());
        return;
    }
    {
        let mut cache = CACHE.lock().unwrap();
        cache.dir = Some(dir.clone());
        cache.limits = limits.clone();
        cache.yt_dlp = yt_dlp;
    }
    let _ = std::thread::Builder::new()
        .name("voice_server-cache".into())
        .spawn(move || clean(&dir, &limits, true));
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Cache {
    dir: Option<PathBuf>,
    limits: Limits,
    yt_dlp: String,
    fetching: HashSet<String>,
    /// Words searched for, and the video they found.
    searches: HashMap<String, String>,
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
fn download(dir: &Path, yt_dlp: &str, id: &str, title: &str, seconds: u32) -> Result<(), String> {
    let url = watch_url(id);
    let part = |kind: &str| dir.join(format!("{id}.{kind}.part"));
    let done = |kind: &str| dir.join(format!("{id}.{kind}"));
    let result = (|| {
        run(yt_dlp, VIDEO_FORMAT, &part("video"), &url)?;
        run(yt_dlp, AUDIO_FORMAT, &part("audio"), &url)?;
        let clean_title: String = title.chars().filter(|c| !c.is_control()).collect();
        fs::write(part("txt"), format!("{seconds}\t{clean_title}\n")).map_err(|e| e.to_string())?;
        for kind in ["video", "audio", "txt"] {
            fs::rename(part(kind), done(kind)).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    if result.is_err() {
        for kind in ["video", "audio", "txt"] {
            let _ = fs::remove_file(part(kind));
        }
    }
    result
}

/// `yt-dlp` sending the stream `format` of `url` into the file `to`.
fn run(yt_dlp: &str, format: &str, to: &Path, url: &str) -> Result<(), String> {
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
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{yt_dlp}: {e}"))?;
    let deadline = Instant::now() + FETCH_TIME;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() && fs::metadata(to).is_ok_and(|m| m.len() > 0) => {
                return Ok(());
            }
            Ok(Some(_)) => return Err(format!("yt-dlp failed ({format})")),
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

/// Removes, from `dir`, half-written files (at start only: later, they may
/// be on their way), files of no video, and the videos [`to_forget`] says.
fn clean(dir: &Path, limits: &Limits, starting: bool) {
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
        if kind.ends_with(".part") {
            if starting {
                let _ = fs::remove_file(file.path());
            }
            continue;
        }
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
        for kind in ["video", "audio", "txt"] {
            let _ = fs::remove_file(dir.join(format!("{id}.{kind}")));
        }
    }
}

/// The videos to forget: those not played for `limits.days`, then the
/// least lately played until the rest fits in `limits.bytes`.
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
        if total > limits.bytes {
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
        assert_eq!(to_forget(&[entry("huge", 101, 0)], &limits, now), ["huge"]);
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
        clean(&dir, &Limits::default(), true);
        assert!(!dir.join(format!("{id}.audio.part")).exists());
        assert!(dir.join(format!("{id}.audio")).exists());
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
