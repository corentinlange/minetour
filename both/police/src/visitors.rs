//! The courier's, the brass band's and the happening's visits in the world:
//! who goes out, where they walk each half second, the item the courier
//! drops, the tune the band plays, the happening's band started and stopped.
use crate::config::Config;
use crate::happening;
use crate::patrol::{self, TICKS_PER_SECOND, flat_distance};
use crate::server::{self, EVERY, HURRY, Npc, OUT_OF_SIGHT, WALK};
use crate::tune::{self, BAND, Hit, TICKS_PER_EIGHTH};
use crate::visit::{self, Errand, Seen, Trip};
use mod_api::{Identifier, ItemStack, LevelRef, PlayerRef, ServerHost, SoundSource};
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
/// How long the courier waits once the item is down.
const HAND_TICKS: u64 = 3 * TICKS_PER_SECOND;

/// Each voice's notes, worked out once.
static SCORE: LazyLock<Vec<Vec<Hit>>> =
    LazyLock::new(|| BAND.iter().map(|&voice| tune::score(voice)).collect());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Delivery,
    Band,
    Happening,
}

/// A visitor, and its place in the group (the band's formation and part).
pub struct Member {
    pub npc: Npc,
    pub place: usize,
}

pub struct Visit {
    pub service: Service,
    pub caller: u128,
    pub level: LevelRef,
    pub members: Vec<Member>,
    pub trip: Trip,
    /// Where they appeared, and go back to.
    pub origin: [f64; 3],
    /// Someone hit one of them: they run off.
    pub hit: bool,
    /// The happening's parts (`trumpet`, `trumpet_2`…), one per musician
    /// by place.
    pub parts: Vec<String>,
    /// The happening's band playing, in the instruments mod.
    pub band: Option<u32>,
    /// The happening's tune (an instruments mod tune id).
    pub tune: String,
}

impl Visit {
    /// Whether the entity `id` is one of them.
    pub fn has(&self, id: u32) -> bool {
        self.members.iter().any(|m| m.npc.entity.id() == id)
    }

    /// The happening's music stops at once, if it plays.
    pub fn hush(&mut self, host: &mut dyn ServerHost) {
        if let Some(band) = self.band.take() {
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

/// The courier, the band or the happening (playing `parts`) appear about
/// `distance` blocks from `player`.
#[allow(clippy::too_many_arguments)]
pub fn send(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    service: Service,
    parts: Vec<String>,
    now: u64,
    seed: u64,
    config: &Config,
) -> Option<Visit> {
    let center = player.entity().position(&*host)?;
    let dimension = player.dimension(&*host)?.to_string();
    let count = match service {
        Service::Delivery => 1,
        Service::Band => BAND.len(),
        Service::Happening => parts.len(),
    };
    let spots = server::find_spots(&*host, level, center, config.distance, seed, count)?;
    let origin = server::standing_at(spots[0]);
    let mut members = Vec::new();
    for place in 0..count {
        let at = server::standing_at(spots[place % spots.len()]);
        let kind = match service {
            Service::Delivery => COURIER,
            Service::Band => MUSICIANS[place % MUSICIANS.len()],
            Service::Happening => match happening::kind(&parts[place]) {
                Some(kind) => kind,
                None => continue,
            },
        };
        match server::spawn_npc(host, &dimension, kind, at, center, config.health) {
            Some(npc) => members.push(Member { npc, place }),
            None => log::warn!("police: could not summon {kind} at {at:?}"),
        }
    }
    if members.is_empty() {
        return None;
    }
    Some(Visit {
        service,
        caller: player.uuid(),
        level,
        members,
        trip: Trip::new(now),
        origin,
        hit: false,
        parts,
        band: None,
        tune: config.happening_tune.clone(),
    })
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
    let caller_player = host
        .player(visit.caller)
        .filter(|&p| p.level(&*host) == Some(visit.level));
    let caller = caller_player.and_then(|p| p.entity().position(&*host));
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
        let place = caller.map(|c| match visit.service {
            Service::Delivery => visit::in_front(c, at, 1.5),
            Service::Band => visit::formation(c, visit.origin, member.place),
            Service::Happening => happening::spot(c, visit.origin, &visit.parts, member.place),
        });
        let near_origin = flat_distance(at, visit.origin) < 2.0;
        match (caller, place) {
            (Some(c), Some(p)) => {
                let there = flat_distance(at, p) < THERE;
                seen.arrived &= there;
                in_place += usize::from(there);
                seen.gone &= near_origin || flat_distance(at, c) > OUT_OF_SIGHT;
            }
            _ => seen.gone &= near_origin,
        }
        places.push(Some((at, place)));
    }
    if visit.service != Service::Delivery && visit.trip.errand == Errand::Arriving {
        seen.arrived |= visit::band_ready(
            in_place,
            visit.members.len(),
            now.saturating_sub(visit.trip.since),
        );
    }
    let stay = match visit.service {
        Service::Delivery => HAND_TICKS,
        Service::Band => u64::from(config.band_seconds) * TICKS_PER_SECOND,
        // As long as the tune, `happening_seconds` at most.
        Service::Happening if visit.band.is_some_and(|b| happening::playing(&*host, b)) => {
            u64::from(config.happening_seconds) * TICKS_PER_SECOND
        }
        Service::Happening => 0,
    };
    let before = visit.trip.errand;
    let errand = visit.trip.step(now, seen, stay);
    if before == Errand::Arriving
        && errand == Errand::Visiting
        && visit.service == Service::Happening
    {
        let musicians: Vec<(u32, &str)> = visit
            .members
            .iter()
            .map(|m| (m.npc.entity.id(), visit.parts[m.place].as_str()))
            .collect();
        visit.band = happening::start(host, &visit.tune, &musicians);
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
