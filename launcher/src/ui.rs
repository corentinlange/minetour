//! The window: status, the "Jouer" button, the settings and the log.

use crate::flow::{self, Event, Options, Out};
use crate::settings::Settings;
use eframe::egui::{self, Color32, RichText};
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
}

impl App {
    pub fn new(ctx: &egui::Context, settings: Settings, options: Options, auto: bool) -> App {
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || repaint.request_repaint());
        let mut status = "Prêt.".to_string();
        if options.dry_run {
            status = "Prêt (simulation : rien ne sera changé).".into();
        } else if options.no_play {
            status = "Prêt (le jeu ne sera pas lancé).".into();
        }
        App {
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

    fn receive(&mut self) {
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
                ui.label("Launcher Horizon");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings.launcher_path)
                            .hint_text("trouvé tout seul")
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
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.receive();
        if self.auto {
            self.auto = false;
            self.start(false);
        }
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(RichText::new("Minetour").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(format!("v{}", env!("CARGO_PKG_VERSION")));
                });
            });

            if let Some(notice) = &self.notice {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new(notice).strong());
                });
            }

            ui.add_space(8.0);
            ui.label(RichText::new(&self.status).size(16.0));
            if let Some(error) = &self.error {
                ui.label(RichText::new(error).color(Color32::from_rgb(230, 80, 70)));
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

            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                let label = if self.playing {
                    "En jeu…"
                } else if self.running {
                    "Patiente…"
                } else {
                    "Jouer"
                };
                let button = egui::Button::new(RichText::new(label).size(26.0).strong())
                    .min_size(egui::vec2(240.0, 56.0));
                let ready = self.settings.native_code_accepted || self.options.dry_run;
                if ui.add_enabled(!self.running && ready, button).clicked() {
                    self.start(false);
                }
                if let Some(server) = &self.server {
                    ui.weak(format!("Serveur : {server}"));
                }
            });
            ui.add_space(12.0);

            egui::CollapsingHeader::new("Réglages").show(ui, |ui| self.settings_ui(ui));

            ui.horizontal(|ui| {
                ui.label("Journal");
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
                            ui.label(RichText::new(line).monospace().size(11.0));
                        }
                    });
            });
        });
    }
}
