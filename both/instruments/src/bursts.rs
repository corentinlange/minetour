//! The teuf over a band's heads: a score springs up in the world each time
//! the band reaches a level of teuf ([`teuf::LEVELS`]), and when it beats the tune's record. Once
//! each per tune played; a text display that goes by itself.
use crate::teuf;
use mod_api::{
    Compound, DisplayRef, EntityRef, LevelRef, ParticleKey, ParticleOptions, ServerHost,
    SoundSource, Tag, Transformation,
};
use std::collections::HashMap;
use std::sync::OnceLock;

/// A level under this teuf is no feat.
const LEVEL_FROM: u32 = 30;
/// A record under this is no feat.
const RECORD_FROM: u32 = 20;
/// Ticks a score stays, a record's, and the time it takes to grow and shrink.
const STAY: i64 = 80;
const RECORD_STAY: i64 = 160;
const GROW: i64 = 6;
const SCALE: f32 = 2.5;
const RECORD_SCALE: f32 = 3.5;
/// How far over the band's middle.
const ABOVE: f64 = 3.6;

static PARTICLES: OnceLock<(ParticleKey, ParticleKey)> = OnceLock::new();

/// The notes and the sparks a score comes with.
pub fn set_particles(notes: ParticleKey, sparks: ParticleKey) {
    let _ = PARTICLES.set((notes, sparks));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feat {
    pub teuf: u32,
    pub record: bool,
}

/// What a band has shown so far while playing a tune.
struct Shown {
    milestones: usize,
    /// The tune's record as it started; None once beaten.
    record: Option<u32>,
}

struct Score {
    session: u32,
    entity: EntityRef,
    display: DisplayRef,
    scale: f32,
    born: i64,
    until: i64,
    grown: bool,
    shrinking: bool,
}

#[derive(Default)]
pub struct Bursts {
    bands: HashMap<u32, Shown>,
    scores: Vec<Score>,
}

impl Bursts {
    /// Band `session` is at `teuf`, on a tune whose record is `record`: what
    /// there is to show, if anything.
    pub fn saw(&mut self, session: u32, teuf: u32, record: u32) -> Option<Feat> {
        let shown = self.bands.entry(session).or_insert(Shown {
            milestones: 0,
            record: (record >= RECORD_FROM).then_some(record),
        });
        let passed = match teuf {
            0..LEVEL_FROM => 0,
            _ => teuf::level(teuf),
        };
        let beaten = shown.record.is_some_and(|r| teuf > r);
        if passed <= shown.milestones && !beaten {
            return None;
        }
        shown.milestones = shown.milestones.max(passed);
        if beaten {
            shown.record = None;
        }
        Some(Feat {
            teuf,
            record: beaten,
        })
    }

    /// Forgets the bands that stopped.
    pub fn keep(&mut self, playing: impl Fn(u32) -> bool) {
        self.bands.retain(|id, _| playing(*id));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        dimension: &str,
        session: u32,
        middle: [f64; 3],
        feat: Feat,
        now: i64,
    ) {
        let at = [middle[0], middle[1] + ABOVE, middle[2]];
        let Some(entity) = host
            .summon(dimension, "minecraft:text_display", at, nbt(feat))
            .and_then(|id| host.entity(id))
        else {
            return;
        };
        entity.set_saved(host, false);
        let Some(display) = host.display(entity) else {
            entity.discard(host);
            return;
        };
        // The band's last score makes room.
        self.scores.retain(|s| {
            let other = s.session != session;
            if !other {
                s.entity.discard(host);
            }
            other
        });
        self.scores.push(Score {
            session,
            entity,
            display,
            scale: if feat.record { RECORD_SCALE } else { SCALE },
            born: now,
            until: now + if feat.record { RECORD_STAY } else { STAY },
            grown: false,
            shrinking: false,
        });
        let sound = if feat.record {
            "minecraft:ui.toast.challenge_complete"
        } else {
            "minecraft:entity.player.levelup"
        };
        let _ = level.play_sound(host, sound, at, SoundSource::Records, 0.8, 1.0);
        if let Some((notes, sparks)) = PARTICLES.get() {
            let notes = ParticleOptions::simple(*notes);
            let _ = level.send_particles(host, &notes, None, at, [1.5, 0.5, 1.5], 1.0, 16);
            let sparks = ParticleOptions::simple(*sparks);
            let count = if feat.record { 80 } else { 25 };
            let _ = level.send_particles(host, &sparks, None, at, [0.3; 3], 0.2, count);
        }
    }

    /// Every tick: the scores grow, shrink and go.
    pub fn tick(&mut self, host: &mut dyn ServerHost, now: i64) {
        self.scores.retain_mut(|s| {
            if now >= s.until + GROW {
                s.entity.discard(host);
                return false;
            }
            // Clients ease from the size they were first told.
            if !s.grown && now >= s.born + 2 {
                s.grown = true;
                resize(host, s.display, s.scale);
            } else if !s.shrinking && now >= s.until {
                s.shrinking = true;
                resize(host, s.display, 0.01);
            }
            true
        });
    }

    pub fn stop(&mut self, host: &mut dyn ServerHost) {
        for score in self.scores.drain(..) {
            score.entity.discard(host);
        }
        self.bands.clear();
    }
}

fn resize(host: &mut dyn ServerHost, display: DisplayRef, scale: f32) {
    let to = Transformation {
        scale: [scale; 3],
        ..Transformation::IDENTITY
    };
    display.set_interpolation_duration(host, GROW as i32);
    display.set_transformation(host, to);
    display.set_start_interpolation(host, 0);
}

fn nbt(feat: Feat) -> Compound {
    let text = |t: &str| Tag::String(t.into());
    let line = |words: &str, color: &str| {
        Tag::Compound(Compound::from([
            ("text".into(), text(words)),
            ("color".into(), text(color)),
            ("bold".into(), Tag::Byte(1)),
        ]))
    };
    let (title, color) = if feat.record {
        ("RECORD BATTU !", "gold")
    } else {
        (teuf::label(feat.teuf), color(feat.teuf))
    };
    let lines = Compound::from([
        ("text".into(), text("")),
        (
            "extra".into(),
            Tag::List(vec![
                line(&format!("{title}\n"), color),
                line(&format!("Teuf {}", feat.teuf), "white"),
            ]),
        ),
    ]);
    Compound::from([
        ("text".into(), Tag::Compound(lines)),
        ("billboard".into(), text("center")),
        ("background".into(), Tag::Int(0)),
        ("shadow".into(), Tag::Byte(1)),
        (
            "transformation".into(),
            Tag::Compound(Compound::from([
                ("translation".into(), floats([0.0; 3])),
                ("left_rotation".into(), floats([0.0, 0.0, 0.0, 1.0])),
                ("scale".into(), floats([0.01; 3])),
                ("right_rotation".into(), floats([0.0, 0.0, 0.0, 1.0])),
            ])),
        ),
        (
            "brightness".into(),
            Tag::Compound(Compound::from([
                ("block".into(), Tag::Int(15)),
                ("sky".into(), Tag::Int(15)),
            ])),
        ),
    ])
}

fn floats<const N: usize>(values: [f32; N]) -> Tag {
    Tag::List(values.map(|v| Tag::Float(v.to_bits())).to_vec())
}

fn color(teuf: u32) -> &'static str {
    match teuf {
        0..100 => "yellow",
        100..200 => "red",
        200..500 => "light_purple",
        _ => "aqua",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(teuf: u32) -> Option<Feat> {
        Some(Feat {
            teuf,
            record: false,
        })
    }

    #[test]
    fn each_milestone_shows_once_per_tune() {
        let mut b = Bursts::default();
        assert_eq!(b.saw(1, 29, 0), None);
        assert_eq!(b.saw(1, 52, 0), score(52));
        assert_eq!(b.saw(1, 40, 52), None);
        assert_eq!(b.saw(1, 60, 52), None);
        // Two at once make one score.
        assert_eq!(b.saw(1, 170, 60), score(170));
        assert_eq!(b.saw(1, 180, 170), None);
        // Another tune starts over.
        b.keep(|id| id != 1);
        assert_eq!(b.saw(1, 55, 200), score(55));
    }

    #[test]
    fn the_record_as_the_tune_started_is_beaten_once() {
        let mut b = Bursts::default();
        assert_eq!(b.saw(1, 28, 40), None);
        let beaten = Some(Feat {
            teuf: 41,
            record: true,
        });
        assert_eq!(b.saw(1, 41, 40), beaten);
        assert_eq!(b.saw(1, 45, 41), None);
        assert_eq!(b.saw(1, 50, 45), score(50));
        // A first record isn't one beaten.
        assert_eq!(b.saw(2, 28, 0), None);
        assert_eq!(b.saw(2, 29, 28), None);
    }
}
