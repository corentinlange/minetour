//! A day in a village: when each person sleeps, works, goes out to the
//! square or the bar, and goes home. Each has their own hours, a little off
//! the others' and changing from day to day, so the streets fill in the
//! morning, are busiest in the afternoon, empty in the evening and are
//! deserted at night.
use crate::people::{Job, Resident};
use crate::rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Activity {
    /// In bed.
    Sleep,
    /// Indoors at home, awake: the light on after dark.
    Home,
    /// At their job.
    Work,
    /// On the square: chatting, sitting, watching.
    Square,
    /// A drink at the bar.
    Bar,
    /// The police's night watch, at the station or on the square.
    Watch,
}

impl Activity {
    #[cfg(test)]
    pub fn outdoors(self) -> bool {
        matches!(self, Activity::Square)
    }

    /// What `/village debug` calls it.
    pub fn name(self) -> &'static str {
        match self {
            Activity::Sleep => "dort",
            Activity::Home => "chez soi",
            Activity::Work => "travaille",
            Activity::Square => "sur la place",
            Activity::Bar => "au bar",
            Activity::Watch => "de garde",
        }
    }
}

/// The hour of the day (0 to 24, 0 at midnight) at the game's `day_time`
/// (0 is 6 in the morning).
pub fn hour(day_time: i64) -> f64 {
    (day_time + 6000).rem_euclid(24000) as f64 / 1000.0
}

/// Which day it is, counted from the world's first morning.
pub fn day(day_time: i64) -> i64 {
    (day_time + 6000).div_euclid(24000)
}

/// What `r` does at `day_time`.
pub fn activity(r: &Resident, day_time: i64) -> Activity {
    let h = hour(day_time);
    let d = day(day_time);
    // Their own lag today, up to an hour and a half.
    let lag = |what: u64| rng::unit(&[r.seed, d as u64, what]) * 1.5;
    let wake = 6.0 + lag(1);
    let bed = 21.5 + r.night_owl * 1.5 + lag(2) * 0.5;
    if r.night_watch {
        return match h {
            h if !(7.0..21.0).contains(&h) => Activity::Watch,
            h if h < 15.0 => Activity::Sleep,
            _ => free_time(r, d, h),
        };
    }
    if h < wake || h >= bed.min(24.0) {
        return Activity::Sleep;
    }
    let (start, end) = match r.job {
        Job::None => (24.0, 24.0),
        Job::Bar(_) => (11.0, 23.5),
        Job::Shop(_) => (8.5, 19.0),
        Job::Police(_) => (8.0, 18.0),
        Job::Field(_) => (7.5, 18.0),
    };
    let lunch = (12.0..13.5).contains(&h) && !matches!(r.job, Job::Bar(_));
    if h >= start + lag(3) * 0.3 && h < end && !lunch {
        return Activity::Work;
    }
    if h < 8.0 || h >= 20.0 + r.night_owl * 1.5 {
        // Up early or late: at home, but a night owl at the bar.
        if h >= 20.0 && r.night_owl > 0.85 {
            return Activity::Bar;
        }
        return Activity::Home;
    }
    free_time(r, d, h)
}

/// What they do with free time between 8 and 20: changes every hour and a
/// half, the square most during the day, more at home in the evening.
fn free_time(r: &Resident, d: i64, h: f64) -> Activity {
    let slot = (h / 1.5) as u64;
    let roll = rng::unit(&[r.seed, d as u64, slot, 7]);
    let evening = h >= 18.0;
    let square = if evening { 0.25 } else { 0.45 } + 0.35 * r.sociable;
    let bar = if evening { 0.25 } else { 0.12 };
    if roll < square {
        Activity::Square
    } else if roll < square + bar {
        Activity::Bar
    } else {
        Activity::Home
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::residents;
    use crate::plan::{Plan, Style};

    fn people() -> Vec<Resident> {
        let mut flat = |_: i32, _: i32| Some(64);
        let plan = Plan::generate(11, 3, Style::Plains, [0, 0], &mut flat).unwrap();
        residents(&plan)
    }

    /// `day_time` of an hour of the first day.
    fn at(h: f64) -> i64 {
        ((h - 6.0) * 1000.0) as i64 + 24000
    }

    fn share(people: &[Resident], h: f64, what: impl Fn(Activity) -> bool) -> f64 {
        let n = people.iter().filter(|r| what(activity(r, at(h)))).count();
        n as f64 / people.len() as f64
    }

    #[test]
    fn hours_and_days() {
        assert_eq!(hour(0), 6.0);
        assert_eq!(hour(6000), 12.0);
        assert_eq!(hour(18000), 0.0);
        assert_eq!(day(17999), 0);
        assert_eq!(day(18000), 1);
    }

    #[test]
    fn everyone_sleeps_at_three_in_the_morning_but_the_watch() {
        let people = people();
        for r in &people {
            let a = activity(r, at(3.0));
            if r.night_watch {
                assert_eq!(a, Activity::Watch);
            } else {
                assert_eq!(a, Activity::Sleep, "{}", r.name);
            }
        }
    }

    #[test]
    fn the_streets_are_busiest_in_the_afternoon() {
        let people = people();
        let out = |a: Activity| a.outdoors();
        let (morning, afternoon, evening, night) = (
            share(&people, 7.0, out),
            share(&people, 15.0, out),
            share(&people, 21.0, out),
            share(&people, 1.0, out),
        );
        assert!(afternoon > 0.25, "{afternoon}");
        assert!(
            afternoon > morning && afternoon > evening,
            "{morning} {afternoon} {evening}"
        );
        assert_eq!(night, 0.0);
        // Most work in the morning, nobody at 3.
        let working = share(&people, 10.0, |a| a == Activity::Work);
        assert!(working > 0.1, "{working}");
        // Home in the evening, asleep later.
        assert!(share(&people, 21.0, |a| a == Activity::Home) > 0.3);
        assert!(share(&people, 23.9, |a| a == Activity::Sleep) > 0.5);
    }

    #[test]
    fn a_day_is_the_same_twice_but_not_every_day() {
        let people = people();
        let r = &people[0];
        for h in 0..24 {
            assert_eq!(activity(r, at(f64::from(h))), activity(r, at(f64::from(h))));
        }
        let days: Vec<Vec<Activity>> = (0..4)
            .map(|d| {
                (16..40)
                    .map(|h| activity(r, d * 24000 + at(f64::from(h) / 2.0)))
                    .collect()
            })
            .collect();
        assert!(days.windows(2).any(|w| w[0] != w[1]));
    }
}
