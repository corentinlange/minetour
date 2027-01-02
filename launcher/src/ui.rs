//! The window: status, the "Jouer" button, the settings and the log.

use crate::flow::{self, Event, Options, Out};
use crate::github;
use crate::horizon::{self, SavedAccounts};
use crate::player;
use crate::settings::{self, Settings};
use crate::theme::{self, Theme};
use crate::update::{self, Restart};
use crate::watch::{self, Action, Watch};
use eframe::egui::{self, Color32, RichText, TextureHandle};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

const LOG_LINES: usize = 5000;

const RELAUNCH: &str = "Nouvelle version des mods : relance le jeu.";

pub struct App {
    settings: Settings,
    options: Options,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    wake: Arc<dyn Fn() + Send + Sync>,
    running: bool,
    playing: bool,
    status: String,
    error: Option<String>,
    log: VecDeque<String>,
    sign_in: Option<(String, String)>,
    /// The browser opened the sign-in page; the code was put in the clipboard.
    sign_in_opened: bool,
    code_copied: bool,
    /// The last sign-in failed: offer a new code.
    new_code: bool,
    launcher_missing: bool,
    /// The manifest's notice, and the server, as read at the last click.
    notice: Option<String>,
    /// What the last cleanup removed.
    freed: Option<String>,
    server: Option<String>,
    /// The mods couldn't be fetched; true when some are installed to play with.
    unreachable: Option<bool>,
    note: Option<String>,
    auto: bool,
    theme: Theme,
    logo: Option<(String, TextureHandle)>,
    backdrop: Option<(String, TextureHandle)>,
    /// A new launcher, started once nothing runs.
    restart: Option<Restart>,
    /// The Horizon launcher's accounts, read at start, when the window comes back to the front
    /// and after a sign-in.
    accounts: Option<SavedAccounts>,
    /// The account and skin URL the head is (being) drawn for, and the head.
    head_for: Option<(String, Option<String>)>,
    head: Option<TextureHandle>,
    /// `account select` runs.
    switching: bool,
    focused: bool,
    /// This launcher's arguments, given to a new one.
    args: Vec<String>,
    watch: Watch,
    /// The mods are being updated by themselves, from this tag or commit.
    background: Option<String>,
    /// "Jouer" was pressed during that update: play once it is done.
    play_next: bool,
    /// New mods came out during the game.
    relaunch: bool,
    /// The server refused the last game for its mods.
    refused: bool,
}

impl App {
    pub fn new(
        ctx: &egui::Context,
        settings: Settings,
        options: Options,
        auto: bool,
        args: Vec<String>,
    ) -> App {
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || repaint.request_repaint());
        let mut status = "Prêt.".to_string();
        if options.dry_run {
            status = "Prêt (simulation : rien ne sera changé).".into();
        } else if options.no_play {
            status = "Prêt (le jeu ne sera pas lancé).".into();
        }
        let mut app = App {
            settings,
            options,
            tx,
            rx,
            wake,
            running: false,
            playing: false,
            status,
            error: None,
            log: VecDeque::new(),
            sign_in: None,
            sign_in_opened: false,
            code_copied: false,
            new_code: false,
            launcher_missing: false,
            notice: None,
            freed: None,
            server: None,
            unreachable: None,
            note: None,
            auto,
            theme: Theme::default(),
            logo: None,
            backdrop: None,
            restart: None,
            accounts: None,
            head_for: None,
            head: None,
            switching: false,
            focused: true,
            // "Jouer" has started by the time a new launcher could: that one shouldn't again.
            args: args.into_iter().filter(|a| a != "--auto").collect(),
            watch: Watch::new(Instant::now()),
            background: None,
            play_next: false,
            relaunch: false,
            refused: false,
        };
        app.set_theme(ctx, theme::remembered().as_ref());
        app.start_up();
        app.read_accounts();
        app
    }

    fn out(&self) -> Out {
        Out::new(self.tx.clone(), self.wake.clone())
    }

    /// In the background: the accounts signed in to the Horizon launcher (a small file).
    fn read_accounts(&self) {
        let out = self.out();
        std::thread::spawn(move || out.send(Event::Accounts(horizon::saved_accounts())));
    }

    /// Keeps the accounts read, and fetches the head of the one that plays if it changed.
    fn got_accounts(&mut self, accounts: SavedAccounts) {
        self.switching = false;
        let playing = accounts.playing().cloned();
        self.accounts = Some(accounts);
        let Some(account) = playing else {
            self.head_for = None;
            self.head = None;
            return;
        };
        let wanted = (account.uuid.clone(), account.skin_url().map(str::to_string));
        if self.head_for.as_ref() == Some(&wanted) {
            return;
        }
        if self.head_for.as_ref().map(|(uuid, _)| uuid) != Some(&wanted.0) {
            self.head = None;
        }
        self.head_for = Some(wanted);
        let out = self.out();
        std::thread::spawn(move || {
            let image = player::head(&account);
            out.send(Event::Head {
                uuid: account.uuid,
                image,
            });
        });
    }

    /// Makes another account the one the game plays as, through the Horizon launcher.
    fn switch_account(&mut self, uuid: String) {
        self.switching = true;
        let settings = self.settings.with_env();
        let dry_run = self.options.dry_run;
        let out = self.out();
        std::thread::spawn(move || {
            if let Err(e) = flow::select_account(&settings, &uuid, dry_run, &out) {
                out.send(Event::Log(format!("Changement de compte impossible : {e}")));
            }
            out.send(Event::Accounts(horizon::saved_accounts()));
        });
    }

    /// In the background: the theme as the manifest has it now. The launcher's update comes
    /// with the first look for new mods, at once.
    fn start_up(&self) {
        let out = self.out();
        std::thread::spawn(move || {
            if let Ok(Some(manifest)) = github::manifest() {
                out.send(Event::Theme(manifest.theme));
            }
        });
    }

    /// Looks for new mods and a new launcher when it is time, and comes back for the next look.
    fn watch(&mut self, ctx: &egui::Context) {
        if self.options.dry_run {
            return;
        }
        let now = Instant::now();
        if let Some(look) = self.watch.look(now, self.settings.test, update::enabled()) {
            watch::ask(look, self.args.clone(), self.out());
        }
        if let Some(next) = self.watch.next() {
            ctx.request_repaint_after(next.saturating_duration_since(now));
        }
    }

    /// Installs new mods if nothing runs, or tells the player in the game.
    fn follow(&mut self, ctx: &egui::Context) {
        let instance = self.settings.with_env().active_instance().to_string();
        let installed = settings::mods_installed_from(&instance);
        match self
            .watch
            .action(installed.as_deref(), self.playing, self.running)
        {
            Action::Nothing => {}
            Action::Tell => {
                self.relaunch = true;
                self.log(format!("== {RELAUNCH}"));
                notify(ctx, RELAUNCH);
            }
            Action::Update(from) => {
                self.log(format!(
                    "== Nouvelle version des mods ({}) : mise à jour.",
                    short(&from)
                ));
                self.status = "Nouvelle version des mods : mise à jour…".into();
                self.background = Some(from);
                self.running = true;
                let settings = self.settings.with_env();
                let options = Options {
                    no_play: true,
                    installed_only: false,
                    background: true,
                    ..self.options
                };
                let out = self.out();
                std::thread::spawn(move || flow::run(&settings, options, &out));
            }
        }
    }

    fn set_theme(&mut self, ctx: &egui::Context, value: Option<&serde_json::Value>) {
        self.theme = Theme::from_manifest(value);
        self.theme.apply(ctx);
        for url in [&self.theme.logo, &self.theme.background_image]
            .into_iter()
            .flatten()
        {
            let loaded = [&self.logo, &self.backdrop]
                .into_iter()
                .flatten()
                .any(|(u, _)| u == url);
            if !loaded {
                let (url, out) = (url.clone(), Out::new(self.tx.clone(), self.wake.clone()));
                std::thread::spawn(move || {
                    let image = theme::picture(&url);
                    out.send(Event::Picture { url, image });
                });
            }
        }
    }

    /// Runs the flow; `installed_only` plays with the mods already installed.
    fn start(&mut self, installed_only: bool) {
        if self.background.is_some() {
            self.play_next = true;
            return;
        }
        self.refused = false;
        self.error = None;
        self.sign_in = None;
        self.new_code = false;
        self.note = None;
        self.notice = None;
        self.freed = None;
        self.unreachable = None;
        self.running = true;
        self.launcher_missing = false;
        let settings = self.settings.with_env();
        let options = Options {
            installed_only,
            ..self.options
        };
        let out = Out::new(self.tx.clone(), self.wake.clone());
        std::thread::spawn(move || flow::run(&settings, options, &out));
    }

    fn log(&mut self, line: String) {
        self.log.push_back(line);
        while self.log.len() > LOG_LINES {
            self.log.pop_front();
        }
    }

    /// Starts the new launcher and ends this one, unless the game or a step still runs.
    fn restart_when_idle(&mut self) {
        if self.running {
            return;
        }
        if let Some(restart) = self.restart.take() {
            match restart.start() {
                Ok(()) => std::process::exit(0),
                Err(e) => self.log(e),
            }
        }
    }

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Log(line) => self.log(line),
                Event::Status(line) => self.status = line,
                Event::SignIn { link, code } => {
                    self.sign_in_opened = webbrowser::open(&link).is_ok();
                    ctx.copy_text(code.clone());
                    self.code_copied = true;
                    self.sign_in = Some((link, code));
                }
                Event::Accounts(accounts) => self.got_accounts(accounts),
                Event::Head { uuid, image } => {
                    if self.head_for.as_ref().is_some_and(|(u, _)| *u == uuid) {
                        self.head =
                            image.map(|image| ctx.load_texture("head", image, egui::TextureOptions::NEAREST));
                    }
                }
                Event::AccountReady => {
                    self.sign_in = None;
                    self.read_accounts();
                }
                Event::LauncherMissing => self.launcher_missing = true,
                Event::ModsRefused => self.refused = true,
                Event::Installed(from) => self.watch.installed(from),
                Event::Looked(found) => {
                    if let Some(e) = &found.error {
                        self.log(format!("Recherche de mises à jour impossible : {e}"));
                    }
                    self.watch.found(Instant::now(), self.settings.test, found);
                    self.follow(ctx);
                }
                Event::Playing => {
                    self.playing = true;
                    self.sign_in = None;
                }
                Event::Notice(text) => self.notice = Some(text),
                Event::Freed(text) => self.freed = Some(text),
                Event::Server(server) => self.server = Some(server),
                Event::ModsUnreachable { installed } => {
                    if self.background.is_none() {
                        self.unreachable = Some(installed);
                    }
                }
                Event::Theme(value) => {
                    theme::remember(value.as_ref());
                    self.set_theme(ctx, value.as_ref());
                }
                Event::Picture { url, image } => {
                    let Some(image) = image else { continue };
                    let texture = ctx.load_texture(url.clone(), image, egui::TextureOptions::LINEAR);
                    if self.theme.logo.as_ref() == Some(&url) {
                        self.logo = Some((url, texture));
                    } else if self.theme.background_image.as_ref() == Some(&url) {
                        self.backdrop = Some((url, texture));
                    }
                }
                Event::Updated(restart) => {
                    self.restart = Some(restart);
                    self.restart_when_idle();
                }
                Event::Finished(result) => {
                    let played = self.playing;
                    self.running = false;
                    self.playing = false;
                    self.relaunch = false;
                    if let Some(from) = self.background.take() {
                        self.updated(from, result);
                    } else {
                        self.finished(result);
                    }
                    if played {
                        // The server may have other mods by now: look at once.
                        self.watch.soon(Instant::now());
                    }
                    if std::mem::take(&mut self.play_next) {
                        self.start(false);
                    }
                    self.restart_when_idle();
                    self.follow(ctx);
                }
            }
        }
    }

    fn finished(&mut self, result: Result<String, String>) {
        // A sign-in that ended in an error: another try needs a new code.
        self.new_code = self.sign_in.take().is_some() && result.is_err();
        match result {
            Ok(_) if self.refused => {
                self.log("== Le serveur a refusé la connexion : ses mods ne sont pas les tiens.".into());
                self.status =
                    "Le serveur a d'autres mods que les tiens : mise à jour dès qu'ils sont publiés.".into();
            }
            Ok(done) => {
                self.log(format!("== {done}"));
                self.status = done;
            }
            Err(e) => {
                self.log(format!("Erreur : {e}"));
                self.status = "Échec.".into();
                self.error = Some(e);
            }
        }
    }

    /// The end of an update of the mods made by itself.
    fn updated(&mut self, from: String, result: Result<String, String>) {
        match result {
            Ok(_) => {
                self.log("== Mods à jour.".into());
                self.status = if self.refused {
                    "Mods mis à jour : tu peux rejouer.".into()
                } else {
                    "Mods à jour : prêt à jouer.".into()
                };
                self.error = None;
                self.unreachable = None;
            }
            Err(e) => {
                self.log(format!("Mise à jour des mods impossible : {e}"));
                self.status = "Mise à jour des mods impossible pour l'instant : « Jouer » réessaiera.".into();
                self.watch.update_failed(from);
            }
        }
    }

    fn pick_launcher(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Où est le launcher Horizon ?")
            .pick_file()
        {
            self.settings.launcher_path = path.display().to_string();
            self.launcher_missing = false;
            self.error = None;
            if let Err(e) = self.settings.save() {
                self.error = Some(e);
            }
        }
    }

    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("settings")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                ui.label("Instance Horizon");
                ui.add(egui::TextEdit::singleline(&mut self.settings.instance).desired_width(300.0));
                ui.end_row();
                ui.label("Instance de test");
                ui.add(egui::TextEdit::singleline(&mut self.settings.test_instance).desired_width(300.0));
                ui.end_row();
                ui.label("Launcher Horizon");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings.launcher_path)
                            .hint_text("trouvé ou installé tout seul")
                            .desired_width(220.0),
                    );
                    if ui.button("Choisir…").clicked() {
                        self.pick_launcher();
                    }
                });
                ui.end_row();
            });
        egui::CollapsingHeader::new("Avancé (développeurs)").show(ui, |ui| {
            egui::Grid::new("advanced")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Version d'Horizon");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings.horizon_version)
                            .hint_text("automatique")
                            .desired_width(300.0),
                    );
                    ui.end_row();
                    ui.label("SDK développeur");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings.developer_sdk)
                            .hint_text("aucun")
                            .desired_width(300.0),
                    );
                    ui.end_row();
                });
        });
        ui.horizontal(|ui| {
            if ui.button("Enregistrer").clicked() {
                self.note = Some(match self.settings.save() {
                    Ok(()) => "Réglages enregistrés.".into(),
                    Err(e) => e,
                });
            }
            if let Some(note) = &self.note {
                ui.label(note);
            }
        });
    }

    /// Minetour or its test version: remembered at once, each with its own instance and server.
    fn version_ui(&mut self, ui: &mut egui::Ui) {
        let before = self.settings.test;
        ui.add_enabled_ui(!self.running, |ui| {
            ui.horizontal(|ui| {
                ui.label("Version :");
                ui.selectable_value(
                    &mut self.settings.test,
                    false,
                    RichText::new("Minetour").size(16.0),
                );
                ui.selectable_value(
                    &mut self.settings.test,
                    true,
                    RichText::new("Minetour (test)").size(16.0),
                );
            });
        });
        if self.settings.test {
            ui.label(
                RichText::new("Mods en cours de développement, sur le serveur de test.")
                    .color(self.theme.secondary),
            );
        }
        if self.settings.test != before {
            // The server shown and the last run's messages were the other version's.
            self.server = None;
            self.error = None;
            self.unreachable = None;
            self.refused = false;
            self.watch.switched(Instant::now());
            if let Err(e) = self.settings.save() {
                self.error = Some(e);
            }
        }
    }

    /// Top right: the head and name of the account the game plays as, as in the Horizon launcher.
    fn account_ui(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let playing = self.accounts.as_ref().and_then(|a| a.playing()).cloned();
        if let Some(account) = &playing {
            let size = egui::vec2(44.0, 44.0);
            match &self.head {
                Some(head) => {
                    ui.add(egui::Image::new(head).fit_to_exact_size(size));
                }
                None => {
                    // No skin to draw from yet (first start offline): a plain head.
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 2.0, theme.secondary.gamma_multiply(0.35));
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        account.name.chars().next().unwrap_or('?'),
                        egui::FontId::proportional(24.0),
                        theme.text,
                    );
                }
            }
        }
        ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
            match &playing {
                Some(account) => {
                    ui.label(
                        RichText::new(format!("Connecté : {}", account.name))
                            .size(16.0)
                            .strong(),
                    );
                }
                None if self.accounts.is_some() => {
                    ui.label(RichText::new("Pas connecté").size(16.0).strong());
                    ui.label(
                        RichText::new("« Jouer » te connecte à ton compte Microsoft.")
                            .small()
                            .color(theme.secondary),
                    );
                }
                None => {}
            }
            let others: Vec<_> = self
                .accounts
                .iter()
                .flat_map(|a| &a.accounts)
                .filter(|a| Some(&a.uuid) != playing.as_ref().map(|p| &p.uuid))
                .map(|a| (a.uuid.clone(), a.name.clone()))
                .collect();
            if !others.is_empty() {
                let mut chosen = None;
                ui.add_enabled_ui(!self.running && !self.switching, |ui| {
                    egui::ComboBox::from_id_salt("account")
                        .selected_text("Changer de compte")
                        .show_ui(ui, |ui| {
                            for (uuid, name) in &others {
                                if ui.selectable_label(false, name).clicked() {
                                    chosen = Some(uuid.clone());
                                }
                            }
                        });
                });
                if let Some(uuid) = chosen {
                    self.switch_account(uuid);
                }
            }
            ui.label(RichText::new(update::VERSION).small().color(theme.secondary));
        });
    }

    /// The Microsoft sign-in, step by step: the Horizon launcher's device code, to enter on
    /// Microsoft's page. The flow goes on by itself once the player has signed in there.
    fn sign_in_ui(&mut self, ui: &mut egui::Ui, link: &str, code: &str, theme: &Theme) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("Connexion à ton compte Microsoft")
                    .size(18.0)
                    .strong(),
            );
            ui.horizontal(|ui| {
                ui.label("Ton code :");
                ui.label(
                    RichText::new(code)
                        .monospace()
                        .size(34.0)
                        .strong()
                        .color(theme.accent),
                );
                if ui.button("Copier le code").clicked() {
                    ui.ctx().copy_text(code.to_string());
                    self.code_copied = true;
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if self.sign_in_opened {
                    ui.label("1. Une page Microsoft s'est ouverte dans ton navigateur.");
                } else {
                    ui.label("1. Ouvre la page Microsoft :");
                }
                if ui.button("Ouvrir la page").clicked() {
                    self.sign_in_opened = webbrowser::open(link).is_ok();
                }
            });
            let paste = if cfg!(target_os = "macos") {
                "Cmd+V"
            } else {
                "Ctrl+V"
            };
            if self.code_copied {
                ui.label(format!(
                    "2. Colle le code dans la page ({paste}) : il est déjà copié. Sinon, recopie-le."
                ));
            } else {
                ui.label("2. Recopie le code dans la page.");
            }
            ui.label("3. Connecte-toi avec le compte Microsoft qui possède Minecraft, puis accepte.");
            ui.label("4. Reviens ici : ça continue tout seul.");
            ui.label(
                RichText::new(format!("Adresse de la page : {link}"))
                    .small()
                    .color(theme.secondary),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("En attente de ta connexion sur la page Microsoft…").strong());
            });
        });
    }

    /// The background picture, covering the window, darkened under the text.
    fn backdrop(&self, ui: &egui::Ui) {
        let Some((_, texture)) = &self.backdrop else {
            return;
        };
        let rect = ui.max_rect();
        let [w, h] = texture.resolution().map(|n| n as f32);
        let scale = (rect.width() / w).max(rect.height() / h);
        let (u, v) = (rect.width() / (w * scale), rect.height() / (h * scale));
        let uv = egui::Rect::from_min_max(
            egui::pos2((1.0 - u) / 2.0, (1.0 - v) / 2.0),
            egui::pos2((1.0 + u) / 2.0, (1.0 + v) / 2.0),
        );
        ui.painter().image(texture.id(), rect, uv, Color32::from_gray(90));
    }
}

impl eframe::App for App {
    /// Also while the window is minimized or hidden.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive(ctx);
        self.watch(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Back to the front: the player may have signed in or switched accounts in Horizon.
        let focused = ctx.input(|i| i.focused);
        if focused && !self.focused {
            self.read_accounts();
        }
        self.focused = focused;
        if self.auto {
            self.auto = false;
            self.start(false);
        }
        let theme = self.theme.clone();
        egui::CentralPanel::default().show(ui, |ui| {
            self.backdrop(ui);
            ui.horizontal(|ui| {
                if let Some((_, logo)) = &self.logo {
                    ui.add(egui::Image::new(logo).max_height(56.0));
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(&theme.title).size(30.0).strong());
                    if let Some(subtitle) = &theme.subtitle {
                        ui.label(RichText::new(subtitle).color(theme.secondary));
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    self.account_ui(ui, &theme);
                });
            });

            for text in [&theme.news, &self.notice].into_iter().flatten() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(text).strong());
                });
            }
            if self.relaunch {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(RELAUNCH).strong().color(theme.accent));
                    ui.label(
                        RichText::new("Ferme-le : le launcher met les mods à jour, puis « Jouer ».")
                            .color(theme.secondary),
                    );
                });
            }

            ui.add_space(8.0);
            ui.label(RichText::new(&self.status).size(16.0));
            if let Some(freed) = &self.freed {
                ui.label(RichText::new(freed).color(theme.secondary));
            }
            if let Some(error) = &self.error {
                ui.label(RichText::new(error).color(Color32::from_rgb(240, 110, 90)));
            }
            if self.new_code && !self.running && ui.button("Nouveau code").clicked() {
                self.start(false);
            }
            if let Some(installed) = self.unreachable
                && !self.running
            {
                ui.horizontal(|ui| {
                    if ui.button("Réessayer").clicked() {
                        self.start(false);
                    }
                    if installed && ui.button("Jouer avec les mods installés").clicked() {
                        self.start(true);
                    }
                });
            }
            if self.launcher_missing && ui.button("Choisir le launcher Horizon…").clicked() {
                self.pick_launcher();
            }

            if let Some((link, code)) = self.sign_in.clone() {
                self.sign_in_ui(ui, &link, &code, &theme);
            }

            if !self.settings.native_code_accepted {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(flow::NATIVE_CODE);
                    if ui.button("J'ai compris, installer les mods").clicked() {
                        self.settings.native_code_accepted = true;
                        if let Err(e) = self.settings.save() {
                            self.error = Some(e);
                        }
                    }
                });
            }

            ui.add_space(14.0);
            self.version_ui(ui);
            ui.add_space(6.0);
            ui.vertical_centered(|ui| {
                let label = if self.playing {
                    "En jeu…"
                } else if self.background.is_some() && !self.play_next {
                    "Mise à jour…"
                } else if self.running {
                    "Patiente…"
                } else if self.refused {
                    "Rejouer"
                } else if self.settings.test {
                    "Jouer en test"
                } else {
                    "Jouer"
                };
                let button =
                    egui::Button::new(RichText::new(label).size(26.0).strong().color(theme.background))
                        .fill(theme.accent)
                        .corner_radius(10.0)
                        .min_size(egui::vec2(240.0, 58.0));
                let ready = self.settings.native_code_accepted || self.options.dry_run;
                let free = !self.running || (self.background.is_some() && !self.play_next);
                if ui.add_enabled(free && ready, button).clicked() {
                    self.start(false);
                }
                if let Some(server) = &self.server {
                    ui.label(RichText::new(format!("Serveur : {server}")).color(theme.secondary));
                }
            });
            ui.add_space(14.0);

            egui::CollapsingHeader::new("Réglages").show(ui, |ui| self.settings_ui(ui));

            ui.horizontal(|ui| {
                ui.label(RichText::new("Journal").color(theme.secondary));
                if ui.small_button("Copier").clicked() {
                    let text = self.log.iter().cloned().collect::<Vec<_>>().join("\n");
                    ui.ctx().copy_text(text);
                }
            });
            egui::Frame::group(ui.style()).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        for line in &self.log {
                            ui.label(RichText::new(line).monospace().size(11.0).color(theme.secondary));
                        }
                    });
            });
        });
    }
}

/// A tag, or a commit shortened.
fn short(from: &str) -> &str {
    match from.get(..7) {
        Some(start) if from.len() == 40 => start,
        _ => from,
    }
}

/// Tells the player, even in the game: the window asks for attention (the Dock icon bounces, the
/// taskbar button flashes) and, on macOS and Linux, a notification shows.
fn notify(ctx: &egui::Context, text: &str) {
    ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
        egui::UserAttentionType::Informational,
    ));
    let mut command = if cfg!(target_os = "macos") {
        let mut command = horizon::command("osascript");
        command
            .arg("-e")
            .arg(format!("display notification {text:?} with title \"Minetour\""));
        command
    } else if cfg!(windows) {
        return;
    } else {
        let mut command = horizon::command("notify-send");
        command.arg("Minetour").arg(text);
        command
    };
    std::thread::spawn(move || {
        let _ = command.status();
    });
}
