//! When the next band comes to a town, without the world: a day drawn some
//! days after the last one, kept in the world's folder so that a restart
//! changes nothing, and the same hour of that day, or of the first one after
//! it with someone in a town. Time is the world's clock, in ticks: it keeps
//! counting when a night is slept through.

pub const DAY: i64 = 24_000;
/// How long after its hour a band may still set off: until three o'clock,
/// for one that comes at noon.
const WINDOW: i64 = 3_000;

/// How often they come, from the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// Days from one to the next, 0 for never, and up to this many more.
    pub days: u32,
    pub random_days: u32,
    /// The hour they set off at, 0 to 23.
    pub hour: u32,
}

impl Times {
    fn latest(self, today: i64) -> i64 {
        today + i64::from(self.days) + i64::from(self.random_days)
    }

    fn draw(self, today: i64, roll: u64) -> i64 {
        let more = roll % (u64::from(self.random_days) + 1);
        today + i64::from(self.days) + more as i64
    }

    /// The hour, from the day's start: a day starts at six.
    fn start(self) -> i64 {
        (i64::from(self.hour) * 1000 + 18_000) % DAY
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tour {
    /// The day the next one comes.
    due: Option<i64>,
    /// The band that came last, not to come twice in a row.
    pub last: String,
}

impl Tour {
    /// Plans the next one when none is, or when it is further than the
    /// settings allow (they changed, or the clock went back). True when it did.
    pub fn plan(&mut self, clock: i64, times: Times, roll: u64) -> bool {
        let today = clock.div_euclid(DAY);
        if times.days == 0 || self.due.is_some_and(|d| d <= times.latest(today)) {
            return false;
        }
        self.due = Some(times.draw(today, roll));
        true
    }

    /// How long until one may set off: 0 when it is time, None for never.
    pub fn wait(&self, clock: i64, times: Times) -> Option<i64> {
        if times.days == 0 {
            return None;
        }
        let today = clock.div_euclid(DAY);
        let start = self.due?.max(today) * DAY + times.start();
        Some(if clock < start {
            start - clock
        } else if clock < start + WINDOW {
            0
        } else {
            start + DAY - clock
        })
    }

    /// The one that was due is there: the next is planned.
    pub fn came(&mut self, clock: i64, times: Times, roll: u64) {
        self.due = Some(times.draw(clock.div_euclid(DAY), roll));
    }

    pub fn to_text(&self) -> String {
        let mut text = String::new();
        if let Some(due) = self.due {
            text += &format!("due {due}\n");
        }
        if !self.last.is_empty() {
            text += &format!("last {}\n", self.last);
        }
        text
    }

    pub fn from_text(text: &str) -> Self {
        let mut tour = Self::default();
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("due", day)) => tour.due = day.trim().parse().ok(),
                Some(("last", band)) => tour.last = band.trim().to_owned(),
                _ => {}
            }
        }
        tour
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMES: Times = Times {
        days: 7,
        random_days: 3,
        hour: 12,
    };
    const NOON: i64 = 6_000;

    fn at(day: i64, time: i64) -> i64 {
        day * DAY + time
    }

    fn due_on(day: i64) -> Tour {
        Tour {
            due: Some(day),
            last: String::new(),
        }
    }

    #[test]
    fn a_week_and_up_to_three_days() {
        let mut days = [0; 4];
        for roll in 0..4000u64 {
            let mut tour = Tour::default();
            assert!(tour.plan(at(5, 100), TIMES, roll.wrapping_mul(0x9e37_79b9)));
            days[(tour.due.unwrap() - 12) as usize] += 1;
        }
        assert!(days.iter().all(|&n| n > 800), "{days:?}");
    }

    #[test]
    fn it_sets_off_around_noon_on_its_day_only() {
        let tour = due_on(12);
        assert_eq!(tour.wait(at(11, NOON), TIMES), Some(DAY));
        assert_eq!(tour.wait(at(12, 0), TIMES), Some(NOON));
        assert_eq!(tour.wait(at(12, NOON), TIMES), Some(0));
        assert_eq!(tour.wait(at(12, NOON + WINDOW - 1), TIMES), Some(0));
        // Nobody was in a town: the next noons.
        let late = at(12, NOON + WINDOW);
        assert_eq!(tour.wait(late, TIMES), Some(DAY - WINDOW));
        assert_eq!(tour.wait(at(13, NOON - 1), TIMES), Some(1));
        assert_eq!(tour.wait(at(20, NOON), TIMES), Some(0));
    }

    #[test]
    fn a_night_slept_through_neither_loses_nor_doubles_it() {
        let mut tour = due_on(12);
        // From the evening before straight to its morning, then its noon.
        assert!(!tour.plan(at(11, 13_000), TIMES, 0));
        assert!(!tour.plan(at(12, 0), TIMES, 0));
        assert_eq!(tour.wait(at(12, 0), TIMES), Some(NOON));
        tour.came(at(12, NOON), TIMES, 0);
        assert_eq!(tour.due, Some(19));
        // The night of its day slept: nothing until the next one.
        for day in 12..19 {
            assert!(!tour.plan(at(day, NOON + 1), TIMES, 5));
            assert!(tour.wait(at(day, NOON + 1), TIMES) > Some(0), "{day}");
        }
        // Its whole day jumped over: the day after.
        assert_eq!(tour.wait(at(20, 0), TIMES), Some(NOON));
    }

    #[test]
    fn every_night_slept_for_a_year() {
        let (mut tour, mut came) = (Tour::default(), Vec::new());
        for day in 0..365 {
            for time in (0..13_000).step_by(10) {
                let clock = at(day, time);
                tour.plan(clock, TIMES, clock as u64 / 7);
                if tour.wait(clock, TIMES) == Some(0) {
                    came.push(day);
                    tour.came(clock, TIMES, clock as u64 / 7);
                }
            }
        }
        assert!(came.len() > 34, "{came:?}");
        assert!(came.windows(2).all(|d| (7..=10).contains(&(d[1] - d[0]))));
    }

    #[test]
    fn a_restart_changes_nothing() {
        let mut tour = Tour::default();
        tour.plan(at(3, 0), TIMES, 2);
        tour.last = "meute".into();
        let mut back = Tour::from_text(&tour.to_text());
        assert_eq!(back, tour);
        assert!(!back.plan(at(3, 20), TIMES, 1));
        assert_eq!(back, tour);
        assert_eq!(Tour::from_text("garbage\ndue x\n"), Tour::default());
    }

    #[test]
    fn a_clock_set_back_or_shorter_delays_plan_again() {
        let mut tour = due_on(112);
        assert!(tour.plan(at(0, 1000), TIMES, 1));
        assert_eq!(tour.due, Some(8));
        let daily = Times {
            days: 1,
            random_days: 0,
            hour: 18,
        };
        assert!(tour.plan(at(0, 1000), daily, 1));
        assert_eq!(tour.wait(at(1, 0), daily), Some(12_000));
    }

    #[test]
    fn never_with_no_days() {
        let never = Times { days: 0, ..TIMES };
        let mut tour = Tour::default();
        assert!(!tour.plan(at(3, NOON), never, 1));
        assert_eq!(due_on(1).wait(at(3, NOON), never), None);
    }
}
