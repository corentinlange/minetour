//! Playing together. A player who starts a tune near someone already
//! playing one joins them, as in Sea of Thieves: same tune, same tempo,
//! from the next bar, each instrument playing its own part.
//!
//! The server owns the sessions: the tune, the game tick its first step
//! falls on, and who plays (with the quality of their instrument). It sends
//! them to the players around, and each client plays every part itself
//! against the level's game time, which vanilla keeps in step with the
//! server's. One message per change, instead of one sound packet per note:
//! all the parts a client hears start on the same client tick, however
//! late the packets come.
use crate::instrument::{Instrument, Quality};
use crate::tunes::{self, TUNES, Tune};

/// Ticks between asking to play and the first note: time for the news to
/// reach the players around.
pub const LEAD: i64 = 6;
/// A player starting a tune this close to someone playing joins them.
pub const JOIN_DISTANCE: f64 = 16.0;
/// A player further than this from every other player of their session
/// leaves it (but the one who started it).
pub const DRIFT_DISTANCE: f64 = 32.0;
/// At most this many players in a session.
pub const MAX_MEMBERS: usize = 16;

/// One player of a session.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub entity: u32,
    pub instrument: Instrument,
    pub quality: Quality,
    /// The tick they start playing on: the first step of a bar.
    pub joined: i64,
}

/// A tune being played.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub id: u32,
    pub tune: usize,
    /// The game tick of the tune's first step.
    pub start: i64,
    pub members: Vec<Member>,
}

impl Session {
    pub fn tune(&self) -> &'static Tune {
        &TUNES[self.tune.min(TUNES.len() - 1)]
    }

    /// The tick it stops on, for a tune that doesn't loop.
    pub fn end(&self) -> Option<i64> {
        let tune = self.tune();
        (!tune.looping).then(|| self.start + i64::from(tune.ticks()))
    }

    /// The first bar's first tick at or after `tick`.
    pub fn next_bar(&self, tick: i64) -> i64 {
        let bar = i64::from(self.tune().bar_ticks());
        let since = (tick - self.start).max(0);
        self.start + (since + bar - 1) / bar * bar
    }

    /// When a player asking at `now` would start playing, if there is still
    /// a bar to play.
    pub fn join_tick(&self, now: i64) -> Option<i64> {
        let joined = self.next_bar(now + LEAD);
        let bar = i64::from(self.tune().bar_ticks());
        match self.end() {
            Some(end) if joined + bar > end => None,
            _ => Some(joined),
        }
    }

    pub fn has(&self, entity: u32) -> bool {
        self.members.iter().any(|m| m.entity == entity)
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
    let tune = session.tune();
    let part = tunes::part(session.tune, member.instrument);
    let step_ticks = i64::from(tune.ticks_per_step);
    let steps = i64::from(tune.steps());
    let mut out = Vec::new();
    let from = (after + 1).max(member.joined).max(session.start);
    let upto = session.end().map_or(upto, |end| upto.min(end - 1));
    for tick in from..=upto {
        let since = tick - session.start;
        if since % step_ticks != 0 {
            continue;
        }
        let step = since / step_ticks;
        let round = (step / steps) as u32;
        let step = (step % steps) as u32;
        let first = part.partition_point(|n| n.at < step);
        for (index, note) in part.iter().enumerate().skip(first) {
            if note.at != step {
                break;
            }
            out.push(Due {
                tick,
                round,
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
    Left(u32),
    /// The session nearby is full.
    Full,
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

    fn place(&self, entity: u32) -> Option<&Place> {
        self.places
            .iter()
            .find(|(e, _)| *e == entity)
            .map(|(_, p)| p)
    }

    /// `player` asks to play tune `tune`: with `toggle`, a player already
    /// playing stops instead. Someone playing within `JOIN_DISTANCE` is
    /// joined, whatever the tune asked; else a new session starts.
    pub fn ask(&mut self, player: &Player, tune: usize, toggle: bool, now: i64) -> Outcome {
        if let Some(id) = self.session_of(player.entity).map(|s| s.id) {
            self.leave(player.entity);
            if toggle {
                return Outcome::Left(id);
            }
        }
        let near = self.sessions.iter_mut().find(|s| {
            s.join_tick(now).is_some()
                && s.members.iter().any(|m| {
                    let place = self
                        .places
                        .iter()
                        .find(|(e, _)| *e == m.entity)
                        .map(|(_, p)| p);
                    place.is_some_and(|p| {
                        p.level == player.level && distance(p.at, player.at) <= JOIN_DISTANCE
                    })
                })
        });
        if let Some(session) = near {
            if session.members.len() >= MAX_MEMBERS {
                return Outcome::Full;
            }
            let joined = session.join_tick(now).unwrap_or(now + LEAD);
            session.members.push(Member {
                entity: player.entity,
                instrument: player.instrument,
                quality: player.quality,
                joined,
            });
            let id = session.id;
            self.set_place(player);
            return Outcome::Joined(id);
        }
        self.next_id = self.next_id.wrapping_add(1);
        let id = self.next_id;
        let start = now + LEAD;
        self.sessions.push(Session {
            id,
            tune: tune.min(TUNES.len() - 1),
            start,
            members: vec![Member {
                entity: player.entity,
                instrument: player.instrument,
                quality: player.quality,
                joined: start,
            }],
        });
        self.set_place(player);
        Outcome::Started(id)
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
    /// quality is taken. Answers the sessions that changed and those that
    /// ended (removed).
    pub fn tick(&mut self, now: i64, place: impl Fn(u32) -> Option<Place>) -> (Vec<u32>, Vec<u32>) {
        self.places = self
            .sessions
            .iter()
            .flat_map(|s| s.members.iter().map(|m| m.entity))
            .filter_map(|e| place(e).map(|p| (e, p)))
            .collect();
        let mut changed = Vec::new();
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
                        if quality != member.quality {
                            member.quality = quality;
                            changed.push(session.id);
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
                changed.push(session.id);
            }
        }
        let mut ended = Vec::new();
        self.sessions.retain(|s| {
            let over = s.members.is_empty() || s.end().is_some_and(|end| now >= end);
            if over {
                ended.push(s.id);
            }
            !over
        });
        changed.retain(|id| !ended.contains(id));
        changed.dedup();
        (changed, ended)
    }

    /// Where a member of a session stands, as last seen.
    pub fn where_is(&self, entity: u32) -> Option<(&str, [f64; 3])> {
        self.place(entity).map(|p| (p.level.as_str(), p.at))
    }
}

pub fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::Instrument::*;

    fn player(entity: u32, instrument: Instrument, x: f64) -> Player {
        Player {
            entity,
            instrument,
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

    #[test]
    fn a_player_close_by_joins_on_the_next_bar_whatever_tune_they_asked() {
        let mut band = Band::default();
        let alice = player(1, Trumpet, 0.0);
        let bob = player(2, Sousaphone, 10.0);
        assert_eq!(band.ask(&alice, MARCH, true, 100), Outcome::Started(1));
        let session = band.session_of(1).unwrap().clone();
        assert_eq!(session.start, 100 + LEAD);
        // Bob asks for another tune 50 ticks later: he joins the march.
        assert_eq!(band.ask(&bob, 0, true, 150), Outcome::Joined(1));
        let session = band.session_of(2).unwrap();
        assert_eq!(session.tune, MARCH);
        let bob_joined = session.members[1].joined;
        let bar = i64::from(session.tune().bar_ticks());
        assert_eq!((bob_joined - session.start) % bar, 0);
        assert!(bob_joined >= 150 + LEAD && bob_joined < 150 + LEAD + bar);
        // Far away, Carol starts her own.
        let carol = player(3, AltoSax, 100.0);
        assert_eq!(band.ask(&carol, 0, true, 150), Outcome::Started(2));
        // Asking again stops.
        assert_eq!(band.ask(&alice, MARCH, true, 200), Outcome::Left(1));
        assert!(band.session_of(1).is_none() && band.session_of(2).is_some());
    }

    #[test]
    fn everyone_plays_their_own_part_on_the_same_ticks() {
        let mut band = Band::default();
        let players = [player(1, Trumpet, 0.0), player(2, SnareDrum, 3.0)];
        band.ask(&players[0], MARCH, true, 0);
        band.ask(&players[1], MARCH, true, 40);
        let session = band.session_of(1).unwrap().clone();
        let tune = session.tune();
        let (trumpet, snare) = (&session.members[0], &session.members[1]);
        let all_trumpet = due(
            &session,
            trumpet,
            -1,
            session.start + i64::from(tune.ticks()) - 1,
        );
        assert_eq!(all_trumpet.len(), tunes::part(MARCH, Trumpet).len());
        assert_eq!(all_trumpet[0].tick, session.start);
        // The snare starts on a bar, on its part's first note of that bar.
        let first = due(&session, snare, -1, snare.joined + 10)[0];
        assert_eq!(first.tick, snare.joined);
        let bar_step = ((snare.joined - session.start) / i64::from(tune.ticks_per_step)) as u32;
        assert_eq!(first.note.at, bar_step);
        // Asked tick by tick or all at once, the same notes.
        let mut by_tick = Vec::new();
        for t in 0..400 {
            by_tick.extend(due(&session, snare, t - 1, t));
        }
        assert_eq!(by_tick, due(&session, snare, -1, 399));
        // Every note falls on a step of the tune.
        for d in &by_tick {
            assert_eq!((d.tick - session.start) % i64::from(tune.ticks_per_step), 0);
        }
        // Looping: the second time round starts one tune later.
        let late = due(
            &session,
            trumpet,
            session.start + i64::from(tune.ticks()) - 1,
            session.start + i64::from(tune.ticks()),
        );
        assert_eq!(late[0].round, 1);
        assert_eq!(late[0].index, 0);
    }

    #[test]
    fn a_call_ends_and_no_one_joins_its_last_bar() {
        let mut band = Band::default();
        let a = player(1, Trumpet, 0.0);
        band.ask(&a, 1, true, 0);
        let session = band.session_of(1).unwrap().clone();
        let end = session.end().unwrap();
        assert!(due(&session, &session.members[0], end - 1, end + 100).is_empty());
        let b = player(2, Trombone, 2.0);
        // Too late to join: B starts a call of their own.
        assert!(matches!(
            band.ask(&b, 1, true, end - 10),
            Outcome::Started(_)
        ));
        let players = [a, b];
        let (_, ended) = band.tick(end, place_of(&players));
        assert!(ended.contains(&session.id));
    }

    #[test]
    fn players_leave_when_they_put_it_away_or_walk_off() {
        let mut band = Band::default();
        let mut players = vec![
            player(1, Trumpet, 0.0),
            player(2, Euphonium, 5.0),
            player(3, BassDrum, 8.0),
        ];
        band.ask(&players[0], MARCH, true, 0);
        band.ask(&players[1], MARCH, true, 1);
        band.ask(&players[2], MARCH, true, 2);
        assert_eq!(band.session_of(1).unwrap().members.len(), 3);
        // The euphonium takes out a trumpet instead: they stop.
        players[1].instrument = Trumpet;
        let (changed, ended) = band.tick(10, place_of(&players));
        assert_eq!((changed, ended), (vec![1], vec![]));
        assert!(band.session_of(2).is_none());
        // The drummer walks 100 blocks away.
        players[2].at[0] = 100.0;
        band.tick(11, place_of(&players));
        assert_eq!(band.session_of(1).unwrap().members.len(), 1);
        // Alone, the trumpet keeps playing; gone, the session ends.
        let (_, ended) = band.tick(12, |_| None);
        assert_eq!(ended, vec![1]);
        assert!(band.sessions.is_empty());
    }
}
