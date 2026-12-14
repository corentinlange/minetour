//! Macs, when Horizon publishes no macOS game or SDK for the Horizon the mods pin (11cd443):
//! Minetour's own build of it (scripts/horizon-macos.py, published by
//! .github/workflows/horizon-macos.yml), downloaded once per Horizon commit and installed as a
//! local developer base, as `developer-install` does, with the prebuilt game the mods compile
//! against (HORIZON_LAUNCHER_DEVELOPER_SDK). When Horizon publishes both, official.rs is used.

use crate::download;
use crate::github::REPO;
use crate::official::digest;
use crate::settings;
use serde::Deserialize;
use std::fs;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

const ASSET: &str = "horizon-macos-arm64.tar.zst";
const FOLDER: &str = "horizon-macos-arm64";

/// One Horizon commit's build, extracted: `base/` (the developer base) and `sdk/`.
pub struct Package {
    pub dir: PathBuf,
    pub tag: String,
}

#[derive(Deserialize)]
struct About {
    commit: String,
    tag: String,
}

fn root() -> Result<PathBuf, String> {
    settings::config_dir()
        .map(|dir| dir.join("horizon"))
        .ok_or_else(|| "Dossier de l'application introuvable.".into())
}

/// The build of `commit` already downloaded, if any.
pub fn extracted(commit: &str) -> Option<Package> {
    let dir = root().ok()?.join(commit);
    let about: About =
        serde_json::from_str(&fs::read_to_string(dir.join("horizon-macos.json")).ok()?).ok()?;
    let complete =
        dir.join("sdk/horizon-prebuilt.json").is_file() && dir.join("base/developer.json").is_file();
    (about.commit == commit && about.tag.starts_with("developer-") && complete)
        .then_some(Package { dir, tag: about.tag })
}

/// Where the build of `commit` is downloaded from: MINETOUR_HORIZON_MACOS_URL (a URL or a file, for
/// tests), else this repository's release `horizon-macos-<commit>`. Its SHA-256 is beside it.
fn url(commit: &str) -> String {
    std::env::var("MINETOUR_HORIZON_MACOS_URL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| {
            format!(
                "https://github.com/{REPO}/releases/download/horizon-macos-{}/{ASSET}",
                &commit[..7]
            )
        })
}

/// Downloads, checks and extracts the build of `commit`; `progress` gets French lines.
pub fn fetch(commit: &str, progress: &mut dyn FnMut(String)) -> Result<Package, String> {
    let root = root()?;
    fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let url = url(commit);
    let want = checksum(&format!("{url}.sha256"), commit).map_err(not_built)?;
    let part = root.join(format!("{commit}.tar.zst.part"));
    let got = download::save(&url, &part, "Téléchargement d'Horizon", progress).map_err(not_built);
    let got = got.inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })?;
    if got != want {
        let _ = fs::remove_file(&part);
        return Err(
            "Le fichier d'Horizon téléchargé est abîmé (somme de contrôle différente) : réessaie.".into(),
        );
    }
    progress("Décompression…".into());
    let temp = root.join(format!("{commit}.tmp"));
    let _ = fs::remove_dir_all(&temp);
    let unpacked = unpack(&part, &temp);
    let _ = fs::remove_file(&part);
    unpacked.map_err(|e| format!("Décompression impossible : {e}"))?;
    let dir = root.join(commit);
    let _ = fs::remove_dir_all(&dir);
    fs::rename(temp.join(FOLDER), &dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let _ = fs::remove_dir_all(&temp);
    extracted(commit).ok_or_else(|| format!("Le fichier téléchargé n'est pas Horizon {}.", &commit[..7]))
}

fn not_built(error: String) -> String {
    if error.contains("(404)") {
        "Horizon n'est pas encore construit pour Mac pour cette version des mods (ça prend une ou deux \
heures après leur mise à jour) : réessaie plus tard."
            .into()
    } else {
        error
    }
}

/// The SHA-256 a `.sha256` file lists (`sha256sum` format).
fn checksum(url: &str, commit: &str) -> Result<String, String> {
    let (reader, _) = download::open(url)?;
    let mut text = String::new();
    reader
        .take(4096)
        .read_to_string(&mut text)
        .map_err(|e| format!("{url}: {e}"))?;
    let sum = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(sum)
    } else {
        Err(format!("Somme de contrôle d'Horizon {} illisible.", &commit[..7]))
    }
}

fn unpack(archive: &Path, into: &Path) -> io::Result<()> {
    let file = BufReader::new(fs::File::open(archive)?);
    let decoder = ruzstd::decoding::StreamingDecoder::new(file).map_err(io::Error::other)?;
    tar::Archive::new(decoder).unpack(into)
}

/// Installs the package's base into `versions` as `developer-install` would: the same files under
/// the tag their digest gives, marked complete last.
pub fn install(package: &Package, versions: &Path) -> Result<(), String> {
    let target = versions.join(&package.tag);
    if target.join(".installed").is_file() {
        return Ok(());
    }
    let staging = versions.join(format!(".minetour-{}", &package.tag[..22]));
    let _ = fs::remove_dir_all(&staging);
    let copied = copy_tree(&package.dir.join("base"), &staging)
        .and_then(|()| digest(&staging))
        .map_err(|e| format!("Installation d'Horizon impossible : {e}"));
    let fail = |e: String| {
        let _ = fs::remove_dir_all(&staging);
        Err(e)
    };
    let tag = match copied {
        Ok(digest) => format!("developer-{digest}"),
        Err(e) => return fail(e),
    };
    if tag != package.tag {
        // The extracted files changed since: download them again next time.
        let _ = fs::remove_dir_all(&package.dir);
        return fail(
            "Les fichiers d'Horizon téléchargés ont changé : réessaie pour les retélécharger.".into(),
        );
    }
    let done = fs::write(staging.join(".installed"), "").and_then(|()| match fs::remove_dir_all(&target) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => fs::rename(&staging, &target),
    });
    match done {
        Ok(()) => Ok(()),
        Err(e) => fail(format!("{}: {e}", target.display())),
    }
}

/// Copies files and folders (clones on APFS, so it takes no room).
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_tree(&source, &target)?;
        } else {
            fs::copy(&source, &target).map_err(|e| format!("{}: {e}", source.display()))?;
        }
    }
    Ok(())
}
