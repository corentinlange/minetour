//! The sound of videos, through the optional `voice_server` mod: it plays
//! from the picture, as far as the display's range, as loud as its volume.
//! Each display has a channel of its own, as a player has for their music.
//! Without the mod, videos play without sound.

use mod_api::ServerHost;
use std::path::PathBuf;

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

/// A display's channel: never a player's id, whose UUID is of version 3
/// or 4; this one says 15 where a UUID says its version.
pub fn channel(dimension: &str, pos: [i32; 3]) -> u128 {
    let mut text = dimension.to_owned();
    for n in pos {
        text.push_str(&format!(",{n}"));
    }
    0xF_u128 << 76 | u128::from(crate::cache::hash(&text))
}

/// Where and how a display's sound plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub channel: u128,
    pub dimension: String,
    pub at: [f64; 3],
    /// 0 to 100.
    pub volume: u8,
    /// Blocks.
    pub range: u8,
}

/// What a sound plays.
pub enum Track {
    File(PathBuf),
    YouTube(String),
}

/// Starts `sound` playing `track` from `seconds` in.
pub fn play(sound: &Sound, track: &Track, seconds: f64, max_seconds: u32) -> Result<(), String> {
    with::place(sound);
    match track {
        Track::File(path) => with::play_file(sound.channel, path, seconds, max_seconds),
        Track::YouTube(url) => with::play_link(sound.channel, url, seconds, max_seconds),
    }
}

/// Volume, range and place, while it plays.
pub fn update(sound: &Sound) {
    with::place(sound);
}

pub fn pause(channel: u128, paused: bool) {
    with::pause(channel, paused);
}

pub fn stop(channel: u128) {
    with::stop(channel);
}

/// The picture of the YouTube video at `url`, if the voice server's cache
/// has it.
pub fn cached_video(url: &str) -> Option<PathBuf> {
    with::cached_video(url)
}

/// Up to 8 YouTube videos for `words`, as the phone finds them. Takes up to
/// 30 seconds: called on a thread of its own.
pub fn search(words: &str) -> Result<Vec<crate::proto::Track>, String> {
    with::search(words)
}

/// `voice_server`'s functions, called only once [`installed`] said yes
/// (the caller checked it before starting the sound).
#[cfg(feature = "voice_server")]
mod with {
    use super::Sound;
    use std::path::{Path, PathBuf};
    use voice_server::{Source, music};

    pub fn place(sound: &Sound) {
        let source = Source::At {
            dimension: sound.dimension.clone(),
            pos: sound.at,
        };
        music::set_source(sound.channel, source);
        music::set_volume(sound.channel, f32::from(sound.volume.min(100)) / 100.0);
        music::set_distance(sound.channel, f32::from(sound.range));
    }

    pub fn play_file(channel: u128, path: &Path, seconds: f64, max: u32) -> Result<(), String> {
        music::play_file(channel, path, seconds, max).map(drop)
    }

    pub fn play_link(channel: u128, url: &str, seconds: f64, max: u32) -> Result<(), String> {
        music::play_for(channel, url, seconds, max).map(drop)
    }

    pub fn pause(channel: u128, paused: bool) {
        if paused {
            music::pause(channel);
        } else {
            music::resume(channel);
        }
    }

    pub fn stop(channel: u128) {
        music::stop(channel);
    }

    pub fn cached_video(url: &str) -> Option<PathBuf> {
        let id = voice_server::cache::video_id(url)?;
        voice_server::cache::cached(&id)?.video
    }

    pub fn search(words: &str) -> Result<Vec<crate::proto::Track>, String> {
        let tracks = music::search(words)?;
        let found = tracks.into_iter().map(|t| crate::proto::Track {
            title: t.title,
            url: t.url,
            seconds: t.seconds.into(),
        });
        Ok(found.collect())
    }
}

/// Without `voice_server` in the build: never called, as it is never
/// installed.
#[cfg(not(feature = "voice_server"))]
mod with {
    use super::Sound;
    use std::path::{Path, PathBuf};

    const ABSENT: &str = "le serveur n'a pas le mod voice_server";

    pub fn place(_: &Sound) {}

    pub fn play_file(_: u128, _: &Path, _: f64, _: u32) -> Result<(), String> {
        Err(ABSENT.into())
    }

    pub fn play_link(_: u128, _: &str, _: f64, _: u32) -> Result<(), String> {
        Err(ABSENT.into())
    }

    pub fn pause(_: u128, _: bool) {}

    pub fn stop(_: u128) {}

    pub fn cached_video(_: &str) -> Option<PathBuf> {
        None
    }

    pub fn search(_: &str) -> Result<Vec<crate::proto::Track>, String> {
        Err(ABSENT.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_display_has_its_own_channel() {
        let a = channel("minecraft:overworld", [1, 2, 3]);
        assert_eq!(a, channel("minecraft:overworld", [1, 2, 3]));
        assert_ne!(a, channel("minecraft:the_nether", [1, 2, 3]));
        assert_ne!(a, channel("minecraft:overworld", [1, 2, 4]));
        assert_eq!(a >> 76 & 0xF, 0xF, "no UUID's version");
    }
}
