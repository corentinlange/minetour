//! Clinking glasses: a right click on a player who holds a drink too, with
//! one in hand. The server decides of it all: who may, how many different
//! people each has toasted in a row (`Chains`), and the noise, the dabs (the
//! emotes mod's) and the fireworks that brings.
use crate::smoke::roll;
use crate::{item, now_playing};
use mod_api::{
    ClientHost, ClipBlock, ClipFluid, EntityRef, EntityUuid, Hand, Host, Identifier, ItemStack,
    LevelRef, MainHand, ParticleKey, ParticleOptions, PayloadBytes, PayloadId, PlayerRef,
    ServerHost, SoundSource, Text,
};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// What is clinked.
const DRINKS: [&str; 3] = ["instruments:beer", "bar:pint", "bar:kombucha"];
/// From feet to feet, in blocks: as far as a player's click goes.
const REACH: f64 = 4.5;
/// Ticks between two toasts of a player.
const REST: i64 = 20;
/// Someone new must come this soon (ticks) for the chain to go on.
const WINDOW: i64 = 20 * 20;
/// The step from which nothing gets louder.
const TOP: usize = 5;
/// The dabs and the rockets come this long (ticks) after the clink.
const AFTER: i64 = 9;
/// From the top step on, those of the chain this close dab too.
const FRIENDS: f64 = 12.0;
/// Players this close are told whose arms move.
const SEEN: f64 = 64.0;
/// What a rocket needs above it, its flight in ticks (14 blocks at most, with
/// the 5 added at random), and how many of ours fly at once.
const SKY: f64 = 18.0;
const FLIGHT: i64 = 21;
const IN_THE_AIR: usize = 12;

/// To the server: the entity (u32, little-endian) of the player clicked.
pub const CLINK: &str = "bar:clink";
/// To the clients around: whose arm moves (`write_moves`).
pub const MOVES: &str = "bar:toast";

static DROPS: OnceLock<ParticleKey> = OnceLock::new();
static FOAM: OnceLock<ParticleKey> = OnceLock::new();
static SPARKS: OnceLock<ParticleKey> = OnceLock::new();

/// Our rockets, by entity, until they are surely gone: they hurt nobody.
static ROCKETS: Mutex<Vec<(u32, i64)>> = Mutex::new(Vec::new());

fn rockets() -> MutexGuard<'static, Vec<(u32, i64)>> {
    ROCKETS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn register(r: &mut dyn mod_api::Registrar) {
    let _ = DROPS.set(r.particle_key("minecraft:falling_honey"));
    let _ = FOAM.set(r.particle_key("minecraft:item_snowball"));
    let _ = SPARKS.set(r.particle_key("minecraft:firework"));
}

// ---- The chain ----

/// How many different people each player toasted in a row.
#[derive(Default)]
struct Chains(HashMap<u128, Chain>);

struct Chain {
    met: Vec<u128>,
    /// When the last new one came, and the last toast of all.
    grown: i64,
    last: i64,
}

/// A player's chain after a toast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Count {
    people: usize,
    /// The other wasn't in it yet.
    new: bool,
}

impl Chains {
    /// `a` and `b` clink at tick `now`: each one's count; None when one of
    /// them did a moment ago.
    fn toast(&mut self, a: u128, b: u128, now: i64) -> Option<[Count; 2]> {
        self.0.retain(|_, c| now - c.last <= WINDOW);
        let resting = |who| self.0.get(who).is_some_and(|c| now - c.last < REST);
        if a == b || resting(&a) || resting(&b) {
            return None;
        }
        Some([self.add(a, b, now), self.add(b, a, now)])
    }

    fn add(&mut self, who: u128, with: u128, now: i64) -> Count {
        let chain = self.0.entry(who).or_insert(Chain {
            met: Vec::new(),
            grown: now,
            last: now,
        });
        chain.last = now;
        if now - chain.grown > WINDOW {
            chain.met.clear();
        }
        let new = !chain.met.contains(&with);
        if new {
            chain.met.push(with);
            chain.grown = now;
        }
        Count {
            people: chain.met.len(),
            new,
        }
    }

    fn met(&self, who: u128) -> &[u128] {
        self.0.get(&who).map_or(&[], |c| &c.met)
    }
}

/// How big a toast is, 1 to `TOP`: the longest chain it made longer.
fn step(counts: [Count; 2]) -> usize {
    let new = counts.iter().filter(|c| c.new).map(|c| c.people);
    new.max().unwrap_or(1).min(TOP)
}

fn rockets_at(step: usize, roll: f64) -> usize {
    match step {
        0..=3 => 0,
        4 => 1,
        _ if roll < 0.5 => 2,
        _ => 3,
    }
}

/// What is heard at `step`: sounds, and their pitch.
fn noises(step: usize) -> &'static [(&'static str, f32)] {
    const ALL: [(&str, f32); 6] = [
        ("minecraft:block.glass.place", 1.7),
        ("minecraft:block.amethyst_block.hit", 1.5),
        ("minecraft:block.bubble_column.bubble_pop", 0.8),
        ("minecraft:entity.villager.celebrate", 1.0),
        ("minecraft:block.bell.use", 1.3),
        ("minecraft:ui.toast.challenge_complete", 1.2),
    ];
    &ALL[..(step + 1).clamp(2, ALL.len())]
}

/// A sound carries 16 blocks times its volume: 16 at the first step, 48 at
/// the last.
fn volume(step: usize) -> f32 {
    0.5 + 0.5 * step.clamp(1, TOP) as f32
}

/// The line above the hotbar.
fn line(count: Count, roll: f64) -> String {
    let lines: &[&str] = match count.people {
        _ if !count.new => &["Encore toi ? Santé !", "On a déjà trinqué, nous deux !"],
        0 | 1 => &["Santé !", "Tchin !", "À la tienne !"],
        2 => &["Santé !", "Et de deux !"],
        3 => &["Santé !", "Tournée générale !", "Jamais deux sans trois !"],
        4 => &["Santé !", "Le patron a sorti les fusées !"],
        _ => &[
            "SANTÉ !",
            "Toute la fanfare trinque !",
            "C'est ma tournée !",
        ],
    };
    let line = lines[((roll * lines.len() as f64) as usize).min(lines.len() - 1)];
    if count.new && count.people > 1 {
        format!("{line} ×{}", count.people)
    } else {
        line.to_owned()
    }
}

// ---- Who may ----

fn is_drink(host: &dyn Host, stack: &ItemStack) -> bool {
    DRINKS.iter().any(|d| item(host, d) == Some(stack.item()))
}

/// The hand `entity` holds a drink in. A client knows it of its own player only.
fn drink(host: &dyn Host, entity: EntityRef) -> Option<Hand> {
    let living = host.living(entity)?;
    [Hand::Main, Hand::Off].into_iter().find(|hand| {
        living
            .hand_item(host, *hand)
            .is_some_and(|s| is_drink(host, &s))
    })
}

/// On a client: whether `entity` holds a drink, in either hand.
fn offers(host: &dyn ClientHost, entity: EntityRef) -> bool {
    let worn = host
        .client_living_snapshot(entity)
        .and_then(|e| e.equipment);
    // The main hand and the off hand come first.
    worn.is_some_and(|slots| slots[..2].iter().flatten().any(|s| is_drink(host, s)))
}

/// Whether `entity` holds an instrument, which takes both arms.
fn plays(host: &dyn Host, entity: EntityRef) -> bool {
    let stack = host
        .living(entity)
        .and_then(|l| l.hand_item(host, Hand::Main));
    let tags = host.tags();
    let instruments = Identifier::parse("instruments:instruments")
        .ok()
        .and_then(|id| tags.key(&id));
    match (stack, instruments) {
        (Some(stack), Some(tag)) => tags.is_in_tag(stack.item(), tag) == Some(true),
        _ => false,
    }
}

/// On a client: the hand its player clinks with by a click on `other`; None
/// when the click isn't a toast.
pub fn click(host: &dyn ClientHost, other: EntityRef) -> Option<Hand> {
    let me = host.local_player()?.entity();
    hand(host, me, other).filter(|_| offers(host, other))
}

/// The hand `me` may clink with against `other`. Sneaking, one drinks.
fn hand(host: &dyn Host, me: EntityRef, other: EntityRef) -> Option<Hand> {
    let hand = drink(host, me)?;
    let near = distance(me.position(host)?, other.position(host)?) <= REACH;
    let sneaks = me.is_shift_key_down(host) == Some(true);
    let busy = hand == Hand::Off && plays(host, me);
    (near && !sneaks && !busy).then_some(hand)
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

// ---- The server ----

/// What comes a moment after a clink.
struct Cheer {
    at: i64,
    level: LevelRef,
    middle: [f64; 3],
    dabs: Vec<u128>,
    rockets: usize,
}

#[derive(Default)]
pub struct Toasts {
    now: i64,
    chains: Chains,
    cheers: Vec<Cheer>,
}

impl Toasts {
    /// A world opens: nothing of the last one.
    pub fn start(&mut self) {
        *self = Self::default();
        rockets().clear();
    }

    /// `player` says they clicked the player of entity `other`.
    pub fn clink(&mut self, host: &mut dyn ServerHost, player: PlayerRef, other: u32) {
        let players = host.players().server_players();
        let Some(other) = players.into_iter().find(|p| p.entity().id() == other) else {
            return;
        };
        let (me, them) = (player.entity(), other.entity());
        let fit =
            |p: PlayerRef| now_playing(&*host, p) && p.entity().is_alive(&*host) == Some(true);
        let sees = host
            .living(me)
            .and_then(|l| l.has_line_of_sight(&*host, them));
        if !fit(player) || !fit(other) || sees != Some(true) {
            return;
        }
        let (Some(hand), Some(theirs), Some(level), Some(a), Some(b)) = (
            hand(&*host, me, them),
            drink(&*host, them),
            player.level(&*host),
            me.position(&*host),
            them.position(&*host),
        ) else {
            return;
        };
        let pair = [player.uuid(), other.uuid()];
        let Some(counts) = self.chains.toast(pair[0], pair[1], self.now) else {
            return;
        };
        let step = step(counts);
        let middle = [0, 1, 2].map(|i| (a[i] + b[i]) / 2.0);
        let glasses = [middle[0], middle[1] + 1.35, middle[2]];

        for (sound, pitch) in noises(step) {
            level.play_sound(
                host,
                sound,
                glasses,
                SoundSource::Players,
                volume(step),
                *pitch,
            );
        }
        burst(host, level, &DROPS, glasses, 0.08, 7);
        if step >= 2 {
            burst(host, level, &FOAM, glasses, 0.1, 6 * step as i32);
        }
        for (who, count) in [player, other].into_iter().zip(counts) {
            let text = line(count, roll(who.uuid(), self.now));
            let _ = who.action_bar(host, Text::literal(&text));
        }
        let mut moves = vec![(me.id(), hand, false)];
        if !plays(&*host, them) {
            moves.push((them.id(), theirs, false));
        }
        tell(host, level, middle, &moves);

        if step >= 3 {
            let mut dabs = pair.to_vec();
            if step == TOP {
                for (who, count) in pair.into_iter().zip(counts) {
                    if count.new && count.people >= TOP {
                        dabs.extend(self.chains.met(who));
                    }
                }
                dabs.sort_unstable();
                dabs.dedup();
            }
            self.cheers.push(Cheer {
                at: self.now + AFTER,
                level,
                middle,
                dabs,
                rockets: rockets_at(step, roll(pair[0], self.now + 1)),
            });
        }
    }

    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        self.now += 1;
        let now = self.now;
        rockets().retain(|(_, until)| now < *until);
        let (due, later) = std::mem::take(&mut self.cheers)
            .into_iter()
            .partition(|c| c.at <= now);
        self.cheers = later;
        for cheer in due {
            dab_all(host, &cheer);
            for n in 0..cheer.rockets {
                launch(host, &cheer, n, now);
            }
        }
    }
}

/// Those of `cheer` who are still there dab, the arm with the glass out.
fn dab_all(host: &mut dyn ServerHost, cheer: &Cheer) {
    let mut moves = Vec::new();
    for uuid in &cheer.dabs {
        let Some(player) = host.player(*uuid) else {
            continue;
        };
        let entity = player.entity();
        let near = player.level(&*host) == Some(cheer.level)
            && entity
                .position(&*host)
                .is_some_and(|at| distance(at, cheer.middle) <= FRIENDS);
        if !near || !now_playing(&*host, player) || plays(&*host, entity) {
            continue;
        }
        let hand = drink(&*host, entity).unwrap_or(Hand::Main);
        let right = (entity.main_arm(&*host) != Some(MainHand::Left)) == (hand == Hand::Main);
        if dab(host, player, right) {
            moves.push((entity.id(), hand, true));
        }
    }
    tell(host, cheer.level, cheer.middle, &moves);
}

/// The emotes mod's short dab, the right arm out or the left one; false
/// without the mod, or when the player is busy with something else.
#[cfg_attr(not(feature = "emotes"), allow(unused_variables, unused_mut))]
fn dab(host: &mut dyn ServerHost, player: PlayerRef, right: bool) -> bool {
    let mut done = false;
    mod_api::if_installed!(host, emotes, {
        done = emotes::dab(host, player, right);
    });
    done
}

/// Rocket `n` of `cheer`, from above the heads; only sparks under a roof.
fn launch(host: &mut dyn ServerHost, cheer: &Cheer, n: usize, now: i64) {
    let level = cheer.level;
    let turn = std::f64::consts::TAU * n as f64 / cheer.rockets as f64;
    let wide = if cheer.rockets > 1 { 1.5 } else { 0.0 };
    let [x, y, z] = cheer.middle;
    let heads = [x, y + 2.2, z];
    let from = [x + wide * turn.cos(), y + 2.6, z + wide * turn.sin()];
    let clear = |to: [f64; 3], from: [f64; 3]| {
        level
            .clip(&*host, from, to, ClipBlock::Collider, ClipFluid::None)
            .is_some_and(|hit| hit.miss)
    };
    let open = clear(from, heads) && clear([from[0], from[1] + SKY, from[2]], from);
    let dimension = level.dimension().id(&*host);
    let Some(dimension) = dimension.filter(|_| open && rockets().len() < IN_THE_AIR) else {
        burst(host, level, &SPARKS, heads, 0.15, 20);
        return;
    };
    let dice = |k: i64| roll((cheer.at as u128) << 8 | n as u128, now * 7 + k);
    let uuid = [0, 1, 2, 3].map(|k| (dice(k) * f64::from(u32::MAX)) as u32);
    let flight = FLIGHT + (dice(4) * 6.0) as i64;
    let summon = rocket(&dimension, from, uuid, flight, dice(5));
    host.commands().run_command(&summon);
    let uuid = uuid.iter().fold(0, |id, part| id << 32 | u128::from(*part));
    match level.entity_by_uuid(&*host, EntityUuid(uuid)) {
        Some(rocket) => rockets().push((rocket.id(), now + flight + 20)),
        None => log::warn!("bar: a rocket was not found after its launch"),
    }
}

/// The command for a rocket with one star, its look from `dice` (0 to 1).
fn rocket(dimension: &str, at: [f64; 3], uuid: [u32; 4], flight: i64, dice: f64) -> String {
    const LOOKS: [(&str, &str); 4] = [
        ("large_ball", "16763904,16777215"),
        ("star", "16753920,16763904"),
        ("burst", "15790320,16766720"),
        ("large_ball", "11743532,16763904"),
    ];
    let (shape, colors) = LOOKS[((dice * LOOKS.len() as f64) as usize).min(LOOKS.len() - 1)];
    let [x, y, z] = at;
    let [a, b, c, d] = uuid.map(|part| part as i32);
    format!(
        "execute in {dimension} run summon minecraft:firework_rocket {x:.3} {y:.3} {z:.3} \
         {{UUID:[I;{a},{b},{c},{d}],LifeTime:{flight},FireworksItem:{{\
         id:\"minecraft:firework_rocket\",count:1,components:{{\"minecraft:fireworks\":\
         {{flight_duration:1,explosions:[{{shape:\"{shape}\",colors:[I;{colors}],\
         has_trail:true,has_twinkle:true}}]}}}}}}}}"
    )
}

/// Whether entity `direct` is one of our rockets.
pub fn is_ours(direct: i32) -> bool {
    rockets().iter().any(|(id, _)| *id as i32 == direct)
}

fn burst(
    host: &mut dyn ServerHost,
    level: LevelRef,
    kind: &OnceLock<ParticleKey>,
    at: [f64; 3],
    spread: f64,
    count: i32,
) {
    if let Some(kind) = kind.get() {
        let kind = ParticleOptions::simple(*kind);
        level.send_particles(host, &kind, None, at, [spread; 3], 0.12, count);
    }
}

/// Tells the players around `at` whose arms move.
fn tell(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], moves: &[(u32, Hand, bool)]) {
    if moves.is_empty() {
        return;
    }
    let near = |p: &PlayerRef| {
        p.level(&*host) == Some(level)
            && p.entity()
                .position(&*host)
                .is_some_and(|pos| distance(pos, at) <= SEEN)
    };
    let to: Vec<PlayerRef> = host
        .players()
        .server_players()
        .into_iter()
        .filter(near)
        .collect();
    let bytes = PayloadBytes(write_moves(moves));
    let _ = host.send_payload_to_players(&to, &PayloadId(MOVES.into()), bytes);
}

/// An entity (u32, little-endian), a byte for the off hand and one for a
/// dab, for each.
fn write_moves(moves: &[(u32, Hand, bool)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (entity, hand, dab) in moves {
        out.extend(entity.to_le_bytes());
        out.extend([u8::from(*hand == Hand::Off), u8::from(*dab)]);
    }
    out
}

pub fn read_moves(bytes: &[u8]) -> Vec<(u32, Hand, bool)> {
    let (moves, _) = bytes.as_chunks::<6>();
    moves
        .iter()
        .map(|[a, b, c, d, off, dab]| {
            let hand = if *off == 0 { Hand::Main } else { Hand::Off };
            (u32::from_le_bytes([*a, *b, *c, *d]), hand, *dab != 0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(people: usize, new: bool) -> Count {
        Count { people, new }
    }

    #[test]
    fn a_chain_counts_different_people() {
        let mut chains = Chains::default();
        for n in 1..=6 {
            let counts = chains.toast(100, n, n as i64 * 100).unwrap();
            assert_eq!(counts, [count(n as usize, true), count(1, true)]);
            assert_eq!(step(counts), (n as usize).min(TOP));
        }
        assert_eq!(chains.met(100), [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn the_same_one_again_neither_counts_nor_keeps_it_going() {
        let mut chains = Chains::default();
        chains.toast(1, 2, 0);
        chains.toast(1, 3, 100);
        let again = chains.toast(1, 2, 300).unwrap();
        assert_eq!(again, [count(2, false), count(1, false)]);
        assert_eq!(step(again), 1);
        // 20 seconds after the last new one, not after the last toast.
        let late = chains.toast(1, 4, 101 + WINDOW).unwrap();
        assert_eq!(late[0], count(1, true));
    }

    #[test]
    fn a_chain_goes_on_for_twenty_seconds() {
        let mut chains = Chains::default();
        chains.toast(1, 2, 0);
        assert_eq!(chains.toast(1, 3, WINDOW).unwrap()[0], count(2, true));
        let over = chains.toast(1, 4, 2 * WINDOW + 1).unwrap();
        assert_eq!(over[0], count(1, true));
        // Started over, the first ones count again.
        assert_eq!(
            chains.toast(1, 2, 2 * WINDOW + 50).unwrap()[0],
            count(2, true)
        );
    }

    #[test]
    fn a_second_between_two_toasts() {
        let mut chains = Chains::default();
        assert!(chains.toast(1, 2, 0).is_some());
        assert_eq!(chains.toast(1, 3, REST - 1), None);
        assert_eq!(chains.toast(3, 2, REST - 1), None, "either of them");
        assert_eq!(chains.toast(3, 4, 1).unwrap()[0], count(1, true));
        assert!(chains.toast(1, 2, REST).is_some());
        assert_eq!(chains.toast(5, 5, 500), None);
    }

    #[test]
    fn two_players_alone_never_get_rockets() {
        let mut chains = Chains::default();
        for t in 0..200 {
            let counts = chains.toast(1, 2, t * REST).unwrap();
            assert_eq!(rockets_at(step(counts), 0.9), 0);
        }
    }

    #[test]
    fn each_step_is_louder() {
        for step in 1..TOP {
            assert!(noises(step + 1).len() > noises(step).len());
            assert!(volume(step + 1) > volume(step));
        }
        assert_eq!(volume(1) * 16.0, 16.0);
        assert_eq!(volume(TOP) * 16.0, 48.0);
        let rockets = [1, 2, 3, 4, 5].map(|step| rockets_at(step, 0.9));
        assert_eq!(rockets, [0, 0, 0, 1, 3]);
        assert_eq!(rockets_at(5, 0.1), 2);
    }

    #[test]
    fn a_line_says_how_many() {
        assert_eq!(line(count(1, true), 0.0), "Santé !");
        assert_eq!(line(count(3, true), 0.0), "Santé ! ×3");
        assert_eq!(line(count(12, true), 0.0), "SANTÉ ! ×12");
        assert!(!line(count(4, false), 1.0).contains('×'));
    }

    /// As the game moves one: up 0.04 blocks a tick faster each tick.
    #[test]
    fn a_rocket_bursts_below_the_sky_asked_for() {
        let (mut up, mut speed) = (0.0, 0.0);
        for _ in 0..FLIGHT + 6 {
            speed += 0.04;
            up += speed;
        }
        assert!(up > 8.0 && up < SKY, "{up}");
    }

    #[test]
    fn a_rocket_has_its_star_and_closes_its_braces() {
        let line = rocket(
            "minecraft:overworld",
            [0.5, 64.0, -3.0],
            [1, 2, 3, 4],
            22,
            1.0,
        );
        assert!(line.contains("explosions:[{shape:"));
        assert!(line.contains(" 0.500 64.000 -3.000 {UUID:[I;1,2,3,4],LifeTime:22,"));
        for (open, close) in [('{', '}'), ('[', ']')] {
            assert_eq!(line.matches(open).count(), line.matches(close).count());
        }
    }

    #[test]
    fn moves_are_read_as_written() {
        let moves = [(7, Hand::Main, false), (1 << 20, Hand::Off, true)];
        assert_eq!(read_moves(&write_moves(&moves)), moves);
        assert!(read_moves(&[1, 2, 3]).is_empty());
    }
}
