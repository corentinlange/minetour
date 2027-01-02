//! Playing together. A player who starts a tune near someone already
//! playing one joins them, as in Sea of Thieves: same tune, same tempo,
//! from the next bar, each instrument playing its own part. When a tune has
//! several parts for an instrument (`trumpet`, `trumpet_2`), its players
//! take them in turn: the first the part 1, the next the part 2, then the
//! part with the fewest players.
//!
//! The server owns the sessions: the tune, the game tick its first step
//! falls on, and who plays (with the quality of their instrument). It sends
//! them to the players around, and each client plays every part itself
//! against the level's game time, which vanilla keeps in step with the
//! server's. One message per change, instead of one sound packet per note:
//! all the parts a client hears start on the same client tick, however
//! late the packets come.
use crate::instrument::{Instrument, Quality};
use crate::repertoire::Progress;
use crate::teuf;
use crate::tunes::{self, Tune};
use std::sync::Arc;

/// Ticks between asking to play and the first note: time for the news to
/// reach the players around.
pub const LEAD: i64 = 6;
/// A player starting a tune this close to someone playing joins them.
pub const JOIN_DISTANCE: f64 = 16.0;
/// A player further than this from every other player of their session
/// leaves it (but the one who started it).
pub const DRIFT_DISTANCE: f64 = 32.0;
/// At most this many players in a session.
pub const MAX_MEMBERS: usize = 32;
/// Someone reading a tune gets better by steps of this, in percent.
const READ_STEP: u8 = 5;

/// One player of a session.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub entity: u32,
    pub instrument: Instrument,
    /// Which of the instrument's parts they play: 0 for its first.
    pub voice: u8,
    /// How their part sounds: their instrument's quality, with the wrong
    /// notes of reading when they do.
    pub quality: Quality,
    /// The tick they start playing on: the first step of a bar.
    pub joined: i64,
    /// They don't know the tune yet and read it: how far they are, in
    /// percent, by steps of `READ_STEP`.
    pub reading: Option<u8>,
}

/// A tune being played.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub id: u32,
    /// The tune's number, the same on the server and its clients.
    pub tune: usize,
    pub music: Arc<Tune>,
    /// The game tick of the tune's first step.
    pub start: i64,
    pub members: Vec<Member>,
    /// How hot the band is, from 0 and with no top (`teuf`).
    pub teuf: f64,
    /// As much of it as its players deserve, without what they brought from
    /// the tune before.
    pub earned: f64,
    /// The tick until which it doesn't fall.
    pub held: i64,
}

impl Session {
    pub fn tune(&self) -> &Tune {
        &self.music
    }

    fn length(&self) -> i64 {
        i64::from(self.music.ticks()).max(1)
    }

    /// A bar's length, on average, in ticks.
    pub fn bar_ticks(&self) -> i64 {
        (self.length() / self.music.bars.len().max(1) as i64).max(1)
    }

    /// The tick it stops on, for a tune that doesn't loop.
    pub fn end(&self) -> Option<i64> {
        (!self.music.looping).then(|| self.start + self.length())
    }

    /// The first bar's first tick at or after `tick`.
    pub fn next_bar(&self, tick: i64) -> i64 {
        let length = self.length();
        let since = (tick - self.start).max(0);
        let (round, offset) = if self.music.looping {
            (since / length, since % length)
        } else {
            (0, since.min(length))
        };
        let bars = &self.music.bars;
        let bar = bars.partition_point(|t| i64::from(*t) < offset);
        let at = bars.get(bar).map_or(length, |t| i64::from(*t));
        self.start + round * length + at
    }

    /// When a player asking at `now` would start playing, if there is still
    /// a bar to play.
    pub fn join_tick(&self, now: i64) -> Option<i64> {
        let joined = self.next_bar(now + LEAD);
        match self.end() {
            Some(end) if joined >= end => None,
            _ => Some(joined),
        }
    }

    pub fn has(&self, entity: u32) -> bool {
        self.members.iter().any(|m| m.entity == entity)
    }

    /// The length of the bar that ends at `now`, for a player who joined at
    /// `joined`, when they played all of it.
    fn bar_ends(&self, now: i64, joined: i64) -> Option<u32> {
        let since = now - self.start;
        if since <= 0 {
            return None;
        }
        let length = self.length();
        let offset = match since % length {
            0 if self.music.looping => length,
            o if self.music.looping => o,
            _ => since,
        };
        let bars = &self.music.bars;
        let n = bars[1..]
            .binary_search(&(offset.min(i64::from(u32::MAX)) as u32))
            .ok()?;
        (now - offset + i64::from(bars[n]) >= joined).then(|| bars[n + 1] - bars[n])
    }
}

/// A note of a member's part that starts on a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Due {
    pub tick: i64,
    /// How many times the tune went round before it.
    pub round: u32,
    /// Its number in the part.
    pub index: usize,
    pub note: tunes::Note,
}

/// The notes of `member`'s part in `session` that start after tick `after`
/// and up to `upto`, in order.
pub fn due(session: &Session, member: &Member, after: i64, upto: i64) -> Vec<Due> {
    let part = session.tune().part(member.instrument, member.voice);
    let length = session.length();
    let from = (after + 1).max(member.joined).max(session.start);
    let upto = session.end().map_or(upto, |end| upto.min(end - 1));
    let mut out = Vec::new();
    if from > upto || part.is_empty() {
        return out;
    }
    let first = (from - session.start) / length;
    let last = (upto - session.start) / length;
    for round in first..=last {
        let base = session.start + round * length;
        let low = from - base;
        let high = (upto - base).min(length - 1);
        let skip = part.partition_point(|n| i64::from(n.at) < low);
        for (index, note) in part.iter().enumerate().skip(skip) {
            if i64::from(note.at) > high {
                break;
            }
            out.push(Due {
                tick: base + i64::from(note.at),
                round: round as u32,
                index,
                note: *note,
            });
        }
    }
    out
}

/// A player asking to play a tune, as the server sees them.
#[derive(Clone, Debug)]
pub struct Player {
    pub entity: u32,
    pub instrument: Instrument,
    /// The part they ask for (other mods' people may); None takes the next
    /// one free.
    pub voice: Option<u8>,
    pub quality: Quality,
    pub level: String,
    pub at: [f64; 3],
}

/// Where a player is, for the server's sessions.
#[derive(Clone, Debug)]
pub struct Place {
    pub level: String,
    pub at: [f64; 3],
    /// What they hold now, if it is a playable instrument.
    pub holding: Option<(Instrument, Quality)>,
}

/// What came of a player's ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Started(u32),
    Joined(u32),
    /// Joined, reading a tune they don't know.
    Reading(u32),
    Left(u32),
    /// The session nearby is full.
    Full,
    /// They don't know the tune they asked to start.
    Unknown,
    /// They don't know the tune nearby, and reading isn't allowed.
    CantRead,
}

/// What changed in a tick.
#[derive(Debug, Default, PartialEq)]
pub struct Ticked {
    /// The sessions that changed (players, qualities).
    pub changed: Vec<u32>,
    /// The sessions that ended, now gone.
    pub ended: Vec<u32>,
    /// A bar read in full, by player entity, of tune number `.1`, and the
    /// ticks it counts for.
    pub read: Vec<(u32, usize, u32)>,
}

/// Every session of the server.
#[derive(Default)]
pub struct Band {
    pub sessions: Vec<Session>,
    next_id: u32,
    /// Where the players of the sessions were at the last tick.
    places: Vec<(u32, Place)>,
}

impl Band {
    /// The session `entity` plays in.
    pub fn session_of(&self, entity: u32) -> Option<&Session> {
        self.sessions.iter().find(|s| s.has(entity))
    }

    pub fn session_mut(&mut self, id: u32) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    fn place(&self, entity: u32) -> Option<&Place> {
        self.places
            .iter()
            .find(|(e, _)| *e == entity)
            .map(|(_, p)| p)
    }

    /// The session someone at `at` would join at `now`, if any.
    pub fn near(&self, level: &str, at: [f64; 3], now: i64) -> Option<&Session> {
        self.sessions.iter().find(|s| {
            s.join_tick(now).is_some()
                && s.members.iter().any(|m| {
                    self.place(m.entity)
                        .is_some_and(|p| p.level == level && distance(p.at, at) <= JOIN_DISTANCE)
                })
        })
    }

    /// `player` asks to play tune number `tune`: with `toggle`, a player
    /// already playing stops instead. Someone playing within
    /// `JOIN_DISTANCE` is joined, whatever the tune asked: reading it when
    /// `knows` says they don't yet, if `reading` allows; else a new
    /// session starts, of a tune they know.
    #[allow(clippy::too_many_arguments)]
    pub fn ask(
        &mut self,
        player: &Player,
        tune: (usize, Arc<Tune>),
        toggle: bool,
        now: i64,
        knows: impl Fn(&Tune) -> Progress,
        reading: bool,
    ) -> Outcome {
        if let Some(id) = self.session_of(player.entity).map(|s| s.id) {
            self.leave(player.entity);
            if toggle {
                return Outcome::Left(id);
            }
        }
        if let Some(id) = self.near(&player.level, player.at, now).map(|s| s.id) {
            let Some(session) = self.session_mut(id) else {
                return Outcome::Full;
            };
            if session.members.len() >= MAX_MEMBERS {
                return Outcome::Full;
            }
            let reads = reading_step(knows(session.tune()));
            if reads.is_some() && !reading {
                return Outcome::CantRead;
            }
            let joined = session.join_tick(now).unwrap_or(now + LEAD);
            let voice = free_voice(session.tune(), player.instrument, &session.members);
            session.members.push(Member {
                entity: player.entity,
                instrument: player.instrument,
                voice,
                quality: played(player.quality, reads),
                joined,
                reading: reads,
            });
            self.set_place(player);
            return if reads.is_some() {
                Outcome::Reading(id)
            } else {
                Outcome::Joined(id)
            };
        }
        if knows(&tune.1) != Progress::Known {
            return Outcome::Unknown;
        }
        Outcome::Started(self.start(tune, std::slice::from_ref(player), now))
    }

    /// `players` start tune `tune` together, at `now + LEAD`: a session of
    /// their own (other mods' people, the first one staying however far the
    /// others go), which anyone nearby may join as any other.
    pub fn start(&mut self, tune: (usize, Arc<Tune>), players: &[Player], now: i64) -> u32 {
        self.next_id = self.next_id.wrapping_add(1);
        let id = self.next_id;
        let start = now + LEAD;
        let mut members: Vec<Member> = Vec::new();
        for p in players {
            let voice = p
                .voice
                .unwrap_or_else(|| free_voice(&tune.1, p.instrument, &members));
            members.push(Member {
                entity: p.entity,
                instrument: p.instrument,
                voice,
                quality: p.quality,
                joined: start,
                reading: None,
            });
        }
        self.sessions.push(Session {
            id,
            tune: tune.0,
            music: tune.1,
            start,
            members,
            teuf: 0.0,
            earned: 0.0,
            held: 0,
        });
        for player in players {
            self.set_place(player);
        }
        id
    }

    /// Ends session `id` at once, whoever plays in it; true when it was
    /// playing.
    pub fn stop(&mut self, id: u32) -> bool {
        let before = self.sessions.len();
        self.sessions.retain(|s| s.id != id);
        self.sessions.len() != before
    }

    /// `entity`, who reads their session's tune, is this far with it: their
    /// next notes sound like it.
    pub fn progressed(&mut self, entity: u32, progress: Progress) {
        let mut members = self.sessions.iter_mut().flat_map(|s| &mut s.members);
        if let Some(member) = members.find(|m| m.entity == entity) {
            member.reading = reading_step(progress);
        }
    }

    /// Someone starts or joins session `id` with the `teuf` of the tune they
    /// just played.
    pub fn brought(&mut self, id: u32, teuf: f64, now: i64) {
        let Some(session) = self.session_mut(id) else {
            return;
        };
        if teuf > session.teuf {
            session.teuf = teuf;
            if now <= session.start {
                session.held = now + teuf::HOLD;
            }
        }
    }

    /// Once a second: each session's teuf, a little closer to what its
    /// players make of it (`musician`), its dancers and the fireworks.
    pub fn warm_up(
        &mut self,
        now: i64,
        musician: impl Fn(&Session, &Member) -> teuf::Musician,
        dancers: impl Fn(&Session) -> usize,
        fireworks: impl Fn(&Session) -> usize,
    ) {
        for session in &mut self.sessions {
            let playing: Vec<teuf::Musician> = session
                .members
                .iter()
                .filter(|m| m.joined <= now)
                .map(|m| musician(session, m))
                .collect();
            let target = teuf::target(&playing, dancers(session), fireworks(session));
            let teuf = teuf::eased(session.teuf, target);
            if teuf > session.teuf || now >= session.held {
                session.teuf = teuf;
            }
            session.earned = session.teuf.min(target);
        }
    }

    fn set_place(&mut self, player: &Player) {
        self.places.retain(|(e, _)| *e != player.entity);
        let place = Place {
            level: player.level.clone(),
            at: player.at,
            holding: Some((player.instrument, player.quality)),
        };
        self.places.push((player.entity, place));
    }

    /// `entity` stops playing; true when they were.
    pub fn leave(&mut self, entity: u32) -> bool {
        let mut left = false;
        for session in &mut self.sessions {
            let before = session.members.len();
            session.members.retain(|m| m.entity != entity);
            left |= session.members.len() != before;
        }
        left
    }

    /// Once a tick: where everyone playing is now (`place` answers None for
    /// a player who left the game or died). Players who put their
    /// instrument away, changed level or wandered away leave; a new
    /// quality is taken. The bars read in full are counted.
    pub fn tick(&mut self, now: i64, place: impl Fn(u32) -> Option<Place>) -> Ticked {
        self.places = self
            .sessions
            .iter()
            .flat_map(|s| s.members.iter().map(|m| m.entity))
            .filter_map(|e| place(e).map(|p| (e, p)))
            .collect();
        let mut out = Ticked::default();
        for session in &mut self.sessions {
            let mut gone = Vec::new();
            for member in &mut session.members {
                let Some(here) = self
                    .places
                    .iter()
                    .find(|(e, _)| *e == member.entity)
                    .map(|(_, p)| p)
                else {
                    gone.push(member.entity);
                    continue;
                };
                match here.holding {
                    Some((instrument, quality)) if instrument == member.instrument => {
                        let quality = played(quality, member.reading);
                        if quality != member.quality {
                            member.quality = quality;
                            out.changed.push(session.id);
                        }
                    }
                    _ => gone.push(member.entity),
                }
            }
            if session.members.len() > 1 {
                // The one who started stays; the others leave when they
                // wander off from everybody.
                for member in &session.members[1..] {
                    let Some(here) = self
                        .places
                        .iter()
                        .find(|(e, _)| *e == member.entity)
                        .map(|(_, p)| p)
                    else {
                        continue;
                    };
                    let close = session.members.iter().any(|other| {
                        other.entity != member.entity
                            && self.places.iter().any(|(e, p)| {
                                *e == other.entity
                                    && p.level == here.level
                                    && distance(p.at, here.at) <= DRIFT_DISTANCE
                            })
                    });
                    if !close {
                        gone.push(member.entity);
                    }
                }
            }
            if !gone.is_empty() {
                session.members.retain(|m| !gone.contains(&m.entity));
                out.changed.push(session.id);
            }
            let know = session.members.iter().filter(|m| m.reading.is_none());
            let know = know.count() as u32;
            for member in session.members.iter().filter(|m| m.reading.is_some()) {
                if let Some(ticks) = session.bar_ends(now, member.joined) {
                    let ticks = taught(ticks, know);
                    out.read.push((member.entity, session.tune, ticks));
                }
            }
        }
        let ended = &mut out.ended;
        self.sessions.retain(|s| {
            let over = s.members.is_empty() || s.end().is_some_and(|end| now >= end);
            if over {
                ended.push(s.id);
            }
            !over
        });
        out.changed.retain(|id| !out.ended.contains(id));
        out.changed.dedup();
        out
    }

    /// Where a member of a session stands, as last seen.
    pub fn where_is(&self, entity: u32) -> Option<(&str, [f64; 3])> {
        self.place(entity).map(|p| (p.level.as_str(), p.at))
    }
}

/// The part a newcomer on `instrument` takes beside `members`: among the
/// instrument's parts that play, the first with the fewest players on it.
pub fn free_voice(tune: &Tune, instrument: Instrument, members: &[Member]) -> u8 {
    (0..tune.voices(instrument))
        .filter(|v| !tune.part(instrument, *v).is_empty())
        .min_by_key(|v| {
            members
                .iter()
                .filter(|m| m.instrument == instrument && m.voice == *v)
                .count()
        })
        .unwrap_or(0)
}

/// How a member's part sounds: worse while they read it.
fn played(quality: Quality, reading: Option<u8>) -> Quality {
    reading.map_or(quality, |percent| quality.reading(percent))
}

fn reading_step(progress: Progress) -> Option<u8> {
    match progress {
        Progress::Known => None,
        Progress::Reading(percent) => Some(percent - percent % READ_STEP),
    }
}

/// What `ticks` of reading count for among `know` players who know the tune:
/// a tenth more for each, half as much again at most.
fn taught(ticks: u32, know: u32) -> u32 {
    ticks + ticks * know.min(5) / 10
}

pub fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::Instrument::*;
    use crate::tunes::Tunes;

    fn player(entity: u32, instrument: Instrument, x: f64) -> Player {
        Player {
            entity,
            instrument,
            voice: None,
            quality: Quality::best(),
            level: "minecraft:overworld".into(),
            at: [x, 64.0, 0.0],
        }
    }

    fn place_of(players: &[Player]) -> impl Fn(u32) -> Option<Place> + '_ {
        |entity| {
            players.iter().find(|p| p.entity == entity).map(|p| Place {
                level: p.level.clone(),
                at: p.at,
                holding: Some((p.instrument, p.quality)),
            })
        }
    }

    const MARCH: usize = 2;

    fn tune(n: usize) -> (usize, Arc<Tune>) {
        (n, Tunes::default().get(n).unwrap().clone())
    }

    /// Asks as someone who knows every tune.
    fn ask(band: &mut Band, p: &Player, n: usize, now: i64) -> Outcome {
        band.ask(p, tune(n), true, now, |_| Progress::Known, true)
    }

    #[test]
    fn a_player_close_by_joins_on_the_next_bar_whatever_tune_they_asked() {
        let mut band = Band::default();
        let alice = player(1, Trumpet, 0.0);
        let bob = player(2, Sousaphone, 10.0);
        assert_eq!(ask(&mut band, &alice, MARCH, 100), Outcome::Started(1));
        let session = band.session_of(1).unwrap().clone();
        assert_eq!(session.start, 100 + LEAD);
        // Bob asks for another tune 50 ticks later: he joins the march.
        assert_eq!(ask(&mut band, &bob, 0, 150), Outcome::Joined(1));
        let session = band.session_of(2).unwrap();
        assert_eq!(session.tune, MARCH);
        let bob_joined = session.members[1].joined;
        let bar = i64::from(session.tune().bars[1]);
        assert_eq!((bob_joined - session.start) % bar, 0);
        assert!(bob_joined >= 150 + LEAD && bob_joined < 150 + LEAD + bar);
        // Far away, Carol starts her own.
        let carol = player(3, AltoSax, 100.0);
        assert_eq!(ask(&mut band, &carol, 0, 150), Outcome::Started(2));
        // Asking again stops.
        assert_eq!(ask(&mut band, &alice, MARCH, 200), Outcome::Left(1));
        assert!(band.session_of(1).is_none() && band.session_of(2).is_some());
    }

    #[test]
    fn a_tune_not_known_is_read_or_refused() {
        let mut band = Band::default();
        let alice = player(1, Trumpet, 0.0);
        let bob = player(2, Trombone, 4.0);
        let knows_none = |_: &Tune| Progress::Reading(0);
        assert_eq!(
            band.ask(&alice, tune(MARCH), true, 0, knows_none, true),
            Outcome::Unknown
        );
        ask(&mut band, &alice, MARCH, 0);
        assert_eq!(
            band.ask(&bob, tune(0), true, 10, knows_none, false),
            Outcome::CantRead
        );
        assert_eq!(
            band.ask(&bob, tune(0), true, 10, knows_none, true),
            Outcome::Reading(1)
        );
        let session = band.session_of(2).unwrap().clone();
        let reader = &session.members[1];
        assert_eq!(reader.reading, Some(0));
        assert!(reader.quality.wrong > Quality::best().wrong + 0.2);
        // Each bar played in full counts, a tenth more with one who knows it;
        // the first one is only partly heard.
        let players = [alice, bob];
        let bar = i64::from(session.tune().bars[1]);
        let mut read = 0;
        for now in 1..(session.start + 3 * bar + 1) {
            read += band
                .tick(now, place_of(&players))
                .read
                .iter()
                .filter(|(e, t, ticks)| {
                    *e == 2 && *t == MARCH && i64::from(*ticks) == bar + bar / 10
                })
                .count();
        }
        let whole_bars = (session.start + 3 * bar - reader.joined) / bar;
        assert_eq!(read as i64, whole_bars);
        // Fewer wrong notes as it goes, and the instrument's own once learned.
        let mut now = session.start + 3 * bar;
        let mut wrong = reader.quality.wrong;
        for progress in [
            Progress::Reading(48),
            Progress::Reading(99),
            Progress::Known,
        ] {
            band.progressed(2, progress);
            now += 1;
            assert_eq!(band.tick(now, place_of(&players)).changed, [1]);
            let quality = band.session_of(2).unwrap().members[1].quality;
            assert!(quality.wrong < wrong);
            wrong = quality.wrong;
        }
        assert_eq!(wrong, Quality::best().wrong);
    }

    #[test]
    fn one_learns_faster_among_those_who_know() {
        let all = [0, 1, 2, 4, 5, 20].map(|know| taught(40, know));
        assert_eq!(all, [40, 44, 48, 56, 60, 60]);
    }

    #[test]
    fn everyone_plays_their_own_part_on_the_same_ticks() {
        let mut band = Band::default();
        let players = [player(1, Trumpet, 0.0), player(2, SnareDrum, 3.0)];
        ask(&mut band, &players[0], MARCH, 0);
        ask(&mut band, &players[1], MARCH, 40);
        let session = band.session_of(1).unwrap().clone();
        let length = i64::from(session.tune().ticks());
        let (trumpet, snare) = (&session.members[0], &session.members[1]);
        let all_trumpet = due(&session, trumpet, -1, session.start + length - 1);
        assert_eq!(all_trumpet.len(), session.tune().part(Trumpet, 0).len());
        assert_eq!(all_trumpet[0].tick, session.start);
        // The snare starts on a bar, on its part's first note of that bar.
        let first = due(&session, snare, -1, snare.joined + 10)[0];
        assert_eq!(first.tick, snare.joined);
        assert!(session.tune().bars.contains(&first.note.at));
        // Asked tick by tick or all at once, the same notes.
        let mut by_tick = Vec::new();
        for t in 0..400 {
            by_tick.extend(due(&session, snare, t - 1, t));
        }
        assert_eq!(by_tick, due(&session, snare, -1, 399));
        // Looping: the second time round starts one tune later.
        let late = due(
            &session,
            trumpet,
            session.start + length - 1,
            session.start + length,
        );
        assert_eq!(late[0].round, 1);
        assert_eq!(late[0].index, 0);
        assert_eq!(
            session.next_bar(session.start + length - 3),
            session.start + length
        );
    }

    #[test]
    fn a_call_ends_and_no_one_joins_its_last_bar() {
        let mut band = Band::default();
        let a = player(1, Trumpet, 0.0);
        ask(&mut band, &a, 1, 0);
        let session = band.session_of(1).unwrap().clone();
        let end = session.end().unwrap();
        assert!(due(&session, &session.members[0], end - 1, end + 100).is_empty());
        let b = player(2, Trombone, 2.0);
        // Too late to join: B starts a call of their own.
        assert!(matches!(
            ask(&mut band, &b, 1, end - 10),
            Outcome::Started(_)
        ));
        let players = [a, b];
        let ticked = band.tick(end, place_of(&players));
        assert!(ticked.ended.contains(&session.id));
    }

    #[test]
    fn players_leave_when_they_put_it_away_or_walk_off() {
        let mut band = Band::default();
        let mut players = vec![
            player(1, Trumpet, 0.0),
            player(2, Euphonium, 5.0),
            player(3, BassDrum, 8.0),
        ];
        ask(&mut band, &players[0], MARCH, 0);
        ask(&mut band, &players[1], MARCH, 1);
        ask(&mut band, &players[2], MARCH, 2);
        assert_eq!(band.session_of(1).unwrap().members.len(), 3);
        // The euphonium takes out a trumpet instead: they stop.
        players[1].instrument = Trumpet;
        let ticked = band.tick(10, place_of(&players));
        assert_eq!((ticked.changed, ticked.ended), (vec![1], vec![]));
        assert!(band.session_of(2).is_none());
        // The drummer walks 100 blocks away.
        players[2].at[0] = 100.0;
        band.tick(11, place_of(&players));
        assert_eq!(band.session_of(1).unwrap().members.len(), 1);
        // Alone, the trumpet keeps playing; gone, the session ends.
        let ticked = band.tick(12, |_| None);
        assert_eq!(ticked.ended, vec![1]);
        assert!(band.sessions.is_empty());
    }

    #[test]
    fn other_mods_people_play_together_and_stop_at_once() {
        let mut band = Band::default();
        let people = [
            player(101, Trumpet, 0.0),
            player(102, Sousaphone, 1.5),
            player(103, SnareDrum, 3.0),
        ];
        let id = band.start(tune(MARCH), &people, 100);
        let session = band.session_of(103).unwrap().clone();
        assert_eq!(session.start, 100 + LEAD);
        assert!(session.members.iter().all(|m| m.joined == session.start));
        // Each plays its own part from the first note.
        for member in &session.members {
            let notes = due(&session, member, -1, session.start + 400);
            assert_eq!(notes[0].index, 0);
        }
        // A player close by joins them, reading a tune they don't know.
        let mut everyone = people.to_vec();
        everyone.push(player(1, Trombone, 6.0));
        let knows_none = |_: &Tune| Progress::Reading(0);
        let outcome = band.ask(&everyone[3], tune(0), true, 150, knows_none, true);
        assert_eq!(outcome, Outcome::Reading(id));
        assert!(band.tick(160, place_of(&everyone)).ended.is_empty());
        assert_eq!(band.session_of(1).unwrap().members.len(), 4);
        // Stopped, it is over for everyone in it at once.
        assert!(band.stop(id));
        assert!(band.sessions.is_empty() && band.session_of(1).is_none());
        assert!(
            band.near("minecraft:overworld", [0.0, 64.0, 0.0], 170)
                .is_none()
        );
        assert!(!band.stop(id));
    }

    /// A tune with two trumpet parts and one trombone part.
    fn two_trumpets() -> (usize, Arc<Tune>) {
        let text = "format = 1\nid = \"duo\"\nname = \"Duo\"\nlooping = true\n\
                    tempo = [[1, 150]]\nmeter = [[1, 16]]\n[parts]\n\
                    trumpet = \"| C5:16 |\"\ntrumpet_2 = \"| E4:16 |\"\n\
                    trombone = \"| C3:16 |\"\n";
        (9, Arc::new(crate::tunefile::read(text).unwrap()))
    }

    #[test]
    fn players_of_one_instrument_take_its_parts_in_turn() {
        let mut band = Band::default();
        let players: Vec<Player> = (1..=4)
            .map(|n| player(n, if n == 4 { Trombone } else { Trumpet }, f64::from(n)))
            .collect();
        for (n, p) in players.iter().enumerate() {
            band.ask(p, two_trumpets(), true, n as i64, |_| Progress::Known, true);
        }
        let session = band.session_of(1).unwrap().clone();
        let voices: Vec<u8> = session.members.iter().map(|m| m.voice).collect();
        // Part 1, part 2, then part 1 again; the trombone its only one.
        assert_eq!(voices, [0, 1, 0, 0]);
        let second = due(&session, &session.members[1], -1, session.start + 40);
        assert_eq!(second[0].note.sound, crate::instrument::Sound::Note(64));
        // The first one leaves: one player on each part, a newcomer takes the first.
        band.leave(1);
        band.ask(
            &player(5, Trumpet, 2.0),
            two_trumpets(),
            true,
            50,
            |_| Progress::Known,
            true,
        );
        let session = band.session_of(5).unwrap();
        assert_eq!(session.members.last().unwrap().voice, 0);
        // A tune with one part for the instrument: everyone on it.
        let mut march = Band::default();
        ask(&mut march, &players[0], MARCH, 0);
        ask(&mut march, &players[1], MARCH, 1);
        assert!(
            march
                .session_of(2)
                .unwrap()
                .members
                .iter()
                .all(|m| m.voice == 0)
        );
    }

    #[test]
    fn other_mods_people_may_choose_their_part() {
        let mut band = Band::default();
        let mut people = vec![player(101, Trumpet, 0.0), player(102, Trumpet, 1.0)];
        people[0].voice = Some(1);
        band.start(two_trumpets(), &people, 0);
        let voices: Vec<u8> = band.sessions[0].members.iter().map(|m| m.voice).collect();
        // The second takes the part left with the fewest: the first.
        assert_eq!(voices, [1, 0]);
    }

    #[test]
    fn the_teuf_warms_up_with_the_players() {
        let mut band = Band::default();
        let players: Vec<Player> = (0..4).map(|n| player(n, Trumpet, f64::from(n))).collect();
        for p in &players {
            ask(&mut band, p, MARCH, 0);
        }
        let perfect = |_: &Session, m: &Member| teuf::Musician {
            accuracy: 1.0,
            drunk: 0,
            tier: m.quality.tier,
            others: 0,
        };
        for second in 1..60 {
            band.warm_up(second * 20, perfect, |_| 0, |_| 0);
        }
        // Four perfect musicians with the best trumpets: 10 × 4 × 1.4 × 1.05.
        let teuf = band.session_of(0).unwrap().teuf;
        assert!((58.3..=58.8).contains(&teuf), "{teuf}");
    }

    #[test]
    fn the_teuf_brought_lasts_a_moment_and_makes_no_record() {
        let mut band = Band::default();
        let p = player(0, Trumpet, 0.0);
        ask(&mut band, &p, MARCH, 0);
        let id = band.session_of(0).unwrap().id;
        band.brought(id, 200.0, 0);
        band.brought(id, 100.0, 0);
        let alone = |_: &Session, m: &Member| teuf::Musician {
            accuracy: 1.0,
            drunk: 0,
            tier: m.quality.tier,
            others: 0,
        };
        let mut teufs = Vec::new();
        for second in 1..40 {
            band.warm_up(second * 20, alone, |_| 0, |_| 0);
            let session = band.session_of(0).unwrap();
            assert!(session.earned < 12.0);
            teufs.push(session.teuf);
        }
        assert_eq!(teufs[8], 200.0);
        assert!(teufs[9] < 200.0);
        assert!(teufs[38] < 15.0);
    }

    #[test]
    fn a_chord_is_due_all_at_once() {
        let text = "format = 1\nid = \"a\"\nname = \"A\"\nlooping = false\n\
                    tempo = [[1, 150]]\nmeter = [[1, 16]]\n[parts]\n\
                    marimba = \"| [C5 E5 G5]:8 C6:8 |\"\n";
        let music = Arc::new(crate::tunefile::read(text).unwrap());
        let member = Member {
            entity: 1,
            instrument: Marimba,
            voice: 0,
            quality: Quality::best(),
            joined: 100,
            reading: None,
        };
        let session = Session {
            id: 1,
            tune: 5,
            music,
            start: 100,
            members: vec![member.clone()],
            teuf: 0.0,
            earned: 0.0,
            held: 0,
        };
        let chord = due(&session, &member, 99, 100);
        let ticks: Vec<_> = chord.iter().map(|d| (d.tick, d.index)).collect();
        assert_eq!(ticks, [(100, 0), (100, 1), (100, 2)]);
        assert_eq!(due(&session, &member, 100, 116).len(), 1);
    }
}
