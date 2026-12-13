//! What lives in the repository and may change: the manifest (servers, notice), the commit of the
//! test version and the Horizon commit the mods pin. Read again at every "Jouer"; only the pins of
//! a release or a commit are kept, as they never change.

use crate::settings;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::time::Duration;

pub const REPO: &str = "corentinlange/minetour";
pub const REPO_URL: &str = "https://github.com/corentinlange/minetour";
const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/corentinlange/minetour/main/launcher/minetour.json";

/// The server when the manifest can't be read.
pub const DEFAULT_SERVER: &str = "minetour.fr:25566";
/// The test server when the manifest names none.
pub const DEFAULT_TEST_SERVER: &str = "dev.minetour.fr:25567";

/// The prerelease CI moves to each commit of main: the test version's mods.
pub const DEV_TAG: &str = "dev";

/// launcher/minetour.json. Unknown fields are ignored, so later launchers' fields don't break
/// this one (it is never updated).
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub server: Option<String>,
    /// The server of the test version.
    pub test_server: Option<String>,
    /// native-build --version, when the automatic choice must be overridden.
    pub horizon_version: Option<String>,
    /// A notice for the players, in French.
    pub message: Option<String>,
    /// The window's look (theme.rs): read leniently, a bad value is left out.
    pub theme: Option<serde_json::Value>,
}

pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    serde_json::from_str(text).map_err(|e| format!("minetour.json illisible : {e}"))
}

/// The manifest on the main branch; None when there is none.
pub fn manifest() -> Result<Option<Manifest>, String> {
    match get(MANIFEST_URL) {
        Ok(text) => parse_manifest(&text).map(Some),
        Err(e) if e.contains("(404)") => Ok(None),
        Err(e) => Err(e),
    }
}

fn agent(redirects: u32) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(redirects)
        .build()
        .into()
}

fn get(url: &str) -> Result<String, String> {
    let mut response = agent(10)
        .get(url)
        .header("User-Agent", "minetour-launcher")
        .call()
        .map_err(|e| describe(url, e))?;
    response
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("Réponse de GitHub illisible : {e}"))
}

fn describe(url: &str, error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(404) => format!("{url} : introuvable (404)"),
        ureq::Error::StatusCode(403 | 429) => RATE_LIMIT.to_string(),
        e => format!("GitHub injoignable ({e})"),
    }
}

pub const RATE_LIMIT: &str = "GitHub limite les requêtes pour quelques minutes.";

/// The tag of the latest release, which `mods add-github` installs; None without a release.
/// Read from the web page's redirect, which doesn't count against GitHub's API limit.
pub fn latest_tag() -> Result<Option<String>, String> {
    let url = format!("https://github.com/{REPO}/releases/latest");
    let response = agent(0)
        .get(&url)
        .header("User-Agent", "minetour-launcher")
        .call()
        .map_err(|e| describe(&url, e))?;
    let location = response
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    Ok(tag_of(location))
}

pub fn tag_of(location: &str) -> Option<String> {
    let tag = location.split_once("/releases/tag/")?.1.trim_end_matches('/');
    (!tag.is_empty()).then(|| tag.to_string())
}

/// The commit the `dev` tag is at (the test version); None when there is no such tag yet.
/// Read from the refs git lists (~3 kB from github.com, not the API and its 60 requests an hour),
/// so a tag moved to a new commit is seen at once. MINETOUR_REFS_FILE, for tests: such a list.
pub fn dev_commit() -> Result<Option<String>, String> {
    let refs = match std::env::var("MINETOUR_REFS_FILE") {
        Ok(file) if !file.is_empty() => fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?,
        _ => get(&format!("{REPO_URL}.git/info/refs?service=git-upload-pack"))?,
    };
    Ok(tag_commit(&refs, DEV_TAG))
}

/// The commit of `tag` in git's list of refs (lines "<length><sha> <ref>"). An annotated tag's
/// commit is on the line of "<ref>^{}".
pub fn tag_commit(refs: &str, tag: &str) -> Option<String> {
    let name = format!("refs/tags/{tag}");
    let mut found = None;
    for line in refs.lines() {
        let line = line.split('\0').next().unwrap_or_default();
        let Some((left, reference)) = line.split_once(' ') else {
            continue;
        };
        let Some(sha) = left.get(left.len().saturating_sub(40)..) else {
            continue;
        };
        if sha.len() != 40 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        if reference.strip_suffix("^{}") == Some(name.as_str()) {
            return Some(sha.to_string());
        }
        if reference == name {
            found = Some(sha.to_string());
        }
    }
    found
}

/// The Horizon commits the mods of `git_ref` pin (`[native] horizon` of each horizon-mod.toml).
/// A release tag or a commit always pins the same: its answer is kept in pins.json and asked once.
pub fn pinned_commits(git_ref: &str) -> Result<BTreeSet<String>, String> {
    let file = settings::config_dir().map(|dir| dir.join("pins.json"));
    let mut kept: BTreeMap<String, BTreeSet<String>> = file
        .as_ref()
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    if let Some(pins) = kept.get(git_ref) {
        return Ok(pins.clone());
    }
    let pins = fetch_pins(git_ref)?;
    if let Some(file) = file.filter(|_| fixed(git_ref)) {
        kept.insert(git_ref.to_string(), pins.clone());
        if let Ok(text) = serde_json::to_string_pretty(&kept) {
            let _ = fs::create_dir_all(file.parent().unwrap_or(&file));
            let _ = fs::write(file, text);
        }
    }
    Ok(pins)
}

/// A release tag (`v1.2.0`) or a full commit: what it points at never changes.
pub fn fixed(git_ref: &str) -> bool {
    let commit = git_ref.len() == 40 && git_ref.chars().all(|c| c.is_ascii_hexdigit());
    let release = git_ref.starts_with('v') && git_ref[1..].split('.').all(|n| n.parse::<u64>().is_ok());
    commit || release
}

fn fetch_pins(git_ref: &str) -> Result<BTreeSet<String>, String> {
    let tree = get(&format!(
        "https://api.github.com/repos/{REPO}/git/trees/{git_ref}?recursive=1"
    ))?;
    let mut pins = BTreeSet::new();
    for path in manifest_paths(&tree)? {
        let text = get(&format!(
            "https://raw.githubusercontent.com/{REPO}/{git_ref}/{path}"
        ))?;
        if let Some(pin) = pinned_commit(&text) {
            pins.insert(pin);
        }
    }
    Ok(pins)
}

#[derive(Deserialize)]
struct Tree {
    tree: Vec<TreeEntry>,
}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
}

pub fn manifest_paths(tree_json: &str) -> Result<Vec<String>, String> {
    let tree: Tree = serde_json::from_str(tree_json).map_err(|e| format!("Arbre GitHub illisible : {e}"))?;
    Ok(tree
        .tree
        .into_iter()
        .map(|e| e.path)
        .filter(|p| p == "horizon-mod.toml" || p.ends_with("/horizon-mod.toml"))
        .collect())
}

pub fn pinned_commit(manifest: &str) -> Option<String> {
    let value: toml::Table = manifest.parse().ok()?;
    let pin = value.get("native")?.get("horizon")?.as_str()?;
    (pin.len() == 40 && pin.chars().all(|c| c.is_ascii_hexdigit())).then(|| pin.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests() {
        let m = parse_manifest(r#"{"server": "minetour.mamahub.fr"}"#).unwrap();
        assert_eq!(m.server.as_deref(), Some("minetour.mamahub.fr"));
        assert!(m.horizon_version.is_none() && m.message.is_none() && m.test_server.is_none());

        // Fields a later launcher may add are ignored.
        let m = parse_manifest(
            r#"{"server": "a.example:25570", "horizon_version": "nightly-x",
                "message": "Maintenance ce soir", "voice": {"port": 24454}}"#,
        )
        .unwrap();
        assert_eq!(m.horizon_version.as_deref(), Some("nightly-x"));
        assert_eq!(m.message.as_deref(), Some("Maintenance ce soir"));

        assert!(parse_manifest("{}").unwrap().server.is_none());
        assert!(parse_manifest("<html>").is_err());
    }

    #[test]
    fn the_shipped_manifest_reads() {
        let m = parse_manifest(include_str!("../minetour.json")).unwrap();
        assert_eq!(m.server.as_deref(), Some(DEFAULT_SERVER));
        assert_eq!(m.test_server.as_deref(), Some(DEFAULT_TEST_SERVER));
    }

    #[test]
    fn dev_tag_commit() {
        let refs = "001e# service=git-upload-pack\n\
000001597be2ac83ebd08f91f79cd6ce5c27d83e98917059 HEAD\0multi_ack thin-pack symref=HEAD:refs/heads/main\n\
003d7be2ac83ebd08f91f79cd6ce5c27d83e98917059 refs/heads/main\n\
003b985d271a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e refs/tags/dev\n\
003e2c76781c64dc28253b91b3a2e15a62401767acc9 refs/tags/v0.6.5\n\
0041017b5332a2daddc619c975288bb5241d49305b2a refs/tags/v0.6.5^{}\n\
0000";
        assert_eq!(
            tag_commit(refs, "dev").as_deref(),
            Some("985d271a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e")
        );
        // An annotated tag: its commit, not the tag object.
        assert_eq!(
            tag_commit(refs, "v0.6.5").as_deref(),
            Some("017b5332a2daddc619c975288bb5241d49305b2a")
        );
        assert_eq!(tag_commit(refs, "de"), None);
        assert_eq!(tag_commit(refs, "v0.6"), None);
        assert_eq!(tag_commit("<html>", "dev"), None);
        assert_eq!(tag_commit("003bnot-a-sha refs/tags/dev\n", "dev"), None);
    }

    #[test]
    fn only_fixed_refs_are_kept() {
        assert!(fixed("v1.2.0"));
        assert!(fixed("985d271a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e"));
        assert!(!fixed("HEAD"));
        assert!(!fixed("main"));
        assert!(!fixed("dev"));
        assert!(!fixed("v1.2.0-rc"));
        assert!(!fixed("985d271"));
    }

    #[test]
    fn latest_tag_from_redirect() {
        assert_eq!(
            tag_of("https://github.com/corentinlange/minetour/releases/tag/v0.4.0").as_deref(),
            Some("v0.4.0")
        );
        assert_eq!(tag_of("https://github.com/corentinlange/minetour/releases"), None);
        assert_eq!(tag_of(""), None);
    }

    #[test]
    fn manifests_and_pins() {
        let tree = r#"{"sha":"x","tree":[
            {"path":"README.md","type":"blob"},
            {"path":"both/police/horizon-mod.toml","type":"blob"},
            {"path":"client/voice-chat/horizon-mod.toml","type":"blob"},
            {"path":"launcher/Cargo.toml","type":"blob"}],"truncated":false}"#;
        assert_eq!(
            manifest_paths(tree).unwrap(),
            vec![
                "both/police/horizon-mod.toml",
                "client/voice-chat/horizon-mod.toml"
            ]
        );

        let manifest = r#"id = "police"
version = "0.1.0"

[native]
game = "26.3"
horizon = "11cd4438f756aa5ed1fb90802dfde0cf7a9e38be"
mixins = "e59da9094f0c2fdda6c627fe9eff22dec6a906f0"
"#;
        assert_eq!(
            pinned_commit(manifest).as_deref(),
            Some("11cd4438f756aa5ed1fb90802dfde0cf7a9e38be")
        );
        assert_eq!(pinned_commit("id = \"x\"\n"), None);
        assert_eq!(pinned_commit("[native]\nhorizon = \"main\"\n"), None);
    }
}
