//! Finding the Horizon launcher and reading what its commands print.

use serde::Deserialize;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A program run in the background. On Windows it gets a console without a window, which the
/// console programs it starts share: this launcher has no console, so without the flag each of
/// them would open a window of its own. Not for programs that should show their own window.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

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
    command("flatpak")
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

/// The Horizon launcher's data folder: HORIZON_LAUNCHER_HOME, else the one it was moved to
/// (its location.json), else the default.
pub fn horizon_home() -> PathBuf {
    homes().0
}

/// Where it builds the mods (`native/`): the same folder, unless it was moved.
pub fn horizon_build_home() -> PathBuf {
    homes().1
}

fn homes() -> (PathBuf, PathBuf) {
    if let Some(home) = std::env::var_os("HORIZON_LAUNCHER_HOME").filter(|h| !h.is_empty()) {
        return (home.clone().into(), home.into());
    }
    #[derive(Deserialize)]
    struct Location {
        roots: Roots,
    }
    #[derive(Deserialize)]
    struct Roots {
        launcher: PathBuf,
        build: Option<PathBuf>,
    }
    let pointer = std::env::var_os("HORIZON_LAUNCHER_LOCATION_FILE")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::config_dir().map(|d| d.join("horizon-launcher-location/location.json")));
    let moved = pointer
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|bytes| serde_json::from_slice::<Location>(&bytes).ok());
    match moved {
        Some(Location { roots }) => {
            let build = roots.build.unwrap_or_else(|| roots.launcher.clone());
            (roots.launcher, build)
        }
        None => {
            let home = dirs::data_dir().unwrap_or_default().join("horizon-launcher");
            (home.clone(), home)
        }
    }
}

// ---- accounts.json: names, UUIDs and skins (the tokens are in the keychain, not there)

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct SavedAccounts {
    pub accounts: Vec<SavedAccount>,
    /// The UUID of the account the game plays as; none: the first one.
    pub selected: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SavedAccount {
    pub uuid: String,
    pub name: String,
    /// `[url, model]`: the skin's URL on textures.minecraft.net, when Horizon kept it.
    #[serde(default)]
    skin: Option<serde_json::Value>,
}

impl SavedAccount {
    pub fn skin_url(&self) -> Option<&str> {
        self.skin.as_ref()?.get(0)?.as_str()
    }
}

impl SavedAccounts {
    /// The account the game plays as, as Horizon picks it: the selected one, else the first.
    pub fn playing(&self) -> Option<&SavedAccount> {
        let selected = self.selected.as_deref().unwrap_or_default();
        self.accounts
            .iter()
            .find(|a| a.uuid == selected)
            .or(self.accounts.first())
    }
}

pub fn parse_saved_accounts(json: &str) -> Result<SavedAccounts, String> {
    serde_json::from_str(json).map_err(|e| format!("accounts.json illisible : {e}"))
}

/// The accounts signed in to the Horizon launcher on this computer; none without the file.
pub fn saved_accounts() -> SavedAccounts {
    std::fs::read_to_string(horizon_home().join("accounts.json"))
        .ok()
        .and_then(|text| parse_saved_accounts(&text).ok())
        .unwrap_or_default()
}

/// What a failed `account sign-in` means, in French. `error` ends with the Horizon launcher's
/// own (English) last line.
pub fn sign_in_error(error: &str) -> String {
    let said = error.to_lowercase();
    let again = "Clique « Nouveau code » pour recommencer.";
    if said.contains("code expired") {
        format!("Le code a expiré avant la connexion (il ne dure que quelques minutes). {again}")
    } else if said.contains("declined") || said.contains("cancelled") {
        format!("La connexion a été refusée ou annulée sur la page Microsoft. {again}")
    } else if said.contains("doesn't own minecraft") {
        format!(
            "Ce compte Microsoft ne possède pas Minecraft: Java Edition. Connecte-toi avec le compte qui l'a acheté (tu peux vérifier sur minecraft.net). {again}"
        )
    } else if said.contains("no minecraft profile") {
        format!("Ce compte n'a pas encore de pseudo Minecraft : choisis-en un sur minecraft.net. {again}")
    } else if said.contains("no xbox profile") {
        format!(
            "Ce compte Microsoft n'a pas encore de profil Xbox : connecte-toi une fois sur xbox.com. {again}"
        )
    } else if said.contains("child account") {
        "C'est un compte enfant : un adulte doit d'abord l'ajouter à sa famille Microsoft.".into()
    } else if said.contains("adult verification") {
        "Ce compte doit d'abord être vérifié par un adulte sur xbox.com.".into()
    } else if said.contains("not available in your country") {
        "Xbox Live n'est pas disponible dans ton pays : la connexion est impossible.".into()
    } else {
        format!(
            "La connexion à Microsoft n'a pas abouti. {again}\n({})",
            error.trim()
        )
    }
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
    /// Its game folder, where servers.dat is.
    #[serde(default)]
    pub home: Option<String>,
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

/// Whether the game was last disconnected for having other mods than the server: in its
/// latest.log, Horizon's "disconnected: incompatible payload <mod>:<message> …".
pub fn refused_for_mods(log: &str) -> bool {
    log.lines()
        .rev()
        .find_map(|line| line.split_once("Horizon: disconnected: "))
        .is_some_and(|(_, why)| why.starts_with("incompatible payload"))
}

// ---- multiplayer list --json: the instance's servers.dat, as the game's Multiplayer screen shows it

#[derive(Debug, Deserialize)]
pub struct ListedServer {
    pub name: String,
    pub address: String,
}

pub fn parse_server_list(json: &str) -> Result<Vec<ListedServer>, String> {
    serde_json::from_str(json).map_err(|e| format!("Liste des serveurs illisible : {e}"))
}

#[derive(Debug, PartialEq)]
pub enum ServerListChange {
    Nothing,
    Add,
    /// Remove the entry at this position (from 1), which has the name but an older address, then add.
    Replace(usize),
}

/// What makes `list` hold the server `name` at `address`. Any entry at that address will do,
/// whatever the player named it; other entries are never touched.
pub fn server_list_change(list: &[ListedServer], name: &str, address: &str) -> ServerListChange {
    // As the game connects: any case, 25565 when no port is given.
    let same = |a: &str, b: &str| {
        let norm = |ip: &str| {
            let ip = ip.trim().to_ascii_lowercase();
            ip.strip_suffix(":25565").map(str::to_string).unwrap_or(ip)
        };
        norm(a) == norm(b)
    };
    if list.iter().any(|s| same(&s.address, address)) {
        return ServerListChange::Nothing;
    }
    match list.iter().position(|s| s.name.trim().eq_ignore_ascii_case(name)) {
        Some(i) => ServerListChange::Replace(i + 1),
        None => ServerListChange::Add,
    }
}

/// Whether `bytes` read as an uncompressed NBT file (what servers.dat is): a named compound,
/// walked to its end without reading past the bytes.
pub fn nbt_readable(bytes: &[u8]) -> bool {
    fn take<'a>(bytes: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (head, rest) = (bytes.get(..n)?, bytes.get(n..)?);
        *bytes = rest;
        Some(head)
    }
    fn length(bytes: &mut &[u8], size: usize) -> Option<usize> {
        let head = take(bytes, size)?;
        let n = head.iter().fold(0i64, |n, b| n << 8 | *b as i64);
        let n = if size == 4 { n as i32 as i64 } else { n };
        usize::try_from(n).ok()
    }
    fn payload(bytes: &mut &[u8], tag: u8, depth: u32) -> Option<()> {
        if depth > 512 {
            return None;
        }
        match tag {
            1 => take(bytes, 1).map(drop),
            2 => take(bytes, 2).map(drop),
            3 | 5 => take(bytes, 4).map(drop),
            4 | 6 => take(bytes, 8).map(drop),
            7 => {
                let n = length(bytes, 4)?;
                take(bytes, n).map(drop)
            }
            8 => {
                let n = length(bytes, 2)?;
                take(bytes, n).map(drop)
            }
            9 => {
                let inner = take(bytes, 1)?[0];
                let n = length(bytes, 4)?;
                (0..n).try_for_each(|_| payload(bytes, inner, depth + 1))
            }
            10 => loop {
                let inner = take(bytes, 1)?[0];
                if inner == 0 {
                    return Some(());
                }
                payload(bytes, 8, depth)?;
                payload(bytes, inner, depth + 1)?;
            },
            11 => {
                let n = length(bytes, 4)?;
                take(bytes, n.checked_mul(4)?).map(drop)
            }
            12 => {
                let n = length(bytes, 4)?;
                take(bytes, n.checked_mul(8)?).map(drop)
            }
            _ => None,
        }
    }
    let mut rest = bytes;
    let root = take(&mut rest, 1) == Some(&[10]);
    root && payload(&mut rest, 8, 0).is_some() && payload(&mut rest, 10, 0).is_some()
}

// ---- mods list --json: what the mod browser installed (not the native mods); packs list --json

#[derive(Debug, Deserialize)]
pub struct BrowserPack {
    pub project: String,
    /// Relative to the instance: `shaderpacks/softlight-2.3.2.hshader`.
    pub file: String,
}

pub fn parse_browser_packs(json: &str) -> Result<Vec<BrowserPack>, String> {
    serde_json::from_str(json).map_err(|e| format!("Liste des packs illisible : {e}"))
}

#[derive(Debug, Deserialize)]
pub struct ListedPack {
    pub enabled: bool,
}

pub fn parse_packs(json: &str) -> Result<Vec<ListedPack>, String> {
    serde_json::from_str(json).map_err(|e| format!("Liste des packs illisible : {e}"))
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
    selected: Option<String>,
}

pub fn parse_installed(json: &str) -> Result<Vec<String>, String> {
    serde_json::from_str::<Installed>(json)
        .map(|i| i.installed)
        .map_err(|e| format!("Liste des versions illisible : {e}"))
}

/// The version an instance without its own plays.
pub fn parse_selected(json: &str) -> Result<Option<String>, String> {
    serde_json::from_str::<Installed>(json)
        .map(|i| i.selected)
        .map_err(|e| format!("Liste des versions illisible : {e}"))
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
    fn refused_for_other_mods() {
        let refused = "[20:01:12] [Render thread/INFO]: Horizon: disconnected: incompatible payload animations:dance (Play): Missing; local Some((\"1\", ToClient)), peer None\n\
[20:01:15] [Render thread/INFO]: Stopping!\n";
        assert!(refused_for_mods(refused));
        // Only the last disconnection counts.
        let later =
            format!("{refused}[20:05:00] [Render thread/INFO]: Horizon: disconnected: Server closed\n");
        assert!(!refused_for_mods(&later));
        assert!(!refused_for_mods(
            "[Render thread/INFO]: Horizon: disconnected: Connection refused (os error 61)"
        ));
        assert!(!refused_for_mods(""));
    }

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
    fn saved_accounts_file() {
        // As the Horizon launcher writes it (no token in it), with made-up players.
        let json = r#"{
          "accounts": [
            {"uuid": "11111111111111111111111111111111", "name": "Steve",
             "skin": ["http://textures.minecraft.net/texture/ab12", "classic"], "cape": null},
            {"uuid": "22222222222222222222222222222222", "name": "Alex", "skin": null}
          ],
          "selected": "22222222222222222222222222222222"
        }"#;
        let saved = parse_saved_accounts(json).unwrap();
        assert_eq!(saved.accounts.len(), 2);
        assert_eq!(
            saved.accounts[0].skin_url(),
            Some("http://textures.minecraft.net/texture/ab12")
        );
        let playing = saved.playing().unwrap();
        assert_eq!(playing.name, "Alex");
        assert_eq!(playing.skin_url(), None);

        // Nothing selected, or a selected account that is gone: the first one plays.
        let first =
            parse_saved_accounts(&json.replace(r#""selected": "2222"#, r#""selected": "9999"#)).unwrap();
        assert_eq!(first.playing().unwrap().name, "Steve");
        let unselected = parse_saved_accounts(r#"{"accounts":[{"uuid":"u","name":"Steve"}]}"#).unwrap();
        assert_eq!(unselected.playing().unwrap().name, "Steve");

        assert!(parse_saved_accounts("{}").unwrap().playing().is_none());
        assert!(parse_saved_accounts("not json").is_err());
    }

    #[test]
    fn sign_in_errors_in_french() {
        let failed = |line: &str| sign_in_error(&format!("« account sign-in » a échoué (code 1) : {line}"));
        assert!(failed("The sign-in code expired. Start again.").starts_with("Le code a expiré"));
        assert!(
            failed("This account doesn't own Minecraft: Java Edition.").contains("ne possède pas Minecraft")
        );
        assert!(failed("Sign-in was declined in the browser.").contains("refusée"));
        let other = failed("Microsoft: timed out");
        assert!(other.starts_with("La connexion à Microsoft n'a pas abouti") && other.contains("timed out"));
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
    fn server_list() {
        let list = parse_server_list(
            r#"[{"name":"Horizon Official","address":"play.playhorizon.dev","icon":false},
                {"name":"Minetour (maison)","address":"192.168.0.132","icon":true},
                {"name":"minetour","address":"old.minetour.fr","icon":false}]"#,
        )
        .unwrap();
        // Not there yet: added; the other entries stay.
        assert_eq!(
            server_list_change(&list[..2], "Minetour", "minetour.fr:25566"),
            ServerListChange::Add
        );
        // Ours, at an older address: the third entry gives way.
        assert_eq!(
            server_list_change(&list, "Minetour", "minetour.fr:25566"),
            ServerListChange::Replace(3)
        );
        // Already there, under any name: nothing to do, again and again.
        assert_eq!(
            server_list_change(&list, "Minetour", "OLD.minetour.fr:25565"),
            ServerListChange::Nothing
        );
        assert_eq!(
            server_list_change(&list, "Minetour (test)", "192.168.0.132"),
            ServerListChange::Nothing
        );
        assert!(parse_server_list("[]").unwrap().is_empty());
        assert!(parse_server_list("No servers").is_err());
    }

    /// servers.dat as the game writes it: a nameless compound holding `servers`, a list of
    /// compounds with `name`, `ip`, `hidden` and maybe `icon`.
    fn servers_dat(entries: &[(&str, &str)]) -> Vec<u8> {
        let string = |out: &mut Vec<u8>, s: &str| {
            out.extend((s.len() as u16).to_be_bytes());
            out.extend(s.as_bytes());
        };
        let mut out = vec![10, 0, 0, 9];
        string(&mut out, "servers");
        out.push(10);
        out.extend((entries.len() as i32).to_be_bytes());
        for (name, ip) in entries {
            for (key, value) in [("name", name), ("ip", ip)] {
                out.push(8);
                string(&mut out, key);
                string(&mut out, value);
            }
            out.push(1);
            string(&mut out, "hidden");
            out.push(0);
            out.push(0);
        }
        out.push(0);
        out
    }

    #[test]
    fn readable_servers_dat() {
        let file = servers_dat(&[
            ("Horizon Official", "play.playhorizon.dev"),
            ("Minetour", "minetour.fr:25566"),
        ]);
        assert!(nbt_readable(&file));
        assert!(nbt_readable(&servers_dat(&[])));
        // Cut short, or not NBT at all (a compressed file, garbage).
        assert!(!nbt_readable(&file[..file.len() - 3]));
        assert!(!nbt_readable(&[0x1f, 0x8b, 8, 0]));
        assert!(!nbt_readable(b"{\"servers\": []}"));
        // A list claiming more entries than there are bytes.
        let mut huge = vec![10, 0, 0, 9, 0, 1, b's', 10];
        huge.extend(i32::MAX.to_be_bytes());
        assert!(!nbt_readable(&huge));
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
    fn shader_packs() {
        let browser = parse_browser_packs(
            r#"[{"source": "horizon", "project": "softlight", "slug": "softlight",
                "kind": "shader", "version": "2.3.2",
                "file": "shaderpacks/softlight-2.3.2.hshader", "checksum": "SHA-256:3e97"}]"#,
        )
        .unwrap();
        assert_eq!(browser[0].project, "softlight");
        assert_eq!(browser[0].file, "shaderpacks/softlight-2.3.2.hshader");
        assert!(parse_browser_packs("[]").unwrap().is_empty());

        let packs = parse_packs(
            r#"[{"kind": "shader", "file": "a.zip", "title": "A", "enabled": false},
                {"kind": "shader", "file": "b.hshader", "title": "B", "enabled": true}]"#,
        )
        .unwrap();
        assert!(packs.iter().any(|p| p.enabled));
    }

    #[test]
    fn versions() {
        let installed = r#"{"installed":["nightly-2026-11-22-f1bb66f","native-11cd443-70aed060c41f"],
            "selected":"native-11cd443-70aed060c41f"}"#;
        assert_eq!(parse_installed(installed).unwrap().len(), 2);
        assert_eq!(
            parse_selected(installed).unwrap().as_deref(),
            Some("native-11cd443-70aed060c41f")
        );
        assert_eq!(parse_selected(r#"{"installed":[]}"#).unwrap(), None);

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
