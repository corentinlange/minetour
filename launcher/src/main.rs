//! Minetour: installs and updates the Minetour mods through the Horizon launcher, then joins the server.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod cleanup;
mod download;
mod flow;
mod github;
mod horizon;
mod install;
#[cfg(target_os = "macos")]
mod macos;
mod official;
mod player;
mod settings;
mod theme;
mod ui;
mod update;
mod watch;

use flow::{Event, Options, Out};
use settings::Settings;
use std::sync::{Arc, mpsc};

const USAGE: &str = "Utilisation : minetour-launcher [--dry-run] [--no-play] [--headless] [--auto] [--installed-only] [--trust-native-code] [--version]

  --dry-run    affiche les commandes du launcher Horizon qui changeraient quelque chose, sans les lancer
  --no-play    installe et compile les mods, mais ne lance pas le jeu (sans compte Microsoft)
  --headless   sans fenêtre : fait tout de suite ce que fait « Jouer » et écrit le journal ici
  --auto       avec la fenêtre : appuie sur « Jouer » au démarrage
  --installed-only
               ne récupère pas les mods sur GitHub : joue avec ceux déjà installés
  --trust-native-code
               accepte (une fois pour toutes) d'installer les mods, qui sont du code natif";

struct Args {
    options: Options,
    headless: bool,
    auto: bool,
    trust_native_code: bool,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args {
        options: Options::default(),
        headless: false,
        auto: false,
        trust_native_code: false,
    };
    for arg in args {
        match arg.as_str() {
            "--dry-run" => parsed.options.dry_run = true,
            "--no-play" => parsed.options.no_play = true,
            "--headless" => parsed.headless = true,
            "--auto" => parsed.auto = true,
            "--trust-native-code" => parsed.trust_native_code = true,
            "--installed-only" => parsed.options.installed_only = true,
            "-h" | "--help" => return Err(USAGE.into()),
            "--version" => {
                println!("{}", update::VERSION);
                std::process::exit(0);
            }
            // macOS adds this when an app is opened from Finder for the first time.
            other if other.starts_with("-psn_") => {}
            other => return Err(format!("Argument inconnu : {other}\n\n{USAGE}")),
        }
    }
    Ok(parsed)
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(words.clone()) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    let mut settings = Settings::load();
    if args.trust_native_code && !settings.native_code_accepted {
        settings.native_code_accepted = true;
        if let Err(e) = settings.save() {
            eprintln!("Réglages non enregistrés : {e}");
        }
    }
    update::clean_up();
    if args.headless {
        if !args.options.dry_run {
            match update::run(&words, github::latest_tag, &|line| println!("{line}")) {
                Ok(Some(restart)) => match restart.run() {
                    Ok(code) => std::process::exit(code),
                    Err(e) => eprintln!("{e}"),
                },
                Ok(None) => {}
                Err(e) => eprintln!("Mise à jour du launcher impossible : {e}"),
            }
        }
        std::process::exit(headless(&settings, args.options));
    }
    let native = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Minetour")
            .with_inner_size([600.0, 640.0])
            .with_min_inner_size([420.0, 420.0]),
        ..Default::default()
    };
    let (options, auto) = (args.options, args.auto);
    let result = eframe::run_native(
        "Minetour",
        native,
        Box::new(move |cc| {
            Ok(Box::new(ui::App::new(
                &cc.egui_ctx,
                settings,
                options,
                auto,
                words,
            )))
        }),
    );
    if let Err(e) = result {
        eprintln!("Impossible d'ouvrir la fenêtre : {e}");
        std::process::exit(1);
    }
}

/// Does what "Jouer" does, printing the log. Returns the exit code.
fn headless(settings: &Settings, options: Options) -> i32 {
    let (tx, rx) = mpsc::channel();
    let out = Out::new(tx, Arc::new(|| {}));
    let settings = settings.with_env();
    std::thread::spawn(move || flow::run(&settings, options, &out));
    for event in rx {
        match event {
            Event::Log(line) => println!("{line}"),
            Event::SignIn { link, code } => println!(">> Ouvre {link} et entre le code {code}"),
            Event::Finished(Ok(done)) => {
                println!("{done}");
                return 0;
            }
            Event::Finished(Err(e)) => {
                eprintln!("Erreur : {e}");
                return 1;
            }
            Event::Notice(text) | Event::Freed(text) => println!(">> {text}"),
            Event::ModsRefused => {
                println!(">> Le serveur a refusé la connexion : ses mods ne sont pas les tiens.")
            }
            Event::ModsUnreachable { installed: true } => {
                println!(">> Pour jouer avec les mods installés : --installed-only")
            }
            Event::Status(_)
            | Event::Theme(_)
            | Event::Picture { .. }
            | Event::Updated(_)
            | Event::LauncherMissing
            | Event::Playing
            | Event::Server(_)
            | Event::ModsUnreachable { .. }
            | Event::Accounts(_)
            | Event::Head { .. }
            | Event::AccountReady
            | Event::Installed(_)
            | Event::Looked(_) => {}
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(list: &[&str]) -> Result<Args, String> {
        parse_args(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn arguments() {
        let a = parse(&["--dry-run", "--no-play", "--installed-only"]).unwrap();
        assert!(a.options.dry_run && a.options.no_play && a.options.installed_only && !a.headless);
        assert!(parse(&["-psn_0_12345"]).is_ok());
        // The server is the manifest's: players can't choose another.
        assert!(parse(&["--server", "a.example"]).is_err());
        assert!(parse(&["minetour://a.example"]).is_err());
    }
}
