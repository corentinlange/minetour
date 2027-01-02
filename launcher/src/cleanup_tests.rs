use super::*;

const OLD_COMMIT: &str = "7ec3f5b46c2cd06bff377e8080bffef3e7edff19";
const COMMIT: &str = "0632bb989214233e82dcd837950a521c15d97d02";

/// Made-up folders laid out as the two launchers', and a Horizon launcher that removes versions
/// in them.
struct Scene {
    root: PathBuf,
    places: Places,
    used: Used,
    builds: Builds,
    asked: Vec<String>,
    /// Versions the Horizon launcher refuses to remove.
    refused: Vec<&'static str>,
    /// What runs, and from which removal on.
    running: Option<&'static str>,
    from: usize,
    log: Vec<String>,
}

impl Computer for Scene {
    fn remove(&mut self, tag: &str) -> Result<(), String> {
        self.asked.push(tag.into());
        if self.refused.contains(&tag) {
            return Err("In use by Horizon. Pick another version for it first.".into());
        }
        let version = self.version(tag);
        if size_of_links(&version) > 0 {
            return Err("Refusing native cache cleanup at an unexpected file or link".into());
        }
        fs::remove_dir_all(version).map_err(|e| e.to_string())
    }

    fn programs(&mut self) -> Option<Vec<String>> {
        if self.asked.len() >= self.from {
            self.running.map(|name| vec![name.into()])
        } else {
            Some(vec!["launchd".into()])
        }
    }

    fn log(&mut self, line: String) {
        self.log.push(line);
    }
}

fn size_of_links(dir: &Path) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| match e.file_type().unwrap() {
            t if t.is_symlink() => 1,
            t if t.is_dir() => size_of_links(&e.path()),
            _ => 0,
        })
        .sum()
}

fn write(path: PathBuf, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn base(commit: &str) -> String {
    format!("developer-{}", commit.repeat(2)[..64].to_owned())
}

fn all_mods() -> Vec<&'static str> {
    FIRST_MODS.into_iter().chain(LATER_MODS).collect()
}

impl Scene {
    fn new(name: &str) -> Scene {
        let root = std::env::temp_dir().join(format!("minetour-cleanup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let places = Places {
            horizon: root.join("horizon-launcher"),
            build: root.join("horizon-launcher"),
            own: root.join("minetour-launcher"),
        };
        write(places.build.join("native/.build.lock"), "");
        fs::create_dir_all(places.horizon.join("versions")).unwrap();
        Scene {
            root,
            places,
            used: Used::default(),
            builds: Builds::default(),
            asked: Vec::new(),
            refused: Vec::new(),
            running: Some("launchd"),
            from: 0,
            log: Vec::new(),
        }
    }

    fn version(&self, tag: &str) -> PathBuf {
        self.places.horizon.join("versions").join(tag)
    }

    /// A Horizon Minetour set up, with all that building on it leaves.
    fn horizon(&self, commit: &str) {
        let tag = base(commit);
        let about = serde_json::json!({ "commit": commit, "tag": tag }).to_string();
        let own = self.places.own.join("horizon-official").join(commit);
        write(own.join("official.json"), &about);
        write(own.join("sdk/horizon-prebuilt.json"), "{}");
        self.base(&tag, commit);
        let native = self.places.build.join("native");
        let short = &commit[..12];
        write(
            native.join(format!("prebuilt/{commit}-aarch64-apple-darwin.developer/api/a")),
            "a",
        );
        write(
            native.join(format!("prebuilt-build/{short}-eb09d1e9/target/a")),
            "a",
        );
        write(native.join(format!("source/{commit}/Cargo.toml")), "a");
    }

    fn base(&self, tag: &str, commit: &str) {
        let about = serde_json::json!({ "revision": commit }).to_string();
        write(self.version(tag).join("developer.json"), &about);
        write(self.version(tag).join(".installed"), "");
    }

    /// A build of `mods`, `age` hours old.
    fn build(&self, tag: &str, commit: &str, mods: &[&str], age: u64) {
        let mods: Vec<_> = mods.iter().map(|id| serde_json::json!({ "id": id })).collect();
        let about = serde_json::json!({
            "base": base(commit), "horizon": commit, "target": "client", "mods": mods
        });
        let version = self.version(tag);
        write(version.join("native-mods.json"), &about.to_string());
        write(version.join("horizon-client"), "game");
        write(version.join(".installed"), "");
        let time = SystemTime::now() - Duration::from_secs(age * 3600);
        let mark = fs::File::options().write(true).open(version.join(".installed"));
        mark.unwrap().set_modified(time).unwrap();
    }

    /// Minetour's instance `id` plays `tag`.
    fn plays(&mut self, id: &str, tag: &str) {
        self.used.versions.insert(tag.into());
        self.used.minetour.push((id.into(), tag.into()));
    }

    fn clean(&mut self) -> Removed {
        let places = Places {
            horizon: self.places.horizon.clone(),
            build: self.places.build.clone(),
            own: self.places.own.clone(),
        };
        let (builds, used) = (std::mem::take(&mut self.builds), std::mem::take(&mut self.used));
        let removed = run(&places, &builds, &used, self);
        (self.builds, self.used) = (builds, used);
        removed
    }

    fn has(&self, tag: &str) -> bool {
        self.version(tag).is_dir()
    }

    /// The names in a folder of the Horizon launcher's `native`.
    fn native(&self, dir: &str) -> Vec<String> {
        folders(&self.places.build.join("native").join(dir))
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Builds A (the oldest) to D, all Minetour's; D is played.
fn four_builds(name: &str) -> Scene {
    let mut scene = Scene::new(name);
    scene.horizon(COMMIT);
    for (i, tag) in ["native-a", "native-b", "native-c", "native-d"]
        .iter()
        .enumerate()
    {
        scene.build(tag, COMMIT, &all_mods(), 10 - i as u64);
    }
    scene.plays("minetour", "native-d");
    scene
}

#[test]
fn the_current_build_and_the_one_before_stay() {
    let mut scene = four_builds("two");
    scene.builds.built("minetour", Some("native-b"), "native-d", true);
    let removed = scene.clean();
    assert_eq!((removed.versions, removed.folders), (2, 0));
    // The one played before, not the one built last.
    assert!(scene.has("native-d") && scene.has("native-b"));
    assert!(!scene.has("native-a") && !scene.has("native-c"));
    // Their Horizon stays whole: the next update builds on it again.
    assert!(scene.has(&base(COMMIT)));
    assert_eq!(scene.native("source"), [COMMIT]);
    assert_eq!(scene.native("prebuilt").len(), 1);
    assert_eq!(scene.native("prebuilt-build").len(), 1);
    // Nothing left to do.
    scene.asked.clear();
    assert_eq!(scene.clean(), Removed::default());
    assert!(scene.asked.is_empty());
}

#[test]
fn without_a_record_the_newest_other_build_stays() {
    let mut scene = four_builds("first");
    assert_eq!(scene.clean().versions, 2);
    assert!(scene.has("native-d") && scene.has("native-c"));

    // Each of the two instances keeps its own two.
    let mut scene = four_builds("instances");
    scene.plays("minetour-test", "native-b");
    assert_eq!(scene.clean().versions, 0);
}

#[test]
fn the_record_of_builds() {
    let mut builds = Builds::default();
    builds.built("minetour", Some("a"), "b", true);
    builds.built("minetour", Some("b"), "b", false);
    assert_eq!(builds.played["minetour"], ["b", "a"]);
    builds.built("minetour", Some("b"), "c", true);
    builds.built("minetour-test", None, "d", false);
    assert_eq!(builds.played["minetour"], ["c", "b"]);
    assert_eq!(builds.played["minetour-test"], ["d"]);
    // "d" was there already: someone else may have made it.
    assert_eq!(builds.made, ["b", "c"].map(String::from).into());

    let scene = Scene::new("record");
    fs::create_dir_all(&scene.places.own).unwrap();
    builds.save(&scene.places.own).unwrap();
    assert_eq!(Builds::load(&scene.places.own).made, builds.made);
    write(scene.places.own.join("builds.json"), "{ cut");
    assert!(Builds::load(&scene.places.own).made.is_empty());
}

#[test]
fn only_minetours_builds_go() {
    let mut scene = four_builds("others");
    // Some of the mods, other mods, and a base Minetour didn't install.
    scene.build(
        "native-some",
        COMMIT,
        &["animations", "instruments", "police"],
        50,
    );
    let mut more = all_mods();
    more.push("raytraced_audio");
    scene.build("native-more", COMMIT, &more, 50);
    scene.build("native-base", OLD_COMMIT, &all_mods(), 50);
    scene.base(&base(OLD_COMMIT), OLD_COMMIT);
    // Releases and Nightlies, an unfinished version, other files.
    for tag in ["nightly-2026-12-13-7ec3f5b", "v0.2.96"] {
        write(scene.version(tag).join(".installed"), "");
    }
    write(scene.version("native-part").join("horizon-client"), "");
    write(scene.version("notes.txt"), "mine");
    // Recorded as Minetour's: goes whatever its mods.
    scene.build("native-made", COMMIT, &["police", "new_mod"], 60);
    scene.builds.made.insert("native-made".into());

    assert_eq!(scene.clean().versions, 3);
    for tag in ["native-a", "native-b", "native-made"] {
        assert!(!scene.has(tag), "{tag}");
    }
    for tag in [
        "native-some",
        "native-more",
        "native-base",
        "native-part",
        "v0.2.96",
    ] {
        assert!(scene.has(tag), "{tag}");
    }
    assert!(scene.has(&base(OLD_COMMIT)) && scene.has("nightly-2026-12-13-7ec3f5b"));
    assert!(scene.version("notes.txt").is_file());
}

#[test]
fn a_version_another_instance_plays_stays() {
    let mut scene = four_builds("played");
    scene.used.versions.insert("native-a".into());
    // The Horizon launcher knows of a use Minetour doesn't.
    scene.refused = vec!["native-b"];
    assert_eq!(scene.clean().versions, 0);
    assert_eq!(scene.asked, ["native-b"]);
    assert!(scene.has("native-a") && scene.has("native-b"));
    assert!(
        scene.log[0].starts_with("native-b reste : In use by Horizon"),
        "{:?}",
        scene.log
    );
}

/// An older Horizon with two builds, then the one played with one.
fn two_horizons(name: &str) -> Scene {
    let scene = four_builds(name);
    scene.horizon(OLD_COMMIT);
    scene.build("native-old1", OLD_COMMIT, &FIRST_MODS, 100);
    scene.build("native-old2", OLD_COMMIT, &FIRST_MODS, 90);
    scene
}

#[test]
fn an_unused_horizon_goes_with_its_last_build() {
    let mut scene = two_horizons("horizon");
    let removed = scene.clean();
    // Builds A, B and the two old ones, the old base; its SDK, links, output and source.
    assert_eq!((removed.versions, removed.folders), (5, 4));
    assert!(!scene.has(&base(OLD_COMMIT)) && scene.has(&base(COMMIT)));
    assert_eq!(
        folders(&scene.places.own.join("horizon-official")),
        [COMMIT.to_string()]
    );
    assert_eq!(scene.native("source"), [COMMIT]);
    assert!(scene.native("prebuilt")[0].starts_with(COMMIT));
    assert!(scene.native("prebuilt-build")[0].starts_with(&COMMIT[..12]));
}

#[test]
fn a_horizon_still_needed_stays_whole() {
    // By a build that isn't Minetour's.
    let mut scene = two_horizons("needed");
    scene.build("native-mine", OLD_COMMIT, &["my_mod"], 200);
    assert_eq!(scene.clean().folders, 0);
    assert!(scene.has("native-mine") && scene.has(&base(OLD_COMMIT)));
    assert_eq!(scene.native("source").len(), 2);

    // By a build that couldn't be removed.
    let mut scene = two_horizons("kept");
    scene.refused = vec!["native-old1"];
    let removed = scene.clean();
    assert_eq!((removed.versions, removed.folders), (3, 0));
    assert!(scene.has(&base(OLD_COMMIT)));

    // Perhaps, by a version that doesn't say what it is made from.
    let mut scene = two_horizons("unknown");
    write(scene.version("native-odd").join(".installed"), "");
    let removed = scene.clean();
    assert_eq!((removed.versions, removed.folders), (4, 0));
    assert!(scene.has("native-odd") && scene.has(&base(OLD_COMMIT)));

    // By an instance that plays the base itself.
    let mut scene = two_horizons("plain");
    scene.used.versions.insert(base(OLD_COMMIT));
    assert_eq!(scene.clean().folders, 0);
    assert!(scene.has(&base(OLD_COMMIT)));
}

#[test]
fn what_others_keep_beside_stays() {
    let mut scene = two_horizons("beside");
    let other = "da342863d42b73ea1734ef985f0c6997ef203b29";
    let native = scene.places.build.join("native");
    write(native.join(format!("source/{other}/a")), "a");
    write(native.join(format!("prebuilt/{other}-x.developer/a")), "a");
    // The SDK Horizon itself downloads for a commit.
    write(
        native.join(format!("prebuilt/{OLD_COMMIT}-aarch64-apple-darwin/a")),
        "a",
    );
    write(scene.places.horizon.join("rust/1.99.1/bin/rustc"), "a");
    let game = scene.root.join("horizon/instances/minetour");
    for file in ["saves/World/level.dat", "options.txt", "screenshots/a.png"] {
        write(game.join(file), "mine");
    }
    write(scene.places.own.join("settings.json"), "{}");
    assert_eq!(scene.clean().folders, 4);
    assert!(native.join(format!("source/{other}/a")).is_file());
    assert!(native.join(format!("prebuilt/{other}-x.developer/a")).is_file());
    assert!(
        native
            .join(format!("prebuilt/{OLD_COMMIT}-aarch64-apple-darwin/a"))
            .is_file()
    );
    assert!(scene.places.horizon.join("rust/1.99.1/bin/rustc").is_file());
    for file in ["saves/World/level.dat", "options.txt", "screenshots/a.png"] {
        assert!(game.join(file).is_file(), "{file}");
    }
    assert!(scene.places.own.join("settings.json").is_file());
}

#[test]
fn nothing_goes_while_a_game_or_a_build_runs() {
    let game = "horizon-client";
    let mut scene = two_horizons("game");
    scene.running = Some(game);
    assert_eq!(scene.clean(), Removed::default());
    // Programs that can't be listed may be a game.
    scene.running = None;
    assert_eq!(scene.clean(), Removed::default());
    assert!(scene.asked.is_empty());

    // Started after the first removal: the others wait.
    scene.running = Some(game);
    scene.from = 1;
    assert_eq!(scene.clean().versions, 1);

    // A build holds its lock.
    let mut scene = two_horizons("build");
    let path = scene.places.build.join("native/.build.lock");
    let lock = fs::File::options().write(true).open(&path).unwrap();
    lock.lock().unwrap();
    assert_eq!(scene.clean(), Removed::default());
    assert!(scene.asked.is_empty());
    drop(lock);
    // Without the lock's file, a compiler tells.
    fs::remove_file(&path).unwrap();
    scene.running = Some("rustc");
    assert_eq!(scene.clean(), Removed::default());
    scene.running = Some("explorer");
    assert_eq!(scene.clean().versions, 5);
}

#[test]
fn planning_changes_nothing() {
    let scene = two_horizons("plan");
    let (versions, old) = plan(&scene.places, &scene.builds, &scene.used);
    assert_eq!(
        versions,
        [
            "native-b",
            "native-a",
            "native-old2",
            "native-old1",
            &base(OLD_COMMIT)
        ]
    );
    assert_eq!(old.len(), 4);
    assert!(size(&old) > 0);
    assert!(versions.iter().all(|tag| scene.has(tag)) && old.iter().all(|f| f.is_dir()));
    assert!(!scene.places.own.join("builds.json").exists());
}

#[test]
fn a_folder_left_half_deleted_is_finished() {
    let mut scene = four_builds("half");
    let half = scene
        .places
        .own
        .join("horizon-official")
        .join(format!("{OLD_COMMIT}{OLD}"));
    write(half.join("sdk/a"), "a");
    let removed = scene.clean();
    assert_eq!((removed.versions, removed.folders), (2, 1));
    assert!(!half.exists());
}

#[cfg(unix)]
#[test]
fn links_are_never_followed() {
    use std::os::unix::fs::symlink;
    let mut scene = two_horizons("links");
    // A version and a source folder that are links to the player's own files.
    let mine = scene.root.join("mine");
    scene.build("native-linked", COMMIT, &all_mods(), 300);
    fs::rename(scene.version("native-linked"), &mine).unwrap();
    symlink(&mine, scene.version("native-linked")).unwrap();
    let source = scene.places.build.join("native/source").join(OLD_COMMIT);
    fs::remove_dir_all(&source).unwrap();
    symlink(&mine, &source).unwrap();
    // And one inside a folder that goes.
    let sdk = scene.places.own.join("horizon-official").join(OLD_COMMIT);
    symlink(&mine, sdk.join("sdk/link")).unwrap();

    let removed = scene.clean();
    assert_eq!((removed.versions, removed.folders), (5, 3));
    assert!(!sdk.exists());
    assert!(mine.join("horizon-client").is_file() && mine.join(".installed").is_file());
    assert!(scene.version("native-linked").is_symlink() && source.is_symlink());

    // Horizon's folders being links themselves: nothing is read behind them.
    let mut scene = two_horizons("linked");
    let (versions, elsewhere) = (scene.places.horizon.join("versions"), scene.root.join("else"));
    fs::rename(&versions, &elsewhere).unwrap();
    symlink(&elsewhere, &versions).unwrap();
    assert_eq!(scene.clean().versions, 0);
    assert!(elsewhere.join("native-a/horizon-client").is_file());
}

#[cfg(target_os = "macos")]
#[test]
fn the_links_of_a_played_build_dont_stop_its_removal() {
    use std::os::unix::fs::symlink;
    let mut scene = four_builds("app");
    for tag in ["native-a", "native-b"] {
        let programs = scene.version(tag).join("Horizon.app/Contents/MacOS");
        fs::create_dir_all(&programs).unwrap();
        fs::create_dir_all(scene.version(tag).join("horizon-native-mods/police")).unwrap();
        symlink(
            "../../../horizon-native-mods",
            programs.join("horizon-native-mods"),
        )
        .unwrap();
    }
    scene.refused = vec!["native-b"];
    assert_eq!(scene.clean().versions, 1);
    assert!(!scene.has("native-a"));
    // Refused: as it was.
    let link = scene
        .version("native-b")
        .join("Horizon.app/Contents/MacOS/horizon-native-mods");
    assert!(link.is_symlink() && link.join("police").is_dir());
    // A link Horizon didn't make: the version stays.
    scene.refused.clear();
    symlink(&scene.root, scene.version("native-b").join("mine")).unwrap();
    assert_eq!(scene.clean().versions, 0);
    assert!(scene.has("native-b") && link.is_symlink());
}

#[cfg(unix)]
#[test]
fn a_folder_that_cant_be_deleted_doesnt_stop_the_rest() {
    use std::os::unix::fs::PermissionsExt;
    let mut scene = two_horizons("denied");
    let source = scene.places.build.join("native/source");
    let allow = |mode| fs::set_permissions(&source, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o555);
    let removed = scene.clean();
    allow(0o755);
    // Root may delete anyway.
    if removed.folders < 4 {
        assert_eq!((removed.versions, removed.folders), (5, 2));
        assert!(source.join(OLD_COMMIT).join("Cargo.toml").is_file());
        assert!(scene.log.iter().any(|l| l.contains(" reste : ")));
        // The next time finds it again, and Minetour's copy of that SDK.
        assert_eq!(scene.clean().folders, 2);
        assert!(!source.join(OLD_COMMIT).exists());
    }
}

#[cfg(windows)]
#[test]
fn a_file_in_use_keeps_its_folder_whole() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut scene = two_horizons("in-use");
    let file = scene
        .places
        .build
        .join("native/source")
        .join(OLD_COMMIT)
        .join("Cargo.toml");
    // Shared with nobody, as a program that locks it.
    let held = fs::File::options().read(true).share_mode(0).open(&file).unwrap();
    assert_eq!(scene.clean().folders, 2);
    drop(held);
    assert!(file.is_file());
    assert_eq!(scene.clean().folders, 2);
}

#[test]
fn messages() {
    assert_eq!(shown(290_400_000), "290 Mo");
    assert_eq!(shown(4_496_000_000), "4,5 Go");
    let removed = |versions, folders, bytes| {
        Removed {
            versions,
            folders,
            bytes,
        }
        .message()
    };
    assert_eq!(removed(0, 0, 5_000_000), None);
    assert_eq!(
        removed(9, 2, 9_900_000_000).unwrap(),
        "Place libérée : 9,9 Go (9 anciennes versions supprimées)."
    );
    assert_eq!(
        removed(1, 0, 0).unwrap(),
        "Nettoyage : 1 ancienne version supprimée."
    );
}

#[test]
fn running_programs() {
    let name = |line| program_name(line).unwrap();
    let mac = "/Users/a/Library/Application Support/x/Horizon.app/Contents/MacOS/horizon-client";
    assert_eq!(name(mac), "horizon-client");
    assert_eq!(name("horizon-client"), "horizon-client");
    assert_eq!(
        name(r#""horizon-client.exe","4242","Console","1","1 024 K""#),
        "horizon-client"
    );
    assert_eq!(program_name(""), None);

    // This test's own program is listed (Linux cuts names at 15 letters).
    let own = std::env::current_exe().unwrap();
    let own = own.file_stem().unwrap().to_string_lossy().into_owned();
    assert!(programs().unwrap().iter().any(|p| p.starts_with(&own[..15])));
}
