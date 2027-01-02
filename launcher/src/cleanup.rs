//! After an update, removes the builds of the game Minetour had made and nobody plays any more, the
//! Horizon bases Minetour installed for them, and what only builds on those bases used.
//!
//! Each instance keeps the build it plays and the one before. A build goes only when Minetour
//! made it ([`Builds`], or for one older than that record its mods and base: [`from_before`]), and a
//! version goes through `horizon-launcher remove`, which refuses one an instance or a running
//! program uses. Nothing is removed while a game or a build runs, and links are never followed.

use crate::horizon;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// No removal starts after this long: the player waits for the game, the rest goes next time.
const TIME: Duration = Duration::from_secs(30);

/// A folder being deleted: one left half deleted is finished next time.
const OLD: &str = ".minetour-old";

/// The mods of every release from v0.6.0 on, and those that came later, up to v0.9.4: they tell
/// Minetour's builds from before builds.json. Later mods don't go here.
const FIRST_MODS: [&str; 6] = [
    "fast_leaf_decay",
    "instruments",
    "police",
    "smartphone",
    "voice_chat",
    "voice_server",
];
const LATER_MODS: [&str; 14] = [
    "animations",
    "bar",
    "beto",
    "dice",
    "emotes",
    "fast_chunks",
    "frames",
    "hub",
    "market",
    "screens",
    "spawn_guard",
    "tents",
    "vehicles",
    "villages",
];

pub struct Places {
    /// The Horizon launcher's data (`versions/`).
    pub horizon: PathBuf,
    /// Where it builds (`native/`), the same folder unless the player moved it.
    pub build: PathBuf,
    /// Minetour's own folder.
    pub own: PathBuf,
}

/// What the instances play now.
#[derive(Default)]
pub struct Used {
    /// Every instance's version, and any other to keep.
    pub versions: BTreeSet<String>,
    /// Minetour's instances (ids) and their versions.
    pub minetour: Vec<(String, String)>,
}

/// builds.json: the builds Minetour made, and the last two each of its instances played, the
/// current one first.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Builds {
    made: BTreeSet<String>,
    played: BTreeMap<String, Vec<String>>,
}

impl Builds {
    pub fn load(own: &Path) -> Builds {
        fs::read_to_string(own.join("builds.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// `instance` went from `before` to `now`, which Minetour just built if it is `new`.
    pub fn built(&mut self, instance: &str, before: Option<&str>, now: &str, new: bool) {
        if new {
            self.made.insert(now.to_string());
        }
        let played = self.played.entry(instance.to_string()).or_default();
        let mut list = vec![now.to_string()];
        for tag in before.map(str::to_string).into_iter().chain(played.drain(..)) {
            if !list.contains(&tag) {
                list.push(tag);
            }
        }
        list.truncate(2);
        *played = list;
    }

    pub fn save(&self, own: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let (path, part) = (own.join("builds.json"), own.join("builds.json.part"));
        fs::write(&part, text)
            .and_then(|()| fs::rename(&part, &path))
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// native-mods.json, in every build: what it was made from.
#[derive(Deserialize)]
struct Record {
    base: String,
    horizon: String,
    target: String,
    mods: Vec<Mod>,
}

#[derive(Deserialize)]
struct Mod {
    id: String,
}

struct Build {
    tag: String,
    record: Record,
    /// When it was last built or built again.
    time: SystemTime,
}

#[derive(Default)]
struct Installed {
    builds: Vec<Build>,
    /// Developer bases: tag and commit.
    bases: Vec<(String, String)>,
    /// The commits the headless servers built here use.
    servers: Vec<String>,
    /// A version that doesn't say what it is made from: it may need any base.
    unknown: bool,
}

/// A folder itself, not a link to one.
fn real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// The names of the folders in `dir`, none if it is a link.
fn folders(dir: &Path) -> Vec<String> {
    if !real_folder(dir) {
        return Vec::new();
    }
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn is_commit(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The installed versions in `horizon`, to tell which one a build added.
pub fn versions(horizon: &Path) -> BTreeSet<String> {
    let dir = horizon.join("versions");
    let complete = |tag: &String| dir.join(tag).join(".installed").is_file();
    folders(&dir).into_iter().filter(complete).collect()
}

impl Installed {
    fn read(places: &Places) -> Installed {
        #[derive(Deserialize)]
        struct Developer {
            revision: String,
        }
        let dir = places.horizon.join("versions");
        let mut installed = Installed::default();
        for tag in versions(&places.horizon) {
            let folder = dir.join(&tag);
            if tag.starts_with("native-") {
                let time = fs::metadata(folder.join(".installed")).and_then(|m| m.modified());
                match (read(&folder.join("native-mods.json")), time) {
                    (Some(record), Ok(time)) => installed.builds.push(Build { tag, record, time }),
                    _ => installed.unknown = true,
                }
            } else if tag.starts_with("developer-") {
                match read::<Developer>(&folder.join("developer.json")) {
                    Some(developer) => installed.bases.push((tag, developer.revision)),
                    None => installed.unknown = true,
                }
            }
        }
        let servers = places.build.join("native/server-builds");
        for server in folders(&servers) {
            match read::<Record>(&servers.join(server).join("native-mods.json")) {
                Some(record) => installed.servers.push(record.horizon),
                None => installed.unknown = true,
            }
        }
        // The newest first.
        installed.builds.sort_by_key(|b| std::cmp::Reverse(b.time));
        installed
    }

    fn forget(&mut self, gone: &[String]) {
        self.builds.retain(|b| !gone.contains(&b.tag));
        self.bases.retain(|(tag, _)| !gone.contains(tag));
    }

    fn uses(&self, commit: &str) -> bool {
        self.builds.iter().any(|b| b.record.horizon == commit)
            || self.bases.iter().any(|(_, c)| c == commit)
            || self.servers.iter().any(|c| c == commit)
    }
}

/// The Horizon bases Minetour set up, by commit: official.rs and macos.rs write their tag beside
/// the SDK.
fn own_bases(own: &Path) -> BTreeMap<String, String> {
    #[derive(Deserialize)]
    struct About {
        commit: String,
        tag: String,
    }
    let mut bases = BTreeMap::new();
    for (root, file) in [
        ("horizon", "horizon-macos.json"),
        ("horizon-official", "official.json"),
    ] {
        for commit in folders(&own.join(root)) {
            let about = read::<About>(&own.join(root).join(&commit).join(file));
            if let Some(about) = about.filter(|a| a.commit == commit && is_commit(&commit)) {
                bases.insert(commit, about.tag);
            }
        }
    }
    bases
}

/// Whether `build` is one of Minetour's from before builds.json: made on a base Minetour
/// installed, with all of the repository's mods and no other (`mods add-github --all`).
fn from_before(build: &Record, bases: &BTreeMap<String, String>) -> bool {
    let has = |id: &&str| build.mods.iter().any(|m| m.id == **id);
    let known = |m: &Mod| FIRST_MODS.contains(&m.id.as_str()) || LATER_MODS.contains(&m.id.as_str());
    bases.get(&build.horizon) == Some(&build.base)
        && FIRST_MODS.iter().all(has)
        && build.mods.iter().all(known)
}

fn old_builds(
    installed: &Installed,
    builds: &Builds,
    bases: &BTreeMap<String, String>,
    used: &Used,
) -> Vec<String> {
    let ours: Vec<&Build> = installed
        .builds
        .iter()
        .filter(|b| b.record.target == "client")
        .filter(|b| builds.made.contains(&b.tag) || from_before(&b.record, bases))
        .collect();
    let mut keep = used.versions.clone();
    keep.extend(used.minetour.iter().map(|(_, now)| now.clone()));
    let mut unsure = 0;
    for (id, now) in &used.minetour {
        let played = builds.played.get(id).into_iter().flatten();
        match played.into_iter().find(|tag| *tag != now) {
            Some(previous) if installed.builds.iter().any(|b| b.tag == *previous) => {
                keep.insert(previous.clone());
            }
            _ => unsure += 1,
        }
    }
    // For an instance whose previous build isn't known: the newest one left.
    for build in &ours {
        if unsure > 0 && keep.insert(build.tag.clone()) {
            unsure -= 1;
        }
    }
    ours.iter()
        .map(|b| b.tag.clone())
        .filter(|tag| !keep.contains(tag))
        .collect()
}

fn old_bases(installed: &Installed, bases: &BTreeMap<String, String>, used: &Used) -> Vec<String> {
    if installed.unknown {
        return Vec::new();
    }
    installed
        .bases
        .iter()
        .filter(|(tag, commit)| bases.get(commit) == Some(tag))
        .filter(|(tag, _)| !used.versions.contains(tag))
        .filter(|(tag, commit)| {
            let needs = |b: &Build| b.record.base == *tag || b.record.horizon == *commit;
            !installed.builds.iter().any(needs)
        })
        .map(|(tag, _)| tag.clone())
        .collect()
}

/// What is kept to build on a commit no installed version uses any more: Minetour's copy of its SDK,
/// the Horizon launcher's links to that copy, its source and what was compiled for it. The next
/// build, on another commit, reads none of it.
fn old_folders(places: &Places, installed: &Installed, bases: &BTreeMap<String, String>) -> Vec<PathBuf> {
    let native = places.build.join("native");
    let (prebuilt, compiled) = (native.join("prebuilt"), native.join("prebuilt-build"));
    let own = [places.own.join("horizon-official"), places.own.join("horizon")];
    let native_folders = [prebuilt.clone(), compiled.clone(), native.join("source")];
    let mut old = Vec::new();
    for dir in own
        .iter()
        .chain(native_folders.iter().filter(|_| real_folder(&native)))
    {
        for name in folders(dir) {
            let gone = |commit: &String| {
                let named = if *dir == prebuilt {
                    name.starts_with(&format!("{commit}-")) && name.ends_with(".developer")
                } else if *dir == compiled {
                    name.starts_with(&format!("{}-", &commit[..12]))
                } else {
                    name == *commit
                };
                named && !installed.unknown && !installed.uses(commit)
            };
            if name.ends_with(OLD) || bases.keys().any(gone) {
                old.push(dir.join(name));
            }
        }
    }
    // Minetour's own folders last: they tell which commits are its own.
    old.sort_by_key(|folder| folder.starts_with(&places.own));
    old
}

/// Everything that would go now: versions, then folders.
pub fn plan(places: &Places, builds: &Builds, used: &Used) -> (Vec<String>, Vec<PathBuf>) {
    let mut installed = Installed::read(places);
    let bases = own_bases(&places.own);
    let mut gone = old_builds(&installed, builds, &bases, used);
    installed.forget(&gone);
    let old = old_bases(&installed, &bases, used);
    installed.forget(&old);
    gone.extend(old);
    (gone, old_folders(places, &installed, &bases))
}

/// The rest of the computer, for the tests to replace.
pub trait Computer {
    /// `horizon-launcher remove`.
    fn remove(&mut self, tag: &str) -> Result<(), String>;
    /// The names of the programs running; None if they can't be listed.
    fn programs(&mut self) -> Option<Vec<String>>;
    fn log(&mut self, line: String);
}

#[derive(Debug, Default, PartialEq)]
pub struct Removed {
    pub versions: usize,
    pub folders: usize,
    pub bytes: u64,
}

/// Removes what [`plan`] lists, as long as no game or build runs. What can't be removed is logged
/// and stays.
pub fn run(places: &Places, builds: &Builds, used: &Used, computer: &mut dyn Computer) -> Removed {
    let mut removed = Removed::default();
    let (versions, folders) = plan(places, builds, used);
    if versions.is_empty() && folders.is_empty() {
        return removed;
    }
    // The lock every native build holds. Without it (Horizon builds elsewhere when a Windows
    // user's name isn't plain ASCII), a running compiler tells.
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .open(places.build.join("native/.build.lock"));
    if lock.as_ref().is_ok_and(|lock| lock.try_lock().is_err()) {
        computer.log("Nettoyage remis à plus tard : une compilation est en cours.".into());
        return removed;
    }
    let busy: &[&str] = match &lock {
        Ok(_) => &["horizon-client", "horizon-server", "horizon-engine"],
        Err(_) => &[
            "horizon-client",
            "horizon-server",
            "horizon-engine",
            "rustc",
            "cargo",
        ],
    };
    let start = Instant::now();
    let may_go_on = |computer: &mut dyn Computer| {
        if start.elapsed() > TIME {
            computer.log("La suite du nettoyage se fera la prochaine fois.".into());
            return false;
        }
        let running = match computer.programs() {
            Some(programs) => programs.iter().any(|name| busy.contains(&name.as_str())),
            None => true,
        };
        if running {
            computer.log("Nettoyage remis à plus tard : un jeu ou une compilation est en cours.".into());
        }
        !running
    };
    let free = || fs4::available_space(&places.horizon).unwrap_or(0);
    let before = free();
    let bases = own_bases(&places.own);

    let mut installed = Installed::read(places);
    let builds = old_builds(&installed, builds, &bases, used);
    let go = |tags: Vec<String>, removed: &mut Removed, computer: &mut dyn Computer| {
        for tag in tags {
            if !may_go_on(computer) {
                return false;
            }
            match remove_version(places, &tag, computer) {
                Ok(()) => removed.versions += 1,
                Err(e) => computer.log(format!("{tag} reste : {e}")),
            }
        }
        true
    };
    let mut on = go(builds, &mut removed, computer);
    if on {
        installed = Installed::read(places);
        on = go(old_bases(&installed, &bases, used), &mut removed, computer);
    }
    if on {
        installed = Installed::read(places);
        let mut failed = false;
        for folder in old_folders(places, &installed, &bases) {
            // Minetour's own stay to tell, next time, whose the folder that resisted is.
            if failed && folder.starts_with(&places.own) {
                continue;
            }
            if !may_go_on(computer) {
                break;
            }
            match remove_folder(&folder) {
                Ok(()) => removed.folders += 1,
                Err(e) => {
                    failed = true;
                    computer.log(format!("{} reste : {e}", folder.display()));
                }
            }
        }
    }
    if removed.versions + removed.folders > 0 {
        removed.bytes = free().saturating_sub(before);
    }
    removed
}

/// The Horizon launcher refuses a version that holds a link, and it makes some itself in each
/// build played on a Mac (Horizon.app): without them it removes the version. If it still refuses,
/// they are put back.
fn remove_version(places: &Places, tag: &str, computer: &mut dyn Computer) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let links = {
        let version = places.horizon.join("versions").join(tag);
        let links = app_links(&version);
        for (link, _) in &links {
            fs::remove_file(link).map_err(|e| format!("{}: {e}", link.display()))?;
        }
        links
    };
    let done = computer.remove(tag);
    #[cfg(target_os = "macos")]
    if done.is_err() {
        for (link, target) in links {
            let _ = std::os::unix::fs::symlink(target, link);
        }
    }
    done?;
    if versions(&places.horizon).contains(tag) {
        return Err("toujours là après sa suppression".into());
    }
    Ok(())
}

/// The links of game_app.rs (Horizon launcher) in a version's Horizon.app, and what they name.
#[cfg(target_os = "macos")]
fn app_links(version: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut dir = version.to_path_buf();
    for part in ["Horizon.app", "Contents", "MacOS"] {
        dir.push(part);
        if !real_folder(&dir) {
            return Vec::new();
        }
    }
    ["native-data", "native-content", "horizon-native-mods"]
        .into_iter()
        .filter_map(|name| {
            let link = dir.join(name);
            let target = fs::read_link(&link).ok()?;
            (target == Path::new("../../..").join(name)).then_some((link, target))
        })
        .collect()
}

/// Renamed first: a folder in use on Windows stays whole. Links inside are removed, not followed.
fn remove_folder(folder: &Path) -> io::Result<()> {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    if name.ends_with(OLD) {
        return fs::remove_dir_all(folder);
    }
    let old = folder.with_file_name(format!("{name}{OLD}"));
    if real_folder(&old) {
        fs::remove_dir_all(&old)?;
    }
    fs::rename(folder, &old)?;
    fs::remove_dir_all(&old)
}

/// The names of the running programs, without path or `.exe`.
pub fn programs() -> Option<Vec<String>> {
    let (program, args): (_, &[&str]) = if cfg!(windows) {
        ("tasklist", &["/FO", "CSV", "/NH"])
    } else {
        ("ps", &["-A", "-ww", "-o", "comm="])
    };
    let output = horizon::command(program).args(args).output().ok()?;
    let listed = String::from_utf8_lossy(&output.stdout);
    let names: Vec<String> = listed.lines().filter_map(program_name).collect();
    (output.status.success() && !names.is_empty()).then_some(names)
}

/// From a line of `ps` (a path on macOS, a name on Linux) or of `tasklist`
/// (`"horizon-client.exe","4242",…`).
fn program_name(line: &str) -> Option<String> {
    let name = match line.trim().strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => line.trim().rsplit('/').next()?,
    };
    let name = name.strip_suffix(".exe").unwrap_or(name);
    (!name.is_empty()).then(|| name.to_string())
}

/// The size of the files in `folders`, links apart.
pub fn size(folders: &[PathBuf]) -> u64 {
    let mut total = 0;
    let mut left: Vec<PathBuf> = folders.to_vec();
    while let Some(dir) = left.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            match entry.metadata() {
                Ok(meta) if meta.is_dir() => left.push(entry.path()),
                Ok(meta) if meta.is_file() => total += meta.len(),
                _ => {}
            }
        }
    }
    total
}

/// « 3,2 Go », « 290 Mo ».
pub fn shown(bytes: u64) -> String {
    let mega = bytes as f64 / 1e6;
    if mega >= 999.5 {
        format!("{:.1} Go", mega / 1e3).replace('.', ",")
    } else {
        format!("{mega:.0} Mo")
    }
}

impl Removed {
    /// What the window says; None when nothing was removed.
    pub fn message(&self) -> Option<String> {
        let what = match (self.versions, self.folders) {
            (0, 0) => return None,
            (0, _) => "anciens fichiers supprimés".to_string(),
            (1, _) => "1 ancienne version supprimée".to_string(),
            (n, _) => format!("{n} anciennes versions supprimées"),
        };
        Some(if self.bytes >= 1_000_000 {
            format!("Place libérée : {} ({what}).", shown(self.bytes))
        } else {
            format!("Nettoyage : {what}.")
        })
    }
}

#[cfg(test)]
#[path = "cleanup_tests.rs"]
mod tests;
