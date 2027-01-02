//! The riot police's vans: one drives up to whoever keeps hitting officers,
//! its siren on, parks, lets its squad out, waits for them and drives off.
//! Drawn with the vehicles mod's minibus; without that mod they come on foot.
use crate::patrol::{TICKS_PER_SECOND, flat_distance};
use crate::server::{self, OUT_OF_SIGHT};
use crate::waves::Wave;
use mod_api::{EntityRef, LevelRef, MobRef, ServerHost, SoundSource};

pub const VAN: &str = "police:van";
/// It parks this close to who it comes for.
const PARK: f64 = 9.0;
/// The longest it drives before it parks where it got to.
const DRIVE: u64 = 20 * TICKS_PER_SECOND;
/// Half seconds without getting anywhere before it parks there.
const STUCK: u32 = 4;
/// The longest it drives off before it vanishes.
const LEAVE: u64 = 30 * TICKS_PER_SECOND;
/// The base of its speed: about 8 blocks a second.
const SPEED: f64 = 0.44;
/// The siren's two notes, A and D, on a note block's F sharp.
const SIREN: [f32; 2] = [1.19, 1.587];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Coming,
    /// Its squad is out.
    Parked,
    Leaving,
}

/// What a van does at a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    /// It parked: its squad gets out.
    Unload,
    /// Out of sight.
    Gone,
}

pub struct Van {
    pub id: u32,
    pub target: u128,
    pub level: LevelRef,
    pub wave: Wave,
    pub entity: EntityRef,
    mob: MobRef,
    /// Where it came from, and goes back to.
    origin: [f64; 3],
    state: State,
    since: u64,
    last: [f64; 3],
    still: u32,
}

impl Van {
    /// A van appears at `at` and sets off towards `to`.
    #[allow(clippy::too_many_arguments)]
    pub fn send(
        host: &mut dyn ServerHost,
        id: u32,
        target: u128,
        level: LevelRef,
        dimension: &str,
        at: [f64; 3],
        to: [f64; 3],
        wave: Wave,
        now: u64,
    ) -> Option<Self> {
        let npc = server::spawn_npc(host, dimension, VAN, at, to, 100.0)?;
        for (attribute, base) in [
            ("minecraft:movement_speed", SPEED),
            ("minecraft:step_height", 1.1),
            ("minecraft:knockback_resistance", 1.0),
        ] {
            npc.living.set_attribute_base(host, attribute, base);
        }
        npc.mob.move_to(host, to, 1.0);
        Some(Self {
            id,
            target,
            level,
            wave,
            entity: npc.entity,
            mob: npc.mob,
            origin: at,
            state: State::Coming,
            since: now,
            last: at,
            still: 0,
        })
    }

    /// Whether its squad is still inside.
    pub fn loaded(&self) -> bool {
        self.state == State::Coming
    }

    /// Half a second more: `to` is where its target stands, None when they
    /// are out of reach, `squad` whether someone of its squad is still out.
    pub fn step(
        &mut self,
        host: &mut dyn ServerHost,
        now: u64,
        to: Option<[f64; 3]>,
        squad: bool,
    ) -> Step {
        let Some(at) = self
            .entity
            .position(&*host)
            .filter(|_| host.entity_is_valid(self.entity))
        else {
            return if self.loaded() {
                Step::Unload
            } else {
                Step::Gone
            };
        };
        server::keep_free(host, self.entity);
        match self.state {
            State::Coming => {
                let Some(to) = to else {
                    self.leave(host, now);
                    return Step::Nothing;
                };
                let note = SIREN[(now / server::EVERY % 2) as usize];
                let _ = self.level.play_sound(
                    host,
                    "minecraft:block.note_block.bit",
                    at,
                    SoundSource::Neutral,
                    2.0,
                    note,
                );
                self.still = if flat_distance(at, self.last) < 0.5 {
                    self.still + 1
                } else {
                    0
                };
                self.last = at;
                let there = flat_distance(at, to) <= PARK;
                if there || self.still >= STUCK || now - self.since >= DRIVE {
                    self.mob.stop(host);
                    self.state = State::Parked;
                    return Step::Unload;
                }
                self.mob.move_to(host, to, 1.0);
            }
            State::Parked if squad => {}
            State::Parked => self.leave(host, now),
            State::Leaving => {
                let seen = host.players().server_players().into_iter().any(|p| {
                    p.level(&*host) == Some(self.level)
                        && p.entity()
                            .position(&*host)
                            .is_some_and(|p| flat_distance(p, at) < 2.0 * OUT_OF_SIGHT)
                });
                let back = flat_distance(at, self.origin) < 3.0;
                if !seen || back || now - self.since >= LEAVE {
                    return Step::Gone;
                }
                if self.mob.is_done(&*host).unwrap_or(true) {
                    self.mob.move_to(host, self.origin, 1.0);
                }
            }
        }
        Step::Nothing
    }

    fn leave(&mut self, host: &mut dyn ServerHost, now: u64) {
        self.state = State::Leaving;
        self.since = now;
        self.mob.move_to(host, self.origin, 1.0);
    }
}
