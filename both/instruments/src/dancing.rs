//! Players dance by a band that has the teuf, as its audience does: those
//! standing still with their hands free, not playing. Calm while the teuf
//! is warm, each their own dance once it is high, in time with the tune.
//! Every client hears the same bands and sees the same players, so they all
//! see the same dances. With the animations mod only.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A band's teuf from which the players around it dance.
pub const DANCE_FROM: u8 = 40;
/// From this teuf on, each dances their own dance, not the calm one.
const LIVELY: u8 = 70;
/// The calm dance.
const CALM: &str = "animations:balancement";
/// Slower than this (blocks a tick), a player stands still.
const STILL: f32 = 0.01;
/// A player not drawn for this long is out of sight.
const UNSEEN: Duration = Duration::from_secs(2);

/// Someone near a band with the teuf: how many beats into the tune it was
/// at `at`, a beat's length in ticks, and whether the teuf is high.
#[derive(Clone, Copy, Debug)]
pub struct Dancer {
    pub entity: u32,
    pub beats: f64,
    pub beat: f64,
    pub lively: bool,
    pub at: Instant,
}

impl Dancer {
    pub fn new(entity: u32, ticks: i64, beat: u32, teuf: u8) -> Dancer {
        let beat = f64::from(beat.max(1));
        Dancer {
            entity,
            beats: ticks as f64 / beat,
            beat,
            lively: teuf >= LIVELY,
            at: Instant::now(),
        }
    }

    fn beats_now(&self) -> f64 {
        self.beats + self.at.elapsed().as_secs_f64() * 20.0 / self.beat
    }
}

#[derive(Default)]
struct State {
    /// Players drawn lately, by entity id.
    seen: Vec<(u32, Instant)>,
    dancers: Vec<Dancer>,
}

static STATE: Mutex<State> = Mutex::new(State {
    seen: Vec::new(),
    dancers: Vec::new(),
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Player `entity` is drawn now.
pub fn seen(entity: u32) {
    let mut s = state();
    let now = Instant::now();
    match s.seen.iter_mut().find(|(id, _)| *id == entity) {
        Some(seen) => seen.1 = now,
        None => s.seen.push((entity, now)),
    }
}

/// The players in sight, for the client's tick to find who dances.
pub fn in_sight() -> Vec<u32> {
    let mut s = state();
    s.seen.retain(|(_, at)| at.elapsed() < UNSEEN);
    s.seen.iter().map(|(id, _)| *id).collect()
}

/// Who dances this tick.
pub fn set(dancers: Vec<Dancer>) {
    state().dancers = dancers;
}

pub fn animate() {
    animations::add_layer(animations::Layer {
        id: "instruments:teuf",
        priority: 50,
        bones: &animations::Bone::ALL,
        pose: dance,
    });
}

fn dance(s: &animations::State, out: &mut animations::Bones) -> f32 {
    let free = s.holding == [false, false] && !s.crouching && !s.riding && s.on_ground;
    if !s.player || !free || s.speed > STILL {
        return 0.0;
    }
    let Some(d) = state()
        .dancers
        .iter()
        .find(|d| d.entity == s.entity)
        .copied()
    else {
        return 0.0;
    };
    let name = if d.lively { None } else { Some(CALM) };
    match animations::dance_pose(name, s, d.beats_now() as f32) {
        Some(bones) => {
            *out = bones;
            1.0
        }
        None => 0.0,
    }
}
