//! The server's half: who knows which dance, and who dances with whom.
use crate::gestures::{GESTURES, QUICK_DAB};
use crate::known::Known;
use crate::proto::{self, Ask, Group, NONE};
use crate::stage::{self, Dance};
use mod_api::{LevelRef, PayloadBytes, PayloadId, PlayerRef, ServerHost, SoundSource, Text};

/// A choreography this close can be joined.
pub const JOIN_RANGE: f64 = 10.0;
/// Further than this from where they started, a dancer has left.
pub const STAY_RANGE: f64 = 0.7;
/// A dance is learned from someone this close, a little more than the
/// client asks for (`client::WATCH_RANGE`).
const SEEN_RANGE: f64 = 16.0;
/// The choreographies are told to the players this close.
const TOLD: f64 = 64.0;
/// A beat without music, in ticks: 120 a minute.
const BEAT: i64 = 10;

struct Member {
    player: PlayerRef,
    at: [f64; 3],
}

struct Choreography {
    level: LevelRef,
    dimension: String,
    members: Vec<Member>,
    group: Group,
}

#[derive(Default)]
pub struct Server {
    dances: Vec<Dance>,
    known: Known,
    choreographies: Vec<Choreography>,
    /// Players in a gesture that lasts, and where.
    posing: Vec<Member>,
    /// Players who just came, to tell what they know.
    pub welcome: Vec<u128>,
    /// The players told of a choreography last time.
    told: Vec<u128>,
    now: i64,
}

impl Server {
    pub fn start(&mut self, host: &dyn ServerHost) {
        stage::add_clips(host);
        *self = Self {
            dances: stage::dances(host),
            known: host
                .world_dir()
                .map(|d| Known::load(&d))
                .unwrap_or_default(),
            ..Self::default()
        };
    }

    pub fn tick(&mut self, host: &mut dyn ServerHost) {
        self.now += 1;
        for uuid in std::mem::take(&mut self.welcome) {
            if let Some(player) = host.player(uuid) {
                self.tell_known(host, player, NONE);
            }
        }
        if self.now % 5 != 0 {
            return;
        }
        let gone = |host: &dyn ServerHost, m: &Member| {
            m.player
                .entity()
                .position(host)
                .is_none_or(|at| distance(at, m.at) > STAY_RANGE)
                || host.player(m.player.uuid()).is_none()
        };
        let (left, posing) = std::mem::take(&mut self.posing)
            .into_iter()
            .partition(|m| gone(&*host, m));
        self.posing = posing;
        for m in left {
            stage::stop(host, m.player);
        }
        let mut changed = false;
        for c in &mut self.choreographies {
            let before = c.members.len();
            c.members
                .retain(|m| !gone(&*host, m) && m.player.level(&*host) == Some(c.level));
            if c.members.len() != before {
                c.group.members = entities(&c.members);
                changed = true;
            }
        }
        self.choreographies.retain(|c| !c.members.is_empty());
        if self.now % 20 == 0 {
            for c in &mut self.choreographies {
                if let Some((beat, start)) = stage::music(&*host, &c.dimension, c.members[0].at) {
                    c.group.beat = beat.clamp(1, 200) as u16;
                    c.group.start = start;
                }
            }
        }
        if changed || self.now % 20 == 0 {
            self.tell_groups(host);
        }
    }

    pub fn ask(&mut self, host: &mut dyn ServerHost, player: PlayerRef, ask: Ask) {
        let entity = player.entity();
        if player.is_spectator(&*host) == Some(true) || entity.is_passenger(&*host) == Some(true) {
            return;
        }
        let Some(at) = entity.position(&*host) else {
            return;
        };
        match ask {
            Ask::Stop => {
                stage::stop(host, player);
                self.leave(player);
            }
            Ask::Gesture(n) => {
                let Some(gesture) = GESTURES.get(usize::from(n)) else {
                    return;
                };
                self.leave(player);
                stage::play(host, player, gesture.clip, false);
                if gesture.seconds.is_none() {
                    self.posing.push(Member { player, at });
                }
            }
            Ask::Dance(n) => {
                let Some(dance) = self.dances.get(usize::from(n)) else {
                    return;
                };
                if !self.known.knows(player.uuid(), dance.id) {
                    return;
                }
                stage::stop(host, player);
                self.leave(player);
                self.dance(&*host, player, at, n);
            }
            Ask::Join => {
                let Some((n, _)) = self.nearest(&*host, player, at, None) else {
                    return;
                };
                let dance = self.choreographies[n].group.dance;
                let Some(known) = self.dances.get(usize::from(dance)) else {
                    return;
                };
                if !self.known.knows(player.uuid(), known.id) {
                    let line = format!(
                        "Tu ne connais pas « {} » : trouve un PNJ qui la danse et regarde-le faire.",
                        known.title
                    );
                    let _ = player.action_bar(host, Text::literal(&line));
                    return;
                }
                stage::stop(host, player);
                self.leave(player);
                self.dance(&*host, player, at, dance);
            }
        }
        self.tell_groups(host);
    }

    /// `crate::dab`.
    pub fn dab(&mut self, host: &mut dyn ServerHost, player: PlayerRef, right: bool) -> bool {
        let mut dancers = self.choreographies.iter().flat_map(|c| &c.members);
        let busy = dancers.any(|m| m.player == player)
            || self.posing.iter().any(|m| m.player == player)
            || player.is_spectator(&*host) == Some(true)
            || player.entity().is_passenger(&*host) == Some(true);
        // The clip puts the left arm out.
        !busy && stage::play(host, player, QUICK_DAB, right)
    }

    /// Into the choreography of that dance close by, or a new one.
    fn dance(&mut self, host: &dyn ServerHost, player: PlayerRef, at: [f64; 3], dance: u8) {
        let member = Member { player, at };
        if let Some((n, _)) = self.nearest(host, player, at, Some(dance)) {
            let c = &mut self.choreographies[n];
            c.members.push(member);
            c.group.members = entities(&c.members);
            return;
        }
        let (Some(level), Some(dimension)) = (
            player.level(host),
            player.dimension(host).map(|d| d.to_string()),
        ) else {
            return;
        };
        let now = level.game_time(host).unwrap_or(0);
        let (beat, start) = stage::music(host, &dimension, at).unwrap_or((BEAT, now));
        let entity = player.entity().id();
        self.choreographies.push(Choreography {
            level,
            dimension,
            members: vec![member],
            group: Group {
                dance,
                leader: entity,
                start,
                beat: beat.clamp(1, 200) as u16,
                members: vec![entity],
            },
        });
    }

    /// The closest choreography `player` isn't in (of `dance`, if given).
    fn nearest(
        &self,
        host: &dyn ServerHost,
        player: PlayerRef,
        at: [f64; 3],
        dance: Option<u8>,
    ) -> Option<(usize, f64)> {
        let level = player.level(host)?;
        self.choreographies
            .iter()
            .enumerate()
            .filter(|(_, c)| c.level == level && dance.is_none_or(|d| c.group.dance == d))
            .filter(|(_, c)| c.members.iter().all(|m| m.player != player))
            .filter_map(|(n, c)| {
                let near = c.members.iter().map(|m| distance(m.at, at));
                Some((n, near.min_by(f64::total_cmp)?))
            })
            .filter(|(_, d)| *d <= JOIN_RANGE)
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    fn leave(&mut self, player: PlayerRef) {
        self.posing.retain(|m| m.player != player);
        for c in &mut self.choreographies {
            c.members.retain(|m| m.player != player);
            c.group.members = entities(&c.members);
        }
        self.choreographies.retain(|c| !c.members.is_empty());
    }

    /// `player` watched `dancer` long enough, says their game.
    pub fn seen(&mut self, host: &mut dyn ServerHost, player: PlayerRef, dance: u8, dancer: u32) {
        let Some(known) = self.dances.get(usize::from(dance)) else {
            return;
        };
        let close = || {
            let dancer = host.entity(dancer)?;
            host.living(dancer)?;
            let is_player = host
                .players()
                .server_players()
                .iter()
                .any(|p| p.entity() == dancer);
            let (a, b) = (dancer.position(&*host)?, player.entity().position(&*host)?);
            let same_level = dancer.level(&*host) == player.level(&*host);
            (!is_player && same_level && distance(a, b) <= SEEN_RANGE).then_some(b)
        };
        let Some(at) = close() else {
            return;
        };
        if !self.known.learn(player.uuid(), known.id) {
            return;
        }
        self.tell_known(host, player, dance);
        if let Some(level) = player.level(&*host) {
            let sound = "minecraft:entity.player.levelup";
            let _ = level.play_sound(host, sound, at, SoundSource::Players, 0.6, 1.4);
        }
    }

    /// For trying it out: every dance, or none.
    pub fn set_all(&mut self, host: &mut dyn ServerHost, player: PlayerRef, all: bool) {
        if all {
            for dance in &self.dances {
                self.known.learn(player.uuid(), dance.id);
            }
        } else {
            self.known.forget(player.uuid());
        }
        self.tell_known(host, player, NONE);
    }

    fn tell_known(&self, host: &mut dyn ServerHost, player: PlayerRef, new: u8) {
        let known = self
            .dances
            .iter()
            .enumerate()
            .filter(|(_, d)| self.known.knows(player.uuid(), d.id))
            .fold(0, |bits, (n, _)| bits | 1 << n);
        send(
            host,
            &[player],
            proto::KNOWN,
            proto::write_known(known, new),
        );
    }

    /// The choreographies, to the players around each; nothing going on, to
    /// those who were told of one.
    fn tell_groups(&mut self, host: &mut dyn ServerHost) {
        let mut told = Vec::new();
        for player in host.players().server_players() {
            let (Some(level), Some(at)) = (player.level(&*host), player.entity().position(&*host))
            else {
                continue;
            };
            let groups: Vec<&Group> = self
                .choreographies
                .iter()
                .filter(|c| c.level == level && distance(c.members[0].at, at) <= TOLD)
                .map(|c| &c.group)
                .collect();
            if !groups.is_empty() {
                told.push(player.uuid());
            }
            if !groups.is_empty() || self.told.contains(&player.uuid()) {
                send(host, &[player], proto::GROUPS, proto::write_groups(&groups));
            }
        }
        self.told = told;
    }
}

fn entities(members: &[Member]) -> Vec<u32> {
    members.iter().map(|m| m.player.entity().id()).collect()
}

fn send(host: &mut dyn ServerHost, to: &[PlayerRef], id: &str, bytes: Vec<u8>) {
    let _ = host.send_payload_to_players(to, &PayloadId(id.into()), PayloadBytes(bytes));
}

pub fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [0, 1, 2].map(|i| a[i] - b[i]);
    d.iter().map(|x| x * x).sum::<f64>().sqrt()
}
