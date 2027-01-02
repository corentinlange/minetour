//! The Fanfareball without the world: what a full ball keeps (its custom
//! data), what a thrown ball does where it lands, when a band let out goes
//! back into its ball, the balls out of their owners' inventories (kept in a
//! file, so that none is lost to a restart), and the timelines of a capture
//! and of a band let out, which the client's drawing follows too. Time is
//! counted in server ticks.
use mod_api::{Compound, Tag};
use std::collections::BTreeMap;

/// The wobbles of a ball on the ground before its « clic ». A capture
/// always succeeds: they are only for the show.
pub const WOBBLES: u64 = 3;
/// How long the band takes to shrink into its ball, or to grow out of it.
pub const SHRINK_TICKS: u64 = 20;
pub const GROW_TICKS: u64 = 16;
/// The ball rests this long before its first wobble, and after its last.
pub const SETTLE_TICKS: u64 = 10;
/// From a wobble's start to the next one's, and how long it rocks.
pub const WOBBLE_TICKS: u64 = 16;
pub const ROCK_TICKS: u64 = 10;
/// How far a wobble tips the ball, in degrees.
pub const ROCK_DEGREES: f32 = 25.0;
/// The tick of a capture (from the hit) at which the ball goes « clic ».
pub const CLICK_TICK: u64 = SHRINK_TICKS + SETTLE_TICKS + WOBBLES * WOBBLE_TICKS + SETTLE_TICKS;
/// A band let out walks to its places at most this long, then plays where it is.
pub const WALK_TICKS: u64 = 20 * 20;
/// Further than this from their band, its owner has gone away: it goes back.
pub const FAR: f64 = 64.0;
/// The smallest scale the game allows (`minecraft:scale`).
pub const TINY: f64 = 0.0625;

/// A musician in a ball: the part they play (`trumpet`, `trumpet_2`…) and
/// their outfit (0 to 5, `happening_1.png` to `_6`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Musician {
    pub part: String,
    pub outfit: u8,
}

/// What a full ball holds: a band, its tune, and who threw it last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fanfare {
    /// The tune's id, as the instruments mod knows it.
    pub tune: String,
    /// Its name when it was caught, for the tooltip.
    pub name: String,
    /// The player's UUID.
    pub owner: u128,
    pub musicians: Vec<Musician>,
    /// The band's own name and jackets (0xRRGGBB), when it has them.
    pub band: Option<String>,
    pub jacket: Option<u32>,
}

impl Fanfare {
    /// The ball's custom data (`minecraft:custom_data`): all of it under
    /// `fanfare`; an empty ball has none.
    pub fn to_nbt(&self) -> Compound {
        let musicians = self
            .musicians
            .iter()
            .map(|m| {
                Tag::compound([
                    ("part", Tag::String(m.part.as_str().into())),
                    ("outfit", Tag::Byte(m.outfit as i8)),
                ])
            })
            .collect();
        let mut fanfare = Tag::compound([
            ("tune", Tag::String(self.tune.as_str().into())),
            ("name", Tag::String(self.name.as_str().into())),
            (
                "owner",
                Tag::String(format!("{:032x}", self.owner).as_str().into()),
            ),
            ("musicians", Tag::List(musicians)),
        ]);
        if let Tag::Compound(fanfare) = &mut fanfare {
            if let Some(band) = &self.band {
                fanfare.insert("band".into(), Tag::String(band.as_str().into()));
            }
            if let Some(jacket) = self.jacket {
                fanfare.insert("jacket".into(), Tag::Int(jacket as i32));
            }
        }
        Compound::from([("fanfare".into(), fanfare)])
    }

    /// What a ball's custom data holds; None for an empty ball, or data
    /// that doesn't read.
    pub fn from_nbt(data: &Compound) -> Option<Fanfare> {
        let fanfare = data.get(&"fanfare".into())?;
        let text = |key: &str| match fanfare.get(key) {
            Some(Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        };
        let tune = text("tune").filter(|t| !t.is_empty())?;
        let name = text("name").unwrap_or_else(|| tune.clone());
        let owner = u128::from_str_radix(&text("owner")?, 16).ok()?;
        let Some(Tag::List(list)) = fanfare.get("musicians") else {
            return None;
        };
        let mut musicians = Vec::new();
        for m in list {
            let Some(Tag::String(part)) = m.get("part") else {
                return None;
            };
            let outfit = match m.get("outfit") {
                Some(Tag::Byte(n)) => *n as u8,
                Some(Tag::Int(n)) => *n as u8,
                _ => 0,
            };
            musicians.push(Musician {
                part: part.to_string_lossy(),
                outfit,
            });
        }
        if musicians.is_empty() {
            return None;
        }
        let jacket = match fanfare.get("jacket") {
            Some(Tag::Int(n)) => Some(*n as u32),
            _ => None,
        };
        Some(Fanfare {
            tune,
            name,
            owner,
            musicians,
            band: text("band"),
            jacket,
        })
    }

    /// The tooltip's line: « Meute · Les Saints · 7 musiciens », « Fanfare »
    /// for a band without a name.
    pub fn label(&self) -> String {
        let n = self.musicians.len();
        let who = if n == 1 { "musicien" } else { "musiciens" };
        let band = self.band.as_deref().unwrap_or("Fanfare");
        format!("{band} · {} · {n} {who}", self.name)
    }
}

/// What a thrown ball does where it lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    /// An empty ball on a band passing through: it goes in.
    Capture,
    /// An empty ball on a band that another one is catching: it goes back to
    /// its thrower.
    Return,
    /// A full ball, wherever it lands: the band comes out.
    Release,
    /// An empty ball on anything else: it drops, as an item.
    Drop,
}

/// What a ball, `full` or not, does on a band passing through (`free`), or
/// beside one being caught (`taken`).
pub fn landing(full: bool, free: bool, taken: bool) -> Landing {
    if full {
        Landing::Release
    } else if free {
        Landing::Capture
    } else if taken {
        Landing::Return
    } else {
        Landing::Drop
    }
}

/// Why a band let out goes back into its ball.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    /// Its musicians are all gone (killed, removed).
    Lost,
    /// Someone hit one of them.
    Hit,
    /// Its owner right-clicked one of them.
    Recalled,
    /// Its owner left the game.
    OwnerGone,
    /// Its owner went to another dimension, or more than `FAR` blocks away.
    OwnerAway,
    /// The tune is over.
    TuneOver,
}

impl Back {
    /// What the owner is told, in French.
    pub fn message(self) -> &'static str {
        match self {
            Back::Lost => "Ta fanfare a disparu : elle t'attend dans sa Fanfareball.",
            Back::Hit => "Aïe ! Ta fanfare retourne dans sa Fanfareball.",
            Back::Recalled => "Ta fanfare revient dans sa Fanfareball.",
            Back::OwnerGone | Back::OwnerAway => {
                "Tu t'es éloigné : ta fanfare est rentrée dans sa Fanfareball."
            }
            Back::TuneOver => "Fin du morceau : ta fanfare rentre dans sa Fanfareball.",
        }
    }
}

/// What the server sees of a band let out, every half second.
#[derive(Clone, Copy, Debug, Default)]
pub struct Watch {
    /// Musicians still there.
    pub left: usize,
    pub hit: bool,
    pub recalled: bool,
    /// The owner is online...
    pub owner_online: bool,
    /// ...in the band's dimension...
    pub owner_here: bool,
    /// ...this far from it.
    pub distance: f64,
    /// The band has played its tune through (or for as long as it may).
    pub over: bool,
}

/// Whether the band goes back into its ball, and why: the first reason.
pub fn back(w: &Watch) -> Option<Back> {
    if w.left == 0 {
        Some(Back::Lost)
    } else if w.hit {
        Some(Back::Hit)
    } else if w.recalled {
        Some(Back::Recalled)
    } else if !w.owner_online {
        Some(Back::OwnerGone)
    } else if !w.owner_here || w.distance > FAR {
        Some(Back::OwnerAway)
    } else if w.over {
        Some(Back::TuneOver)
    } else {
        None
    }
}

/// What a band let out does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Growing out of the ball.
    Growing,
    /// Walking to its places in front of the owner.
    Walking,
    /// Playing its tune.
    Playing,
    /// Shrinking back into the ball.
    Shrinking,
    /// In the ball: the musicians are removed, the ball goes to its owner.
    Done,
}

/// A band let out: its stage, and since when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outing {
    pub stage: Stage,
    pub since: u64,
}

impl Outing {
    pub fn new(now: u64) -> Self {
        Self {
            stage: Stage::Growing,
            since: now,
        }
    }

    /// The stage at `now`: `arrived` when everyone is in their place,
    /// `back` when the band must go back into its ball.
    pub fn step(&mut self, now: u64, arrived: bool, back: Option<Back>) -> Stage {
        let elapsed = now.saturating_sub(self.since);
        let next = match self.stage {
            Stage::Done => Stage::Done,
            Stage::Shrinking if elapsed >= SHRINK_TICKS => Stage::Done,
            Stage::Shrinking => Stage::Shrinking,
            _ if back.is_some() => Stage::Shrinking,
            Stage::Growing if elapsed >= GROW_TICKS => Stage::Walking,
            Stage::Walking if arrived || elapsed >= WALK_TICKS => Stage::Playing,
            stage => stage,
        };
        if next != self.stage {
            self.stage = next;
            self.since = now;
        }
        self.stage
    }
}

/// A musician's scale `t` ticks into shrinking (1 down to `TINY`).
pub fn shrink_scale(t: u64) -> f64 {
    (1.0 - t as f64 / SHRINK_TICKS as f64).max(TINY)
}

/// A musician's scale `t` ticks into growing (`TINY` up to 1).
pub fn grow_scale(t: u64) -> f64 {
    (t as f64 / GROW_TICKS as f64).clamp(TINY, 1.0)
}

/// The tick (from the hit) at which a capture's wobble `n` (from 0) starts.
pub fn wobble_start(n: u64) -> u64 {
    SHRINK_TICKS + SETTLE_TICKS + n * WOBBLE_TICKS
}

/// How far a caught ball is tipped `t` ticks after the hit, in degrees:
/// still while the band shrinks into it, then `WOBBLES` times to one side
/// and the other, then still again.
pub fn wobble(t: f32) -> f32 {
    for n in 0..WOBBLES {
        let into = t - wobble_start(n) as f32;
        if (0.0..ROCK_TICKS as f32).contains(&into) {
            let phase = into / ROCK_TICKS as f32;
            // One way, then the other, dying down: in f64, as the client's
            // other maths (the server build links against an older C library).
            let swing = (f64::from(phase) * std::f64::consts::TAU).sin() as f32;
            return ROCK_DEGREES * swing * (1.0 - 0.4 * phase);
        }
    }
    0.0
}

/// `count` points evenly along the line from `from` to `to`, both ends left
/// out: a beam of particles.
pub fn beam(from: [f64; 3], to: [f64; 3], count: usize) -> Vec<[f64; 3]> {
    (1..=count)
        .map(|i| {
            let f = i as f64 / (count + 1) as f64;
            [0, 1, 2].map(|k| from[k] + (to[k] - from[k]) * f)
        })
        .collect()
}

/// Where a ball out of its owner's inventory is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// Thrown, in the air.
    Flying,
    /// Catching a band, on the ground.
    Capturing,
    /// Its band let out.
    Released,
    /// Waiting for its owner to come back online (or the server restarted).
    Waiting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub owner: u128,
    /// None: an empty ball.
    pub fanfare: Option<Fanfare>,
    pub out: Out,
}

/// The balls out of their owners' inventories, so that none is lost: the
/// server writes it to a file whenever it changes, and after a restart every
/// ball in it waits for its owner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    next: u64,
    entries: BTreeMap<u64, Entry>,
}

impl Ledger {
    /// A ball goes out: its number in the ledger.
    pub fn add(&mut self, owner: u128, fanfare: Option<Fanfare>, out: Out) -> u64 {
        self.next += 1;
        let entry = Entry {
            owner,
            fanfare,
            out,
        };
        self.entries.insert(self.next, entry);
        self.next
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.entries.get(&id)
    }

    pub fn set(&mut self, id: u64, out: Out) {
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.out = out;
        }
    }

    /// The ball is back in an inventory (or dropped as an item).
    pub fn remove(&mut self, id: u64) -> Option<Entry> {
        self.entries.remove(&id)
    }

    /// Whether `owner` has a band out, or on its way out: one at a time.
    pub fn has_band_out(&self, owner: u128) -> bool {
        self.entries.values().any(|e| {
            e.owner == owner && e.fanfare.is_some() && matches!(e.out, Out::Flying | Out::Released)
        })
    }

    /// The balls waiting for their owners: their numbers and owners.
    pub fn waiting(&self) -> Vec<(u64, u128)> {
        self.entries
            .iter()
            .filter(|(_, e)| e.out == Out::Waiting)
            .map(|(id, e)| (*id, e.owner))
            .collect()
    }

    /// The file: a line per ball, its owner, its tune and name and its
    /// musicians (`part:outfit`), then the band's name and jackets when it
    /// has them, tab separated; `-` for an empty ball.
    pub fn to_text(&self) -> String {
        let mut text = String::from(
            "# Fanfareballs out of their owners' inventories, given back at their next login.\n",
        );
        for entry in self.entries.values() {
            text.push_str(&format!("{:032x}", entry.owner));
            match &entry.fanfare {
                None => text.push_str("\t-"),
                Some(f) => {
                    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
                    let musicians: Vec<String> = f
                        .musicians
                        .iter()
                        .map(|m| format!("{}:{}", clean(&m.part), m.outfit))
                        .collect();
                    text.push_str(&format!(
                        "\t{}\t{}\t{}",
                        clean(&f.tune),
                        clean(&f.name),
                        musicians.join(" ")
                    ));
                    if f.band.is_some() || f.jacket.is_some() {
                        let band = clean(f.band.as_deref().unwrap_or_default());
                        let jacket = f.jacket.map_or(String::new(), |j| format!("{j:06x}"));
                        text.push_str(&format!("\t{band}\t{jacket}"));
                    }
                }
            }
            text.push('\n');
        }
        text
    }

    /// The file read back: every ball in it waits for its owner. Lines that
    /// don't read are left out.
    pub fn from_text(text: &str) -> Ledger {
        let mut ledger = Ledger::default();
        for line in text.lines() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let Some(owner) = fields
                .first()
                .and_then(|o| u128::from_str_radix(o, 16).ok())
            else {
                continue;
            };
            let fanfare = match fields[1..] {
                ["-"] => None,
                [tune, name, musicians, ref own @ ..] if !tune.is_empty() && own.len() <= 2 => {
                    let own = |n: usize| own.get(n).filter(|o| !o.is_empty());
                    let musicians: Option<Vec<Musician>> = musicians
                        .split(' ')
                        .filter(|m| !m.is_empty())
                        .map(|m| {
                            let (part, outfit) = m.rsplit_once(':')?;
                            Some(Musician {
                                part: part.to_owned(),
                                outfit: outfit.parse().ok()?,
                            })
                        })
                        .collect();
                    match musicians {
                        Some(musicians) if !musicians.is_empty() => Some(Fanfare {
                            tune: tune.to_owned(),
                            name: name.to_owned(),
                            owner,
                            musicians,
                            band: own(0).map(|b| b.to_string()),
                            jacket: own(1).and_then(|j| u32::from_str_radix(j, 16).ok()),
                        }),
                        _ => continue,
                    }
                }
                _ => continue,
            };
            ledger.add(owner, fanfare, Out::Waiting);
        }
        ledger
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: u128 = 0x59ec5a3b_0000_4000_8000_0123456789ab;
    const YOU: u128 = 7;

    fn band() -> Fanfare {
        Fanfare {
            tune: "saints".into(),
            name: "Les Saints".into(),
            owner: ME,
            musicians: vec![
                Musician {
                    part: "trumpet".into(),
                    outfit: 0,
                },
                Musician {
                    part: "trumpet_2".into(),
                    outfit: 5,
                },
                Musician {
                    part: "bass_drum".into(),
                    outfit: 3,
                },
            ],
            band: None,
            jacket: None,
        }
    }

    fn meute() -> Fanfare {
        Fanfare {
            band: Some("Meute".into()),
            jacket: Some(0x1e3c96),
            ..band()
        }
    }

    #[test]
    fn a_full_ball_keeps_its_band_in_its_custom_data() {
        let band = band();
        let data = band.to_nbt();
        assert_eq!(Fanfare::from_nbt(&data), Some(band.clone()));
        assert_eq!(band.label(), "Fanfare · Les Saints · 3 musiciens");
        let meute = meute();
        assert_eq!(Fanfare::from_nbt(&meute.to_nbt()), Some(meute.clone()));
        assert_eq!(meute.label(), "Meute · Les Saints · 3 musiciens");
        let mut one = band.clone();
        one.musicians.truncate(1);
        assert_eq!(one.label(), "Fanfare · Les Saints · 1 musicien");
        // An empty ball, or data that doesn't read, holds nothing.
        assert_eq!(Fanfare::from_nbt(&Compound::new()), None);
        let mut nobody = band.clone();
        nobody.musicians.clear();
        assert_eq!(Fanfare::from_nbt(&nobody.to_nbt()), None);
        let mut broken = data.clone();
        if let Some(Tag::Compound(f)) = broken.get_mut(&"fanfare".into()) {
            f.insert("owner".into(), Tag::String("not hex".into()));
        }
        assert_eq!(Fanfare::from_nbt(&broken), None);
        // No name: the tune's id stands in.
        let mut unnamed = data;
        if let Some(Tag::Compound(f)) = unnamed.get_mut(&"fanfare".into()) {
            f.remove(&"name".into());
        }
        assert_eq!(Fanfare::from_nbt(&unnamed).unwrap().name, "saints");
    }

    #[test]
    fn the_first_ball_catches_the_next_goes_back_and_a_full_one_opens() {
        assert_eq!(landing(false, true, false), Landing::Capture);
        assert_eq!(landing(false, false, true), Landing::Return);
        assert_eq!(landing(false, false, false), Landing::Drop);
        for (free, taken) in [(true, false), (false, true), (false, false)] {
            assert_eq!(landing(true, free, taken), Landing::Release);
        }
    }

    #[test]
    fn a_band_let_out_goes_back_for_the_first_reason() {
        let fine = Watch {
            left: 3,
            owner_online: true,
            owner_here: true,
            distance: 10.0,
            ..Watch::default()
        };
        assert_eq!(back(&fine), None);
        assert_eq!(back(&Watch { left: 0, ..fine }), Some(Back::Lost));
        assert_eq!(back(&Watch { hit: true, ..fine }), Some(Back::Hit));
        let recalled = Watch {
            recalled: true,
            ..fine
        };
        assert_eq!(back(&recalled), Some(Back::Recalled));
        let gone = Watch {
            owner_online: false,
            owner_here: false,
            ..fine
        };
        assert_eq!(back(&gone), Some(Back::OwnerGone));
        let elsewhere = Watch {
            owner_here: false,
            ..fine
        };
        assert_eq!(back(&elsewhere), Some(Back::OwnerAway));
        assert_eq!(
            back(&Watch {
                distance: FAR,
                ..fine
            }),
            None
        );
        let far = Watch {
            distance: FAR + 0.5,
            ..fine
        };
        assert_eq!(back(&far), Some(Back::OwnerAway));
        assert_eq!(back(&Watch { over: true, ..fine }), Some(Back::TuneOver));
        // A hit wins over the end of the tune.
        let both = Watch {
            hit: true,
            over: true,
            ..fine
        };
        assert_eq!(back(&both), Some(Back::Hit));
        for why in [
            Back::Lost,
            Back::Hit,
            Back::Recalled,
            Back::OwnerGone,
            Back::OwnerAway,
            Back::TuneOver,
        ] {
            assert!(why.message().contains("Fanfareball"), "{why:?}");
        }
    }

    #[test]
    fn a_band_grows_walks_plays_and_shrinks_back() {
        let mut o = Outing::new(0);
        assert_eq!(o.step(GROW_TICKS - 1, true, None), Stage::Growing);
        assert_eq!(o.step(GROW_TICKS, false, None), Stage::Walking);
        assert_eq!(o.step(GROW_TICKS + 10, false, None), Stage::Walking);
        assert_eq!(o.step(GROW_TICKS + 20, true, None), Stage::Playing);
        assert_eq!(o.step(1000, true, None), Stage::Playing);
        assert_eq!(o.step(1010, true, Some(Back::TuneOver)), Stage::Shrinking);
        // Shrinking, nothing stops it.
        assert_eq!(o.step(1011, true, None), Stage::Shrinking);
        assert_eq!(o.step(1010 + SHRINK_TICKS, true, None), Stage::Done);
        assert_eq!(o.step(2000, true, Some(Back::Hit)), Stage::Done);
        // Never there: it plays where it got to.
        let mut o = Outing::new(0);
        o.step(GROW_TICKS, false, None);
        assert_eq!(o.step(GROW_TICKS + WALK_TICKS, false, None), Stage::Playing);
        // Hit while it grows: straight back in.
        let mut o = Outing::new(0);
        assert_eq!(o.step(3, false, Some(Back::Hit)), Stage::Shrinking);
    }

    #[test]
    fn they_shrink_and_grow_within_the_games_scales() {
        assert_eq!(shrink_scale(0), 1.0);
        assert!((shrink_scale(SHRINK_TICKS / 2) - 0.5).abs() < 1e-9);
        assert_eq!(shrink_scale(SHRINK_TICKS), TINY);
        assert_eq!(shrink_scale(1000), TINY);
        assert_eq!(grow_scale(0), TINY);
        assert_eq!(grow_scale(GROW_TICKS), 1.0);
        assert_eq!(grow_scale(1000), 1.0);
    }

    #[test]
    fn the_ball_wobbles_three_times_then_clicks() {
        // Still while the band shrinks into it, and between wobbles.
        assert_eq!(wobble(0.0), 0.0);
        assert_eq!(wobble((SHRINK_TICKS + SETTLE_TICKS) as f32 - 0.5), 0.0);
        // Rocking at three of the wobbles' places, none after.
        let rocking = (0..10)
            .filter(|n| wobble(wobble_start(*n) as f32 + ROCK_TICKS as f32 * 0.25) > 5.0)
            .count();
        assert_eq!(rocking as u64, WOBBLES);
        let most = (0..CLICK_TICK * 4)
            .map(|t| wobble(t as f32 / 4.0).abs())
            .fold(0.0, f32::max);
        assert!(most <= ROCK_DEGREES && most > ROCK_DEGREES / 2.0);
        // Both ways in one wobble.
        let start = wobble_start(0) as f32;
        assert!(wobble(start + ROCK_TICKS as f32 * 0.25) > 5.0);
        assert!(wobble(start + ROCK_TICKS as f32 * 0.75) < -5.0);
        // The clic comes after the last one is over.
        assert!(CLICK_TICK > wobble_start(WOBBLES - 1) + ROCK_TICKS);
        assert_eq!(wobble(CLICK_TICK as f32), 0.0);
    }

    #[test]
    fn a_beam_runs_between_its_ends() {
        let points = beam([0.0, 0.0, 0.0], [4.0, 2.0, -8.0], 3);
        assert_eq!(
            points,
            [[1.0, 0.5, -2.0], [2.0, 1.0, -4.0], [3.0, 1.5, -6.0]]
        );
        assert!(beam([0.0; 3], [1.0; 3], 0).is_empty());
    }

    #[test]
    fn one_band_out_at_a_time_and_every_ball_comes_back() {
        let mut ledger = Ledger::default();
        assert!(!ledger.has_band_out(ME));
        let empty = ledger.add(ME, None, Out::Flying);
        assert!(!ledger.has_band_out(ME), "an empty ball in the air");
        let full = ledger.add(ME, Some(band()), Out::Flying);
        assert!(ledger.has_band_out(ME) && !ledger.has_band_out(YOU));
        ledger.set(full, Out::Released);
        assert!(ledger.has_band_out(ME));
        // Gone back in while its owner was away: it waits for them.
        ledger.set(full, Out::Waiting);
        assert!(!ledger.has_band_out(ME));
        assert_eq!(ledger.waiting(), [(full, ME)]);
        let caught = ledger.add(YOU, Some(band()), Out::Capturing);
        assert!(!ledger.has_band_out(YOU), "a capture isn't a band out");
        assert_eq!(ledger.remove(full).unwrap().fanfare, Some(band()));
        assert!(ledger.waiting().is_empty());
        assert!(ledger.remove(full).is_none());
        assert!(ledger.remove(empty).is_some() && ledger.remove(caught).is_some());
        assert_eq!(ledger.to_text().lines().count(), 1, "only its heading left");
    }

    #[test]
    fn after_a_restart_every_ball_out_waits_for_its_owner() {
        let mut ledger = Ledger::default();
        let mut tabbed = band();
        tabbed.name = "Un\tnom\nbizarre".into();
        tabbed.owner = YOU;
        ledger.add(ME, Some(band()), Out::Released);
        ledger.add(ME, None, Out::Flying);
        ledger.add(YOU, Some(tabbed), Out::Capturing);
        ledger.add(ME, Some(meute()), Out::Waiting);
        let text = ledger.to_text();
        let back = Ledger::from_text(&text);
        let waiting = back.waiting();
        assert_eq!(waiting.len(), 4);
        assert_eq!(back.get(waiting[3].0).unwrap().fanfare, Some(meute()));
        let entries: Vec<&Entry> = waiting
            .iter()
            .map(|(id, _)| back.get(*id).unwrap())
            .collect();
        assert_eq!(entries[0].fanfare, Some(band()));
        assert_eq!(entries[1].fanfare, None);
        assert_eq!(entries[1].owner, ME);
        let theirs = entries[2].fanfare.as_ref().unwrap();
        assert_eq!(
            (theirs.owner, theirs.name.as_str()),
            (YOU, "Un nom bizarre")
        );
        // Read again, the same.
        assert_eq!(Ledger::from_text(&back.to_text()), back);
        // Lines that don't read are left out, the others kept.
        let messy = format!("{text}nonsense\n12\tsaints\tLes Saints\ttrumpet:x\n\n");
        assert_eq!(Ledger::from_text(&messy).waiting().len(), 4);
        assert_eq!(Ledger::from_text(""), Ledger::default());
    }
}
