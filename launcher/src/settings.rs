//! The player's settings, in the user's config folder. The server isn't one: it comes from the
//! repository's manifest.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_INSTANCE: &str = "Minetour";
/// The test version's own instance: its mods and options never mix with the other's.
pub const DEFAULT_TEST_INSTANCE: &str = "Minetour (test)";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub instance: String,
    /// Plays the test version (the `dev` prerelease, on the test server) instead of Minetour.
    pub test: bool,
    pub test_instance: String,
    /// The Horizon launcher program, when it isn't where it is usually installed.
    pub launcher_path: String,
    /// `--version` for native-build, for a locally built game (maintainers only).
    pub horizon_version: String,
    /// HORIZON_LAUNCHER_DEVELOPER_SDK for a locally built game (maintainers only).
    pub developer_sdk: String,
    /// The player read that the mods are native code and agreed to install them
    /// (what `--trust-native-code` says to the Horizon launcher).
    pub native_code_accepted: bool,
}

impl Settings {
    pub fn load() -> Settings {
        let mut settings = config_dir()
            .and_then(|dir| fs::read_to_string(dir.join("settings.json")).ok())
            .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
            .unwrap_or_default();
        settings.fill_defaults();
        settings
    }

    fn fill_defaults(&mut self) {
        if self.instance.trim().is_empty() {
            self.instance = DEFAULT_INSTANCE.into();
        }
        if self.test_instance.trim().is_empty() {
            self.test_instance = DEFAULT_TEST_INSTANCE.into();
        }
    }

    /// The instance of the chosen version.
    pub fn active_instance(&self) -> &str {
        if self.test {
            &self.test_instance
        } else {
            &self.instance
        }
    }

    pub fn save(&self) -> Result<(), String> {
        write_json("settings.json", self)
    }

    /// The settings with the environment's overrides, which win.
    pub fn with_env(&self) -> Settings {
        let mut s = self.clone();
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        if let Some(v) = var("MINETOUR_HORIZON_LAUNCHER") {
            s.launcher_path = v;
        }
        if let Some(v) = var("MINETOUR_HORIZON_VERSION") {
            s.horizon_version = v;
        }
        if let Some(v) = var("HORIZON_LAUNCHER_DEVELOPER_SDK") {
            s.developer_sdk = v;
        }
        if let Some(v) = var("MINETOUR_INSTANCE") {
            if s.test {
                s.test_instance = v;
            } else {
                s.instance = v;
            }
        }
        s
    }
}

/// MINETOUR_LAUNCHER_HOME replaces it, for tests that must leave the player's settings alone.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("MINETOUR_LAUNCHER_HOME").filter(|h| !h.is_empty()) {
        return Some(home.into());
    }
    dirs::config_dir().map(|dir| dir.join("minetour-launcher"))
}

/// The instances that were given the shader pack once (`shader.json`).
#[derive(Default, Serialize, Deserialize)]
struct ShaderGiven {
    #[serde(default)]
    instances: Vec<String>,
}

fn shader_given() -> ShaderGiven {
    config_dir()
        .and_then(|dir| fs::read_to_string(dir.join("shader.json")).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn shader_given_to(instance: &str) -> bool {
    shader_given().instances.iter().any(|i| i == instance)
}

pub fn remember_shader_given(instance: &str) -> Result<(), String> {
    let mut given = shader_given();
    given.instances.push(instance.to_string());
    write_json("shader.json", &given)
}

/// What each instance's mods were last installed from (`mods.json`): the latest release's tag,
/// or the test version's commit. The window updates them by itself when that changes on GitHub.
fn installed() -> BTreeMap<String, String> {
    config_dir()
        .and_then(|dir| fs::read_to_string(dir.join("mods.json")).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn mods_installed_from(instance: &str) -> Option<String> {
    installed().remove(instance.trim())
}

pub fn remember_mods_installed_from(instance: &str, from: &str) -> Result<(), String> {
    let mut installed = installed();
    installed.insert(instance.trim().to_string(), from.to_string());
    write_json("mods.json", &installed)
}

fn write_json(name: &str, value: &impl Serialize) -> Result<(), String> {
    let dir = config_dir().ok_or("Dossier de configuration introuvable.")?;
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let path = dir.join(name);
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// A server address from the manifest or MINETOUR_SERVER (`host` or `host:port`), if it is one.
pub fn valid_address(input: &str) -> Option<String> {
    let s = input.trim();
    let valid = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']'));
    valid.then(|| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(
            valid_address(" play.example.org "),
            Some("play.example.org".into())
        );
        assert_eq!(
            valid_address("play.example.org:25570"),
            Some("play.example.org:25570".into())
        );
        assert_eq!(valid_address("[::1]:25565"), Some("[::1]:25565".into()));
        assert_eq!(valid_address("rm -rf /"), None);
        assert_eq!(valid_address(""), None);
    }

    #[test]
    fn settings_round_trip_and_defaults() {
        let s = Settings {
            instance: "Minetour".into(),
            native_code_accepted: true,
            ..Settings::default()
        };
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), s);
        // An older or hand-edited file, with missing or retired fields, still loads.
        let partial: Settings = serde_json::from_str(r#"{"server":"a.b","instance":"X"}"#).unwrap();
        assert_eq!(partial.instance, "X");
        assert_eq!(partial.launcher_path, "");
        assert!(!partial.test);
    }

    #[test]
    fn each_version_has_its_instance() {
        // A settings file from before the test version.
        let mut s: Settings =
            serde_json::from_str(r#"{"instance":"Minetour","native_code_accepted":true}"#).unwrap();
        s.fill_defaults();
        assert_eq!(s.active_instance(), DEFAULT_INSTANCE);
        s.test = true;
        assert_eq!(s.active_instance(), DEFAULT_TEST_INSTANCE);
        let text = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert!(back.test);
        assert_eq!(back.active_instance(), DEFAULT_TEST_INSTANCE);
    }
}
