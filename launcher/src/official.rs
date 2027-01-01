//! The official Horizon of the commit the mods pin, set up by Minetour itself rather than by the
//! Horizon launcher, which refuses SDKs newer than itself: from the list Horizon signs
//! (install.rs), the commit's Nightly for this computer is installed as a local developer base,
//! as `developer-install` does, and the compiled slices of its SDK for this computer are unpacked
//! into one folder, the prebuilt game the mods compile against (HORIZON_LAUNCHER_DEVELOPER_SDK).
//! Every file is checked against the SHA-256 the signed list gives for it.

use crate::horizon;
use crate::install::{self, Releases};
use crate::settings;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};

pub const SDK: &str = "HORIZON_LAUNCHER_DEVELOPER_SDK";

pub const INTEL: &str = "Les Mac Intel ne sont pas pris en charge : Horizon ne publie de quoi compiler les mods \
que pour les Mac Apple (M1 et suivants).";

pub const WINDOWS_ARM: &str = "Les PC Windows ARM ne sont pas pris en charge : Horizon ne publie de quoi compiler \
les mods que pour Windows x64 (processeurs Intel ou AMD).";

pub const OTHER: &str = "Ce système n'est pas pris en charge : Horizon ne publie de quoi compiler les mods que pour \
Windows x64, Linux x64 et les Mac Apple (M1 et suivants).";

/// The SDK's compiled slices a mod build reads.
const SLICES: [&str; 3] = ["runtime", "api", "engine"];

/// What Horizon publishes for one kind of computer: the Nightly's file and the SDK's target.
#[derive(Debug, PartialEq)]
pub struct Platform {
    pub nightly: &'static str,
    pub target: &'static str,
}

/// The platform of `os` and `arch` (as in std::env::consts), or why the mods can't be built there.
pub fn platform(os: &str, arch: &str) -> Result<Platform, String> {
    let (nightly, target) = match (os, arch) {
        ("macos", "aarch64") => ("horizon-macos-arm64.zip", "aarch64-apple-darwin"),
        ("windows", "x86_64") => ("horizon-windows-x64.zip", "x86_64-pc-windows-gnu"),
        ("linux", "x86_64") => ("horizon-linux-x86_64.tar.gz", "x86_64-unknown-linux-gnu"),
        ("macos", _) => return Err(INTEL.into()),
        ("windows", _) => return Err(WINDOWS_ARM.into()),
        _ => return Err(OTHER.into()),
    };
    Ok(Platform { nightly, target })
}

pub fn this_platform() -> Result<Platform, String> {
    platform(std::env::consts::OS, std::env::consts::ARCH)
}

/// A file of the signed list.
#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub tag: String,
    pub name: String,
    pub sha256: String,
}

/// What `commit` needs on one platform: its Nightly, and its SDK's slices.
pub struct Found {
    releases: Releases,
    pub nightly: Asset,
    slices: Vec<Asset>,
    target: &'static str,
}

/// The Nightly and SDK slices of `commit` for `platform` in the list; None unless all are there.
pub fn assets(releases: &Releases, commit: &str, platform: &Platform) -> Option<(Asset, Vec<Asset>)> {
    let asset = |tag: &str, name: &str| {
        let tag = releases.tags.iter().find(|t| t.tag == tag)?;
        let file = tag.files.iter().find(|f| f.name == name)?;
        Some(Asset {
            tag: tag.tag.clone(),
            name: name.to_string(),
            sha256: file.sha256.to_ascii_lowercase(),
        })
    };
    // nightly-2026-12-13-7ec3f5b; the SDK's tag has the whole commit.
    let nightly = releases
        .tags
        .iter()
        .filter(|t| t.tag.starts_with("nightly-") && horizon::game_tag_of(&t.tag, commit))
        .find_map(|t| asset(&t.tag, platform.nightly))?;
    let sdk = format!("sdk-{commit}");
    let slices = SLICES
        .iter()
        .map(|slice| asset(&sdk, &format!("{slice}-{}.tar.xz", platform.target)))
        .collect::<Option<Vec<_>>>()?;
    Some((nightly, slices))
}

/// Minetour's copy of what Horizon published of a commit (.github/workflows/horizon-mirror.yml):
/// the files, and the list Horizon signed them in.
const MIRROR: &str = "https://github.com/corentinlange/minetour/releases/download/horizon-";

/// What Horizon publishes of `commit` for this computer, or published and Minetour kept a copy
/// of (Horizon keeps compiled SDKs for its latest Nightlies only); None when neither has it all.
pub fn find(commit: &str) -> Result<Option<Found>, String> {
    let platform = this_platform()?;
    let releases = install::releases()?;
    if let Some(found) = found(releases, commit, &platform) {
        return Ok(Some(found));
    }
    Ok(mirrored(commit).and_then(|releases| found(releases, commit, &platform)))
}

fn found(releases: Releases, commit: &str, platform: &Platform) -> Option<Found> {
    let (nightly, slices) = assets(&releases, commit, platform)?;
    Some(Found {
        releases,
        nightly,
        slices,
        target: platform.target,
    })
}

/// The list of Minetour's copy of `commit`, its files downloaded from the copy: still checked
/// against Horizon's signature and sums. None when there is no copy.
fn mirrored(commit: &str) -> Option<Releases> {
    let base = format!("{MIRROR}{}", &commit[..7]);
    let mut releases = install::releases_at(&format!("{base}/releases.json")).ok()?;
    releases.bases = vec![format!("{base}/{{file}}")];
    Some(releases)
}

/// One commit's official Horizon, set up: its developer base's tag and its SDK folder.
pub struct Package {
    pub tag: String,
    pub sdk: PathBuf,
}

/// official.json, beside the SDK, written last.
#[derive(Serialize, Deserialize)]
struct About {
    commit: String,
    tag: String,
}

/// Where Minetour keeps `commit`'s SDK.
pub fn folder(commit: &str) -> Result<PathBuf, String> {
    settings::config_dir()
        .map(|dir| dir.join("horizon-official").join(commit))
        .ok_or_else(|| "Dossier de l'application introuvable.".into())
}

/// `commit`'s official Horizon, if it was set up (its base may have been removed since).
pub fn installed(commit: &str) -> Option<Package> {
    installed_in(&folder(commit).ok()?, commit)
}

fn installed_in(dir: &Path, commit: &str) -> Option<Package> {
    let about: About = serde_json::from_str(&fs::read_to_string(dir.join("official.json")).ok()?).ok()?;
    let sdk = dir.join("sdk");
    (about.commit == commit && sdk.join("horizon-prebuilt.json").is_file())
        .then_some(Package { tag: about.tag, sdk })
}

/// Downloads, checks and sets up what `find` found: the SDK into `dir` ([`folder`]), the Nightly
/// as a developer base into `versions` (the Horizon launcher's). What is already there stays.
pub fn fetch(
    commit: &str,
    found: &Found,
    dir: &Path,
    versions: &Path,
    progress: &mut dyn FnMut(String),
) -> Result<Package, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let sdk = dir.join("sdk");
    if !sdk.join("horizon-prebuilt.json").is_file() {
        let part = dir.join("sdk.part");
        let _ = fs::remove_dir_all(&part);
        fs::create_dir_all(&part).map_err(|e| format!("{}: {e}", part.display()))?;
        for (n, slice) in found.slices.iter().enumerate() {
            let what = format!(
                "Téléchargement du jeu précompilé ({}/{})",
                n + 1,
                found.slices.len()
            );
            let archive = save(found, slice, dir, &what, progress)?;
            progress(format!("Décompression de {}…", slice.name));
            let unpacked = unpack(&archive, &part);
            let _ = fs::remove_file(&archive);
            unpacked.map_err(|e| format!("Décompression de {} impossible : {e}", slice.name))?;
        }
        check_identity(&part, commit, found.target)?;
        let _ = fs::remove_dir_all(&sdk);
        fs::rename(&part, &sdk).map_err(|e| format!("{}: {e}", sdk.display()))?;
    }
    let about = installed_in(dir, commit).map(|p| p.tag);
    let tag = match about.filter(|tag| versions.join(tag).join(".installed").is_file()) {
        Some(tag) => tag,
        None => {
            let what = format!("Téléchargement d'Horizon {}", &commit[..7]);
            let archive = save(found, &found.nightly, dir, &what, progress)?;
            progress("Installation d'Horizon…".into());
            let tag = install_base(&archive, commit, versions);
            let _ = fs::remove_file(&archive);
            let tag = tag?;
            let about = About {
                commit: commit.to_string(),
                tag: tag.clone(),
            };
            let text = serde_json::to_string_pretty(&about).map_err(|e| e.to_string())?;
            fs::write(dir.join("official.json"), text).map_err(|e| e.to_string())?;
            tag
        }
    };
    Ok(Package { tag, sdk })
}

/// Downloads `asset` into `dir` and checks it against the list.
fn save(
    found: &Found,
    asset: &Asset,
    dir: &Path,
    what: &str,
    progress: &mut dyn FnMut(String),
) -> Result<PathBuf, String> {
    let path = dir.join(&asset.name);
    let file = install::File {
        name: asset.name.clone(),
        sha256: asset.sha256.clone(),
    };
    let got = install::save(&found.releases, &asset.tag, &file, &path, what, progress);
    match got {
        Ok(sum) if sum == asset.sha256 => Ok(path),
        Ok(_) => {
            let _ = fs::remove_file(&path);
            Err(format!(
                "{} téléchargé n'est pas celui que Horizon a signé (somme de contrôle différente) : réessaie.",
                asset.name
            ))
        }
        Err(e) => {
            let _ = fs::remove_file(&path);
            Err(e)
        }
    }
}

/// The SDK says which commit, target and side it was built for (horizon-prebuilt.json).
fn check_identity(sdk: &Path, commit: &str, target: &str) -> Result<(), String> {
    #[derive(Deserialize)]
    struct Identity {
        commit: String,
        target: String,
        side: String,
    }
    let file = sdk.join("horizon-prebuilt.json");
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let id: Identity = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    if id.commit != commit || id.target != target || id.side != "client" {
        return Err(format!(
            "Le jeu précompilé téléchargé n'est pas celui d'Horizon {} pour {target}.",
            &commit[..7]
        ));
    }
    Ok(())
}

/// Installs the Nightly `archive` (one folder inside) into `versions` as `developer-install`
/// would: developer.json naming the commit, under the tag the files' digest gives, marked
/// complete last. Returns the tag.
fn install_base(archive: &Path, commit: &str, versions: &Path) -> Result<String, String> {
    let staging = versions.join(format!(".minetour-{}", &commit[..7]));
    let _ = fs::remove_dir_all(&staging);
    let result = (|| {
        fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
        unpack(archive, &staging).map_err(|e| format!("Décompression d'Horizon impossible : {e}"))?;
        let game = only_folder(&staging)?;
        let record = serde_json::json!({ "revision": commit }).to_string();
        fs::write(game.join("developer.json"), record).map_err(|e| e.to_string())?;
        let tag = format!("developer-{}", digest(&game)?);
        let target = versions.join(&tag);
        if !target.join(".installed").is_file() {
            fs::write(game.join(".installed"), "").map_err(|e| e.to_string())?;
            let _ = fs::remove_dir_all(&target);
            fs::rename(&game, &target).map_err(|e| format!("{}: {e}", target.display()))?;
        }
        Ok(tag)
    })();
    let _ = fs::remove_dir_all(&staging);
    result
}

/// The one folder `dir` holds, as Horizon's archives have it (horizon-windows-x64/…).
fn only_folder(dir: &Path) -> Result<PathBuf, String> {
    let entries: Vec<_> = fs::read_dir(dir)
        .and_then(|list| list.collect::<io::Result<Vec<_>>>())
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    match entries.as_slice() {
        [entry] if entry.path().is_dir() => Ok(entry.path()),
        _ => Err("L'archive d'Horizon n'a pas la forme attendue (un seul dossier).".into()),
    }
}

/// Unpacks a .zip, .tar.gz or .tar.xz into `into`. Paths that would leave it are refused.
fn unpack(archive: &Path, into: &Path) -> io::Result<()> {
    let file = BufReader::new(fs::File::open(archive)?);
    let name = archive.to_string_lossy();
    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(file).map_err(io::Error::other)?;
        zip.extract(into).map_err(io::Error::other)
    } else if name.ends_with(".tar.gz") {
        tar::Archive::new(flate2::read::GzDecoder::new(file)).unpack(into)
    } else if name.ends_with(".tar.xz") {
        tar::Archive::new(lzma_rust2::XzReader::new(file, true)).unpack(into)
    } else {
        Err(io::Error::other(format!("{name} : format inconnu")))
    }
}

/// The Horizon launcher's developer tag digest (developer_install.rs `digest_tree`).
pub fn digest(root: &Path) -> Result<String, String> {
    fn walk(dir: &Path, hash: &mut Sha256) -> io::Result<()> {
        let mut entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name();
            let name = name.as_encoded_bytes();
            hash.update((name.len() as u64).to_le_bytes());
            hash.update(name);
            let kind = entry.file_type()?;
            if kind.is_dir() {
                hash.update(b"directory");
                walk(&entry.path(), hash)?;
                hash.update(b"end");
            } else if kind.is_file() {
                let mut file = fs::File::open(entry.path())?;
                hash.update(b"file");
                hash.update(file.metadata()?.len().to_le_bytes());
                io::copy(&mut file, hash)?;
            } else {
                return Err(io::Error::other(format!(
                    "{}: ni fichier ni dossier",
                    entry.path().display()
                )));
            }
        }
        Ok(())
    }
    let mut hash = Sha256::new();
    walk(root, &mut hash).map_err(|e| e.to_string())?;
    Ok(format!("{:x}", hash.finalize()))
}

/// Pairs of revision and tag in `versions --installed` (text), whose developer builds read
/// "Local unsigned developer build · REVISION · TAG  prepared".
pub fn developer_builds(text: &str) -> Vec<(&str, &str)> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split(" · ").skip(1);
            let revision = parts.next()?.trim();
            let tag = parts.next()?.split_whitespace().next()?;
            (revision.len() == 40).then_some((revision, tag))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const COMMIT: &str = "7ec3f5b46c2cd06bff377e8080bffef3e7edff19";

    #[test]
    fn platforms() {
        let mac = platform("macos", "aarch64").unwrap();
        assert_eq!(mac.nightly, "horizon-macos-arm64.zip");
        assert_eq!(mac.target, "aarch64-apple-darwin");
        let windows = platform("windows", "x86_64").unwrap();
        assert_eq!(windows.nightly, "horizon-windows-x64.zip");
        assert_eq!(windows.target, "x86_64-pc-windows-gnu");
        let linux = platform("linux", "x86_64").unwrap();
        assert_eq!(linux.nightly, "horizon-linux-x86_64.tar.gz");
        assert_eq!(linux.target, "x86_64-unknown-linux-gnu");
        // No SDK for them: a message rather than a build that fails.
        assert_eq!(platform("macos", "x86_64"), Err(INTEL.into()));
        assert_eq!(platform("windows", "aarch64"), Err(WINDOWS_ARM.into()));
        assert_eq!(platform("linux", "aarch64"), Err(OTHER.into()));
        assert_eq!(platform("freebsd", "x86_64"), Err(OTHER.into()));
        assert!(this_platform().is_ok() || !cfg!(target_arch = "x86_64") || cfg!(target_os = "macos"));
    }

    /// A list as releases.json's payload has it, with the files of `nightly` and `sdk`.
    fn releases(base: &str, nightly: &[(&str, &str)], sdk: &[(&str, &str)]) -> Releases {
        let files = |list: &[(&str, &str)]| {
            list.iter()
                .map(|(name, sum)| serde_json::json!({ "name": name, "sha256": sum, "size": 1 }))
                .collect::<Vec<_>>()
        };
        serde_json::from_value(serde_json::json!({
            "role": "releases", "epoch": 1, "bases": [base],
            "tags": [
                { "tag": "launcher@0.2.109", "files": [] },
                { "tag": "nightly-2026-12-06-11cd443", "files": files(&[("horizon-linux-x86_64.tar.gz", "00")]) },
                { "tag": "nightly-2026-12-13-7ec3f5b", "files": files(nightly) },
                { "tag": format!("sdk-{COMMIT}"), "files": files(sdk) },
            ]
        }))
        .unwrap()
    }

    fn linux_sdk() -> Vec<(&'static str, &'static str)> {
        vec![
            ("runtime-x86_64-unknown-linux-gnu.tar.xz", "AA"),
            ("api-x86_64-unknown-linux-gnu.tar.xz", "bb"),
            ("engine-x86_64-unknown-linux-gnu.tar.xz", "cc"),
            ("engine-x86_64-unknown-linux-gnu-server.tar.xz", "dd"),
        ]
    }

    #[test]
    fn assets_of_a_commit() {
        let linux = platform("linux", "x86_64").unwrap();
        let list = releases("x", &[("horizon-linux-x86_64.tar.gz", "11")], &linux_sdk());
        let (nightly, slices) = assets(&list, COMMIT, &linux).unwrap();
        assert_eq!(nightly.tag, "nightly-2026-12-13-7ec3f5b");
        assert_eq!(nightly.name, "horizon-linux-x86_64.tar.gz");
        let names: Vec<_> = slices
            .iter()
            .map(|s| (s.name.as_str(), s.sha256.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("runtime-x86_64-unknown-linux-gnu.tar.xz", "aa"),
                ("api-x86_64-unknown-linux-gnu.tar.xz", "bb"),
                ("engine-x86_64-unknown-linux-gnu.tar.xz", "cc"),
            ]
        );
        assert!(slices.iter().all(|s| s.tag == format!("sdk-{COMMIT}")));

        // No Nightly for this system, a slice missing, or another commit: nothing.
        let mac = platform("macos", "aarch64").unwrap();
        assert!(assets(&list, COMMIT, &mac).is_none());
        let mut partial = linux_sdk();
        partial.remove(1);
        let list = releases("x", &[("horizon-linux-x86_64.tar.gz", "11")], &partial);
        assert!(assets(&list, COMMIT, &linux).is_none());
        let list = releases("x", &[("horizon-linux-x86_64.tar.gz", "11")], &linux_sdk());
        assert!(assets(&list, "11cd4438f756aa5ed1fb90802dfde0cf7a9e38be", &linux).is_none());
        assert!(assets(&list, "7ec", &linux).is_none());
    }

    fn sha256(path: &Path) -> String {
        format!("{:x}", Sha256::digest(fs::read(path).unwrap()))
    }

    /// A tar.xz of `files`, as the SDK's slices are made.
    fn tar_xz(path: &Path, files: &[(&str, &str)]) {
        let options = lzma_rust2::XzOptions::with_preset(1);
        let xz = lzma_rust2::XzWriter::new(fs::File::create(path).unwrap(), options).unwrap();
        let mut tar = tar::Builder::new(xz);
        for (name, text) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(0o644);
            tar.append_data(&mut header, name, text.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
    }

    fn tar_gz(path: &Path, files: &[(&str, &str)]) {
        let gz = flate2::write::GzEncoder::new(fs::File::create(path).unwrap(), Default::default());
        let mut tar = tar::Builder::new(gz);
        for (name, text) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(0o755);
            tar.append_data(&mut header, name, text.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap().flush().unwrap();
    }

    #[test]
    fn sets_up_a_commit_from_checked_files() {
        let scratch = std::env::temp_dir().join(format!("minetour-official-{}", std::process::id()));
        let _ = fs::remove_dir_all(&scratch);
        let (served, versions) = (scratch.join("served"), scratch.join("versions"));
        let sdk_tag = format!("sdk-{COMMIT}");
        fs::create_dir_all(served.join("nightly-2026-12-13-7ec3f5b")).unwrap();
        fs::create_dir_all(served.join(&sdk_tag)).unwrap();
        fs::create_dir_all(&versions).unwrap();

        let nightly = served.join("nightly-2026-12-13-7ec3f5b/horizon-linux-x86_64.tar.gz");
        tar_gz(
            &nightly,
            &[
                ("horizon-linux-x86_64/horizon-client", "game"),
                ("horizon-linux-x86_64/exporters/a.jar", "jar"),
            ],
        );
        let identity = serde_json::json!({
            "commit": COMMIT, "target": "x86_64-unknown-linux-gnu", "side": "client", "rustc": "rustc 1.99.1"
        })
        .to_string();
        let mut sdk = Vec::new();
        for slice in SLICES {
            let name = format!("{slice}-x86_64-unknown-linux-gnu.tar.xz");
            let path = served.join(&sdk_tag).join(&name);
            let inside = format!("./{slice}/lib{slice}.so");
            let mut files = vec![(inside.as_str(), slice)];
            if slice == "runtime" {
                files.push(("./horizon-prebuilt.json", identity.as_str()));
            }
            tar_xz(&path, &files);
            sdk.push((name, sha256(&path)));
        }
        let sdk: Vec<_> = sdk.iter().map(|(n, s)| (n.as_str(), s.as_str())).collect();
        let base = format!("{}/{{tag}}/{{file}}", served.display());
        let linux = platform("linux", "x86_64").unwrap();

        // A Nightly whose sum isn't the list's is refused, and nothing is installed.
        let list = releases(&base, &[("horizon-linux-x86_64.tar.gz", &"0".repeat(64))], &sdk);
        let (nightly_asset, slices) = assets(&list, COMMIT, &linux).unwrap();
        let found = Found {
            releases: list,
            nightly: nightly_asset,
            slices,
            target: linux.target,
        };
        let dir = scratch.join("minetour/horizon-official").join(COMMIT);
        let error = fetch(COMMIT, &found, &dir, &versions, &mut |_| {}).err().unwrap();
        assert!(error.contains("somme de contrôle"), "{error}");
        assert_eq!(fs::read_dir(&versions).unwrap().count(), 0);
        assert!(installed_in(&dir, COMMIT).is_none());

        let list = releases(&base, &[("horizon-linux-x86_64.tar.gz", &sha256(&nightly))], &sdk);
        let (nightly_asset, slices) = assets(&list, COMMIT, &linux).unwrap();
        let found = Found {
            releases: list,
            nightly: nightly_asset,
            slices,
            target: linux.target,
        };
        let package = fetch(COMMIT, &found, &dir, &versions, &mut |_| {}).unwrap();
        assert_eq!(package.sdk, dir.join("sdk"));
        for slice in SLICES {
            assert!(package.sdk.join(format!("{slice}/lib{slice}.so")).is_file());
        }
        let game = versions.join(&package.tag);
        assert!(package.tag.starts_with("developer-"));
        assert_eq!(
            fs::read_to_string(game.join("developer.json")).unwrap(),
            format!("{{\"revision\":\"{COMMIT}\"}}")
        );
        assert!(game.join("exporters/a.jar").is_file() && game.join(".installed").is_file());
        // The tag is the digest of the files, without the mark written after it.
        fs::remove_file(game.join(".installed")).unwrap();
        assert_eq!(package.tag, format!("developer-{}", digest(&game).unwrap()));
        fs::write(game.join(".installed"), "").unwrap();
        // Only the base and the SDK are left: no archive, no staging folder.
        assert_eq!(fs::read_dir(&versions).unwrap().count(), 1);
        let mut left: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["official.json", "sdk"]);
        assert_eq!(installed_in(&dir, COMMIT).unwrap().tag, package.tag);

        // Set up already: nothing is downloaded again.
        fs::remove_dir_all(&served).unwrap();
        let again = fetch(COMMIT, &found, &dir, &versions, &mut |_| {}).unwrap();
        assert_eq!(again.tag, package.tag);

        // An SDK for another target is refused.
        assert!(check_identity(&package.sdk, COMMIT, "aarch64-apple-darwin").is_err());
        assert!(check_identity(&package.sdk, &COMMIT.replace('7', "8"), linux.target).is_err());
        fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn installed_developer_builds() {
        let text = "  nightly-2026-11-22-f1bb66f  prepared\n\
            * Local unsigned developer build · 11cd4438f756aa5ed1fb90802dfde0cf7a9e38be · native-11cd443-92e0994260db  prepared\n\
            \x20 Local unsigned developer build · 11cd4438f756aa5ed1fb90802dfde0cf7a9e38be · developer-0fbc888f  not prepared\n";
        assert_eq!(
            developer_builds(text),
            vec![
                (
                    "11cd4438f756aa5ed1fb90802dfde0cf7a9e38be",
                    "native-11cd443-92e0994260db"
                ),
                ("11cd4438f756aa5ed1fb90802dfde0cf7a9e38be", "developer-0fbc888f"),
            ]
        );
        assert!(developer_builds("").is_empty());
    }

    #[test]
    fn digest_is_the_horizon_launchers() {
        let dir = std::env::temp_dir().join(format!("minetour-digest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("b/empty")).unwrap();
        fs::write(dir.join("a.txt"), "hello").unwrap();
        fs::write(dir.join("b/c"), "").unwrap();
        let mut want = Sha256::new();
        for part in [
            &5u64.to_le_bytes()[..],
            b"a.txt",
            b"file",
            &5u64.to_le_bytes(),
            b"hello",
            &1u64.to_le_bytes(),
            b"b",
            b"directory",
            &1u64.to_le_bytes(),
            b"c",
            b"file",
            &0u64.to_le_bytes(),
            &5u64.to_le_bytes(),
            b"empty",
            b"directory",
            b"end",
            b"end",
        ] {
            want.update(part);
        }
        assert_eq!(digest(&dir).unwrap(), format!("{:x}", want.finalize()));
        fs::remove_dir_all(&dir).unwrap();
    }
}
