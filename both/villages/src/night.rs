//! Music at night in a village: first the neighbours wake up and ask for
//! quiet, then they call the police, who come, warn the musician, and
//! strike with the baton as long as they go on playing; once it is quiet
//! the police leave and the village goes back to sleep. One `Complaint`
//! per musician, stepped once a second; pure, so it can be tested.

/// Noise a second of playing makes, and more with the teuf.
pub fn loudness(teuf: u32) -> f64 {
    1.0 + f64::from(teuf.min(200)) / 50.0
}

/// Woken from this much noise; the police called from this much.
pub const WAKE: f64 = 2.0;
pub const CALL: f64 = 14.0;
/// Noise that fades in a quiet second.
pub const FADE: f64 = 0.5;
/// "Chut !" again every this many seconds while it goes on.
pub const HUSH_EVERY: i64 = 8;
/// The police strike from this many seconds after the warning...
pub const GRACE: i64 = 5;
/// ...this often (ticks).
pub const STRIKE_EVERY: i64 = 30;
/// This many blows, each within this many ticks of the last, whichever
/// officer gives them: the player is under arrest.
pub const ARREST: u32 = 5;
pub const IN_A_ROW: i64 = 8 * 20;
/// Quiet this long (seconds), the police leave; this long, the lights go off.
pub const QUIET_POLICE: i64 = 8;
pub const QUIET_LIGHTS: i64 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Calm,
    /// Neighbours awake, lights on.
    Woken,
    /// The police are on their way.
    Called,
    /// Warned by the police, who stand by.
    Warned,
    /// Struck with the baton while it goes on.
    Striking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Lights on in the houses around, "Chut !".
    Wake,
    Hush,
    /// Send the police.
    Call,
    Warn,
    /// It's quiet: the police go back.
    Leave,
    /// Back to sleep: lights off.
    Sleep,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Complaint {
    pub noise: f64,
    pub stage: Stage,
    /// Ticks: when the musician last played, when the stage began, the last blow.
    pub last_played: i64,
    pub since: i64,
    pub last_strike: i64,
    pub last_hush: i64,
    /// Blows taken in a row.
    pub blows: u32,
}

impl Complaint {
    pub fn new(now: i64) -> Self {
        Complaint {
            noise: 0.0,
            stage: Stage::Calm,
            last_played: now,
            since: now,
            last_strike: i64::MIN / 2,
            last_hush: i64::MIN / 2,
            blows: 0,
        }
    }

    /// Once a second: whether they `played` in that second and how loud,
    /// and whether the police have reached them.
    pub fn second(&mut self, now: i64, played: Option<u32>, police_here: bool) -> Vec<Event> {
        let mut events = Vec::new();
        match played {
            Some(teuf) => {
                self.noise += loudness(teuf);
                self.last_played = now;
            }
            None => self.noise = (self.noise - FADE).max(0.0),
        }
        let quiet = (now - self.last_played) / 20;
        let mut to = |stage: Stage, event: Option<Event>, this: &mut Complaint| {
            this.stage = stage;
            this.since = now;
            if let Some(e) = event {
                events.push(e);
            }
        };
        match self.stage {
            Stage::Calm if self.noise >= WAKE => {
                to(Stage::Woken, Some(Event::Wake), self);
                self.last_hush = now;
            }
            Stage::Woken if self.noise >= CALL => to(Stage::Called, Some(Event::Call), self),
            Stage::Woken if quiet >= QUIET_LIGHTS => {
                self.noise = 0.0;
                to(Stage::Calm, Some(Event::Sleep), self);
            }
            Stage::Woken if played.is_some() && now - self.last_hush >= HUSH_EVERY * 20 => {
                self.last_hush = now;
                events.push(Event::Hush);
            }
            Stage::Called | Stage::Warned | Stage::Striking if quiet >= QUIET_POLICE => {
                self.noise = WAKE;
                to(Stage::Woken, Some(Event::Leave), self);
            }
            Stage::Called if police_here => to(Stage::Warned, Some(Event::Warn), self),
            Stage::Warned if played.is_some() && now - self.since >= GRACE * 20 => {
                to(Stage::Striking, None, self);
            }
            _ => {}
        }
        events
    }

    /// Every tick while striking: whether a blow falls now.
    pub fn blow(&mut self, now: i64, playing: bool, police_here: bool) -> bool {
        if self.stage != Stage::Striking || !playing || !police_here {
            return false;
        }
        if now - self.last_strike >= STRIKE_EVERY {
            let in_a_row = now - self.last_strike <= IN_A_ROW;
            self.blows = if in_a_row { self.blows + 1 } else { 1 };
            self.last_strike = now;
            return true;
        }
        false
    }
}

/// A block a player pushed by the police could land on or in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// Air, grass, flowers: a fall goes on through it.
    Free,
    Firm,
    /// Water, lava, fire, or not loaded.
    Danger,
}

/// One block of a push: the column from the feet down three blocks. None
/// to go on to the next block; Some(safe) once it is clear.
fn step_safe(column: [Ground; 4]) -> Option<bool> {
    if column.contains(&Ground::Danger) {
        // Water beside, or under the planks of a pier.
        return Some(false);
    }
    if column[0] == Ground::Firm {
        // A wall: the push stops against it.
        return Some(true);
    }
    if column[1..].contains(&Ground::Firm) {
        None
    } else {
        // A drop of more than two blocks.
        Some(false)
    }
}

/// Whether a push along the given columns (one a block, the nearest
/// first) leaves the player on safe ground.
pub fn safe_way(columns: impl IntoIterator<Item = [Ground; 4]>) -> bool {
    for column in columns {
        if let Some(safe) = step_safe(column) {
            return safe;
        }
    }
    true
}

/// Which way the police may push a player they strike: away from the
/// officer, or turned up to a right angle, the first way `safe` allows;
/// none if no way is. A player already low on health isn't pushed at all
/// when any way around them is unsafe.
pub fn push_way(
    away: [f64; 2],
    low: bool,
    safe: &mut dyn FnMut([f64; 2]) -> bool,
) -> Option<[f64; 2]> {
    let length = away[0].hypot(away[1]);
    let away = if length < 1e-6 {
        [1.0, 0.0]
    } else {
        [away[0] / length, away[1] / length]
    };
    let turned = |degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        [away[0] * cos - away[1] * sin, away[0] * sin + away[1] * cos]
    };
    if low {
        let around = (0..8).all(|k| safe(turned(f64::from(k) * 45.0)));
        return around.then_some(away);
    }
    [0.0, 45.0, -45.0, 90.0, -90.0]
        .into_iter()
        .map(turned)
        .find(|&way| safe(way))
}

#[cfg(test)]
mod tests {
    use super::*;

    use Ground::{Danger, Firm, Free};

    const FLAT: [Ground; 4] = [Free, Firm, Firm, Firm];

    #[test]
    fn a_push_ends_on_firm_ground_only() {
        assert!(safe_way([FLAT, FLAT, FLAT]));
        // Down two blocks is a step; three is a drop.
        assert!(safe_way([FLAT, [Free, Free, Free, Firm]]));
        assert!(!safe_way([FLAT, [Free, Free, Free, Free]]));
        // Water or lava within three blocks, or under the planks of a pier.
        assert!(!safe_way([FLAT, FLAT, [Danger, Firm, Firm, Firm]]));
        assert!(!safe_way([[Free, Firm, Danger, Danger]]));
        assert!(!safe_way([[Free, Danger, Firm, Firm]]));
        // A wall stops the push before the water behind it.
        assert!(safe_way([[Firm, Firm, Firm, Firm], [Danger; 4]]));
    }

    #[test]
    fn the_police_push_away_from_danger() {
        let close =
            |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
        // Dry all around: straight away from the officer.
        let way = push_way([2.0, 0.0], false, &mut |_| true).unwrap();
        assert!(close(way, [1.0, 0.0]));
        // Water to the east (x > 0): turned, never back toward the officer.
        let mut dry = |w: [f64; 2]| w[0] < 0.5;
        let way = push_way([1.0, 0.0], false, &mut dry).unwrap();
        assert!(way[0] >= -1e-9 && way[0] < 0.5);
        // Water on every side but the officer's: no push.
        assert_eq!(push_way([1.0, 0.0], false, &mut |w| w[0] < -0.5), None);
        // Low on health: no push at all near water, whichever way it is.
        assert_eq!(push_way([1.0, 0.0], true, &mut |w| w[1] > -0.9), None);
        let way = push_way([0.0, 3.0], true, &mut |_| true).unwrap();
        assert!(close(way, [0.0, 1.0]));
    }

    /// Plays (`Some(teuf)`) or not each second from `start`, returning the events.
    fn run(c: &mut Complaint, start: i64, seconds: &[Option<u32>], police: bool) -> Vec<Event> {
        let mut all = Vec::new();
        for (n, p) in seconds.iter().enumerate() {
            all.extend(c.second(start + n as i64 * 20, *p, police));
        }
        all
    }

    #[test]
    fn a_few_notes_wake_the_neighbours_who_hush() {
        let mut c = Complaint::new(0);
        let events = run(&mut c, 0, &[Some(0), Some(0)], false);
        assert_eq!(events, vec![Event::Wake]);
        assert_eq!(c.stage, Stage::Woken);
        // Still playing: "Chut !" again now and then.
        let events = run(&mut c, 40, &[Some(0); 9], false);
        assert!(events.contains(&Event::Hush));
        // Then quiet for long enough: back to sleep, no police.
        let mut c = Complaint::new(0);
        run(&mut c, 0, &[Some(0); 3], false);
        let events = run(&mut c, 60, &[None; 45], false);
        assert_eq!(events, vec![Event::Sleep]);
        assert_eq!(c.stage, Stage::Calm);
    }

    #[test]
    fn going_on_calls_the_police_who_warn_then_strike() {
        let mut c = Complaint::new(0);
        let events = run(&mut c, 0, &[Some(0); 14], false);
        assert!(events.contains(&Event::Call), "{events:?}");
        assert_eq!(c.stage, Stage::Called);
        // A hot teuf is louder: called sooner.
        let mut hot = Complaint::new(0);
        let fast = run(&mut hot, 0, &[Some(150); 5], false);
        assert!(fast.contains(&Event::Call), "{fast:?}");
        // The police arrive: a warning first, no blow yet.
        let now = 14 * 20;
        assert_eq!(c.second(now, Some(0), true), vec![Event::Warn]);
        assert!(!c.blow(now + 1, true, true));
        run(&mut c, now + 20, &[Some(0); GRACE as usize], true);
        assert_eq!(c.stage, Stage::Striking);
        let t = now + 20 * (GRACE + 1);
        assert!(c.blow(t, true, true));
        assert!(!c.blow(t + 5, true, true));
        assert!(c.blow(t + STRIKE_EVERY, true, true));
        // Not while they stop, nor with the police away.
        assert!(!c.blow(t + 2 * STRIKE_EVERY, false, true));
        assert!(!c.blow(t + 2 * STRIKE_EVERY, true, false));
    }

    #[test]
    fn five_blows_in_a_row_and_they_are_arrested() {
        let mut c = Complaint::new(0);
        c.stage = Stage::Striking;
        let mut t = 1000;
        for blows in 1..=3 {
            assert!(c.blow(t, true, true));
            assert_eq!(c.blows, blows);
            t += STRIKE_EVERY;
        }
        // A rest starts the count over; a blow just in time doesn't.
        t = c.last_strike + IN_A_ROW + 1;
        assert!(c.blow(t, true, true));
        assert_eq!(c.blows, 1);
        for n in 1..i64::from(ARREST) {
            assert!(c.blows < ARREST);
            assert!(c.blow(t + n * IN_A_ROW, true, true));
        }
        assert_eq!(c.blows, ARREST);
    }

    #[test]
    fn quiet_sends_the_police_back() {
        let mut c = Complaint::new(0);
        run(&mut c, 0, &[Some(0); 14], false);
        c.second(300, Some(0), true);
        let events = run(&mut c, 320, &[None; 9], true);
        assert_eq!(events, vec![Event::Leave]);
        assert_eq!(c.stage, Stage::Woken);
        assert!(!c.blow(600, true, true));
    }
}
