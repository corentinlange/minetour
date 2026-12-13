//! The window: status, the "Jouer" button, the settings and the log.

use crate::flow::{self, Event, Options, Out};
use crate::github;
use crate::settings::Settings;
use crate::theme::{self, Theme};
use crate::update::{self, Restart};
use eframe::egui::{self, Color32, RichText, TextureHandle};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

const LOG_LINES: usize = 5000;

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
    launcher_missing: bool,
    /// The manifest's notice, and the server, as read at the last click.
    notice: Option<String>,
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
            launcher_missing: false,
            notice: None,
            server: None,
            unreachable: None,
            note: None,
            auto,
            theme: Theme::default(),
            logo: None,
            backdrop: None,
            restart: None,
        };
        app.set_theme(ctx, theme::remembered().as_ref());
        app.start_up(args);
        app
    }

    /// In the background: the theme as the manifest has it now, then the launcher's update.
    fn start_up(&self, args: Vec<String>) {
        let out = Out::new(self.tx.clone(), self.wake.clone());
        let dry_run = self.options.dry_run;
        std::thread::spawn(move || {
            if let Ok(Some(manifest)) = github::manifest() {
                out.send(Event::Theme(manifest.theme));
            }
            if dry_run {
                return;
            }
            let status = |line: String| {
                out.send(Event::Log(line.clone()));
                out.send(Event::Status(line));
            };
            match update::run(&args, &status) {
                Ok(Some(restart)) => out.send(Event::Updated(restart)),
                Ok(None) => {}
                Err(e) => out.send(Event::Log(format!("Mise à jour du launcher impossible : {e}"))),
            }
        });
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
        self.error = None;
        self.sign_in = None;
        self.note = None;
        self.notice = None;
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
                    let _ = webbrowser::open(&link);
                    self.sign_in = Some((link, code));
                }
                Event::LauncherMissing => self.launcher_missing = true,
                Event::Playing => {
                    self.playing = true;
                    self.sign_in = None;
                }
                Event::Notice(text) => self.notice = Some(text),
                Event::Server(server) => self.server = Some(server),
                Event::ModsUnreachable { installed } => self.unreachable = Some(installed),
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
                    self.running = false;
                    self.playing = false;
                    self.sign_in = None;
                    match result {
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
                    self.restart_when_idle();
                }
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
            if let Err(e) = self.settings.save() {
                self.error = Some(e);
            }
        }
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
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive(&ctx);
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
                    ui.label(RichText::new(update::VERSION).small().color(theme.secondary));
                });
            });

            for text in [&theme.news, &self.notice].into_iter().flatten() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(text).strong());
                });
            }

            ui.add_space(8.0);
            ui.label(RichText::new(&self.status).size(16.0));
            if let Some(error) = &self.error {
                ui.label(RichText::new(error).color(Color32::from_rgb(240, 110, 90)));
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
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label("Connexion à ton compte Microsoft (celui qui possède Minecraft) :");
                    ui.horizontal(|ui| {
                        ui.label("1. Ouvre");
                        ui.hyperlink(&link);
                    });
                    ui.horizontal(|ui| {
                        ui.label("2. Entre le code");
                        ui.label(RichText::new(&code).monospace().size(20.0).strong());
                        if ui.button("Copier").clicked() {
                            ui.ctx().copy_text(code.clone());
                        }
                    });
                    ui.label("Cette fenêtre continue toute seule une fois connecté.");
                });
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
                } else if self.running {
                    "Patiente…"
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
                if ui.add_enabled(!self.running && ready, button).clicked() {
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
