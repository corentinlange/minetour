//! What "Jouer" does, step by step, through the Horizon launcher's commands. Everything that may
//! change (the manifest, the mods, the Horizon they pin) is read again at every click.

use crate::cleanup;
use crate::github;
use crate::horizon::{self, AccountStep, Launcher};
use crate::install;
#[cfg(target_os = "macos")]
use crate::macos;
use crate::official;
use crate::settings::{self, Settings, valid_address};
use std::collections::{BTreeSet, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const NATIVE_CODE: &str = "Les mods Minetour sont du code natif : comme un programme, ils ont accès à tout ton ordinateur. \
Ils sont publics (github.com/corentinlange/minetour) mais pas vérifiés par Horizon. Accepte-le pour les installer.";

pub const NO_TEST: &str =
    "Aucune version de test n'est publiée pour l'instant : choisis Minetour pour jouer.";

#[derive(Debug)]
pub enum Event {
    Log(String),
    Status(String),
    SignIn {
        link: String,
        code: String,
    },
    /// The Horizon launcher wasn't found: the player should pick it.
    LauncherMissing,
    /// The manifest's notice for the players.
    Notice(String),
    /// The server this click joins.
    Server(String),
    /// The mods couldn't be fetched: the player may retry, or play with the installed ones.
    ModsUnreachable {
        installed: bool,
    },
    Playing,
    Finished(Result<String, String>),
    /// The manifest's `theme`, read again.
    Theme(Option<serde_json::Value>),
    /// A theme picture, downloaded or from the cache.
    Picture {
        url: String,
        image: Option<eframe::egui::ColorImage>,
    },
    /// A new launcher is in place: start it once nothing runs.
    Updated(crate::update::Restart),
    /// The accounts signed in to the Horizon launcher, as read now.
    Accounts(horizon::SavedAccounts),
    /// The head of the account `uuid` plays as; None: no skin to draw it from.
    Head {
        uuid: String,
        image: Option<eframe::egui::ColorImage>,
    },
    /// The account is ready to play (maybe just signed in): read the accounts again.
    AccountReady,
    /// Old versions were removed: what, and the space it freed.
    Freed(String),
    /// The mods were installed from this tag or commit.
    Installed(String),
    /// The game ended after the server refused it for having other mods.
    ModsRefused,
    /// What a look for new mods and a new launcher found (watch.rs).
    Looked(crate::watch::Found),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// Print the commands that change something instead of running them.
    pub dry_run: bool,
    /// Stop before `play`.
    pub no_play: bool,
    /// Don't fetch the mods: play with the ones installed (GitHub unreachable).
    pub installed_only: bool,
    /// Brings the mods of an instance played before up to date, asking the player nothing: no
    /// Horizon launcher installed, no sign-in, no instance created.
    pub background: bool,
}

/// Where a job's events go; `wake` asks the window to redraw.
#[derive(Clone)]
pub struct Out {
    tx: Sender<Event>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Out {
    pub fn new(tx: Sender<Event>, wake: Arc<dyn Fn() + Send + Sync>) -> Out {
        Out { tx, wake }
    }

    pub fn send(&self, event: Event) {
        let _ = self.tx.send(event);
        (self.wake)();
    }

    fn log(&self, line: impl Into<String>) {
        self.send(Event::Log(line.into()));
    }

    fn status(&self, line: impl Into<String>) {
        let line = line.into();
        self.log(format!("== {line}"));
        self.send(Event::Status(line));
    }
}

/// Runs the whole flow and reports its end as [`Event::Finished`].
pub fn run(settings: &Settings, options: Options, out: &Out) {
    let result = steps(settings, options, out);
    out.send(Event::Finished(result));
}

fn steps(settings: &Settings, options: Options, out: &Out) -> Result<String, String> {
    if !settings.native_code_accepted && !options.dry_run {
        return Err(NATIVE_CODE.into());
    }
    let instance_name = instance_name(settings)?;
    if options.dry_run {
        out.log("Simulation : les commandes qui changent quelque chose sont affichées, pas lancées.");
    }

    out.status("Lecture des informations du serveur…");
    let manifest = match github::manifest() {
        Ok(Some(manifest)) => manifest,
        Ok(None) => {
            out.log("Pas de minetour.json sur GitHub : valeurs par défaut.");
            github::Manifest::default()
        }
        Err(e) => {
            out.log(format!("minetour.json non lu ({e}) : valeurs par défaut."));
            github::Manifest::default()
        }
    };
    if let Some(message) = manifest
        .message
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
    {
        out.log(format!("Message : {message}"));
        out.send(Event::Notice(message.to_string()));
    }
    out.send(Event::Theme(manifest.theme.clone()));
    let server = if settings.test {
        server_address(manifest.test_server.as_deref(), github::DEFAULT_TEST_SERVER, out)
    } else {
        server_address(manifest.server.as_deref(), github::DEFAULT_SERVER, out)
    };
    out.log(format!("Serveur : {server}"));
    out.send(Event::Server(server.clone()));

    // Where the mods come from: the latest release, or for the test version the commit the `dev`
    // prerelease is at now. A test version's error is kept for the mods step, which then offers
    // to retry or to play with the installed mods.
    let source = if options.installed_only {
        None
    } else if settings.test {
        out.status("Recherche de la version de test…");
        match github::dev_commit() {
            Ok(Some(commit)) => {
                out.log(format!("Version de test : commit {}", &commit[..7]));
                Some(Ok(commit))
            }
            Ok(None) => return Err(NO_TEST.into()),
            Err(e) => Some(Err(e)),
        }
    } else {
        Some(github::latest_tag().map(|tag| tag.unwrap_or_else(|| "HEAD".into())))
    };

    out.status("Recherche du launcher Horizon…");
    let launcher = if options.dry_run || options.background {
        horizon::locate(&settings.launcher_path)
    } else {
        install::locate_or_install(&settings.launcher_path, &mut |line| {
            out.log(line.clone());
            out.send(Event::Status(line));
        })
        .inspect_err(|_| out.send(Event::LauncherMissing))
    }?;
    let mut env = Vec::new();
    if !settings.developer_sdk.trim().is_empty() {
        env.push((
            official::SDK.to_string(),
            settings.developer_sdk.trim().to_string(),
        ));
    }
    let cli = Cli {
        launcher,
        env,
        dry_run: options.dry_run,
        out: out.clone(),
    };
    let version = cli.query(&["--version"])?;
    out.log(format!("{} ({})", version.trim(), cli.launcher.display()));

    // Only playing needs the account (and preparing, when no Minecraft is installed).
    if !options.background && !options.no_play {
        out.status("Vérification du compte Microsoft…");
        account(&cli)?;
    }

    out.status("Préparation de l'instance…");
    let instance = instance(&cli, instance_name, !options.background)?;
    let id = instance.id.clone();

    out.status("Vérification des mises à jour…");
    let chosen = [
        settings.horizon_version.as_str(),
        manifest.horizon_version.as_deref().unwrap_or(""),
    ]
    .into_iter()
    .map(str::trim)
    .find(|v| !v.is_empty());
    let base = base(&cli, chosen, source.as_ref())?;
    let cli = with_sdk(cli, base.as_deref().or(instance.version.as_deref()));

    let mods_list = ["mods", "list", "--instance", id.as_str()];
    let before = horizon::parse_mods(&cli.query(&mods_list).unwrap_or_default());
    if options.installed_only {
        out.log("Mods non mis à jour : on joue avec ceux déjà installés.");
    } else {
        out.status("Installation et mise à jour des mods…");
        // The latest release, or for the test version the exact commit the `dev` tag is at.
        let link = match &source {
            Some(Ok(commit)) if settings.test => Ok(format!("{}/commit/{commit}", github::REPO_URL)),
            Some(Err(e)) if settings.test => {
                out.log(format!("Version de test introuvable : {e}"));
                Err(e.clone())
            }
            _ => Ok(github::REPO_URL.to_string()),
        };
        let fetched = link.and_then(|link| {
            cli.run(&[
                "mods",
                "add-github",
                &link,
                "--all",
                "--instance",
                &id,
                "--trust-native-code",
            ])
        });
        if let Err(e) = fetched {
            // The details are in the log above.
            let installed = !before.is_empty();
            out.send(Event::ModsUnreachable { installed });
            let why = if e.contains("rate limit") || e == github::RATE_LIMIT {
                github::RATE_LIMIT
            } else {
                "Impossible de récupérer les mods depuis GitHub (connexion ?)."
            };
            return Err(if installed {
                format!("{why} Réessaie, ou joue avec les mods déjà installés.")
            } else {
                format!("{why} Réessaie un peu plus tard.")
            });
        }
        if let Some(Ok(from)) = &source
            && from != "HEAD"
            && !options.dry_run
        {
            if let Err(e) = settings::remember_mods_installed_from(instance_name, from) {
                out.log(format!("Version des mods non retenue : {e}"));
            }
            out.send(Event::Installed(from.clone()));
        }
        let after = horizon::parse_mods(&cli.query(&mods_list).unwrap_or_default());
        let changes = horizon::describe_changes(&before, &after);
        if changes.is_empty() {
            out.status("Les mods sont à jour.");
        }
        for line in changes {
            out.log(line);
        }
    }

    // Always: the Horizon launcher reuses a build already made from the same mods (~2 s).
    out.status("Compilation des mods…");
    let mut build = vec!["native-build", "--instance", &id];
    if let Some(base) = &base {
        build.extend(["--version", base]);
    }
    build.push("--trust-native-code");
    let versions = cleanup::versions(&horizon::horizon_home());
    cli.run(&build).map_err(|e| build_error(&e))?;
    if !options.installed_only
        && let Err(e) = clean_up(&cli, settings, &instance, base.as_deref(), &versions)
    {
        out.log(format!("Anciennes versions non supprimées : {e}"));
    }

    let name = if settings.test {
        "Minetour (test)"
    } else {
        "Minetour"
    };
    if let Err(e) = server_in_list(&cli, &instance, name, &server) {
        out.log(format!("Serveur non ajouté à la liste Multijoueur : {e}"));
    }
    if !options.installed_only
        && let Err(e) = shader_pack(&cli, &id)
    {
        out.log(format!("Shader {SHADER_PACK} non installé ou pas à jour : {e}"));
    }

    if options.no_play {
        return Ok("Prêt : mods installés et compilés (jeu non lancé).".into());
    }
    out.status(format!("En jeu sur {server}…"));
    out.send(Event::Playing);
    let played = cli.run(&["play", "--instance", &id, "--server", &server]);
    if let Some(home) = instance.home.as_ref().filter(|_| !cli.dry_run) {
        let log = std::fs::read_to_string(std::path::Path::new(home).join("logs/latest.log"));
        if horizon::refused_for_mods(&log.unwrap_or_default()) {
            out.send(Event::ModsRefused);
        }
    }
    played?;
    Ok("Partie terminée.".into())
}

/// Removes the versions the new build of `instance` leaves unused (cleanup.rs). `base` is the one
/// it was built on, `before` the versions installed until then.
fn clean_up(
    cli: &Cli,
    settings: &Settings,
    instance: &horizon::Instance,
    base: Option<&str>,
    before: &BTreeSet<String>,
) -> Result<(), String> {
    let list = horizon::parse_instances(&cli.query(&["--json", "instance", "list"])?)?;
    let selected = horizon::parse_selected(&cli.query(&["--json", "versions", "--installed"])?)?;
    let mut used = cleanup::Used::default();
    used.versions
        .extend(list.iter().filter_map(|i| i.version.clone()));
    used.versions.extend(selected);
    used.versions.extend(base.map(str::to_string));
    for name in [&settings.instance, &settings.test_instance] {
        if let Some(found) = horizon::find_instance(&list, name)
            && let Some(version) = &found.version
        {
            used.minetour.push((found.id.clone(), version.clone()));
        }
    }
    let places = cleanup::Places {
        horizon: horizon::horizon_home(),
        build: horizon::horizon_build_home(),
        own: settings::config_dir().ok_or("Dossier de l'application introuvable.")?,
    };
    let mut builds = cleanup::Builds::load(&places.own);
    if cli.dry_run {
        let (versions, mut folders) = cleanup::plan(&places, &builds, &used);
        for tag in &versions {
            cli.out.log(format!("[simulation] suppression de {tag}"));
        }
        for folder in &folders {
            cli.out
                .log(format!("[simulation] suppression de {}", folder.display()));
        }
        folders.extend(
            versions
                .iter()
                .map(|tag| places.horizon.join("versions").join(tag)),
        );
        if !folders.is_empty() {
            let size = cleanup::shown(cleanup::size(&folders));
            cli.out.log(format!(
                "[simulation] jusqu'à {size} à libérer, rien n'est supprimé."
            ));
        }
        return Ok(());
    }
    let (_, now) = used
        .minetour
        .iter()
        .find(|(id, _)| *id == instance.id)
        .ok_or("version de l'instance inconnue")?;
    builds.built(
        &instance.id,
        instance.version.as_deref(),
        now,
        !before.contains(now),
    );
    builds.save(&places.own)?;
    let (versions, folders) = cleanup::plan(&places, &builds, &used);
    if versions.is_empty() && folders.is_empty() {
        return Ok(());
    }
    cli.out.status("Nettoyage des anciennes versions…");
    if let Some(message) = cleanup::run(&places, &builds, &used, &mut cli.clone()).message() {
        cli.out.log(message.clone());
        cli.out.send(Event::Freed(message));
    }
    Ok(())
}

/// How long a version's removal may take (antivirus, hard disk) before the game starts anyway.
const REMOVAL: Duration = Duration::from_secs(180);

impl cleanup::Computer for Cli {
    fn remove(&mut self, tag: &str) -> Result<(), String> {
        self.out.log(format!("$ {}", self.shown(&["remove", tag])));
        let mut child = self
            .command(&["remove", tag])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Impossible de lancer le launcher Horizon : {e}"))?;
        let start = Instant::now();
        while child.try_wait().map_err(|e| e.to_string())?.is_none() {
            if start.elapsed() > REMOVAL {
                return Err("le launcher Horizon ne répond pas".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        if output.status.success() {
            return Ok(());
        }
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }

    fn programs(&mut self) -> Option<Vec<String>> {
        cleanup::programs()
    }

    fn log(&mut self, line: String) {
        self.out.log(line);
    }
}

/// The shader pack every instance gets, from Horizon's registry: the Horizon launcher checks it
/// against the SHA-256 listed there.
const SHADER_PACK: &str = "softlight";

/// Installs the shader pack the first time an instance is played, and turns it on unless another
/// pack already runs. After that it is only updated: a pack turned off, replaced or removed by
/// the player stays so.
fn shader_pack(cli: &Cli, id: &str) -> Result<(), String> {
    let installed = || {
        let list = cli.query(&["--json", "mods", "list", "--instance", id])?;
        let packs = horizon::parse_browser_packs(&list)?;
        Ok::<_, String>(packs.into_iter().find(|p| p.project == SHADER_PACK))
    };
    if installed()?.is_some() {
        return cli.run(&["mods", "update", SHADER_PACK, "--instance", id]);
    }
    if settings::shader_given_to(id) {
        return Ok(());
    }
    let list = cli.query(&["--json", "packs", "list", "--kind", "shader", "--instance", id])?;
    let other_on = horizon::parse_packs(&list)?.iter().any(|p| p.enabled);
    cli.run(&[
        "mods",
        "install",
        SHADER_PACK,
        "--source",
        "horizon",
        "--instance",
        id,
    ])?;
    if cli.dry_run {
        return Ok(());
    }
    settings::remember_shader_given(id)?;
    let Some(pack) = installed()? else {
        return Err("absent de la liste après son installation".into());
    };
    if other_on {
        return Ok(());
    }
    let file = pack.file.trim_start_matches("shaderpacks/");
    cli.run(&["packs", "on", file, "--kind", "shader", "--instance", id])
}

/// The server in the instance's Multiplayer list, so that a player who lost the connection joins
/// again from the game. Through the Horizon launcher, which keeps every other entry and field;
/// an entry of this name with an older address is replaced. A servers.dat that doesn't read is
/// left alone (the Horizon launcher would start a new list over it).
fn server_in_list(cli: &Cli, instance: &horizon::Instance, name: &str, server: &str) -> Result<(), String> {
    if let Some(home) = &instance.home {
        let file = std::path::Path::new(home).join("servers.dat");
        if let Ok(bytes) = std::fs::read(&file)
            && !bytes.is_empty()
            && !horizon::nbt_readable(&bytes)
        {
            return Err(format!("{} est illisible : laissé tel quel.", file.display()));
        }
    }
    let id = instance.id.as_str();
    let list = cli.query(&["--json", "multiplayer", "list", "--instance", id])?;
    match horizon::server_list_change(&horizon::parse_server_list(&list)?, name, server) {
        horizon::ServerListChange::Nothing => return Ok(()),
        horizon::ServerListChange::Add => {}
        horizon::ServerListChange::Replace(position) => {
            let position = position.to_string();
            cli.run(&["multiplayer", "remove", &position, "--instance", id])?;
        }
    }
    cli.run(&["multiplayer", "add", server, "--name", name, "--instance", id])
}

/// MINETOUR_SERVER (maintainers' tests), else the manifest's, else `default`.
fn server_address(from_manifest: Option<&str>, default: &str, out: &Out) -> String {
    if let Some(server) = std::env::var("MINETOUR_SERVER")
        .ok()
        .and_then(|v| valid_address(&v))
    {
        out.log("Serveur imposé par MINETOUR_SERVER.");
        return server;
    }
    match from_manifest {
        Some(text) => valid_address(text).unwrap_or_else(|| {
            out.log(format!(
                "Adresse du manifeste invalide ({text}) : serveur par défaut."
            ));
            default.to_string()
        }),
        None => default.to_string(),
    }
}

/// The chosen version's instance. The test version's must be another one, or their mods mix.
fn instance_name(settings: &Settings) -> Result<&str, String> {
    let name = settings.active_instance();
    if settings.test && name.trim().eq_ignore_ascii_case(settings.instance.trim()) {
        return Err(
            "La version de test a besoin de sa propre instance : change son nom dans les réglages.".into(),
        );
    }
    Ok(name)
}

fn account(cli: &Cli) -> Result<(), String> {
    // A list this launcher can't read (a later Horizon) is left to `play`, which checks too.
    let accounts = match horizon::parse_accounts(&cli.query(&["--json", "account", "list"])?) {
        Ok(accounts) => accounts,
        Err(e) => {
            cli.out.log(format!("{e} : on continue."));
            return Ok(());
        }
    };
    match accounts.next_step() {
        AccountStep::Ready(name) => {
            cli.out.log(format!("Compte Microsoft : {name}"));
            cli.out.send(Event::AccountReady);
            return Ok(());
        }
        AccountStep::NotOwner(name) => {
            return Err(format!(
                "Le compte {name} ne possède pas Minecraft: Java Edition, ou son profil est incomplet : vérifie sur minecraft.net."
            ));
        }
        AccountStep::NotConfigured => {
            return Err("Ce launcher Horizon ne sait pas connecter de compte Microsoft : installe la version officielle.".into());
        }
        AccountStep::Select { uuid, name } => {
            cli.out.log(format!("Le jeu jouera avec le compte {name}."));
            cli.run(&["account", "select", &uuid])?;
        }
        AccountStep::SignIn => {
            cli.out
                .status("Il faut te connecter à Microsoft, une seule fois.");
            cli.run(&["account", "sign-in"])
                .map_err(|e| horizon::sign_in_error(&e))?;
        }
        AccountStep::SignInAgain { uuid, name } => {
            cli.out
                .status(format!("Le compte {name} doit se reconnecter à Microsoft."));
            cli.run(&["account", "sign-in", "--for", &uuid])
                .map_err(|e| horizon::sign_in_error(&e))?;
        }
    }
    if cli.dry_run {
        return Ok(());
    }
    let accounts = horizon::parse_accounts(&cli.query(&["--json", "account", "list"])?)?;
    match accounts.next_step() {
        AccountStep::Ready(name) => {
            cli.out.log(format!("Compte Microsoft : {name}"));
            cli.out.send(Event::AccountReady);
            Ok(())
        }
        _ => Err("La connexion au compte Microsoft n'a pas abouti. Réessaie.".into()),
    }
}

/// Makes the account `uuid` the one the game plays as, like the Horizon launcher's account menu.
pub fn select_account(settings: &Settings, uuid: &str, dry_run: bool, out: &Out) -> Result<(), String> {
    let cli = Cli {
        launcher: horizon::locate(&settings.launcher_path)?,
        env: Vec::new(),
        dry_run,
        out: out.clone(),
    };
    cli.run(&["account", "select", uuid])
}

fn instance(cli: &Cli, name: &str, create: bool) -> Result<horizon::Instance, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Indique un nom d'instance dans les réglages.".into());
    }
    let named = || horizon::Instance {
        id: name.into(),
        name: name.into(),
        home: None,
        version: None,
        java: None,
    };
    let list = match horizon::parse_instances(&cli.query(&["--json", "instance", "list"])?) {
        Ok(list) => list,
        Err(e) => {
            // The commands take a name as well as an id.
            cli.out.log(format!("{e} : on continue avec le nom « {name} »."));
            return Ok(named());
        }
    };
    if let Some(found) = horizon::find_instance(&list, name) {
        if found.java.is_some() {
            return Err(format!(
                "L'instance « {} » est une instance Minecraft Java : choisis un autre nom d'instance dans les réglages.",
                found.name
            ));
        }
        cli.out.log(format!(
            "Instance : {} ({})",
            found.name,
            found.version.as_deref().unwrap_or("version par défaut")
        ));
        return Ok(found.clone());
    }
    if !create {
        return Err(format!("L'instance « {name} » n'existe plus."));
    }
    cli.out
        .log(format!("L'instance « {name} » n'existe pas encore : création."));
    cli.run(&["instance", "create", name])?;
    if cli.dry_run {
        return Ok(named());
    }
    let list = horizon::parse_instances(&cli.query(&["--json", "instance", "list"])?)?;
    horizon::find_instance(&list, name)
        .cloned()
        .ok_or_else(|| format!("L'instance « {name} » n'a pas pu être créée."))
}

/// The installed Horizon version the mods build on (`native-build --version`), or None to let
/// the Horizon launcher keep the one the instance plays. Follows the `[native] horizon` pin of
/// the mods of `source` (a tag or commit; None: the installed mods), so a new Horizon is picked
/// up when the mods move to it.
fn base(
    cli: &Cli,
    chosen: Option<&str>,
    source: Option<&Result<String, String>>,
) -> Result<Option<String>, String> {
    if let Some(chosen) = chosen {
        cli.out.log(format!("Version d'Horizon imposée : {chosen}"));
        return Ok(Some(chosen.to_string()));
    }
    let Some(source) = source else {
        return Ok(None);
    };
    let installed = match horizon::parse_installed(&cli.query(&["--json", "versions", "--installed"])?) {
        Ok(installed) => installed,
        Err(e) => {
            cli.out.log(format!("{e} : le launcher Horizon choisira."));
            return Ok(None);
        }
    };
    let pins = source.clone().and_then(|r| github::pinned_commits(&r));
    let pin = match pins {
        Ok(pins) if pins.len() == 1 => pins.into_iter().next(),
        Ok(pins) => {
            cli.out.log(format!(
                "Les mods visent {} versions d'Horizon : le launcher Horizon choisira.",
                pins.len()
            ));
            None
        }
        Err(e) => {
            cli.out.log(format!(
                "Version visée par les mods inconnue ({e}) : le launcher Horizon choisira."
            ));
            None
        }
    };
    if let Some(pin) = &pin {
        cli.out
            .log(format!("Les mods sont faits pour Horizon {}.", &pin[..7]));
        return pinned(cli, pin, &installed);
    }
    let has_game = installed
        .iter()
        .any(|t| t.starts_with("nightly-") || t.starts_with('v') || t.starts_with("developer-"));
    if !has_game {
        cli.out.status("Installation d'Horizon…");
        cli.run(&["install", "latest"])?;
        if !cli.dry_run {
            let installed = horizon::parse_installed(&cli.query(&["--json", "versions", "--installed"])?)?;
            if let Some(tag) = installed.first() {
                ready(cli, tag)?;
            }
        }
    }
    Ok(None)
}

/// The Horizon the mods pin, for this computer: Horizon's own Nightly and SDK of that commit, which
/// Minetour downloads and sets up itself (official.rs), so that the Horizon launcher's version
/// doesn't decide which SDK it takes; else on a Mac, Minetour's build of it (macos.rs).
fn pinned(cli: &Cli, pin: &str, installed: &[String]) -> Result<Option<String>, String> {
    let short = &pin[..7];
    if let Some(package) = official::installed(pin).filter(|p| installed.contains(&p.tag)) {
        ready(cli, &package.tag)?;
        cli.out.log(format!("Horizon {short} : à jour."));
        return Ok(Some(package.tag));
    }
    // Minetour's build for Macs, already installed: no need to ask what Horizon publishes.
    #[cfg(target_os = "macos")]
    if let Some(package) = macos::extracted(pin).filter(|p| installed.contains(&p.tag)) {
        ready(cli, &package.tag)?;
        cli.out.log(format!("Horizon {short} pour Mac : à jour."));
        return Ok(Some(package.tag));
    }
    match official::find(pin)? {
        Some(found) => official_base(cli, pin, &found),
        None => unpublished(cli, pin),
    }
}

/// Sets up `pin`'s official Horizon, downloaded once per commit.
fn official_base(cli: &Cli, pin: &str, found: &official::Found) -> Result<Option<String>, String> {
    let short = &pin[..7];
    if cli.dry_run {
        cli.out.log(format!(
            "[simulation] téléchargement et installation d'Horizon {short} ({}) et de son jeu précompilé",
            found.nightly.tag
        ));
        return Ok(None);
    }
    cli.out.status(format!(
        "Téléchargement d'Horizon {short} (une seule fois par version)…"
    ));
    let out = cli.out.clone();
    let versions = horizon::horizon_home().join("versions");
    let package = official::fetch(pin, found, &official::folder(pin)?, &versions, &mut |line| {
        out.log(line.clone());
        out.send(Event::Status(line));
    })?;
    let listed = horizon::parse_installed(&cli.query(&["--json", "versions", "--installed"])?)?;
    if !listed.contains(&package.tag) {
        return Err(format!(
            "Le launcher Horizon ne trouve pas Horizon {short} installé dans {}.",
            versions.display()
        ));
    }
    cli.out.log(format!("Horizon {short} installé : {}", package.tag));
    ready(cli, &package.tag)?;
    Ok(Some(package.tag))
}

#[cfg(not(target_os = "macos"))]
fn unpublished(_cli: &Cli, pin: &str) -> Result<Option<String>, String> {
    Err(format!(
        "Horizon ne publie pas (ou plus) pour cet ordinateur la version {} qu'utilisent les mods : \
         impossible de les compiler ici pour l'instant.",
        &pin[..7]
    ))
}

/// Horizon publishes no macOS game or SDK of `pin`: Minetour's build of it, downloaded and
/// installed once.
#[cfg(target_os = "macos")]
fn unpublished(cli: &Cli, pin: &str) -> Result<Option<String>, String> {
    let short = &pin[..7];
    cli.out.log(format!(
        "Horizon ne publie pas {short} pour Mac : on prend la construction de Minetour."
    ));
    let package = match macos::extracted(pin) {
        Some(package) => package,
        None if cli.dry_run => {
            cli.out
                .log(format!("[simulation] téléchargement d'Horizon {short} pour Mac"));
            return Ok(None);
        }
        None => {
            cli.out.status(format!(
                "Téléchargement d'Horizon {short} pour Mac (une seule fois par version)…"
            ));
            let out = cli.out.clone();
            macos::fetch(pin, &mut |line| {
                out.log(line.clone());
                out.send(Event::Status(line));
            })?
        }
    };
    let installed = || -> Result<bool, String> {
        let list = horizon::parse_installed(&cli.query(&["--json", "versions", "--installed"])?)?;
        Ok(list.contains(&package.tag))
    };
    if !installed()? {
        if cli.dry_run {
            cli.out
                .log(format!("[simulation] installation de {}", package.tag));
            return Ok(Some(package.tag));
        }
        cli.out.status(format!("Installation d'Horizon {short}…"));
        macos::install(&package, &horizon::horizon_home().join("versions"))?;
        if !installed()? {
            return Err(format!(
                "Le launcher Horizon ne trouve pas Horizon {short} installé dans {}.",
                horizon::horizon_home().display()
            ));
        }
        cli.out.log(format!("Horizon {short} installé : {}", package.tag));
    }
    ready(cli, &package.tag)?;
    Ok(Some(package.tag))
}

/// The prebuilt game Minetour downloaded for the developer base `version` builds on, unless one is
/// set by hand.
fn with_sdk(mut cli: Cli, version: Option<&str>) -> Cli {
    let Some(version) = version else {
        return cli;
    };
    if cli.env.iter().any(|(key, _)| key == official::SDK) {
        return cli;
    }
    let text = cli.query(&["versions", "--installed"]).unwrap_or_default();
    let Some(revision) = official::developer_builds(&text)
        .into_iter()
        .find(|(_, tag)| *tag == version)
        .map(|(revision, _)| revision.to_string())
    else {
        return cli;
    };
    let sdk = official::installed(&revision).map(|p| p.sdk);
    #[cfg(target_os = "macos")]
    let sdk = sdk.or_else(|| macos::extracted(&revision).map(|p| p.dir.join("sdk")));
    if let Some(sdk) = sdk {
        let sdk = sdk.display().to_string();
        cli.out.log(format!("Jeu précompilé pour les mods : {sdk}"));
        cli.env.push((official::SDK.into(), sdk));
    }
    cli
}

/// How the Horizon launcher names the command (without `sudo`) that installs the build tools a
/// Linux lacks.
const INSTALL_RUNS: &str = "Install runs: ";

/// A failed `native-build` in French when the cause is known. The Horizon launcher reads the mods'
/// content itself, even when the game and SDK are Minetour's: content fields newer than it (an
/// entity type's `width`, say) are refused until it is updated.
fn build_error(error: &str) -> String {
    if error.contains("unknown field") {
        format!(
            "Les mods utilisent une fonction d'Horizon plus récente que le launcher Horizon installé : \
             il faut attendre sa mise à jour ou une version des mods qui s'en passe.\n({})",
            error.trim()
        )
    } else if let Some((_, command)) = error.split_once(INSTALL_RUNS) {
        format!(
            "Il manque des outils à ton Linux pour construire le jeu. Ouvre un terminal, colle cette \
             commande, puis clique de nouveau sur « Jouer » :\nsudo {}",
            command.trim()
        )
    } else {
        error.to_string()
    }
}

/// Prepares an installed version's resources if it isn't already: from the player's own
/// Minecraft install, else downloaded from Mojang for the signed-in account.
fn ready(cli: &Cli, tag: &str) -> Result<(), String> {
    if cli.dry_run {
        return Ok(());
    }
    let text = cli.query(&["versions", "--installed"])?;
    if !horizon::needs_preparing(&text, tag) {
        return Ok(());
    }
    cli.out.status("Préparation des ressources du jeu…");
    if cli.run(&["prepare", "--version", tag]).is_err() {
        cli.run(&["prepare", "--download", "--version", tag])?;
    }
    Ok(())
}

#[derive(Clone)]
struct Cli {
    launcher: Launcher,
    env: Vec<(String, String)>,
    dry_run: bool,
    out: Out,
}

impl Cli {
    fn command(&self, args: &[&str]) -> Command {
        let mut command = horizon::command(&self.launcher.program);
        command
            .args(&self.launcher.prefix)
            .args(args)
            .stdin(Stdio::null())
            // Minetour chooses when the Horizon launcher changes, not the launcher itself.
            .env("HORIZON_LAUNCHER_NO_SELF_UPDATE", "1");
        for (key, value) in &self.env {
            command.env(key, value);
        }
        command
    }

    fn shown(&self, args: &[&str]) -> String {
        let mut words = vec![quote(&self.launcher.program.display().to_string())];
        words.extend(self.launcher.prefix.iter().map(|w| quote(w)));
        words.extend(args.iter().map(|w| quote(w)));
        words.join(" ")
    }

    /// A command that only reads: run even in a dry run, its output returned.
    fn query(&self, args: &[&str]) -> Result<String, String> {
        let output = self
            .command(args)
            .output()
            .map_err(|e| format!("Impossible de lancer le launcher Horizon : {e}"))?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        let said = String::from_utf8_lossy(&output.stderr);
        Err(format!("« {} » a échoué : {}", args.join(" "), said.trim()))
    }

    /// A command that changes something: its output goes to the log as it comes.
    fn run(&self, args: &[&str]) -> Result<(), String> {
        let shown = self.shown(args);
        if self.dry_run {
            self.out.log(format!("[simulation] {shown}"));
            return Ok(());
        }
        self.out.log(format!("$ {shown}"));
        let mut child = self
            .command(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Impossible de lancer le launcher Horizon : {e}"))?;
        let tail = Arc::new(Mutex::new(VecDeque::new()));
        let readers = [
            child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
            child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
        ];
        let threads: Vec<_> = readers
            .into_iter()
            .flatten()
            .map(|stream| {
                let out = self.out.clone();
                let tail = tail.clone();
                std::thread::spawn(move || forward(stream, &out, &tail))
            })
            .collect();
        for thread in threads {
            let _ = thread.join();
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            return Ok(());
        }
        // The last line, or the one build_error knows.
        let last = tail
            .lock()
            .map(|t| {
                let known = t
                    .iter()
                    .rev()
                    .find(|l| l.contains("unknown field") || l.contains(INSTALL_RUNS));
                known.or(t.back()).cloned()
            })
            .unwrap_or_default()
            .unwrap_or_default();
        let code = status
            .code()
            .map_or("interrompu".to_string(), |c| format!("code {c}"));
        Err(format!(
            "« {} » a échoué ({code}) : {last}",
            args[..args.len().min(2)].join(" ")
        ))
    }
}

/// Sends `stream`'s lines to the log (a sign-in code as its own event too), keeping the last ones.
fn forward(stream: Box<dyn Read + Send>, out: &Out, tail: &Mutex<VecDeque<String>>) {
    let mut reader = BufReader::new(stream);
    let mut bytes = Vec::new();
    while reader.read_until(b'\n', &mut bytes).is_ok_and(|n| n > 0) {
        let text = String::from_utf8_lossy(&bytes);
        // Progress lines redraw themselves with carriage returns: keep what was drawn last.
        let line = text
            .trim_end()
            .rsplit('\r')
            .next()
            .unwrap_or("")
            .trim_end()
            .to_string();
        bytes.clear();
        if line.is_empty() {
            continue;
        }
        if let Some((link, code)) = horizon::sign_in_prompt(&line) {
            out.send(Event::SignIn { link, code });
        }
        if let Ok(mut tail) = tail.lock() {
            tail.push_back(line.clone());
            if tail.len() > 20 {
                tail.pop_front();
            }
        }
        out.log(line);
    }
}

fn quote(word: &str) -> String {
    if !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@".contains(c))
    {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn quoting() {
        assert_eq!(quote("--instance"), "--instance");
        assert_eq!(
            quote("/Applications/Horizon.app/Contents/MacOS/horizon-launcher"),
            "/Applications/Horizon.app/Contents/MacOS/horizon-launcher"
        );
        assert_eq!(quote("My Instance"), "'My Instance'");
        assert_eq!(quote("it's"), r"'it'\''s'");
    }

    #[test]
    fn dry_run_prints_instead_of_running() {
        let (tx, rx) = mpsc::channel();
        let cli = Cli {
            launcher: Launcher {
                program: "/nowhere/horizon-launcher".into(),
                prefix: vec![],
            },
            env: vec![],
            dry_run: true,
            out: Out::new(tx, Arc::new(|| {})),
        };
        cli.run(&["mods", "add-github", github::REPO_URL, "--all"])
            .unwrap();
        match rx.try_recv().unwrap() {
            Event::Log(line) => assert_eq!(
                line,
                "[simulation] /nowhere/horizon-launcher mods add-github https://github.com/corentinlange/minetour --all"
            ),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn build_errors() {
        let refused = "« native-build --instance » a échoué (code 1) : vehicles: entity type car: unknown field `width`";
        let said = build_error(refused);
        assert!(said.starts_with("Les mods utilisent une fonction d'Horizon plus récente"));
        assert!(said.contains("unknown field `width`"));
        let tools = "« native-build --instance » a échoué (code 1) : Install runs: apt-get install -y build-essential";
        assert!(build_error(tools).ends_with("\nsudo apt-get install -y build-essential"));
        let other = "« native-build --instance » a échoué (code 101) : error[E0425]";
        assert_eq!(build_error(other), other);
    }

    #[test]
    fn native_code_needs_consent() {
        let (tx, rx) = mpsc::channel();
        run(
            &Settings::default(),
            Options::default(),
            &Out::new(tx, Arc::new(|| {})),
        );
        match rx.try_recv().unwrap() {
            Event::Finished(Err(e)) => assert_eq!(e, NATIVE_CODE),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn server_from_manifest_else_default() {
        if std::env::var_os("MINETOUR_SERVER").is_some() {
            return;
        }
        let (tx, _rx) = mpsc::channel();
        let out = Out::new(tx, Arc::new(|| {}));
        let prod = github::DEFAULT_SERVER;
        assert_eq!(
            server_address(Some("mc.example.net:25570"), prod, &out),
            "mc.example.net:25570"
        );
        assert_eq!(server_address(None, prod, &out), prod);
        assert_eq!(server_address(Some("not an address"), prod, &out), prod);
        let test = github::DEFAULT_TEST_SERVER;
        assert_eq!(server_address(None, test, &out), "dev.minetour.fr:25567");
        assert_eq!(server_address(Some("bad address"), test, &out), test);
    }

    #[test]
    fn each_version_its_instance() {
        let mut settings = Settings {
            instance: "Minetour".into(),
            test_instance: "Minetour (test)".into(),
            ..Settings::default()
        };
        assert_eq!(instance_name(&settings).unwrap(), "Minetour");
        settings.test = true;
        assert_eq!(instance_name(&settings).unwrap(), "Minetour (test)");
        settings.test_instance = " minetour ".into();
        assert!(instance_name(&settings).is_err());
        settings.test = false;
        assert_eq!(instance_name(&settings).unwrap(), "Minetour");
    }
}
