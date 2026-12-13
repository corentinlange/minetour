//! The player's side of a YouTube video: its numbered frames come when the
//! network brings them, sometimes several at once; each is shown
//! [`video::TUBE_DELAY`] after the time its number says, so they play
//! evenly at [`video::TUBE_FPS`]. The server starts the sound that much
//! after the picture, so they stay together.
//!
//! The time a frame "says" is when frame 0 came plus its number of steps,
//! frame 0's arrival being taken from the frame that came the earliest for
//! its number: the server sends them on time, so frames that come together
//! were late, all but the last. A late frame doesn't push the others back,
//! and frames too late are skipped: the picture keeps up with the sound.
use crate::video;
use std::collections::VecDeque;
use std::time::Instant;

/// Frames kept at most: 3 s.
const MOST: usize = 30;

pub struct Jitter<T> {
    epoch: Instant,
    /// When frame 0 came, or would have, in seconds from `epoch`.
    base: Option<f64>,
    frames: VecDeque<(u32, T)>,
    last: Option<u32>,
    /// Since when it is paused, in seconds from `epoch`.
    paused_at: Option<f64>,
}

impl<T> Default for Jitter<T> {
    fn default() -> Self {
        Jitter::new(Instant::now())
    }
}

impl<T> Jitter<T> {
    pub fn new(now: Instant) -> Self {
        Jitter {
            epoch: now,
            base: None,
            frames: VecDeque::new(),
            last: None,
            paused_at: None,
        }
    }

    fn seconds(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.epoch).as_secs_f64()
    }

    fn step() -> f64 {
        1.0 / f64::from(video::TUBE_FPS)
    }

    /// Frame `number` came. A number that goes back starts a new video.
    pub fn push(&mut self, number: u32, frame: T, now: Instant) {
        if self.last.is_some_and(|last| number <= last) {
            self.clear();
        }
        self.last = Some(number);
        let mut came = self.seconds(now) - f64::from(number) * Self::step();
        if let Some(paused_at) = self.paused_at {
            // Came while paused: as if it came when the pause started.
            came -= self.seconds(now) - paused_at;
        }
        self.base = Some(self.base.map_or(came, |base| base.min(came)));
        self.frames.push_back((number, frame));
        while self.frames.len() > MOST {
            self.frames.pop_front();
        }
    }

    /// While paused, frames wait; time paused doesn't count.
    pub fn pause(&mut self, paused: bool, now: Instant) {
        let now = self.seconds(now);
        match (paused, self.paused_at) {
            (true, None) => self.paused_at = Some(now),
            (false, Some(at)) => {
                self.paused_at = None;
                if let Some(base) = &mut self.base {
                    *base += now - at;
                }
            }
            _ => {}
        }
    }

    /// The frame to show now, if a new one is due: the latest due, the
    /// ones before it skipped.
    pub fn due(&mut self, now: Instant) -> Option<T> {
        if self.paused_at.is_some() {
            return None;
        }
        let base = self.base?;
        let now = self.seconds(now);
        let delay = video::TUBE_DELAY.as_secs_f64();
        let mut shown = None;
        while let Some((number, _)) = self.frames.front() {
            // A microsecond's leeway for rounding.
            if base + f64::from(*number) * Self::step() + delay > now + 1e-6 {
                break;
            }
            shown = self.frames.pop_front().map(|(_, frame)| frame);
        }
        shown
    }

    /// The video ended: what waits goes.
    pub fn clear(&mut self) {
        self.base = None;
        self.frames.clear();
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// What shows at each 10 ms, from `start` to `end` ms.
    fn shown(jitter: &mut Jitter<u32>, t0: Instant, from: u64, to: u64) -> Vec<(u64, u32)> {
        (from..to)
            .step_by(10)
            .filter_map(|t| Some((t, jitter.due(t0 + ms(t))?)))
            .collect()
    }

    #[test]
    fn frames_in_bursts_play_evenly_after_the_delay() {
        let t0 = Instant::now();
        let mut jitter = Jitter::new(t0);
        // Frames 0 to 9, sent every 100 ms, come in two bursts, at 400 and
        // 900 ms: frame 0 shows at 700 ms, the others 100 ms apart.
        for n in 0..5 {
            jitter.push(n, n, t0 + ms(400));
        }
        let mut seen = shown(&mut jitter, t0, 400, 900);
        for n in 5..10 {
            jitter.push(n, n, t0 + ms(900));
        }
        seen.extend(shown(&mut jitter, t0, 900, 1700));
        let expected: Vec<(u64, u32)> = (0..10).map(|n| (700 + 100 * u64::from(n), n)).collect();
        assert_eq!(seen, expected);
    }

    #[test]
    fn frames_too_late_are_skipped_and_the_next_keep_their_time() {
        let t0 = Instant::now();
        let mut jitter = Jitter::new(t0);
        jitter.push(0, 0, t0);
        assert_eq!(jitter.due(t0 + ms(700)), Some(0));
        // Frames 1 to 3 come a second late: 1 and 2 are past, 3 is due.
        for n in 1..4 {
            jitter.push(n, n, t0 + ms(1000));
        }
        assert_eq!(jitter.due(t0 + ms(1000)), Some(3));
        assert_eq!(jitter.due(t0 + ms(1050)), None);
        jitter.push(4, 4, t0 + ms(1050));
        assert_eq!(jitter.due(t0 + ms(1090)), None);
        assert_eq!(jitter.due(t0 + ms(1100)), Some(4));
    }

    #[test]
    fn a_pause_holds_the_frames_and_shifts_their_time() {
        let t0 = Instant::now();
        let mut jitter = Jitter::new(t0);
        for n in 0..3 {
            jitter.push(n, n, t0 + ms(100 * u64::from(n)));
        }
        assert_eq!(jitter.due(t0 + ms(700)), Some(0));
        jitter.pause(true, t0 + ms(750));
        assert_eq!(jitter.due(t0 + ms(2000)), None);
        jitter.pause(false, t0 + ms(2750));
        // Two seconds paused: frame 1 at 800 + 2000 ms.
        assert_eq!(jitter.due(t0 + ms(2790)), None);
        assert_eq!(jitter.due(t0 + ms(2800)), Some(1));
        // The next frames after the pause keep the same time.
        jitter.push(3, 3, t0 + ms(2300 + 1000));
        assert_eq!(jitter.due(t0 + ms(2900)), Some(2));
        assert_eq!(jitter.due(t0 + ms(2990)), None);
        assert_eq!(jitter.due(t0 + ms(3000)), Some(3));
    }

    #[test]
    fn a_new_video_starts_over_and_a_slow_player_skips() {
        let t0 = Instant::now();
        let mut jitter = Jitter::new(t0);
        for n in 0..5 {
            jitter.push(n, n, t0 + ms(400));
        }
        // Not asked for a while: the latest due shows, the rest skipped.
        assert_eq!(jitter.due(t0 + ms(1050)), Some(3));
        jitter.push(0, 100, t0 + ms(5000));
        assert_eq!(jitter.due(t0 + ms(5600)), None);
        assert_eq!(jitter.due(t0 + ms(5700)), Some(100));
    }
}
