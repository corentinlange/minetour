//! Installs the official Horizon launcher when it isn't there, for this user only (no
//! administrator): its latest release from the list Horizon signs (docs/security.md, "Signed
//! lists"), each file checked against the SHA-256 that list pins.

use crate::download;
use crate::horizon::{self, Launcher};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::Deserialize;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const DIST: &str = "https://dl.playhorizon.dev/dist";
/// roles-1.json, which the Horizon launcher builds in and starts from: its root (1 of 1) and the
/// key of the releases list. Later roles files are followed from there.
const EPOCH: u64 = 1;
const ROOT: &[&str] = &["M552DlGPycMhcT7WEZ9xWhkUE+tAUO1KSNOx1sdQ9lU="];
const RELEASES_KEYS: &[&str] = &["m++JJAsVOqwwVfOArWR4yvwctB7mxJbeapvFs2ZcUfw="];

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signatures: Vec<String>,
}

/// releases.json: what Horizon publishes (launchers, Nightlies, SDKs), each file with its SHA-256.
#[derive(Deserialize)]
pub struct Releases {
    role: String,
    epoch: u64,
    /// Where files are: "https://dl.playhorizon.dev/{tag}/{file}".
    pub bases: Vec<String>,
    pub tags: Vec<Tag>,
}

#[derive(Deserialize)]
pub struct Tag {
    pub tag: String,
    #[serde(default)]
    pub files: Vec<File>,
}

#[derive(Deserialize)]
pub struct File {
    pub name: String,
    pub sha256: String,
}

#[derive(Deserialize)]
struct Roles {
    epoch: u64,
    root: Root,
    releases: Vec<String>,
}

#[derive(Deserialize)]
struct Root {
    keys: Vec<String>,
    threshold: usize,
}

/// The release file for this computer.
fn asset() -> Result<&'static str, String> {
    let name = if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "horizon-launcher-macos-arm64.zip"
        } else {
            "horizon-launcher-macos-x64.zip"
        }
    } else if cfg!(windows) {
        if cfg!(target_arch = "aarch64") {
            "horizon-launcher-setup-arm64.exe"
        } else {
            "horizon-launcher-setup.exe"
        }
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "horizon-launcher-linux-x86_64.tar.gz"
    } else {
        return Err("Horizon ne publie pas de launcher pour ce système : installe-le à la main.".into());
    };
    Ok(name)
}

/// Downloads and installs the latest Horizon launcher, and returns it.
pub fn install(progress: &mut dyn FnMut(String)) -> Result<Launcher, String> {
    let name = asset()?;
    let releases = releases()?;
    let tag = latest_launcher(&releases.tags).ok_or("Aucun launcher Horizon dans la liste des versions.")?;
    let file = tag
        .files
        .iter()
        .find(|f| f.name == name)
        .ok_or_else(|| format!("Le launcher Horizon {} n'a pas de {name}.", tag.tag))?;
    progress(format!(
        "Launcher Horizon {}",
        tag.tag.trim_start_matches("launcher@")
    ));

    let temp = std::env::temp_dir().join(format!("minetour-horizon-{}", std::process::id()));
    fs::create_dir_all(&temp).map_err(|e| format!("{}: {e}", temp.display()))?;
    let result = (|| {
        let saved = temp.join(name);
        let what = "Téléchargement du launcher Horizon";
        if save(&releases, &tag.tag, file, &saved, what, progress)? != file.sha256.to_ascii_lowercase() {
            return Err(
                "Le launcher Horizon téléchargé n'est pas celui que Horizon a signé : réessaie.".into(),
            );
        }
        progress("Installation du launcher Horizon…".into());
        put(&saved, &temp)
    })();
    let _ = fs::remove_dir_all(&temp);
    let program = result?;
    if !program.is_file() {
        return Err(format!(
            "Launcher Horizon introuvable après l'installation : {}",
            program.display()
        ));
    }
    Ok(Launcher::at(program))
}

/// Where it goes: MINETOUR_HORIZON_INSTALL_DIR (tests), else the system's per-user place.
fn folder(default: impl FnOnce() -> Option<PathBuf>) -> Result<PathBuf, String> {
    std::env::var_os("MINETOUR_HORIZON_INSTALL_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(default)
        .ok_or_else(|| "Dossier personnel introuvable.".into())
}

/// macOS: Horizon.app, from the zip, into ~/Applications.
#[cfg(target_os = "macos")]
fn put(zip: &Path, temp: &Path) -> Result<PathBuf, String> {
    let into = folder(|| dirs::home_dir().map(|h| h.join("Applications")))?;
    let unzipped = temp.join("app");
    run(horizon::command("ditto")
        .arg("-x")
        .arg("-k")
        .arg(zip)
        .arg(&unzipped))?;
    let app = into.join("Horizon.app");
    fs::create_dir_all(&into).map_err(|e| format!("{}: {e}", into.display()))?;
    // Moved in from beside it: the temporary folder may be on another volume.
    let staging = into.join(".Horizon.app.minetour");
    let _ = fs::remove_dir_all(&staging);
    run(horizon::command("ditto")
        .arg(unzipped.join("Horizon.app"))
        .arg(&staging))?;
    let _ = fs::remove_dir_all(&app);
    fs::rename(&staging, &app).map_err(|e| format!("{}: {e}", app.display()))?;
    Ok(horizon::program_in(&app))
}

/// Linux: the program, from the tar.gz, into ~/.local/bin, and an entry in the applications menu.
#[cfg(target_os = "linux")]
fn put(archive: &Path, temp: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;
    let into = folder(|| dirs::home_dir().map(|h| h.join(".local/bin")))?;
    run(horizon::command("tar")
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(temp))?;
    let program = into.join("horizon-launcher");
    let staging = into.join(".horizon-launcher.minetour");
    fs::create_dir_all(&into).map_err(|e| format!("{}: {e}", into.display()))?;
    fs::copy(temp.join("horizon-launcher"), &staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    fs::set_permissions(&staging, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    fs::rename(&staging, &program).map_err(|e| format!("{}: {e}", program.display()))?;
    // Not needed to play: Horizon in the menu, as its own install guide does.
    let _ = horizon::command(&program).arg("desktop-entry").output();
    Ok(program)
}

/// Windows: the official setup, without its window (`setup --quiet`), into
/// %LOCALAPPDATA%\Programs\Horizon Launcher with a Start menu entry; it prints the program.
#[cfg(windows)]
fn put(setup: &Path, _temp: &Path) -> Result<PathBuf, String> {
    let mut command = horizon::command(setup);
    command.args(["setup", "--quiet"]);
    if let Ok(dir) = folder(|| None) {
        command.arg("--dir").arg(dir);
    }
    let output = command
        .output()
        .map_err(|e| format!("Installation impossible : {e}"))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "L'installation du launcher Horizon a échoué : {}",
            said.trim()
        ));
    }
    let printed = String::from_utf8_lossy(&output.stdout);
    let program = printed.lines().last().unwrap_or_default().trim();
    Ok(PathBuf::from(program))
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn put(_: &Path, _: &Path) -> Result<PathBuf, String> {
    Err("Installe le launcher Horizon à la main.".into())
}

#[cfg(unix)]
fn run(command: &mut std::process::Command) -> Result<(), String> {
    let output = command.output().map_err(|e| format!("{command:?}: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let said = String::from_utf8_lossy(&output.stderr);
        Err(format!("Installation impossible : {}", said.trim()))
    }
}

/// The highest launcher@X.Y.Z.
fn latest_launcher(tags: &[Tag]) -> Option<&Tag> {
    let version = |tag: &Tag| -> Option<Vec<u64>> {
        let text = tag.tag.strip_prefix("launcher@")?;
        text.split('.').map(|n| n.parse().ok()).collect()
    };
    tags.iter()
        .filter(|t| version(t).is_some())
        .max_by_key(|t| version(t))
}

/// Saves `file` of `tag` to `path`, from the first of the list's hosts that has it, and returns
/// its SHA-256 (for the caller to check against the list's).
pub fn save(
    releases: &Releases,
    tag: &str,
    file: &File,
    path: &Path,
    what: &str,
    progress: &mut dyn FnMut(String),
) -> Result<String, String> {
    let mut got = Err("La liste des versions d'Horizon ne dit pas où le télécharger.".to_string());
    for base in &releases.bases {
        let url = base.replace("{tag}", tag).replace("{file}", &file.name);
        got = download::save(&url, path, what, progress);
        if got.is_ok() {
            break;
        }
    }
    got
}

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let (reader, _) = download::open(url)?;
    let mut bytes = Vec::new();
    reader
        .take(16 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{url}: {e}"))?;
    Ok(bytes)
}

/// releases.json, signed by a key of the releases role of the roles its epoch names.
pub fn releases() -> Result<Releases, String> {
    releases_at(&format!("{DIST}/releases.json"))
}

/// A releases.json as Horizon signed it, from `url`: Horizon's, or a copy of an older one.
pub fn releases_at(url: &str) -> Result<Releases, String> {
    let envelope = parse(&fetch(url)?)?;
    let payload = decode(&envelope.payload)?;
    let releases: Releases = serde_json::from_slice(&payload)
        .map_err(|e| format!("Liste des versions d'Horizon illisible : {e}"))?;
    let keys = releases_keys(releases.epoch)?;
    if releases.role != "releases" || signers("releases", &payload, &envelope.signatures, &keys) == 0 {
        return Err(
            "La liste des versions d'Horizon n'est pas signée par Horizon : rien n'est installé.".into(),
        );
    }
    Ok(releases)
}

/// The releases role's keys at `epoch`: built in for the first, else from each roles file after
/// it, each signed by the root before it and by its own.
fn releases_keys(epoch: u64) -> Result<Vec<String>, String> {
    let mut root = Root {
        keys: ROOT.iter().map(|k| k.to_string()).collect(),
        threshold: 1,
    };
    let mut keys: Vec<String> = RELEASES_KEYS.iter().map(|k| k.to_string()).collect();
    if !(EPOCH..=EPOCH + 64).contains(&epoch) {
        return Err(format!(
            "Liste des versions d'Horizon d'une époque inconnue ({epoch})."
        ));
    }
    for next in EPOCH + 1..=epoch {
        let envelope = parse(&fetch(&format!("{DIST}/roles-{next}.json"))?)?;
        let payload = decode(&envelope.payload)?;
        let roles: Roles =
            serde_json::from_slice(&payload).map_err(|e| format!("roles-{next}.json illisible : {e}"))?;
        let signed =
            |root: &Root| signers("roles", &payload, &envelope.signatures, &root.keys) >= root.threshold;
        if roles.epoch != next || !signed(&root) || !signed(&roles.root) {
            return Err(format!(
                "roles-{next}.json n'est pas signé par Horizon : rien n'est installé."
            ));
        }
        root = roles.root;
        keys = roles.releases;
    }
    Ok(keys)
}

fn parse(bytes: &[u8]) -> Result<Envelope, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("Liste signée d'Horizon illisible : {e}"))
}

fn decode(text: &str) -> Result<Vec<u8>, String> {
    STANDARD
        .decode(text)
        .map_err(|e| format!("Liste signée d'Horizon illisible : {e}"))
}

/// How many of `keys` signed `payload` as a `kind` list: Ed25519 over "horizon dist v2 KIND\n" + payload.
fn signers(kind: &str, payload: &[u8], signatures: &[String], keys: &[String]) -> usize {
    let mut message = format!("horizon dist v2 {kind}\n").into_bytes();
    message.extend_from_slice(payload);
    let signatures: Vec<Signature> = signatures
        .iter()
        .filter_map(|s| STANDARD.decode(s).ok())
        .filter_map(|s| Signature::from_slice(&s).ok())
        .collect();
    keys.iter()
        .filter_map(|k| STANDARD.decode(k).ok())
        .filter_map(|k| VerifyingKey::try_from(k.as_slice()).ok())
        .filter(|key| signatures.iter().any(|s| key.verify(&message, s).is_ok()))
        .count()
}

/// The first Horizon launcher known to link the mods on Windows for the Horizon they pin: 0.2.109
/// leaves out imm32, version and dinput8. Minetour turns its self-update off, so it updates it here.
const OLDEST: &str = "0.2.183";

fn too_old(launcher: &Launcher) -> bool {
    horizon::command(&launcher.program)
        .arg("--version")
        .output()
        .is_ok_and(|o| older(&String::from_utf8_lossy(&o.stdout)))
}

/// Whether "horizon-launcher X.Y.Z" is before [`OLDEST`].
fn older(said: &str) -> bool {
    said.split_whitespace()
        .last()
        .is_some_and(|version| crate::update::newer(OLDEST, version))
}

/// The program, when it isn't found, is installed (unless the player chose one).
pub fn locate_or_install(chosen: &str, progress: &mut dyn FnMut(String)) -> Result<Launcher, String> {
    match horizon::locate(chosen) {
        Ok(launcher) if cfg!(windows) && chosen.trim().is_empty() && too_old(&launcher) => {
            progress("Mise à jour du launcher Horizon…".into());
            Ok(install(progress).unwrap_or_else(|e| {
                progress(format!("Launcher Horizon non mis à jour : {e}"));
                launcher
            }))
        }
        Ok(launcher) => Ok(launcher),
        Err(e) if !chosen.trim().is_empty() => Err(e),
        Err(_) => install(progress)
            .map_err(|e| format!("Launcher Horizon introuvable, et son installation a échoué : {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Downloads and installs for real: run with MINETOUR_HORIZON_INSTALL_DIR set to a scratch folder,
    /// `cargo test installs_for_real -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn installs_for_real() {
        assert!(std::env::var_os("MINETOUR_HORIZON_INSTALL_DIR").is_some());
        let launcher = install(&mut |line| println!("{line}")).unwrap();
        let version = horizon::command(&launcher.program)
            .arg("--version")
            .output()
            .unwrap();
        println!("{}", String::from_utf8_lossy(&version.stdout));
        assert!(version.status.success());
    }

    #[test]
    fn newest_launcher() {
        let tags: Vec<Tag> = [
            "nightly-2026-12-06-11cd443",
            "launcher@0.2.9",
            "launcher@0.2.109",
            "launcher@x",
        ]
        .iter()
        .map(|t| Tag {
            tag: t.to_string(),
            files: vec![],
        })
        .collect();
        assert_eq!(latest_launcher(&tags).unwrap().tag, "launcher@0.2.109");
    }

    #[test]
    fn old_launchers() {
        assert!(older("horizon-launcher 0.2.109\n"));
        assert!(!older("horizon-launcher 0.2.183\n"));
        assert!(!older("horizon-launcher 0.3.0\n"));
        assert!(!older(""));
    }

    #[test]
    fn signatures_are_checked() {
        // A list Horizon didn't sign has no signer among its keys.
        let keys: Vec<String> = RELEASES_KEYS.iter().map(|k| k.to_string()).collect();
        let forged = STANDARD.encode([7u8; 64]);
        assert_eq!(signers("releases", b"{}", &[forged], &keys), 0);
        assert!(releases_keys(0).is_err());
        assert_eq!(releases_keys(EPOCH).unwrap(), keys);
        assert!(asset().is_ok() || !cfg!(any(target_os = "macos", windows)));
    }
}
