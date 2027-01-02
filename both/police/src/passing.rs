//! The bands that pass through the towns (the villages mod's French ones and
//! the hub mod's square): every week or so, as `tour` says, one of the
//! server's (`fanfares`) comes to a town where a player is, plays one tune on
//! its square and leaves. Whoever is quick catches it with a Fanfareball.
use crate::balls;
use crate::config::Config;
use crate::fanfares::{self, Band};
use crate::happening;
use crate::patrol::TICKS_PER_SECOND;
use crate::server::{self, OVERWORLD, Police, World, tell};
use crate::spot::{self, Cached, Stage, Terrain};
use crate::tour::Tour;
use crate::visit::Trip;
use crate::visitors::{self, Concert, Service, Visit};
use mod_api::{EntityRef, LevelRef, PlayerRef, ServerHost};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::{Path, PathBuf};

/// The tour's file, in the world's folder.
const FILE: &str = "police/tour.txt";
/// The players this close to where a band plays hear it come.
const HEARD_COMING: f64 = 96.0;
/// How far from any player it appears, if it can.
const UNSEEN: f64 = 16.0;
/// A band that could not come tries again after this long.
const PATIENCE: u64 = 30 * TICKS_PER_SECOND;

#[derive(Default)]
pub struct Passing {
    bands: Vec<Band>,
    tour: Tour,
    /// Where the tour is written; None before the server started.
    file: Option<PathBuf>,
    /// The server's folder.
    dir: PathBuf,
    retry: u64,
}

impl Passing {
    /// The server starts, in `dir`: its bands, and the tour of its `world`.
    pub fn load(&mut self, world: Option<PathBuf>, dir: &Path) {
        *self = Self::default();
        self.dir = dir.to_owned();
        for line in fanfares::reload(&mut self.bands, &dir.join(fanfares::DIR)) {
            log::info!("police: {line}");
        }
        self.file = world.map(|w| w.join(FILE));
        if let Some(file) = &self.file {
            self.tour = match std::fs::read_to_string(file) {
                Ok(text) => Tour::from_text(&text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Tour::default(),
                Err(e) => {
                    log::error!("police: reading {}: {e}", file.display());
                    Tour::default()
                }
            };
        }
    }

    fn save(&self) {
        if let Some(file) = &self.file {
            balls::write(file, &self.tour.to_text());
        }
    }

    /// The server's bands, or the one of its settings when it has none.
    fn bands(&self, config: &Config) -> Vec<Band> {
        if self.bands.is_empty() {
            vec![Band::playing(&config.happening_tune)]
        } else {
            self.bands.clone()
        }
    }
}

/// Any number.
fn roll() -> u64 {
    RandomState::new().build_hasher().finish()
}

fn one_of<T: Copy>(all: &[T]) -> Option<T> {
    let n = roll().checked_rem(all.len() as u64)?;
    Some(all[n as usize])
}

/// The middle of the town `at` is in, in the Overworld.
#[allow(unused_mut, unused_variables)]
fn town_at(host: &dyn ServerHost, at: [f64; 3]) -> Option<[f64; 3]> {
    let mut town = None;
    mod_api::if_installed!(host, hub, {
        town = hub::square_at(at);
    });
    mod_api::if_installed!(host, villages, {
        town = town.or_else(|| villages::town_at(OVERWORLD, at));
    });
    town
}

/// The middles of the towns where players are, once for each player there.
fn towns(host: &dyn ServerHost) -> Vec<[f64; 3]> {
    let Some(level) = host.level(OVERWORLD) else {
        return Vec::new();
    };
    host.players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(host) == Some(level) && p.is_spectator(host) != Some(true))
        .filter_map(|p| town_at(host, p.entity().position(host)?))
        .collect()
}

/// The tunes of `band` the instruments mod knows.
fn known<'a>(host: &dyn ServerHost, band: &'a Band) -> Vec<&'a String> {
    let known = |t: &&String| happening::tune_name(host, t).is_some();
    band.tunes.iter().filter(known).collect()
}

impl Police {
    /// The band passing through, if one is.
    fn band_here(&self) -> Option<&Concert> {
        self.visits.iter().find_map(|v| v.concert.as_ref())
    }

    /// Every half second, in the Overworld: the next band comes when it is
    /// time and someone is in a town.
    pub fn pass_by(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        let times = self.config.fanfare;
        let Some(clock) = level.day_time(&*host) else {
            return;
        };
        if self.passing.tour.plan(clock, times, roll()) {
            self.passing.save();
        }
        if self.passing.tour.wait(clock, times) != Some(0)
            || self.now < self.passing.retry
            || self.band_here().is_some()
        {
            return;
        }
        let Some(town) = one_of(&towns(&*host)) else {
            return;
        };
        match self.pass(host, level, town, None) {
            Ok(_) => {
                self.passing.tour.came(clock, times, roll());
                self.passing.save();
            }
            Err(why) => {
                log::warn!("police: no band today: {why}");
                self.passing.retry = self.now + PATIENCE;
            }
        }
    }

    /// The band `name`, or any of them, comes to play around `middle`: its
    /// name; Err, why not, in French.
    fn pass(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        middle: [f64; 3],
        name: Option<&str>,
    ) -> Result<String, String> {
        let bands = self.passing.bands(&self.config);
        let ready: Vec<&Band> = bands
            .iter()
            .filter(|b| name.is_none_or(|n| b.id == n))
            .filter(|b| !known(&*host, b).is_empty())
            .collect();
        let Some(band) = fanfares::choose(&ready, &self.passing.tour.last, roll()) else {
            return Err("aucun de ses morceaux n'est sur le serveur (mod instruments)".into());
        };
        let tune = one_of(&known(&*host, band)).cloned().unwrap_or_default();
        let mut parts = happening::band_for(&*host, &tune).unwrap_or_default();
        parts = band.of(parts);
        if let Some(most) = band.most {
            parts = happening::few(&parts, most);
        }
        let visit = self.set_off(host, level, middle, band, tune, parts);
        self.visits
            .push(visit.ok_or("il n'y a pas la place de jouer ici")?);
        for player in server::players_within(&*host, level, middle, HEARD_COMING) {
            tell(host, player, "Tiens, on entend une fanfare au loin…");
        }
        self.passing.tour.last = band.id.clone();
        self.passing.save();
        Ok(band.label().to_owned())
    }

    /// `band` appears where it can walk from, to play `tune` around `middle`.
    fn set_off(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        middle: [f64; 3],
        band: &Band,
        tune: String,
        parts: Vec<String>,
    ) -> Option<Visit> {
        let dimension = level.dimension().id(&*host)?.to_string();
        let kinds: Vec<&str> = parts.iter().filter_map(|p| happening::kind(p)).collect();
        let players: Vec<[f64; 3]> = server::players_within(&*host, level, middle, f64::MAX)
            .into_iter()
            .filter_map(|p| p.entity().position(&*host))
            .collect();
        let start = (roll() % 8) as f64 / 8.0;
        let distance = self.config.distance;
        let Place { at, side, spots } = {
            let mut world = World {
                host: &*host,
                level,
            };
            place(
                &mut Cached::new(&mut world),
                middle,
                start,
                distance,
                &parts,
                &players,
            )?
        };
        let members = visitors::appear(host, &dimension, &kinds, &spots, at, self.config.health);
        if members.is_empty() {
            return None;
        }
        let visit = Visit {
            service: Service::Passing,
            caller: 0,
            level,
            members,
            trip: Trip::new(self.now),
            origin: server::standing_at(spots[0]),
            hit: false,
            concert: Some(Concert {
                at,
                side,
                parts,
                tune,
                name: band.name.clone(),
                jacket: band.jacket,
                playing: None,
            }),
        };
        show_clothes(host, &visit);
        log::info!(
            "police: {} passes through with {} musicians, from {:?} to {at:?}",
            if band.id.is_empty() {
                "a band"
            } else {
                &band.id
            },
            visit.members.len(),
            visit.origin
        );
        Some(visit)
    }

    /// `/fanfare venir`: the band `name`, or any, comes now, to the town `me`
    /// is in or else to them, or from the console to a town with someone in it.
    pub fn invite(
        &mut self,
        host: &mut dyn ServerHost,
        me: Option<PlayerRef>,
        name: Option<&str>,
    ) -> String {
        if self.band_here().is_some() {
            return "Une fanfare est déjà de passage.".into();
        }
        let bands = self.passing.bands(&self.config);
        if let Some(name) = name
            && !bands.iter().any(|b| b.id == name)
        {
            let ids: Vec<&str> = self.passing.bands.iter().map(|b| b.id.as_str()).collect();
            return if ids.is_empty() {
                format!(
                    "Pas de fanfare {name} : il n'y en a aucune dans {}.",
                    fanfares::DIR
                )
            } else {
                format!("Pas de fanfare {name}. Il y a : {}.", ids.join(", "))
            };
        }
        let to = match me {
            Some(me) => me
                .level(&*host)
                .zip(me.entity().position(&*host))
                .map(|(level, at)| {
                    let town = (host.level(OVERWORLD) == Some(level)).then(|| town_at(&*host, at));
                    (level, town.flatten().unwrap_or(at))
                }),
            None => host.level(OVERWORLD).zip(one_of(&towns(&*host))),
        };
        let Some((level, middle)) = to else {
            return "Personne n'est dans une ville.".into();
        };
        match self.pass(host, level, middle, name) {
            Ok(band) => {
                let [x, _, z] = middle.map(|c| c.floor());
                format!("En route : {band}, vers {x} {z}.")
            }
            Err(why) => format!("Aucune fanfare ne peut venir : {why}."),
        }
    }

    /// `/fanfare prochaine`.
    pub fn next_band(&self, host: &dyn ServerHost) -> String {
        let clock = host.level(OVERWORLD).and_then(|l| l.day_time(host));
        let wait = clock.and_then(|c| self.passing.tour.wait(c, self.config.fanfare));
        let next = match wait {
            None => "Aucune fanfare n'est prévue (fanfare_days = 0).".into(),
            Some(0) => "Une fanfare passe dès que quelqu'un est dans une ville.".into(),
            Some(ticks) => soon(ticks, self.config.fanfare.hour),
        };
        match self.band_here() {
            Some(c) => {
                let band = c.name.as_deref().unwrap_or("une fanfare");
                let [x, _, z] = c.at.map(|c| c.floor());
                format!("En ce moment : {band}, vers {x} {z}. {next}")
            }
            None => next,
        }
    }

    /// `/fanfare recharger`: the settings and the bands read again, what is
    /// wrong left as it was.
    pub fn reload_bands(&mut self, host: &dyn ServerHost) -> Vec<String> {
        let dir = self.passing.dir.clone();
        let mut lines = fanfares::reload(&mut self.passing.bands, &dir.join(fanfares::DIR));
        match Config::load(&dir) {
            Ok(config) => self.config = config,
            Err(e) => lines.push(format!("{e} ; les anciens réglages restent.")),
        }
        for band in self.passing.bands(&self.config) {
            let known = known(host, &band);
            let lost: Vec<&str> = band
                .tunes
                .iter()
                .filter(|t| !known.contains(t))
                .map(String::as_str)
                .collect();
            if !lost.is_empty() {
                let file = match band.id.as_str() {
                    "" => "happening_tune".into(),
                    id => format!("{id}.toml"),
                };
                let then = if known.is_empty() {
                    "elle ne passera pas"
                } else {
                    "elle jouera les autres"
                };
                lines.push(format!(
                    "{file} : morceau absent du serveur, {} ; {then} (/instruments recharger).",
                    lost.join(", ")
                ));
            }
        }
        lines
    }
}

/// When the next band comes, `ticks` from now, in the players' words.
fn soon(ticks: i64, hour: u32) -> String {
    let days = ticks / crate::tour::DAY;
    let minutes = ticks / (60 * TICKS_PER_SECOND as i64);
    let days = match days {
        0 => "dans moins d'un jour".into(),
        1 => "dans un jour et quelques".into(),
        n => format!("dans {n} jours et quelques"),
    };
    format!(
        "Prochaine fanfare {days}, vers {hour} h (au plus {} h {:02} de jeu), \
         si quelqu'un est dans une ville.",
        minutes / 60,
        minutes % 60
    )
}

/// Where a band plays, which way from there it stands, and the spots it
/// appears at, the first its way home.
struct Place {
    at: [f64; 3],
    side: [f64; 3],
    spots: Vec<[i32; 3]>,
}

/// A place for a band of `parts` around `middle`; it appears `distance`
/// blocks from there, away from the `players`.
fn place(
    terrain: &mut dyn Terrain,
    middle: [f64; 3],
    start: f64,
    distance: f64,
    parts: &[String],
    players: &[[f64; 3]],
) -> Option<Place> {
    let side = |at: [f64; 3], way: f64| {
        let (sin, cos) = (way * std::f64::consts::TAU).sin_cos();
        [at[0] + distance * cos, at[1], at[2] + distance * sin]
    };
    let places = |at: [f64; 3], way: f64| {
        (0..parts.len())
            .map(|n| happening::spot(at, side(at, way), parts, n))
            .collect()
    };
    let Stage { at, way, spots } = spot::stage(terrain, middle, start, places)?;
    let side = side(at, way);
    let ways_in = spot::reach(terrain, spots[spots.len() / 2], distance);
    let flat = |a: [i32; 3], b: [f64; 3]| crate::patrol::flat_distance(server::standing_at(a), b);
    let furthest = ways_in.iter().map(|s| flat(*s, at)).fold(0.0, f64::max);
    let far: Vec<[i32; 3]> = ways_in
        .iter()
        .copied()
        .filter(|s| flat(*s, at) >= furthest * 0.8)
        .collect();
    let unseen: Vec<[i32; 3]> = far
        .iter()
        .copied()
        .filter(|s| players.iter().all(|p| flat(*s, *p) > UNSEEN))
        .collect();
    let first = one_of(&unseen).or_else(|| one_of(&far))?;
    let mut spots = ways_in;
    spots.sort_by(|a, b| {
        let from = |s: &[i32; 3]| flat(*s, server::standing_at(first));
        from(a).total_cmp(&from(b))
    });
    spots.truncate(parts.len());
    Some(Place { at, side, spots })
}

/// The players around a passing band hear what its musicians wear.
pub fn show_clothes(host: &mut dyn ServerHost, visit: &Visit) {
    let Some(concert) = &visit.concert else {
        return;
    };
    let worn: Vec<(EntityRef, u8)> = visit
        .members
        .iter()
        .map(|m| (m.npc.entity, balls::outfit(m.npc.entity)))
        .collect();
    // Seen on its way too, between where it appeared and where it plays.
    let at = visit
        .members
        .first()
        .and_then(|m| m.npc.entity.position(&*host))
        .unwrap_or(concert.at);
    server::show_clothes(host, visit.level, at, &worn, concert.jacket);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patrol::flat_distance;
    use crate::spot::Cell;

    /// A square 41 blocks wide, with a basin in its middle, houses around it
    /// and one street out to the east.
    struct Town;

    impl Terrain for Town {
        fn cell(&mut self, [x, y, z]: [i32; 3]) -> Cell {
            let square = x.abs() <= 20 && z.abs() <= 20;
            let street = x > 20 && z.abs() <= 3;
            match y {
                _ if y > 63 && (square || street) => Cell::Air,
                63 if x.abs() <= 3 && z.abs() <= 3 => Cell::Liquid,
                ..=63 => Cell::Ground,
                64..=70 => Cell::Blocked,
                _ => Cell::Air,
            }
        }
    }

    #[test]
    fn a_band_finds_its_place_and_a_way_there_in_a_town() {
        let parts: Vec<String> = happening::PARTS.iter().map(|p| p.0.to_owned()).collect();
        let middle = [0.5, 64.0, 0.5];
        for start in 0..8 {
            let start = f64::from(start) / 8.0;
            let player = [[18.0, 64.0, 0.0]];
            let Place { at, side, spots } = place(
                &mut Cached::new(&mut Town),
                middle,
                start,
                30.0,
                &parts,
                &player,
            )
            .unwrap();
            assert!(flat_distance(at, middle) < 17.0);
            assert_eq!(spots.len(), parts.len());
            for n in 0..parts.len() {
                let [x, _, z] = happening::spot(at, side, &parts, n).map(|c| c.floor() as i32);
                assert_eq!(Town.cell([x, 63, z]), Cell::Ground, "{x} {z}");
                assert_eq!(Town.cell([x, 64, z]), Cell::Air, "{x} {z}");
            }
            for s in &spots {
                assert_eq!(s[1], 64);
                assert!(
                    flat_distance(server::standing_at(*s), at) > 15.0,
                    "{s:?} {at:?}"
                );
            }
            let first = server::standing_at(spots[0]);
            assert!(flat_distance(first, player[0]) > UNSEEN, "{first:?}");
        }
    }

    #[test]
    fn a_server_without_bands_has_the_one_of_its_settings() {
        let config = Config::parse("happening_tune = \"you_and_me\"").unwrap();
        let mut passing = Passing::default();
        assert_eq!(passing.bands(&config), [Band::playing("you_and_me")]);
        let own = fanfares::parse("x", "name = \"X\"\ntunes = [\"saints\"]").unwrap();
        passing.bands.push(own.clone());
        assert_eq!(passing.bands(&config), [own]);
    }

    #[test]
    fn soon_in_words() {
        let line = soon(7 * 24_000 + 6_000, 12);
        assert!(
            line.contains("dans 7 jours") && line.contains("2 h 25"),
            "{line}"
        );
        assert!(soon(5_000, 18).contains("moins d'un jour, vers 18 h"));
    }
}
