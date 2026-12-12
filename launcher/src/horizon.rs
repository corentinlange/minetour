//! Finding the Horizon launcher and reading what its commands print.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

/// How to start the Horizon launcher: a program, plus arguments that come first (flatpak).
#[derive(Clone, Debug, PartialEq)]
pub struct Launcher {
    pub program: PathBuf,
    pub prefix: Vec<String>,
}

impl Launcher {
    pub fn at(program: PathBuf) -> Launcher {
        Launcher {
            program,
            prefix: Vec::new(),
        }
    }

    pub fn display(&self) -> String {
        let mut words = vec![self.program.display().to_string()];
        words.extend(self.prefix.iter().cloned());
        words.join(" ")
    }
}

/// The launcher the player chose, else the first one found where Horizon installs itself.
pub fn locate(chosen: &str) -> Result<Launcher, String> {
    let chosen = chosen.trim();
    if !chosen.is_empty() {
        let path = program_in(Path::new(chosen));
        return if path.is_file() {
            Ok(Launcher::at(path))
        } else {
            Err(format!("Le launcher Horizon choisi est introuvable : {chosen}"))
        };
    }
    for path in candidates() {
        if path.is_file() {
            return Ok(Launcher::at(path));
        }
    }
    if cfg!(target_os = "linux") && flatpak_installed() {
        return Ok(Launcher {
            program: "flatpak".into(),
            prefix: vec!["run".into(), FLATPAK_ID.into()],
        });
    }
    Err(
        "Launcher Horizon introuvable. Installe-le depuis https://playhorizon.dev, ou indique où il est."
            .into(),
    )
}

/// A picked macOS app bundle means the program inside it.
pub fn program_in(path: &Path) -> PathBuf {
    if path.extension().is_some_and(|e| e == "app") {
        path.join("Contents/MacOS/horizon-launcher")
    } else {
        path.to_path_buf()
    }
}

const FLATPAK_ID: &str = "dev.horizon.Launcher";

fn flatpak_installed() -> bool {
    Command::new("flatpak")
        .args(["info", FLATPAK_ID])
        .output()
        .is_ok_and(|o| o.status.success())
}

fn candidates() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    let mut list = Vec::new();
    if cfg!(target_os = "macos") {
        for dir in [PathBuf::from("/Applications"), home.join("Applications")] {
            for app in ["Horizon.app", "Horizon Launcher.app"] {
                list.push(program_in(&dir.join(app)));
            }
        }
    } else if cfg!(windows) {
        // The per-user setup installs into %LOCALAPPDATA%\Programs\Horizon Launcher.
        if let Some(local) = dirs::data_local_dir() {
            list.push(local.join(r"Programs\Horizon Launcher\horizon-launcher.exe"));
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(dir) = std::env::var_os(var) {
                list.push(PathBuf::from(dir).join(r"Horizon Launcher\horizon-launcher.exe"));
            }
        }
        list.extend(on_path("horizon-launcher.exe"));
    } else {
        list.extend(on_path("horizon-launcher"));
        list.push(home.join(".local/bin/horizon-launcher"));
        // `horizon-launcher desktop-entry` writes an entry pointing at wherever the binary is.
        let data = dirs::data_dir().unwrap_or_else(|| home.join(".local/share"));
        if let Ok(text) = std::fs::read_to_string(data.join("applications/horizon-launcher.desktop")) {
            list.extend(desktop_exec(&text));
        }
        for dir in [
            home.join("Applications"),
            home.join(".local/bin"),
            home.join("Downloads"),
        ] {
            list.extend(app_images(&dir));
        }
    }
    list
}

fn on_path(name: &str) -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).map(|dir| dir.join(name)).collect())
        .unwrap_or_default()
}

fn app_images(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            name.starts_with("horizon") && name.ends_with(".appimage")
        })
        .collect();
    found.sort();
    found.reverse(); // the newest version name first
    found
}

/// The program of a .desktop entry's Exec line, unless it starts another program (flatpak, env).
pub fn desktop_exec(entry: &str) -> Option<PathBuf> {
    let line = entry.lines().find_map(|l| l.trim().strip_prefix("Exec="))?;
    let program = match line.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => line.split_whitespace().next()?,
    };
    let path = PathBuf::from(program);
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    (path.is_absolute() && name.starts_with("horizon")).then_some(path)
}

// ---- account list --json

#[derive(Debug, Deserialize)]
pub struct Accounts {
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default = "yes")]
    pub sign_in_configured: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct Account {
    pub name: String,
    pub uuid: String,
    #[serde(default)]
    pub selected: bool,
    pub authentication: Option<Authentication>,
}

#[derive(Debug, Deserialize)]
pub struct Authentication {
    pub state: String,
}

/// What to do about the Microsoft account before playing.
#[derive(Debug, PartialEq)]
pub enum AccountStep {
    Ready(String),
    SignIn,
    SignInAgain { uuid: String, name: String },
    Select { uuid: String, name: String },
    NotOwner(String),
    NotConfigured,
}

pub fn parse_accounts(json: &str) -> Result<Accounts, String> {
    serde_json::from_str(json).map_err(|e| format!("Liste des comptes illisible : {e}"))
}

impl Accounts {
    pub fn next_step(&self) -> AccountStep {
        let Some(account) = self.accounts.iter().find(|a| a.selected) else {
            return match self.accounts.first() {
                Some(a) => AccountStep::Select {
                    uuid: a.uuid.clone(),
                    name: a.name.clone(),
                },
                None if !self.sign_in_configured => AccountStep::NotConfigured,
                None => AccountStep::SignIn,
            };
        };
        let state = account.authentication.as_ref().map_or("", |a| a.state.as_str());
        match state {
            "sign_in_required" => AccountStep::SignInAgain {
                uuid: account.uuid.clone(),
                name: account.name.clone(),
            },
            "ownership_required" => AccountStep::NotOwner(account.name.clone()),
            // ready, needs_refresh (renewed at play) and retry (a keychain that didn't answer).
            _ => AccountStep::Ready(account.name.clone()),
        }
    }
}

/// The link and code `account sign-in` prints: "To sign in, open LINK in a browser and enter the code CODE".
pub fn sign_in_prompt(line: &str) -> Option<(String, String)> {
    let (_, rest) = line.split_once(" open ")?;
    let (link, rest) = rest.split_once(" in a browser and enter the code ")?;
    let code = rest.split_whitespace().next()?;
    Some((link.trim().to_string(), code.to_string()))
}

// ---- instance list --json

#[derive(Clone, Debug, Deserialize)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    /// Some for a Minecraft: Java Edition instance, which can't take Horizon mods.
    pub java: Option<serde_json::Value>,
}

pub fn parse_instances(json: &str) -> Result<Vec<Instance>, String> {
    serde_json::from_str(json).map_err(|e| format!("Liste des instances illisible : {e}"))
}

/// The instance called `wanted`, by name or id, ignoring case.
pub fn find_instance<'a>(list: &'a [Instance], wanted: &str) -> Option<&'a Instance> {
    let wanted = wanted.trim();
    list.iter()
        .find(|i| i.name.eq_ignore_ascii_case(wanted) || i.id.eq_ignore_ascii_case(wanted))
}

// ---- mods list (text: its --json leaves native mods out)

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct InstalledMod {
    pub id: String,
    pub version: String,
    /// What follows in parentheses: "native mod, from GitHub: owner/repo @ 142e6ae".
    pub origin: String,
}

/// The native mods: `id version  (native mod, from GitHub: owner/repo @ commit)`, each followed
/// by an indented link. Packs from the mod browser have other lines and are left out.
pub fn parse_mods(text: &str) -> Vec<InstalledMod> {
    let mut mods: Vec<InstalledMod> = text
        .lines()
        .filter_map(|line| {
            let (head, rest) = line.split_once("  (native mod")?;
            let mut words = head.split_whitespace();
            let (id, version) = (words.next()?, words.next()?);
            let origin = format!("native mod{}", rest.trim_end().trim_end_matches(')'));
            Some(InstalledMod {
                id: id.into(),
                version: version.into(),
                origin,
            })
        })
        .collect();
    mods.sort();
    mods
}

/// What changed between two lists, as French lines for the log.
pub fn describe_changes(before: &[InstalledMod], after: &[InstalledMod]) -> Vec<String> {
    let mut lines = Vec::new();
    for m in after {
        match before.iter().find(|b| b.id == m.id) {
            None => lines.push(format!("Nouveau mod : {} {}", m.id, m.version)),
            Some(b) if b != m => lines.push(format!("Mis à jour : {} {} → {}", m.id, b.version, m.version)),
            Some(_) => {}
        }
    }
    for b in before {
        if !after.iter().any(|m| m.id == b.id) {
            lines.push(format!("Retiré : {}", b.id));
        }
    }
    lines
}

// ---- versions

#[derive(Debug, Deserialize)]
struct Installed {
    #[serde(default)]
    installed: Vec<String>,
}

pub fn parse_installed(json: &str) -> Result<Vec<String>, String> {
    serde_json::from_str::<Installed>(json)
        .map(|i| i.installed)
        .map_err(|e| format!("Liste des versions illisible : {e}"))
}

#[derive(Debug, Deserialize)]
pub struct Release {
    pub tag: String,
    #[serde(default)]
    pub available_here: bool,
}

pub fn parse_releases(json: &str) -> Result<Vec<Release>, String> {
    serde_json::from_str(json).map_err(|e| format!("Liste des versions illisible : {e}"))
}

/// A release or Nightly (not a native or developer build) made from `commit`.
/// Nightly tags end with the short commit: nightly-2026-12-06-11cd443.
pub fn game_tag_of(tag: &str, commit: &str) -> bool {
    let short = &commit[..commit.len().min(7)];
    let game = tag.starts_with("nightly-") || tag.starts_with('v');
    game && short.len() == 7 && tag.rsplit('-').next() == Some(short)
}

/// Whether `versions --installed` (text) says `tag` still needs preparing.
pub fn needs_preparing(text: &str, tag: &str) -> bool {
    text.lines()
        .any(|l| l.split_whitespace().any(|w| w == tag) && l.contains("not prepared"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounts() {
        let ready = r#"{"accounts":[{"name":"Steve","uuid":"u1","selected":true,
            "authentication":{"state":"ready","expires_at":1,"message":"Ready for online play"}}],
            "sign_in_configured":true,"owner":true}"#;
        assert_eq!(
            parse_accounts(ready).unwrap().next_step(),
            AccountStep::Ready("Steve".into())
        );

        let none = r#"{"accounts":[],"sign_in_configured":true,"owner":false}"#;
        assert_eq!(parse_accounts(none).unwrap().next_step(), AccountStep::SignIn);

        let unconfigured = r#"{"accounts":[],"sign_in_configured":false,"owner":false}"#;
        assert_eq!(
            parse_accounts(unconfigured).unwrap().next_step(),
            AccountStep::NotConfigured
        );

        let expired = r#"{"accounts":[{"name":"Alex","uuid":"u2","selected":true,
            "authentication":{"state":"sign_in_required","message":"Sign in again in your browser."}}]}"#;
        assert_eq!(
            parse_accounts(expired).unwrap().next_step(),
            AccountStep::SignInAgain {
                uuid: "u2".into(),
                name: "Alex".into()
            }
        );

        let refresh = r#"{"accounts":[{"name":"Alex","uuid":"u2","selected":true,
            "authentication":{"state":"needs_refresh"}}]}"#;
        assert_eq!(
            parse_accounts(refresh).unwrap().next_step(),
            AccountStep::Ready("Alex".into())
        );

        let not_owner = r#"{"accounts":[{"name":"Alex","uuid":"u2","selected":true,
            "authentication":{"state":"ownership_required"}}]}"#;
        assert_eq!(
            parse_accounts(not_owner).unwrap().next_step(),
            AccountStep::NotOwner("Alex".into())
        );

        let unselected = r#"{"accounts":[{"name":"Alex","uuid":"u2","selected":false}]}"#;
        assert_eq!(
            parse_accounts(unselected).unwrap().next_step(),
            AccountStep::Select {
                uuid: "u2".into(),
                name: "Alex".into()
            }
        );

        assert!(parse_accounts("not json").is_err());
    }

    #[test]
    fn sign_in_line() {
        let line = "To sign in, open https://www.microsoft.com/link in a browser and enter the code ABCD1234";
        assert_eq!(
            sign_in_prompt(line),
            Some(("https://www.microsoft.com/link".into(), "ABCD1234".into()))
        );
        let again = "To sign Alex in again, open https://microsoft.com/devicelogin in a browser and enter the code XY";
        assert_eq!(
            sign_in_prompt(again),
            Some(("https://microsoft.com/devicelogin".into(), "XY".into()))
        );
        assert_eq!(sign_in_prompt("Signed in as Alex."), None);
    }

    #[test]
    fn instances() {
        let json = r#"[
          {"id":"horizon","name":"Horizon","kind":"default","home":"/h","version":null,"java":null},
          {"id":"minetour","name":"Minetour","kind":"own","home":"/h/i/minetour",
           "version":"native-11cd443-70aed060c41f","java":null},
          {"id":"vanilla","name":"Vanilla 26.3","kind":"own","home":"/h/v","version":null,
           "java":{"minecraft":"26.3"}}]"#;
        let list = parse_instances(json).unwrap();
        let found = find_instance(&list, "minetour").unwrap();
        assert_eq!(found.id, "minetour");
        assert_eq!(found.version.as_deref(), Some("native-11cd443-70aed060c41f"));
        assert!(find_instance(&list, " MINETOUR ").is_some());
        assert!(find_instance(&list, "vanilla").unwrap().java.is_some());
        assert!(find_instance(&list, "Autre").is_none());
    }

    #[test]
    fn mods_and_changes() {
        let before = parse_mods(
            "police 0.1.0  (native mod, from GitHub: corentinlange/minetour @ 142e6ae)\n\
             \x20 https://github.com/corentinlange/minetour/tree/142e6ae1e7b63b15f7df65eec94361992134ef90\n\
             voice_chat 1.1.0  (native mod, from GitHub: corentinlange/minetour @ 142e6ae)\n\
             \x20 https://github.com/corentinlange/minetour/tree/142e6ae\n",
        );
        assert_eq!(before.len(), 2);
        assert_eq!(before[0].id, "police");
        assert_eq!(
            before[0].origin,
            "native mod, from GitHub: corentinlange/minetour @ 142e6ae"
        );

        let after = parse_mods(
            "voice_chat 1.2.0  (native mod, from GitHub: corentinlange/minetour @ 9999999)\n\
             police 0.1.0  (native mod, from GitHub: corentinlange/minetour @ 142e6ae)\n\
             smartphone 0.5.1  (native mod, from GitHub: corentinlange/minetour @ 9999999)\n",
        );
        assert_eq!(
            describe_changes(&before, &after),
            vec![
                "Nouveau mod : smartphone 0.5.1",
                "Mis à jour : voice_chat 1.1.0 → 1.2.0"
            ]
        );
        assert!(describe_changes(&after, &after).is_empty());
        assert!(parse_mods("").is_empty());
        assert!(
            parse_mods("Nothing installed from the browser yet: horizon-launcher mods search <text>")
                .is_empty()
        );
        // A pack from the mod browser.
        assert!(parse_mods("Faithful  1.2  (Modrinth, faithful)\n  file.zip  abc\n").is_empty());
    }

    #[test]
    fn versions() {
        let installed = r#"{"installed":["nightly-2026-11-22-f1bb66f","native-11cd443-70aed060c41f"],
            "selected":"native-11cd443-70aed060c41f"}"#;
        assert_eq!(parse_installed(installed).unwrap().len(), 2);
        let releases = parse_releases(
            r#"[{"tag":"nightly-2026-12-06-11cd443","name":"N","date":"2026-12-06","prerelease":true,
                 "available_here":false,"installed":false}]"#,
        )
        .unwrap();
        assert!(!releases[0].available_here);

        let pin = "11cd4438f756aa5ed1fb90802dfde0cf7a9e38be";
        assert!(game_tag_of("nightly-2026-12-06-11cd443", pin));
        assert!(!game_tag_of("native-11cd443-70aed060c41f", pin));
        assert!(!game_tag_of("nightly-2026-11-22-f1bb66f", pin));
        assert!(!game_tag_of("nightly-2026-12-06-11cd443", "11cd"));

        let text = "  nightly-a  prepared\n  nightly-b  not prepared\n";
        assert!(needs_preparing(text, "nightly-b"));
        assert!(!needs_preparing(text, "nightly-a"));
    }

    // .desktop entries only exist on Linux, and "/home/..." isn't an absolute path on Windows.
    #[cfg(unix)]
    #[test]
    fn desktop_entries() {
        let entry = "[Desktop Entry]\nName=Horizon\nExec=/home/a/Apps/horizon-launcher.AppImage %U\n";
        assert_eq!(
            desktop_exec(entry),
            Some(PathBuf::from("/home/a/Apps/horizon-launcher.AppImage"))
        );
        let quoted = "[Desktop Entry]\nExec=\"/opt/My Apps/horizon-launcher\" %U\n";
        assert_eq!(
            desktop_exec(quoted),
            Some(PathBuf::from("/opt/My Apps/horizon-launcher"))
        );
        assert_eq!(
            desktop_exec("[Desktop Entry]\nExec=flatpak run dev.horizon.Launcher %U\n"),
            None
        );
    }

    #[test]
    fn app_bundle_means_its_program() {
        assert_eq!(
            program_in(Path::new("/Applications/Horizon.app")),
            PathBuf::from("/Applications/Horizon.app/Contents/MacOS/horizon-launcher")
        );
        assert_eq!(
            program_in(Path::new("/usr/bin/horizon-launcher")),
            PathBuf::from("/usr/bin/horizon-launcher")
        );
    }
}
