//! The mods' log, on the server's own output. Built against the prebuilt
//! game, mods share a copy of `log` that isn't the game's, and that nobody
//! listens to: every line of theirs would be lost.
use log::{LevelFilter, Log, Metadata, Record};

struct Output;

impl Log for Output {
    fn enabled(&self, line: &Metadata) -> bool {
        line.level() <= LevelFilter::Info
    }

    fn log(&self, line: &Record) {
        if self.enabled(line.metadata()) {
            eprintln!("[{}/{}] {}", line.target(), line.level(), line.args());
        }
    }

    fn flush(&self) {}
}

/// Listens to the mods' `log`, unless the game, or another mod, does.
pub fn listen() {
    if log::max_level() == LevelFilter::Off && log::set_logger(&Output).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}
