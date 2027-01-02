//! The courier's, the brass band's and the passing bands' visits in the
//! world: who goes out, where they walk each half second, the item the
//! courier drops, the tune the brass band plays, a passing band's started and
//! stopped.
use crate::config::Config;
use crate::happening;
use crate::patrol::{self, TICKS_PER_SECOND, flat_distance};
use crate::server::{self, EVERY, HURRY, Npc, OUT_OF_SIGHT, WALK};
use crate::tune::{self, BAND, Hit, TICKS_PER_EIGHTH};
use crate::visit::{self, Errand, Seen, Trip};
use mod_api::{Identifier, ItemStack, LevelRef, PlayerRef, ServerHost, SoundSource, Text};
use std::sync::LazyLock;

/// The courier's entity type.
pub const COURIER: &str = "police:courier";
/// The musicians' entity types, one per skin and instrument: trumpets for the
/// first three, a drum for the fourth.
pub const MUSICIANS: [&str; 4] = [
    "police:musician_1",
    "police:musician_2",
    "police:musician_3",
    "police:musician_4",
];
/// Visitors who were hit run this fast.
const FLEE: f64 = 0.9;
/// Within this of its place, a visitor is there.
const THERE: f64 = 1.2;
/// The band is heard about 48 blocks away.
const LOUD: f32 = 3.0;
const HEARD: f64 = 48.0;
/// How long the courier waits once the item is down.
const HAND_TICKS: u64 = 3 * TICKS_PER_SECOND;

/// Each voice's notes, worked out once.
static SCORE: LazyLock<Vec<Vec<Hit>>> =
    LazyLock::new(|| BAND.iter().map(|&voice| tune::score(voice)).collect());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Delivery,
    Band,
    /// Nobody called it: it came to a town by itself (`passing`).
    Passing,
}

/// What a passing band plays, and where.
pub struct Concert {
    /// What they stand in an arc around, and which way from there.
    pub at: [f64; 3],
    pub side: [f64; 3],
    /// Their parts (`trumpet`, `trumpet_2`…), one per musician by place.
    pub parts: Vec<String>,
    /// An instruments mod tune id.
    pub tune: String,
    /// The band's name and jackets, when it has them.
    pub name: Option<String>,
    pub jacket: Option<u32>,
    /// It playing, in the instruments mod.
    pub playing: Option<u32>,
}

/// A visitor, and its place in the group (the band's formation and part).
pub struct Member {
    pub npc: Npc,
    pub place: usize,
}

pub struct Visit {
    pub service: Service,
    /// 0 for a passing band.
    pub caller: u128,
    pub level: LevelRef,
    pub members: Vec<Member>,
    pub trip: Trip,
    /// Where they appeared, and go back to.
    pub origin: [f64; 3],
    /// Someone hit one of them: they run off.
    pub hit: bool,
    /// A passing band's.
    pub concert: Option<Concert>,
}

impl Visit {
    /// Whether the entity `id` is one of them.
    pub fn has(&self, id: u32) -> bool {
        self.members.iter().any(|m| m.npc.entity.id() == id)
    }

    /// A passing band's music stops at once, if it plays.
    pub fn hush(&mut self, host: &mut dyn ServerHost) {
        if let Some(band) = self.concert.as_mut().and_then(|c| c.playing.take()) {
            happening::stop(host, band);
        }
    }

    /// Takes them out of the world, their music stopped; the killed fall
    /// as they are.
    pub fn remove(&mut self, host: &mut dyn ServerHost) {
        self.hush(host);
        for member in &self.members {
            if member.npc.living.alive(&*host) == Some(true) {
                member.npc.entity.discard(host);
            }
        }
    }
}

/// The courier or the brass band appear about `distance` blocks from `player`.
pub fn send(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    service: Service,
    now: u64,
    seed: u64,
    config: &Config,
) -> Option<Visit> {
    let center = player.entity().position(&*host)?;
    let dimension = player.dimension(&*host)?.to_string();
    let kinds: Vec<&str> = match service {
        Service::Delivery => vec![COURIER],
        _ => (0..BAND.len())
            .map(|n| MUSICIANS[n % MUSICIANS.len()])
            .collect(),
    };
    let spots = server::find_spots(&*host, level, center, config.distance, seed, kinds.len())?;
    let members = appear(host, &dimension, &kinds, &spots, center, config.health);
    if members.is_empty() {
        return None;
    }
    Some(Visit {
        service,
        caller: player.uuid(),
        level,
        members,
        trip: Trip::new(now),
        origin: server::standing_at(spots[0]),
        hit: false,
        concert: None,
    })
}

/// One visitor of each of `kinds`, by place, at `spots`, facing `facing`.
pub fn appear(
    host: &mut dyn ServerHost,
    dimension: &str,
    kinds: &[&str],
    spots: &[[i32; 3]],
    facing: [f64; 3],
    health: f32,
) -> Vec<Member> {
    let mut members = Vec::new();
    for (place, kind) in kinds.iter().enumerate() {
        let at = server::standing_at(spots[place % spots.len()]);
        match server::spawn_npc(host, dimension, kind, at, facing, health) {
            Some(npc) => members.push(Member { npc, place }),
            None => log::warn!("police: could not summon {kind} at {at:?}"),
        }
    }
    members
}

/// The visit's half second: what they see, their errand, each one's walk.
pub fn act(
    host: &mut dyn ServerHost,
    visit: &mut Visit,
    now: u64,
    seed: u64,
    config: &Config,
) -> Errand {
    visit
        .members
        .retain(|m| host.entity_is_valid(m.npc.entity) && m.npc.living.alive(&*host) == Some(true));
    // Who they come to, or where: a passing band goes to its place.
    let caller = match &visit.concert {
        Some(concert) => Some(concert.at),
        None => host
            .player(visit.caller)
            .filter(|&p| p.level(&*host) == Some(visit.level))
            .and_then(|p| p.entity().position(&*host)),
    };
    // Whose eyes they vanish from.
    let watching: Vec<[f64; 3]> = match &visit.concert {
        Some(_) => server::players_within(&*host, visit.level, visit.origin, f64::MAX)
            .into_iter()
            .filter_map(|p| p.entity().position(&*host))
            .collect(),
        None => caller.into_iter().collect(),
    };
    let mut places = Vec::new();
    let mut in_place = 0;
    let mut seen = Seen {
        caller_here: caller.is_some(),
        arrived: true,
        gone: true,
        hit: visit.hit,
        dead: visit.members.is_empty(),
    };
    for member in &visit.members {
        let Some(at) = member.npc.entity.position(&*host) else {
            places.push(None);
            continue;
        };
        let place = caller.map(|c| match &visit.concert {
            Some(concert) => happening::spot(c, concert.side, &concert.parts, member.place),
            None if visit.service == Service::Delivery => visit::in_front(c, at, 1.5),
            None => visit::formation(c, visit.origin, member.place),
        });
        if let Some(p) = place {
            let there = flat_distance(at, p) < THERE;
            seen.arrived &= there;
            in_place += usize::from(there);
        }
        let unseen = caller.is_some()
            && watching
                .iter()
                .all(|&w| flat_distance(at, w) > OUT_OF_SIGHT);
        seen.gone &= unseen || flat_distance(at, visit.origin) < 2.0;
        places.push(Some((at, place)));
    }
    if visit.service != Service::Delivery && visit.trip.errand == Errand::Arriving {
        let longest = match visit.service {
            Service::Passing => visit::TOWN_WAIT_TICKS,
            _ => visit::BAND_WAIT_TICKS,
        };
        seen.arrived |= visit::band_ready(
            in_place,
            visit.members.len(),
            now.saturating_sub(visit.trip.since),
            longest,
        );
    }
    let playing = visit.concert.as_ref().and_then(|c| c.playing);
    let stay = match visit.service {
        Service::Delivery => HAND_TICKS,
        Service::Band => u64::from(config.band_seconds) * TICKS_PER_SECOND,
        // As long as the tune, `happening_seconds` at most.
        Service::Passing if playing.is_some_and(|b| happening::playing(&*host, b)) => {
            u64::from(config.happening_seconds) * TICKS_PER_SECOND
        }
        Service::Passing => 0,
    };
    let before = visit.trip.errand;
    let errand = visit.trip.step(now, seen, stay);
    if before == Errand::Arriving
        && errand == Errand::Visiting
        && let Some(concert) = &mut visit.concert
    {
        let musicians: Vec<(u32, &str)> = visit
            .members
            .iter()
            .map(|m| (m.npc.entity.id(), concert.parts[m.place].as_str()))
            .collect();
        concert.playing = happening::start(host, &concert.tune, &musicians);
        if concert.playing.is_some() {
            announce(host, visit.level, concert);
        }
    }
    if visit::music_stops(errand, visit.hit) {
        visit.hush(host);
    }
    if before == Errand::Arriving
        && errand == Errand::Visiting
        && visit.service == Service::Delivery
        && let (Some(c), Some(courier)) = (caller, visit.members.first())
    {
        drop_item(host, visit.level, courier, c, seed, config);
    }
    let count = visit.members.len();
    for (n, (member, spot)) in visit.members.iter().zip(places).enumerate() {
        let Some((at, place)) = spot else {
            continue;
        };
        let npc = &member.npc;
        server::keep_free(host, npc.entity);
        let idle = npc.mob.is_done(&*host).unwrap_or(true);
        let repath = idle || now.is_multiple_of(2 * EVERY);
        let home = patrol::slot(visit.origin, n, count, 1.0);
        match (errand, place, caller) {
            (Errand::Visiting, Some(p), Some(c)) if flat_distance(at, p) <= THERE => {
                if !idle {
                    npc.mob.stop(host);
                }
                npc.mob.look_at(host, [c[0], c[1] + 1.6, c[2]]);
            }
            (Errand::Arriving | Errand::Visiting, Some(p), _) if repath => {
                npc.mob.move_to(host, p, HURRY);
            }
            (Errand::Leaving, _, _) if repath => {
                npc.mob.move_to(host, home, WALK);
            }
            (Errand::Fleeing, _, _) if repath => {
                npc.mob.move_to(host, home, FLEE);
            }
            _ => {}
        }
    }
    errand
}

/// The players by a passing band that starts read its name and its tune's.
fn announce(host: &mut dyn ServerHost, level: LevelRef, concert: &Concert) {
    let tune = happening::tune_name(&*host, &concert.tune).unwrap_or_default();
    let band = concert.name.as_deref().unwrap_or("La fanfare");
    log::info!("police: {band} plays {}", concert.tune);
    for player in server::players_within(&*host, level, concert.at, HEARD) {
        let line = Text::literal(format!("{band} joue « {tune} »"));
        let _ = player.action_bar(host, line);
    }
}

/// The courier drops one of the items between itself and the caller.
fn drop_item(
    host: &mut dyn ServerHost,
    level: LevelRef,
    courier: &Member,
    caller: [f64; 3],
    seed: u64,
    config: &Config,
) {
    let Some(at) = courier.npc.entity.position(&*host) else {
        return;
    };
    let Some(id) = visit::pick(&config.delivery_items, seed) else {
        return;
    };
    let stack = Identifier::parse(id)
        .ok()
        .and_then(|id| host.item_key(&id))
        .and_then(|item| ItemStack::new(item, config.delivery_count));
    let Some(stack) = stack else {
        log::warn!("police: no item {id}");
        return;
    };
    courier
        .npc
        .mob
        .look_at(host, [caller[0], caller[1] + 1.0, caller[2]]);
    courier.npc.living.swing(host, mod_api::Hand::Main, false);
    server::show_swings(host, level, &[courier.npc.entity], at);
    let [x, y, z] = visit::in_front(caller, at, 0.8);
    let _ = level.spawn_item(host, x, y + 0.5, z, stack, 10);
}

/// Every tick: a band with the caller plays the tune, looping, each
/// musician their part, from where they stand.
pub fn play(host: &mut dyn ServerHost, visit: &Visit, now: u64) {
    if visit.service != Service::Band || visit.trip.errand != Errand::Visiting {
        return;
    }
    let elapsed = now.saturating_sub(visit.trip.since);
    if !elapsed.is_multiple_of(TICKS_PER_EIGHTH) {
        return;
    }
    let eighth = ((elapsed / TICKS_PER_EIGHTH) % u64::from(tune::LENGTH)) as u32;
    let mut swung = Vec::new();
    let mut centre = None;
    for member in &visit.members {
        let Some(at) = member.npc.entity.position(&*host) else {
            continue;
        };
        centre.get_or_insert(at);
        let notes = &SCORE[member.place % SCORE.len()];
        let mut swing = false;
        for hit in notes.iter().filter(|h| h.at == eighth) {
            let ear = [at[0], at[1] + 1.5, at[2]];
            let _ =
                visit
                    .level
                    .play_sound(host, hit.sound, ear, SoundSource::Records, LOUD, hit.pitch);
            swing |= hit.swing;
        }
        if swing {
            swung.push(member.npc.entity);
        }
    }
    if let Some(at) = centre
        && !swung.is_empty()
    {
        server::show_swings(host, visit.level, &swung, at);
    }
}
