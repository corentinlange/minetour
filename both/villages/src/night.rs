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
            self.last_strike = now;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
