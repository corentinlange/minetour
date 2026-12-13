//! The launcher updates itself without asking: at start and while its window stays open
//! (watch.rs), when the latest release is newer than this build and has this system's file,
//! that file is downloaded, checked against the SHA-256 published beside it, put in place of
//! this one, and started instead.
//!
//! Never twice for one release (self-update.json keeps the last one tried), never from a
//! developer build (version "dev"), nor with MINETOUR_NO_SELF_UPDATE set.

use crate::download;
use crate::github::REPO;
use crate::settings;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The release tag CI builds from (MINETOUR_LAUNCHER_VERSION), else "dev".
pub const VERSION: &str = match option_env!("MINETOUR_LAUNCHER_VERSION") {
    Some(version) if !version.is_empty() => version,
    _ => "dev",
};

const ASSET: &str = if cfg!(target_os = "macos") {
    "minetour-launcher-macos.zip"
} else if cfg!(windows) {
    "minetour-launcher-windows.exe"
} else {
    "minetour-launcher-linux"
};

/// Set for the copy an update starts, which then doesn't look for one.
const UPDATED: &str = "MINETOUR_UPDATED_FROM";

/// The new launcher, in place, to start with this one's arguments.
#[derive(Debug)]
pub struct Restart {
    program: PathBuf,
    args: Vec<String>,
    /// On macOS, the app it is in: started with `open`, as from the Finder.
    app: Option<PathBuf>,
}

impl Restart {
    /// Starts the new launcher's window; this one should then end.
    pub fn start(self) -> Result<(), String> {
        let mut command = match &self.app {
            Some(app) => {
                // `open` starts the app with a fresh environment: what matters of this one goes along.
                let mut command = Command::new("open");
                command.arg("-n").arg("--env").arg(format!("{UPDATED}={VERSION}"));
                for (key, value) in std::env::vars() {
                    if key.starts_with("MINETOUR_") || key.starts_with("HORIZON_") {
                        command.arg("--env").arg(format!("{key}={value}"));
                    }
                }
                command.arg(app).arg("--args");
                command
            }
            None => Command::new(&self.program),
        };
        command
            .args(&self.args)
            .env(UPDATED, VERSION)
            .spawn()
            .map(drop)
            .map_err(|e| format!("Nouveau launcher non démarré : {e}"))
    }

    /// Runs the new launcher here, without a window, and gives its exit code.
    pub fn run(self) -> Result<i32, String> {
        Command::new(&self.program)
            .args(&self.args)
            .env(UPDATED, VERSION)
            .status()
            .map(|s| s.code().unwrap_or(1))
            .map_err(|e| format!("Nouveau launcher non démarré : {e}"))
    }
}

fn numbers(version: &str) -> Option<Vec<u64>> {
    let version = version.trim().trim_start_matches('v');
    version.split('.').map(|n| n.parse().ok()).collect()
}

pub fn newer(latest: &str, current: &str) -> bool {
    matches!((numbers(latest), numbers(current)), (Some(l), Some(c)) if l > c)
}

pub fn enabled() -> bool {
    VERSION != "dev"
        && std::env::var_os("MINETOUR_NO_SELF_UPDATE").is_none_or(|v| v.is_empty())
        && std::env::var_os(UPDATED).is_none()
}

/// Leftovers of the last update (Windows' old program).
pub fn clean_up() {
    if let Ok(program) = std::env::current_exe() {
        let _ = fs::remove_file(program.with_extension("old"));
    }
}

fn tried_file() -> Option<PathBuf> {
    settings::config_dir().map(|d| d.join("self-update.json"))
}

fn tried(tag: &str) -> bool {
    tried_file()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .is_some_and(|v| v["tried"] == tag)
}

fn remember(tag: &str) {
    if let Some(path) = tried_file() {
        let _ = fs::create_dir_all(path.parent().unwrap_or(Path::new(".")));
        let _ = fs::write(path, serde_json::json!({ "tried": tag }).to_string());
    }
}

/// Updates the launcher if a newer release has a file for this system; `status` gets a line
/// once there is one. `args` are this launcher's, given again to the new one. `latest` gives the
/// latest release's tag (github::latest_tag, or what it said a moment ago).
pub fn run(
    args: &[String],
    latest: impl FnOnce() -> Result<Option<String>, String>,
    status: &dyn Fn(String),
) -> Result<Option<Restart>, String> {
    if !enabled() {
        return Ok(None);
    }
    // MINETOUR_UPDATE_URL, for tests: a folder or URL holding `latest` (a tag) and TAG/ASSET.
    let base = std::env::var("MINETOUR_UPDATE_URL")
        .ok()
        .filter(|v| !v.is_empty());
    let tag = match &base {
        Some(base) => Some(word(&format!("{base}/latest"))?),
        None => latest()?,
    };
    let Some(tag) = tag else {
        return Ok(None);
    };
    if !newer(&tag, VERSION) || tried(&tag) {
        return Ok(None);
    }
    let url = match &base {
        Some(base) => format!("{base}/{tag}/{ASSET}"),
        None => format!("https://github.com/{REPO}/releases/download/{tag}/{ASSET}"),
    };
    let want = match word(&format!("{url}.sha256")) {
        Ok(sum) => sum,
        // A release without this system's file, or from before the sums were published.
        Err(e) if e.contains("(404)") => return Ok(None),
        Err(e) => return Err(e),
    };
    status("Mise à jour du launcher…".into());
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let staging = program.with_file_name(format!(
        "minetour-launcher-update{}",
        std::env::consts::EXE_SUFFIX
    ));
    let got = download::save(&url, &staging, "Mise à jour du launcher", &mut |_| {});
    let result = match got {
        Ok(got) if got == want => {
            remember(&tag);
            replace(&staging, &program, &tag, args)
        }
        Ok(_) => Err("Mise à jour du launcher abîmée (somme de contrôle différente).".into()),
        Err(e) => Err(e),
    };
    let _ = fs::remove_file(&staging);
    result.map(Some)
}

/// The first word of a small text file: a tag, or the SHA-256 of a `sha256sum` line.
fn word(url: &str) -> Result<String, String> {
    let (reader, _) = download::open(url)?;
    let mut text = String::new();
    reader
        .take(4096)
        .read_to_string(&mut text)
        .map_err(|e| format!("{url}: {e}"))?;
    let word = text.split_whitespace().next().unwrap_or_default();
    Ok(word.to_ascii_lowercase())
}

/// Whether `program --version` says `tag`: it starts, and is the release it should be.
fn says(program: &Path, tag: &str) -> Result<(), String> {
    let output = crate::horizon::command(program)
        .arg("--version")
        .output()
        .map_err(|e| format!("Le nouveau launcher ne démarre pas : {e}"))?;
    let said = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if output.status.success() && said == tag {
        Ok(())
    } else {
        Err(format!(
            "Le nouveau launcher n'est pas {tag} ({said}) : mise à jour abandonnée."
        ))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn replace(new: &Path, program: &Path, tag: &str, args: &[String]) -> Result<Restart, String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(new, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    says(new, tag)?;
    fs::rename(new, program).map_err(|e| format!("{}: {e}", program.display()))?;
    Ok(Restart {
        program: program.to_path_buf(),
        args: args.to_vec(),
        app: None,
    })
}

/// The running program can't be replaced, but it can be renamed: it moves aside (removed at the
/// next start) and the new one takes its name.
#[cfg(windows)]
fn replace(new: &Path, program: &Path, tag: &str, args: &[String]) -> Result<Restart, String> {
    says(new, tag)?;
    let old = program.with_extension("old");
    let _ = fs::remove_file(&old);
    fs::rename(program, &old).map_err(|e| format!("{}: {e}", program.display()))?;
    if let Err(e) = fs::rename(new, program) {
        let _ = fs::rename(&old, program);
        return Err(format!("{}: {e}", program.display()));
    }
    Ok(Restart {
        program: program.to_path_buf(),
        args: args.to_vec(),
        app: None,
    })
}

/// The app's Contents are replaced by the zip's, in the same Minetour.app (its signature is the
/// zip's ad hoc one; a file this program downloads carries no quarantine).
#[cfg(target_os = "macos")]
fn replace(zip: &Path, program: &Path, tag: &str, args: &[String]) -> Result<Restart, String> {
    let Some(app) = program
        .ancestors()
        .nth(3)
        .filter(|a| a.extension().is_some_and(|e| e == "app"))
    else {
        return Err("Ce launcher n'est pas dans Minetour.app : pas de mise à jour.".into());
    };
    let temp = app.join("update.tmp");
    let _ = fs::remove_dir_all(&temp);
    let result = (|| {
        ditto(&["-x", "-k"], zip, &temp)?;
        let contents = temp.join("Minetour.app/Contents");
        says(&contents.join("MacOS/minetour-launcher"), tag)?;
        let (current, old) = (app.join("Contents"), app.join("Contents.old"));
        let _ = fs::remove_dir_all(&old);
        fs::rename(&current, &old).map_err(|e| format!("{}: {e}", current.display()))?;
        if let Err(e) = fs::rename(&contents, &current) {
            let _ = fs::rename(&old, &current);
            return Err(format!("{}: {e}", current.display()));
        }
        let _ = fs::remove_dir_all(&old);
        Ok(())
    })();
    let _ = fs::remove_dir_all(&temp);
    result?;
    Ok(Restart {
        program: program.to_path_buf(),
        args: args.to_vec(),
        app: Some(app.to_path_buf()),
    })
}

#[cfg(target_os = "macos")]
fn ditto(flags: &[&str], from: &Path, to: &Path) -> Result<(), String> {
    let output = crate::horizon::command("ditto")
        .args(flags)
        .arg(from)
        .arg(to)
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "ditto : {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("v0.6.0", "v0.5.2"));
        assert!(newer("v0.10.0", "v0.9.9"));
        assert!(!newer("v0.5.2", "v0.5.2"));
        assert!(!newer("v0.5.1", "v0.5.2"));
        assert!(!newer("v1.0.0", "dev"));
        assert!(!newer("nightly", "v0.5.2"));
        // The test version's prerelease never updates the launcher.
        assert!(!newer("dev", "v0.5.2"));
    }
}
