//! `config/voice_server.toml`, beside `server.properties`. Only flat
//! `key = value` lines: a full TOML parser would be the mod's largest part.
use crate::music::Tools;
use std::path::Path;

pub const FILE: &str = "config/voice_server.toml";

pub const DEFAULT: &str = "\
# Voice Server: Simple Voice Chat for this server. Restart to apply.

# The UDP port voices go through. Open it on the server's firewall.
port = 24454
# Where players hear each other, in blocks.
distance = 48.0
whisper_distance = 24.0
# Where the sounds of a phone are heard (its music, videos, video messages):
# full beside it, fading to nothing at this distance.
phone_distance = 10.0
# The address clients send voice to. Empty: the one they joined the game with.
voice_host = \"\"

# Voice in the browser, for players without the mod: the page and its socket
# listen on web_port; web_url is the HTTPS address players open (a reverse
# proxy in front gives it a certificate, which browsers need for the mic).
# Empty: no browser voice.
web_port = 24455
web_url = \"\"

# Music players start from their phone, streamed from YouTube by yt-dlp and
# decoded by ffmpeg: both must be installed. Volume from 0.0 to 1.0.
yt_dlp = \"yt-dlp\"
ffmpeg = \"ffmpeg\"
music_volume = 0.5

# YouTube videos played are kept in media-cache/ (their small video and
# their sound), to play again at once: at most this many MB, forgotten after
# this many days unplayed; a video longer than media_cache_longest seconds
# only streams (a screen's is kept as long as the frames mod plays it).
media_cache_mb = 8192
media_cache_days = 30
media_cache_longest = 1200
";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub port: u16,
    pub distance: f64,
    pub whisper_distance: f64,
    pub phone_distance: f64,
    pub voice_host: String,
    pub web_port: u16,
    pub web_url: String,
    pub keep_alive_ms: i32,
    pub mtu: i32,
    pub music: Tools,
    pub cache: crate::cache::Limits,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            port: 24454,
            distance: 48.0,
            whisper_distance: 24.0,
            phone_distance: 10.0,
            voice_host: String::new(),
            web_port: 24455,
            web_url: String::new(),
            keep_alive_ms: 1000,
            mtu: 1024,
            music: Tools::default(),
            cache: crate::cache::Limits::default(),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut config = Self::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = |what: &str| format!("{FILE} line {}: {what}", n + 1);
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| bad("expected key = value"))?;
            let value = value.trim();
            match key.trim() {
                "port" => config.port = value.parse().map_err(|_| bad("port: 1 to 65535"))?,
                "distance" => config.distance = number(value).ok_or_else(|| bad("distance"))?,
                "whisper_distance" => {
                    config.whisper_distance =
                        number(value).ok_or_else(|| bad("whisper_distance"))?
                }
                "phone_distance" => {
                    config.phone_distance = number(value).ok_or_else(|| bad("phone_distance"))?
                }
                "voice_host" => {
                    config.voice_host =
                        quoted(value).ok_or_else(|| bad("voice_host: a quoted string"))?
                }
                "web_port" => {
                    config.web_port = value.parse().map_err(|_| bad("web_port: 1 to 65535"))?
                }
                "web_url" => {
                    config.web_url = quoted(value).ok_or_else(|| bad("web_url: a quoted string"))?
                }
                "yt_dlp" => {
                    config.music.yt_dlp =
                        quoted(value).ok_or_else(|| bad("yt_dlp: a quoted string"))?
                }
                "ffmpeg" => {
                    config.music.ffmpeg =
                        quoted(value).ok_or_else(|| bad("ffmpeg: a quoted string"))?
                }
                "music_volume" => {
                    config.music.volume = value
                        .parse()
                        .ok()
                        .filter(|v: &f32| (0.0..=1.0).contains(v))
                        .ok_or_else(|| bad("music_volume: 0.0 to 1.0"))?
                }
                "media_cache_mb" => {
                    let mb: u64 = value.parse().map_err(|_| bad("media_cache_mb: a number"))?;
                    config.cache.bytes = mb << 20;
                }
                "media_cache_days" => {
                    config.cache.days = value
                        .parse()
                        .map_err(|_| bad("media_cache_days: a number"))?
                }
                "media_cache_longest" => {
                    config.cache.longest = value
                        .parse()
                        .map_err(|_| bad("media_cache_longest: seconds"))?
                }
                other => return Err(bad(&format!("unknown key {other}"))),
            }
        }
        if config.port == 0 || config.web_port == 0 {
            return Err(format!("{FILE}: port 0"));
        }
        Ok(config)
    }

    /// The server's config, writing the default file the first time.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let path = dir.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&path, DEFAULT);
                Ok(Self::default())
            }
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }
}

fn quoted(value: &str) -> Option<String> {
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.to_owned())
}

fn number(value: &str) -> Option<f64> {
    value
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite() && *v > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_file_is_the_default_config() {
        assert_eq!(Config::parse(DEFAULT).unwrap(), Config::default());
    }

    #[test]
    fn reads_values_and_names_mistakes() {
        let c = Config::parse("port = 25000\ndistance = 32\nvoice_host = \"10.0.0.2\"").unwrap();
        assert_eq!(
            (c.port, c.distance, c.voice_host.as_str()),
            (25000, 32.0, "10.0.0.2")
        );
        assert!(Config::parse("prot = 1").unwrap_err().contains("line 1"));
        assert!(Config::parse("distance = -3").is_err());
        assert_eq!(Config::default().phone_distance, 10.0);
        let c = Config::parse("phone_distance = 6").unwrap();
        assert_eq!((c.phone_distance, c.distance), (6.0, 48.0));
        assert!(Config::parse("phone_distance = 0").is_err());
        let c = Config::parse("media_cache_mb = 500\nmedia_cache_days = 7").unwrap();
        assert_eq!(
            (c.cache.bytes, c.cache.days, c.cache.longest),
            (500 << 20, 7, 1200)
        );
        assert!(Config::parse("media_cache_mb = -1").is_err());
        assert!(Config::parse("port = 0").is_err());
        let c = Config::parse("yt_dlp = \"/usr/local/bin/yt-dlp\"\nmusic_volume = 0.8").unwrap();
        assert_eq!(c.music.yt_dlp, "/usr/local/bin/yt-dlp");
        assert_eq!((c.music.ffmpeg.as_str(), c.music.volume), ("ffmpeg", 0.8));
        assert!(Config::parse("music_volume = 2").is_err());
        let c = Config::parse("web_port = 8133\nweb_url = \"https://voix.example/\"").unwrap();
        assert_eq!(
            (c.web_port, c.web_url.as_str()),
            (8133, "https://voix.example/")
        );
    }
}
