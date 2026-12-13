//! The head of the player the game plays as, drawn as the Horizon launcher draws it
//! (its `heads.rs`): the 8x8 face of the skin with the hat layer over it.
//!
//! The skin is the one Horizon keeps in accounts.json, else the one Mojang's public session
//! server lists for the UUID (no token needed). Skins are kept on disk, so the head shows offline
//! too; without one, the player's default skin from the game files Horizon prepared.

use crate::download;
use crate::horizon::{self, SavedAccount};
use crate::settings;
use eframe::egui::{Color32, ColorImage};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long a skin URL from the session server is trusted before it is asked again (a skin
/// changed on minecraft.net shows within a day), as in the Horizon launcher.
const SESSION_SKIN_FOR: Duration = Duration::from_secs(24 * 3600);

/// The player's head as an 8x8 picture, or None when there is no skin to draw it from.
pub fn head(account: &SavedAccount) -> Option<ColorImage> {
    let cache = settings::config_dir()?.join("heads");
    let face = face_of(account, &cache, &fetch).or_else(|| default_face(&account.uuid))?;
    let pixels: Vec<Color32> = face
        .iter()
        .map(|[r, g, b, a]| Color32::from_rgba_unmultiplied(*r, *g, *b, *a))
        .collect();
    Some(ColorImage::new([8, 8], pixels))
}

/// The face of the player's own skin, from the cache or downloaded into it.
fn face_of(
    account: &SavedAccount,
    cache: &Path,
    fetch: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<Vec<[u8; 4]>> {
    let url = match account.skin_url() {
        Some(url) => url.to_string(),
        None => session_skin(&account.uuid, cache, fetch)?,
    };
    // Public Minecraft textures only: the name of the file is the texture's hash.
    let hash = url
        .strip_prefix("https://textures.minecraft.net/texture/")
        .or_else(|| url.strip_prefix("http://textures.minecraft.net/texture/"))
        .filter(|h| !h.is_empty() && h.len() <= 128 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let file = cache.join(format!("{hash}.png"));
    if let Some(face) = fs::read(&file).ok().and_then(|png| face(&png)) {
        return Some(face);
    }
    let png = fetch(&format!("https://textures.minecraft.net/texture/{hash}"))?;
    let face = face(&png)?;
    if fs::create_dir_all(cache).is_ok() {
        let _ = fs::write(file, png);
    }
    Some(face)
}

/// The skin URL the session server lists for `uuid`, kept for a day in `cache`. None when the
/// player wears a default skin, or when it can't be asked and nothing is kept.
fn session_skin(uuid: &str, cache: &Path, fetch: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<String> {
    let uuid = format!("{:032x}", parse_uuid(uuid)?);
    let file = cache.join(format!("{uuid}.skin-url"));
    let kept = fs::read_to_string(&file).ok();
    let fresh = fs::metadata(&file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < SESSION_SKIN_FOR);
    let url = match kept {
        Some(url) if fresh => url,
        kept => {
            let profile = format!("https://sessionserver.mojang.com/session/minecraft/profile/{uuid}");
            match fetch(&profile).and_then(|body| skin_in_profile(&body)) {
                Some(url) => {
                    if fs::create_dir_all(cache).is_ok() {
                        let _ = fs::write(&file, &url);
                    }
                    url
                }
                // Offline: the URL kept, however old.
                None => kept?,
            }
        }
    };
    (!url.is_empty()).then_some(url)
}

/// The skin URL in a session server profile; empty when the profile has no skin of its own.
fn skin_in_profile(body: &[u8]) -> Option<String> {
    use base64::Engine;
    let profile: serde_json::Value = serde_json::from_slice(body).ok()?;
    let textures = profile["properties"]
        .as_array()?
        .iter()
        .find(|p| p["name"] == "textures")?["value"]
        .as_str()?;
    let textures = base64::engine::general_purpose::STANDARD.decode(textures).ok()?;
    let textures: serde_json::Value = serde_json::from_slice(&textures).ok()?;
    Some(
        textures["textures"]["SKIN"]["url"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
    )
}

/// A small download (a skin, a profile): at most 1 MB.
fn fetch(url: &str) -> Option<Vec<u8>> {
    let (reader, _) = download::open(url).ok()?;
    let mut bytes = Vec::new();
    reader.take(1 << 20).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The 8x8 face, row by row as RGBA, with the hat layer over it, read as the game reads a skin
/// (`SkinTextureDownloader.processLegacySkin`): the head has no transparency, and an old 64x32
/// skin whose hat layer is fully opaque has no hat.
pub fn face(skin_png: &[u8]) -> Option<Vec<[u8; 4]>> {
    let reader = image::ImageReader::with_format(std::io::Cursor::new(skin_png), image::ImageFormat::Png);
    if !matches!(reader.into_dimensions().ok()?, (64, 32 | 64)) {
        return None;
    }
    let skin = image::load_from_memory_with_format(skin_png, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let no_hat = skin.height() == 32 && (32..64).all(|x| (0..32).all(|y| skin.get_pixel(x, y).0[3] >= 128));
    let mut out = Vec::with_capacity(64);
    for y in 0..8 {
        for x in 0..8 {
            let mut base = skin.get_pixel(8 + x, 8 + y).0;
            base[3] = 255;
            let hat = skin.get_pixel(40 + x, 8 + y).0;
            out.push(if hat[3] > 0 && !no_hat { hat } else { base });
        }
    }
    Some(out)
}

/// A UUID written with or without dashes.
pub fn parse_uuid(text: &str) -> Option<u128> {
    let hex: String = text.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 {
        return None;
    }
    u128::from_str_radix(&hex, 16).ok()
}

/// The default skin of a player without one of their own, as the game picks it
/// (`DefaultPlayerSkin.get`: the UUID's `hashCode`, among Steve, Alex and the seven others, each
/// wide or slim).
pub fn default_skin(uuid: u128) -> &'static str {
    const SKINS: [&str; 18] = [
        "slim/alex",
        "slim/ari",
        "slim/efe",
        "slim/kai",
        "slim/makena",
        "slim/noor",
        "slim/steve",
        "slim/sunny",
        "slim/zuri",
        "wide/alex",
        "wide/ari",
        "wide/efe",
        "wide/kai",
        "wide/makena",
        "wide/noor",
        "wide/steve",
        "wide/sunny",
        "wide/zuri",
    ];
    let hilo = ((uuid >> 64) as u64) ^ (uuid as u64);
    let hash = ((hilo >> 32) as i32) ^ (hilo as i32);
    SKINS[hash.rem_euclid(SKINS.len() as i32) as usize]
}

/// The face of the default skin for `uuid`, from the game files of a version Horizon prepared
/// (none before the first game).
fn default_face(uuid: &str) -> Option<Vec<[u8; 4]>> {
    let skin = default_skin(parse_uuid(uuid)?);
    let versions = horizon::horizon_home().join("versions");
    game_files(&versions)
        .into_iter()
        .map(|dir| dir.join(format!("assets/minecraft/textures/entity/player/{skin}.png")))
        .find_map(|path| face(&fs::read(path).ok()?))
}

/// `<version>/.local/horizon-client/<game version>`: where prepared versions keep the game's files.
fn game_files(versions: &Path) -> Vec<PathBuf> {
    let list = |dir: &Path| -> Vec<PathBuf> {
        fs::read_dir(dir)
            .map(|entries| entries.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    };
    list(versions)
        .iter()
        .flat_map(|version| list(&version.join(".local/horizon-client")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn png(skin: &image::RgbaImage) -> Vec<u8> {
        let mut png = Vec::new();
        skin.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        png
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("minetour-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn account(skin: Option<&str>) -> SavedAccount {
        let json = serde_json::json!({
            "uuid": "069a79f444e94726a5befca90e38aaf5", "name": "Notch",
            "skin": skin.map(|url| serde_json::json!([url, "classic"])),
        });
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn the_face_wears_its_hat() {
        let mut skin = image::RgbaImage::new(64, 64);
        skin.put_pixel(8, 8, image::Rgba([1, 2, 3, 255]));
        skin.put_pixel(9, 8, image::Rgba([4, 5, 6, 0]));
        skin.put_pixel(41, 8, image::Rgba([7, 8, 9, 255]));
        skin.put_pixel(15, 15, image::Rgba([10, 11, 12, 255]));
        let face = face(&png(&skin)).unwrap();
        assert_eq!(face.len(), 64);
        assert_eq!(face[0], [1, 2, 3, 255]);
        // The hat over the face; the face itself is never see-through.
        assert_eq!(face[1], [7, 8, 9, 255]);
        assert_eq!(face[63], [10, 11, 12, 255]);
        assert_eq!(face[2], [0, 0, 0, 255]);
    }

    #[test]
    fn old_skins_wear_a_hat_only_if_it_is_see_through_somewhere() {
        let mut old = image::RgbaImage::new(64, 32);
        for x in 32..64 {
            for y in 0..32 {
                old.put_pixel(x, y, image::Rgba([9, 9, 9, 255]));
            }
        }
        old.put_pixel(8, 8, image::Rgba([1, 2, 3, 255]));
        assert_eq!(face(&png(&old)).unwrap()[0], [1, 2, 3, 255]);
        old.put_pixel(63, 31, image::Rgba([0, 0, 0, 0]));
        assert_eq!(face(&png(&old)).unwrap()[0], [9, 9, 9, 255]);
    }

    #[test]
    fn only_skin_sized_pictures() {
        assert!(face(&png(&image::RgbaImage::new(128, 64))).is_none());
        assert!(face(&png(&image::RgbaImage::new(64, 48))).is_none());
        assert!(face(b"not a picture").is_none());
    }

    #[test]
    fn default_skins_follow_the_uuid() {
        assert_eq!(
            parse_uuid("36532b5e-c442-3dbb-a24c-c7e55d0f979a"),
            Some(0x36532b5ec4423dbba24cc7e55d0f979a)
        );
        assert_eq!(parse_uuid("not-a-uuid"), None);
        assert_eq!(default_skin(0), "slim/alex");
        assert_eq!(default_skin(1), "slim/ari");
        assert_eq!(default_skin(6), "slim/steve");
        assert_eq!(default_skin(15), "wide/steve");
        assert_eq!(default_skin(u128::MAX), "slim/alex");
        // The hash folds the two halves together: the same skin for the same UUID, always.
        let uuid = parse_uuid("069a79f444e94726a5befca90e38aaf5").unwrap();
        assert_eq!(default_skin(uuid), default_skin(uuid));
    }

    #[test]
    fn skins_are_kept_and_shown_offline() {
        let dir = temp_dir("heads");
        let mut skin = image::RgbaImage::new(64, 64);
        skin.put_pixel(8, 8, image::Rgba([12, 34, 56, 255]));
        let skin = png(&skin);
        let asked = RefCell::new(Vec::new());
        let online = |url: &str| {
            asked.borrow_mut().push(url.to_string());
            Some(skin.clone())
        };
        // http, as Mojang writes the URLs: downloaded over https.
        let notch = account(Some("http://textures.minecraft.net/texture/ab12"));
        assert_eq!(face_of(&notch, &dir, &online).unwrap()[0], [12, 34, 56, 255]);
        assert_eq!(*asked.borrow(), ["https://textures.minecraft.net/texture/ab12"]);
        assert_eq!(face_of(&notch, &dir, &|_| None).unwrap()[0], [12, 34, 56, 255]);
        // Never a picture from anywhere else.
        let elsewhere = account(Some("https://example.org/texture/ab12"));
        assert!(face_of(&elsewhere, &dir, &|_| panic!("asked the network")).is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn without_a_skin_in_the_account_the_session_server_says() {
        use base64::Engine;
        let dir = temp_dir("session");
        let mut skin = image::RgbaImage::new(64, 64);
        skin.put_pixel(8, 8, image::Rgba([90, 80, 70, 255]));
        let skin = png(&skin);
        let textures = base64::engine::general_purpose::STANDARD
            .encode(r#"{"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/cd34"}}}"#);
        let profile = format!(
            r#"{{"id":"x","name":"Notch","properties":[{{"name":"textures","value":"{textures}"}}]}}"#
        );
        let asked = RefCell::new(Vec::new());
        let online = |url: &str| {
            asked.borrow_mut().push(url.to_string());
            if url.starts_with("https://sessionserver.mojang.com/") {
                Some(profile.clone().into_bytes())
            } else {
                Some(skin.clone())
            }
        };
        let notch = account(None);
        assert_eq!(face_of(&notch, &dir, &online).unwrap()[0], [90, 80, 70, 255]);
        assert_eq!(
            asked.borrow()[0],
            "https://sessionserver.mojang.com/session/minecraft/profile/069a79f444e94726a5befca90e38aaf5"
        );
        // The URL and the skin are kept: nothing more to ask.
        assert_eq!(face_of(&notch, &dir, &|_| None).unwrap()[0], [90, 80, 70, 255]);

        // A profile without a skin of its own: the default one.
        let plain = base64::engine::general_purpose::STANDARD.encode(r#"{"textures":{}}"#);
        let profile = format!(r#"{{"properties":[{{"name":"textures","value":"{plain}"}}]}}"#);
        assert_eq!(skin_in_profile(profile.as_bytes()).as_deref(), Some(""));
        assert_eq!(skin_in_profile(b"<html>"), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn default_skins_from_the_prepared_game() {
        let versions = temp_dir("versions");
        let files = versions.join("nightly-x/.local/horizon-client/26.3");
        fs::create_dir_all(&files).unwrap();
        assert_eq!(game_files(&versions), vec![files]);
        assert!(game_files(&versions.join("missing")).is_empty());
        fs::remove_dir_all(versions).unwrap();
    }
}
