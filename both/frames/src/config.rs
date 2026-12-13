//! The server's settings for this mod, in `frames/config.toml` beside the
//! world: written with the defaults the first time, read at each start.
//! One `key = value` a line; `#` starts a comment.

use crate::decode::Tools;
use crate::fetch::Limits;
use std::path::Path;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub curl: String,
    pub ffmpeg: String,
    pub yt_dlp: String,
    /// The largest picture and video downloaded, in megabytes.
    pub picture_mb: u64,
    pub video_mb: u64,
    /// How long a download may take, in seconds.
    pub download_seconds: u64,
    /// What the downloads kept on disk may weigh, in megabytes.
    pub cache_mb: u64,
    /// The longest a video plays, in minutes.
    pub video_minutes: u32,
    /// Frames sent a second.
    pub fps: u32,
    /// Sites never fetched, beside the home network's: `example.com`
    /// (and its subdomains), or an address.
    pub blocked: Vec<String>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            curl: "curl".into(),
            ffmpeg: "ffmpeg".into(),
            yt_dlp: "yt-dlp".into(),
            picture_mb: 20,
            video_mb: 300,
            download_seconds: 120,
            cache_mb: 2000,
            video_minutes: 180,
            fps: 10,
            blocked: Vec::new(),
        }
    }
}

impl Config {
    /// Reads `path`, or writes it with the defaults when there is none.
    pub fn load(path: &Path) -> Config {
        match std::fs::read_to_string(path) {
            Ok(text) => Config::parse(&text),
            Err(_) => {
                let config = Config::default();
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Err(e) = std::fs::write(path, config.text()) {
                    log::warn!("frames: writing {}: {e}", path.display());
                }
                config
            }
        }
    }

    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or_default().trim();
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim().trim_matches('"').trim();
            let number = |old: u64| value.parse().unwrap_or(old);
            match key.trim() {
                "curl" => c.curl = value.into(),
                "ffmpeg" => c.ffmpeg = value.into(),
                "yt_dlp" => c.yt_dlp = value.into(),
                "picture_mb" => c.picture_mb = number(c.picture_mb).clamp(1, 100),
                "video_mb" => c.video_mb = number(c.video_mb).clamp(1, 4000),
                "download_seconds" => {
                    c.download_seconds = number(c.download_seconds).clamp(5, 3600)
                }
                "cache_mb" => c.cache_mb = number(c.cache_mb).max(10),
                "video_minutes" => {
                    c.video_minutes = number(c.video_minutes.into()).clamp(1, 240) as u32
                }
                "fps" => c.fps = number(c.fps.into()).clamp(1, 20) as u32,
                "blocked" => {
                    c.blocked = value
                        .split(',')
                        .map(|s| s.trim().to_lowercase())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                other => log::warn!("frames: unknown setting {other}"),
            }
        }
        c
    }

    fn text(&self) -> String {
        format!(
            "# Frames: the server's settings. Restart the server to apply them.\n\
             # The programs, by name on the PATH or by full path.\n\
             curl = \"{}\"\n\
             ffmpeg = \"{}\"\n\
             yt_dlp = \"{}\"\n\
             # The largest picture and video downloaded, in megabytes.\n\
             picture_mb = {}\n\
             video_mb = {}\n\
             # How long a download may take, in seconds.\n\
             download_seconds = {}\n\
             # What the files kept in frames/cache may weigh, in megabytes.\n\
             cache_mb = {}\n\
             # The longest a video plays, in minutes, and its frames a second.\n\
             video_minutes = {}\n\
             fps = {}\n\
             # Sites never fetched, comma separated (the home network never is).\n\
             blocked = \"{}\"\n",
            self.curl,
            self.ffmpeg,
            self.yt_dlp,
            self.picture_mb,
            self.video_mb,
            self.download_seconds,
            self.cache_mb,
            self.video_minutes,
            self.fps,
            self.blocked.join(", "),
        )
    }

    pub fn tools(&self) -> Tools {
        Tools {
            ffmpeg: self.ffmpeg.clone(),
            yt_dlp: self.yt_dlp.clone(),
        }
    }

    pub fn limits(&self) -> Limits {
        Limits {
            picture_bytes: self.picture_mb * 1_000_000,
            video_bytes: self.video_mb * 1_000_000,
            time: Duration::from_secs(self.download_seconds),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_read_back() {
        let c = Config {
            blocked: vec!["a.example".into(), "1.2.3.4".into()],
            ..Config::default()
        };
        assert_eq!(Config::parse(&c.text()), c);
    }

    #[test]
    fn values_are_kept_in_bounds() {
        let c = Config::parse(
            "fps = 500\npicture_mb = 0 # none\nvideo_minutes = x\nblocked = \"A.example ,\"",
        );
        assert_eq!(c.fps, 20);
        assert_eq!(c.picture_mb, 1);
        assert_eq!(c.video_minutes, 180);
        assert_eq!(c.blocked, ["a.example"]);
        assert_eq!(c.limits().picture_bytes, 1_000_000);
    }
}
