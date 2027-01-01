//! The server's slow work, on threads of its own so its tick never waits:
//! loading what a link points at (downloaded into the cache, or found on
//! YouTube), and starting a video.

use crate::address::{Refusal, Url};
use crate::cache::{self, Cache};
use crate::card;
use crate::config::Config;
use crate::decode::{self, Decoded, Input, NoStart, Play, Player};
use crate::display::{Media, MediaKind};
use crate::fetch::{self, Body, Curl, Failure, FileKind, System};
use crate::picture::{self, PICTURE_SIDE};
use crate::voice;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Threads loading links: two links load at once, the others wait.
const LOADERS: usize = 2;

/// Names what a display shows: its link, and how many times it was loaded
/// again. Never 0, which is "nothing".
pub fn media_id(url: &str, reload: u32) -> u64 {
    let id = cache::hash(url) ^ u64::from(reload).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    id.max(1)
}

/// What a link gave, kept by the server for as long as it is shown.
#[derive(Clone, Debug)]
pub enum Content {
    /// A still picture, packed to travel ([`picture::pack`]).
    Picture(Arc<Vec<u8>>),
    Video(Video),
}

/// Where a video's picture and sound come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Video {
    /// A file in the cache; `repeat` for an animated picture.
    File { path: PathBuf, repeat: bool },
    /// A YouTube video, by its link.
    YouTube(String),
}

/// What a load gives: what to tell clients, and what the server keeps.
pub struct Loaded {
    pub media: Media,
    /// What was found, or why nothing was.
    pub content: Result<Content, Failure>,
}

/// A link to load, for a display.
pub struct Request {
    pub key: (String, [i32; 3]),
    pub id: u64,
    pub url: String,
}

/// Loads links on [`LOADERS`] threads; [`Loader::done`] hands back what
/// they found.
pub struct Loader {
    requests: Sender<Request>,
    answers: Receiver<(Request, Loaded)>,
}

impl Loader {
    pub fn start(config: Config, cache: Arc<Cache>) -> Loader {
        let (requests, queue) = mpsc::channel::<Request>();
        let (answer, answers) = mpsc::channel();
        let queue = Arc::new(Mutex::new(queue));
        for i in 0..LOADERS {
            let (queue, answer) = (queue.clone(), answer.clone());
            let (config, cache) = (config.clone(), cache.clone());
            let spawned = std::thread::Builder::new()
                .name(format!("frames loader {i}"))
                .spawn(move || {
                    loop {
                        let request = match queue.lock().unwrap().recv() {
                            Ok(r) => r,
                            Err(_) => return,
                        };
                        let loaded = load(&config, &cache, &request);
                        if answer.send((request, loaded)).is_err() {
                            return;
                        }
                    }
                });
            if let Err(e) = spawned {
                log::warn!("frames: no thread to load links: {e}");
            }
        }
        Loader { requests, answers }
    }

    pub fn ask(&self, request: Request) {
        let _ = self.requests.send(request);
    }

    pub fn done(&self) -> Vec<(Request, Loaded)> {
        self.answers.try_iter().collect()
    }
}

fn failed(id: u64, why: Failure) -> Loaded {
    Loaded {
        media: Media {
            id,
            status: why.message(),
            ..Media::default()
        },
        // Without a network, no site is known.
        content: Err(match why {
            Failure::Refused(r @ Refusal::Unknown) => Failure::Passing(r.message().into()),
            why => why,
        }),
    }
}

/// Loads `request`'s link: never fails, a failure is said in the status.
fn load(config: &Config, cache: &Cache, request: &Request) -> Loaded {
    if let Some(name) = request.url.strip_prefix(card::SCHEME) {
        let Some(image) = card::card(name) else {
            return failed(request.id, Failure::Final("Pas de mire de ce nom".into()));
        };
        let media = Media {
            id: request.id,
            kind: MediaKind::Picture,
            size: [image.width as u16, image.height as u16],
            ..Media::default()
        };
        let content = Content::Picture(Arc::new(picture::pack(&image)));
        return Loaded {
            media,
            content: Ok(content),
        };
    }
    let url = match Url::parse(&request.url) {
        Ok(url) => url,
        Err(refusal) => return failed(request.id, Failure::Refused(refusal)),
    };
    let result = if url.is_youtube() {
        youtube(config, &url.text())
    } else {
        fetched(config, cache, &url)
    };
    match result {
        Ok((mut media, content)) => {
            media.id = request.id;
            Loaded {
                media,
                content: Ok(content),
            }
        }
        Err(why) => {
            log::info!("frames: {} : {}", url.text(), why.message());
            failed(request.id, why)
        }
    }
}

/// A YouTube video, from the voice server's cache or found on YouTube, and
/// then on its way to the cache.
fn youtube(config: &Config, url: &str) -> Result<(Media, Content), Failure> {
    let duration = match voice::cached(url) {
        Some((_, duration)) => duration,
        None => {
            let found = decode::find(&config.tools(), url)?;
            let seconds = (found.duration_ms / 1000) as u32;
            voice::keep(url, &found.title, seconds, config.video_minutes * 60);
            found.duration_ms
        }
    };
    let media = Media {
        kind: MediaKind::Video,
        size: [16, 9],
        duration,
        sound: true,
        ..Media::default()
    };
    Ok((media, Content::Video(Video::YouTube(url.to_owned()))))
}

/// The link's file, from the cache or downloaded into it.
fn fetched(config: &Config, cache: &Cache, url: &Url) -> Result<(Media, Content), Failure> {
    let text = url.text();
    let disk = |e: std::io::Error| Failure::Passing(e.to_string());
    let last = |why: &str| Failure::Final(why.into());
    let _alone = cache.alone(&text);
    let path = match cache.get(&text) {
        Some(path) => path,
        None => {
            let partial = cache.partial(&text).map_err(disk)?;
            let mut body = Body::create(&partial, config.limits()).map_err(disk)?;
            let mut curl = Curl {
                program: config.curl.clone(),
                time: config.limits().time,
            };
            let got = fetch::download(
                url,
                &config.blocked,
                &mut System,
                &mut curl,
                &mut body,
                &mut std::thread::sleep,
            );
            drop(body);
            if let Err(failure) = got {
                let _ = std::fs::remove_file(&partial);
                return Err(failure);
            }
            cache.keep(&partial, &text).map_err(disk)?
        }
    };
    let kind = kind_of(&path).ok_or_else(|| last("Ce lien n'est ni une image ni une vidéo"))?;
    let tools = config.tools();
    let found = if kind.is_picture() {
        match decode::picture(&tools, &path, PICTURE_SIDE).map_err(Failure::Final)? {
            Decoded::Still(image) => {
                let media = Media {
                    kind: MediaKind::Picture,
                    size: [image.width as u16, image.height as u16],
                    ..Media::default()
                };
                (media, Content::Picture(Arc::new(picture::pack(&image))))
            }
            Decoded::Moving(image) => {
                let media = Media {
                    kind: MediaKind::Video,
                    size: [image.width as u16, image.height as u16],
                    ..Media::default()
                };
                let video = Video::File { path, repeat: true };
                (media, Content::Video(video))
            }
        }
    } else {
        let probe = decode::probe(&tools, &path);
        if !probe.picture {
            cache.forget(&text);
            return Err(last("Pas d'image dans cette vidéo"));
        }
        let media = Media {
            kind: MediaKind::Video,
            size: probe.size,
            duration: probe.duration_ms,
            sound: probe.sound,
            ..Media::default()
        };
        let video = Video::File {
            path,
            repeat: false,
        };
        (media, Content::Video(video))
    };
    Ok(found)
}

fn kind_of(path: &Path) -> Option<FileKind> {
    let mut head = [0; fetch::SNIFF_BYTES];
    let mut file = std::fs::File::open(path).ok()?;
    file.read_exact(&mut head).ok()?;
    fetch::sniff(&head)
}

/// How a display's video starts: from where, in which size, and its sound.
pub struct Start {
    pub key: (String, [i32; 3]),
    pub id: u64,
    pub video: Video,
    pub position_ms: u64,
    pub size: [u32; 2],
    pub levels: Vec<[u32; 2]>,
    /// The sound's channel ([`voice`]), when it plays one.
    pub sound: Option<voice::Sound>,
}

/// Starts a video on a thread of its own: it takes seconds for a YouTube
/// one. `done` gets the player, or why there is none.
pub fn start(config: &Config, start: Start, done: Sender<(Start, Result<Player, NoStart>)>) {
    let config = config.clone();
    let spawned = std::thread::Builder::new()
        .name("frames video start".into())
        .spawn(move || {
            let player = play(&config, &start);
            let _ = done.send((start, player));
        });
    if let Err(e) = spawned {
        log::warn!("frames: no thread to start a video: {e}");
    }
}

fn play(config: &Config, start: &Start) -> Result<Player, NoStart> {
    let seconds = start.position_ms as f64 / 1000.0;
    let max_seconds = config.video_minutes * 60;
    let (input, repeat) = match &start.video {
        Video::File { path, repeat } => (Input::File(path.clone()), *repeat),
        Video::YouTube(url) => match voice::cached(url) {
            Some((path, _)) => (Input::File(path), false),
            None => {
                let found = decode::find(&config.tools(), url).map_err(NoStart::Failed)?;
                (Input::Stream(found.stream), false)
            }
        },
    };
    // The sound waits, paused, for the first frame.
    let sound = start.sound.as_ref().and_then(|sound| {
        let from = match &start.video {
            Video::File { path, .. } => voice::Track::File(path.clone()),
            Video::YouTube(url) => voice::Track::YouTube(url.clone()),
        };
        match voice::play(sound, &from, seconds, max_seconds) {
            Ok(()) => {
                voice::pause(sound.channel, true);
                voice::wait(sound.channel);
                Some(sound.channel)
            }
            Err(e) => {
                log::warn!("frames: the sound of a video: {e}");
                None
            }
        }
    });
    let play = Play {
        input,
        start: seconds,
        size: start.size,
        fps: config.fps,
        max_seconds,
        repeat,
    };
    match Player::start(&config.ffmpeg, &play, start.levels.clone()) {
        Ok(player) => {
            if let Some(channel) = sound {
                voice::pause(channel, false);
            }
            Ok(player)
        }
        Err(e) => {
            if let Some(channel) = sound {
                voice::stop(channel);
            }
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_loaded_again_is_something_new() {
        let url = "https://example.com/a.png";
        assert_eq!(media_id(url, 0), media_id(url, 0));
        assert_ne!(media_id(url, 0), media_id(url, 1));
        assert_ne!(media_id(url, 0), media_id("https://example.com/b.png", 0));
        assert_ne!(media_id("", 0), 0);
    }

    #[test]
    fn a_refused_link_says_why_without_loading() {
        let config = Config::default();
        let cache = Cache::new(std::env::temp_dir().join("frames-never"), 1);
        for (url, why) in [
            (
                "http://192.168.1.10/a.png",
                "Adresse refusée : réseau privé",
            ),
            (
                "file:///etc/passwd",
                "Seuls les liens http:// et https:// sont lus",
            ),
            ("https://localhost/a.png", "Adresse refusée : réseau local"),
        ] {
            let request = Request {
                key: ("minecraft:overworld".into(), [0; 3]),
                id: 7,
                url: url.into(),
            };
            let loaded = load(&config, &cache, &request);
            assert_eq!(loaded.media.kind, MediaKind::None, "{url}");
            assert!(matches!(loaded.content, Err(Failure::Refused(_))));
            assert_eq!(loaded.media.id, 7);
            assert_eq!(loaded.media.status, why);
        }
    }
}
