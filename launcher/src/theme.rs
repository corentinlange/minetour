//! The window's look: Minetour's by default, changed by the manifest's optional `theme`
//! (colors as #rrggbb, a background picture and a logo as PNG links, a title, a subtitle and news).
//! A value that doesn't read is left out: the default stays.

use crate::download;
use crate::settings;
use eframe::egui::{self, Color32, ColorImage};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub accent: Color32,
    pub background: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub background_image: Option<String>,
    pub logo: Option<String>,
    pub title: String,
    pub subtitle: Option<String>,
    pub news: Option<String>,
}

impl Default for Theme {
    fn default() -> Theme {
        Theme {
            accent: Color32::from_rgb(0x7c, 0xb3, 0x6b),
            background: Color32::from_rgb(0x1d, 0x2b, 0x1f),
            text: Color32::from_rgb(0xf2, 0xef, 0xe6),
            secondary: Color32::from_rgb(0xb9, 0xc4, 0xb0),
            background_image: None,
            logo: None,
            title: "Minetour".into(),
            subtitle: None,
            news: None,
        }
    }
}

/// The biggest picture downloaded.
const MAX_PICTURE: u64 = 4 << 20;

impl Theme {
    /// The default with what `value` (the manifest's `theme`) says that reads.
    pub fn from_manifest(value: Option<&serde_json::Value>) -> Theme {
        let mut theme = Theme::default();
        let Some(value) = value else {
            return theme;
        };
        let text = |key: &str| {
            value
                .get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|t| !t.is_empty() && t.len() <= 500)
                .map(str::to_string)
        };
        for (key, slot) in [
            ("accent", &mut theme.accent),
            ("background", &mut theme.background),
            ("text", &mut theme.text),
            ("secondary", &mut theme.secondary),
        ] {
            if let Some(color) = text(key).and_then(|t| color(&t)) {
                *slot = color;
            }
        }
        let link = |key: &str| text(key).filter(|t| t.starts_with("https://"));
        theme.background_image = link("background_image");
        theme.logo = link("logo");
        if let Some(title) = text("title") {
            theme.title = title;
        }
        theme.subtitle = text("subtitle");
        theme.news = text("news");
        theme
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(self.text);
        visuals.panel_fill = self.background;
        visuals.window_fill = self.background;
        visuals.extreme_bg_color = shade(self.background, 0.7);
        visuals.faint_bg_color = shade(self.background, 1.2);
        visuals.hyperlink_color = self.accent;
        visuals.selection.bg_fill = self.accent.gamma_multiply(0.6);
        visuals.widgets.noninteractive.bg_stroke.color = shade(self.background, 1.6);
        visuals.widgets.inactive.weak_bg_fill = shade(self.background, 1.5);
        visuals.widgets.inactive.bg_fill = shade(self.background, 1.5);
        visuals.widgets.hovered.weak_bg_fill = shade(self.background, 1.9);
        visuals.widgets.hovered.bg_fill = shade(self.background, 1.9);
        visuals.widgets.active.weak_bg_fill = self.accent;
        ctx.set_visuals(visuals);
    }
}

/// `#rrggbb`.
pub fn color(text: &str) -> Option<Color32> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some(Color32::from_rgb(byte(0)?, byte(2)?, byte(4)?))
}

fn shade(color: Color32, factor: f32) -> Color32 {
    let channel = |c: u8| (c as f32 * factor).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(channel(color.r()), channel(color.g()), channel(color.b()))
}

/// The last theme read, kept so the window opens with it.
pub fn remembered() -> Option<serde_json::Value> {
    let text = fs::read_to_string(settings::config_dir()?.join("theme.json")).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn remember(value: Option<&serde_json::Value>) {
    let Some(dir) = settings::config_dir() else {
        return;
    };
    let path = dir.join("theme.json");
    match value {
        Some(value) if fs::create_dir_all(&dir).is_ok() => {
            let _ = fs::write(path, value.to_string());
        }
        _ => {
            let _ = fs::remove_file(path);
        }
    }
}

/// The PNG at `url`, from the disk cache (one file per link) or downloaded into it.
pub fn picture(url: &str) -> Option<ColorImage> {
    let name = format!("{:x}", Sha256::digest(url.as_bytes()));
    let path = settings::config_dir()?.join("pictures").join(&name[..24]);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => {
            let (reader, _) = download::open(url).ok()?;
            let mut bytes = Vec::new();
            reader.take(MAX_PICTURE + 1).read_to_end(&mut bytes).ok()?;
            if bytes.len() as u64 > MAX_PICTURE {
                return None;
            }
            decode(&bytes)?;
            let _ = fs::create_dir_all(path.parent()?);
            let _ = fs::write(&path, &bytes);
            bytes
        }
    };
    decode(&bytes)
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
    if image.width() > 4096 || image.height() > 4096 {
        return None;
    }
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(color("#1d2b1f"), Some(Color32::from_rgb(0x1d, 0x2b, 0x1f)));
        assert_eq!(color("1d2b1f"), None);
        assert_eq!(color("#1d2b1"), None);
        assert_eq!(color("#zz2b1f"), None);
    }

    #[test]
    fn manifest_theme() {
        assert_eq!(Theme::from_manifest(None), Theme::default());
        let value = serde_json::json!({
            "accent": "#ff0000", "background": "red", "text": 12,
            "logo": "https://example.org/logo.png", "background_image": "http://example.org/b.png",
            "title": "Minetour 2", "subtitle": "  ", "news": "Serveur en maintenance ce soir"
        });
        let theme = Theme::from_manifest(Some(&value));
        assert_eq!(theme.accent, Color32::from_rgb(255, 0, 0));
        assert_eq!(theme.background, Theme::default().background);
        assert_eq!(theme.text, Theme::default().text);
        assert_eq!(theme.logo.as_deref(), Some("https://example.org/logo.png"));
        assert_eq!(theme.background_image, None);
        assert_eq!(theme.title, "Minetour 2");
        assert_eq!(theme.subtitle, None);
        assert_eq!(theme.news.as_deref(), Some("Serveur en maintenance ce soir"));
        assert_eq!(
            Theme::from_manifest(Some(&serde_json::json!("oops"))),
            Theme::default()
        );
    }

    #[test]
    fn only_png_pictures() {
        assert!(decode(b"not a picture").is_none());
        let mut png = Vec::new();
        image::RgbaImage::new(2, 3)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(decode(&png).unwrap().resolution(), [2, 3]);
    }
}
