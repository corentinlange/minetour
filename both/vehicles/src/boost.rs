//! The boost: a push of about a second and a half, faster and harder, then
//! twenty seconds to charge again. The server keeps each vehicle's and
//! refuses one that isn't charged; the driver's game follows the same clock
//! from what it sees (the vehicle boosting or not) to draw the gauge.

/// How long a boost lasts, in ticks.
pub const LENGTH: u64 = 30;
/// How long it takes to charge again once it ends, in ticks.
pub const RECHARGE: u64 = 400;
/// Top speed and acceleration while boosting, times the usual.
pub const SPEED: f64 = 1.4;
pub const ACCEL: f64 = 2.5;

/// A vehicle's boost, on a clock of ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Boost {
    /// It boosts until this tick.
    until: u64,
    /// It may boost again from this tick.
    ready_at: u64,
}

impl Boost {
    pub fn active(&self, now: u64) -> bool {
        now < self.until
    }

    pub fn ready(&self, now: u64) -> bool {
        now >= self.ready_at
    }

    /// Boosts from `now`, if it is charged: true then.
    pub fn fire(&mut self, now: u64) -> bool {
        if !self.ready(now) {
            return false;
        }
        self.until = now + LENGTH;
        self.ready_at = self.until + RECHARGE;
        true
    }

    /// Seen from a client: a boost that started at `now` (it knows no
    /// better), or one that ended at `now`.
    pub fn started(&mut self, now: u64) {
        self.until = now + LENGTH;
        self.ready_at = self.until + RECHARGE;
    }

    pub fn ended(&mut self, now: u64) {
        self.until = self.until.min(now);
        self.ready_at = now + RECHARGE;
    }

    /// How full the gauge is, 0 to 1: empty while boosting, filling up as it
    /// charges.
    pub fn charge(&self, now: u64) -> f32 {
        if self.active(now) {
            return 0.0;
        }
        let left = self.ready_at.saturating_sub(now);
        1.0 - left.min(RECHARGE) as f32 / RECHARGE as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_lasts_then_charges_again() {
        let mut b = Boost::default();
        assert!(b.ready(0) && b.charge(0) == 1.0);
        assert!(b.fire(100));
        assert!(b.active(100) && b.active(100 + LENGTH - 1));
        assert!(!b.active(100 + LENGTH));
        assert_eq!(b.charge(110), 0.0);
        // Refused until charged, however often asked.
        for t in 101..100 + LENGTH + RECHARGE {
            assert!(!b.fire(t), "{t}");
        }
        let half = 100 + LENGTH + RECHARGE / 2;
        assert!((b.charge(half) - 0.5).abs() < 1e-6);
        assert!(b.fire(100 + LENGTH + RECHARGE));
    }

    #[test]
    fn a_client_follows_what_it_sees() {
        let mut b = Boost::default();
        b.started(50);
        assert!(b.active(60) && b.charge(60) == 0.0);
        // It saw it end a tick early: the charge starts from there.
        b.ended(78);
        assert!(!b.active(78));
        assert!(!b.ready(78 + RECHARGE - 1) && b.ready(78 + RECHARGE));
        assert!(b.charge(78 + RECHARGE / 4) > 0.24 && b.charge(78 + RECHARGE / 4) < 0.26);
    }
}
