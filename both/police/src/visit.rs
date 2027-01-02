//! A visit by the courier, the brass band or a band passing through, without
//! the world: what the visitors do next ([`Trip`]), where they stand, and what
//! the courier brings. Time is counted in server ticks.
use crate::patrol::{ARRIVE_TICKS, LEAVE_TICKS, TICKS_PER_SECOND, flat_distance};

/// The longest visitors who were hit run before they vanish.
pub const FLEE_TICKS: u64 = 20 * TICKS_PER_SECOND;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Errand {
    /// Walking to the caller.
    Arriving,
    /// With the caller: the courier hands over, the band plays.
    Visiting,
    /// Walking away, to vanish.
    Leaving,
    /// Hit: running away, to vanish.
    Fleeing,
    /// Gone: the visitors are removed.
    Done,
}

/// How long a band waits for its last musicians before it plays: the one
/// that was called, and one that crosses a town.
pub const BAND_WAIT_TICKS: u64 = 20 * TICKS_PER_SECOND;
pub const TOWN_WAIT_TICKS: u64 = 45 * TICKS_PER_SECOND;

/// Whether a band can play: three quarters of its `count` musicians are in
/// place, or it has waited `longest`. One musician stuck behind a
/// tree doesn't keep the others waiting.
pub fn band_ready(in_place: usize, count: usize, elapsed: u64, longest: u64) -> bool {
    in_place * 4 >= count * 3 || elapsed >= longest
}

/// What the visitors see at a step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// The caller is online, in the visitors' dimension (always for a band
    /// passing through: it has none).
    pub caller_here: bool,
    /// Every visitor is in its place by the caller.
    pub arrived: bool,
    /// Every visitor is far enough to vanish unseen.
    pub gone: bool,
    /// Someone hit one of them.
    pub hit: bool,
    /// All of them were killed.
    pub dead: bool,
}

/// A visit's errand, and since when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trip {
    pub errand: Errand,
    pub since: u64,
}

impl Trip {
    pub fn new(now: u64) -> Self {
        Self {
            errand: Errand::Arriving,
            since: now,
        }
    }

    /// The errand at `now`, after what the visitors saw; `stay` is how many
    /// ticks they stay with the caller. Visitors who can't get all the way
    /// stay where they got to.
    pub fn step(&mut self, now: u64, seen: Seen, stay: u64) -> Errand {
        let elapsed = now.saturating_sub(self.since);
        let next = match self.errand {
            Errand::Done => Errand::Done,
            _ if seen.dead => Errand::Done,
            Errand::Fleeing if seen.gone || elapsed >= FLEE_TICKS => Errand::Done,
            Errand::Fleeing => Errand::Fleeing,
            _ if seen.hit => Errand::Fleeing,
            Errand::Arriving | Errand::Visiting if !seen.caller_here => Errand::Leaving,
            Errand::Arriving if seen.arrived || elapsed >= ARRIVE_TICKS => Errand::Visiting,
            Errand::Visiting if elapsed >= stay => Errand::Leaving,
            Errand::Leaving if seen.gone || elapsed >= LEAVE_TICKS => Errand::Done,
            errand => errand,
        };
        if next != self.errand {
            self.errand = next;
            self.since = now;
        }
        self.errand
    }
}

/// Whether a band's music stops: once it was hit, or isn't with the caller
/// any more (walking off, running away, gone). Then it stops at once, for
/// everyone, players who joined in too.
pub fn music_stops(errand: Errand, hit: bool) -> bool {
    hit || errand != Errand::Visiting
}

/// The way from `caller` towards `from`, flat and of length 1 (south when
/// they stand on each other).
pub fn towards(caller: [f64; 3], from: [f64; 3]) -> (f64, f64) {
    let distance = flat_distance(caller, from);
    if distance < 1e-6 {
        return (0.0, 1.0);
    }
    (
        (from[0] - caller[0]) / distance,
        (from[2] - caller[2]) / distance,
    )
}

/// Where someone coming from `from` stops in front of `caller`: `gap`
/// blocks from them, on their side.
pub fn in_front(caller: [f64; 3], from: [f64; 3], gap: f64) -> [f64; 3] {
    let (dx, dz) = towards(caller, from);
    [caller[0] + dx * gap, caller[1], caller[2] + dz * gap]
}

/// Where musician `index` of the band coming from `from` stands, facing
/// `caller`: two rows of four, the first 3.5 blocks away, 1.5 blocks apart.
pub fn formation(caller: [f64; 3], from: [f64; 3], index: usize) -> [f64; 3] {
    let (dx, dz) = towards(caller, from);
    let row = (index / 4) as f64;
    let along = (index % 4) as f64 * 1.5 - 2.25;
    let out = 3.5 + row * 1.5;
    [
        caller[0] + dx * out - dz * along,
        caller[1],
        caller[2] + dz * out + dx * along,
    ]
}

/// One of `items`, chosen by `seed`.
pub fn pick(items: &[String], seed: u64) -> Option<&str> {
    if items.is_empty() {
        return None;
    }
    Some(&items[(seed % items.len() as u64) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAY: u64 = 3 * TICKS_PER_SECOND;

    fn here() -> Seen {
        Seen {
            caller_here: true,
            ..Seen::default()
        }
    }

    #[test]
    fn visitors_come_stay_and_leave() {
        let mut t = Trip::new(0);
        assert_eq!(t.step(100, here(), STAY), Errand::Arriving);
        let arrived = Seen {
            arrived: true,
            ..here()
        };
        assert_eq!(t.step(200, arrived, STAY), Errand::Visiting);
        assert_eq!(t.step(200 + STAY - 1, arrived, STAY), Errand::Visiting);
        assert_eq!(t.step(200 + STAY, arrived, STAY), Errand::Leaving);
        let gone = Seen {
            gone: true,
            ..here()
        };
        assert_eq!(t.step(400, gone, STAY), Errand::Done);
        assert_eq!(t.step(500, here(), STAY), Errand::Done);
    }

    #[test]
    fn hit_visitors_run_off_and_killed_ones_are_done() {
        let hit = Seen {
            hit: true,
            ..here()
        };
        for errand in [Errand::Arriving, Errand::Visiting, Errand::Leaving] {
            let mut t = Trip { errand, since: 0 };
            assert_eq!(t.step(10, hit, STAY), Errand::Fleeing);
            assert_eq!(t.step(20, here(), STAY), Errand::Fleeing);
            assert_eq!(t.step(10 + FLEE_TICKS, here(), STAY), Errand::Done);
        }
        let mut t = Trip::new(0);
        assert_eq!(t.step(10, hit, STAY), Errand::Fleeing);
        assert_eq!(t.step(30, Seen { gone: true, ..hit }, STAY), Errand::Done);
        let mut t = Trip::new(0);
        assert_eq!(t.step(10, Seen { dead: true, ..hit }, STAY), Errand::Done);
    }

    #[test]
    fn a_hit_stops_the_music_at_once_and_so_does_leaving() {
        let errands = [
            Errand::Arriving,
            Errand::Visiting,
            Errand::Leaving,
            Errand::Fleeing,
            Errand::Done,
        ];
        for errand in errands {
            assert!(music_stops(errand, true), "{errand:?}");
            assert_eq!(music_stops(errand, false), errand != Errand::Visiting);
        }
        // Hit while playing: they run off, and the music stops then.
        let mut t = Trip {
            errand: Errand::Visiting,
            since: 0,
        };
        let hit = Seen {
            hit: true,
            ..here()
        };
        assert!(music_stops(t.step(10, hit, STAY), false));
    }

    #[test]
    fn no_caller_sends_them_away_and_no_way_there_keeps_them_short() {
        let mut t = Trip::new(0);
        assert_eq!(t.step(10, Seen::default(), STAY), Errand::Leaving);
        assert_eq!(
            t.step(10 + LEAVE_TICKS, Seen::default(), STAY),
            Errand::Done
        );
        let mut t = Trip::new(0);
        assert_eq!(t.step(ARRIVE_TICKS - 1, here(), STAY), Errand::Arriving);
        assert_eq!(t.step(ARRIVE_TICKS, here(), STAY), Errand::Visiting);
    }

    #[test]
    fn the_courier_stops_in_front_and_brings_one_of_the_items() {
        let spot = in_front([0.0, 64.0, 0.0], [10.0, 70.0, 0.0], 1.5);
        assert_eq!(spot, [1.5, 64.0, 0.0]);
        assert_eq!(
            in_front([1.0, 2.0, 3.0], [1.0, 9.0, 3.0], 1.5),
            [1.0, 2.0, 4.5]
        );
        let items: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(pick(&items, 4), Some("b"));
        assert_eq!(pick(&[], 4), None);
    }

    #[test]
    fn the_band_lines_up_in_two_rows_of_four() {
        let caller = [0.0, 64.0, 0.0];
        let from = [0.0, 64.0, 30.0];
        let spots: Vec<_> = (0..8).map(|i| formation(caller, from, i)).collect();
        for (i, s) in spots.iter().enumerate() {
            let row = if i < 4 { 3.5 } else { 5.0 };
            assert!((s[2] - row).abs() < 1e-9, "{i}: {s:?}");
        }
        assert!((spots[0][0] - spots[3][0]).abs() > 4.4);
        // Nobody stands on anybody.
        for a in 0..8 {
            for b in a + 1..8 {
                assert!(flat_distance(spots[a], spots[b]) >= 1.5 - 1e-9);
            }
        }
    }

    #[test]
    fn a_band_plays_without_its_stragglers() {
        let ready = |there, count, elapsed| band_ready(there, count, elapsed, BAND_WAIT_TICKS);
        assert!(!ready(12, 17, 0));
        assert!(ready(13, 17, 0));
        assert!(ready(8, 8, 0));
        assert!(!ready(5, 8, BAND_WAIT_TICKS - 1));
        assert!(ready(0, 8, BAND_WAIT_TICKS));
    }
}
