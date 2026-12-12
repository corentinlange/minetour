//! The date and time in France, for photo captions and the phone's clock,
//! without a time zone database: central European time, summer time from
//! the last Sunday of March to the last Sunday of October (1:00 UTC).
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Local {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    /// 0 for Sunday.
    pub weekday: u32,
}

impl Local {
    /// `12/12 21:04`.
    pub fn short(&self) -> String {
        format!(
            "{:02}/{:02} {:02}:{:02}",
            self.day, self.month, self.hour, self.minute
        )
    }

    /// `21:04`.
    pub fn time(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// `samedi 12 décembre`.
    pub fn date(&self) -> String {
        const DAYS: [&str; 7] = [
            "dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi",
        ];
        const MONTHS: [&str; 12] = [
            "janvier",
            "février",
            "mars",
            "avril",
            "mai",
            "juin",
            "juillet",
            "août",
            "septembre",
            "octobre",
            "novembre",
            "décembre",
        ];
        format!(
            "{} {} {}",
            DAYS[self.weekday as usize % 7],
            self.day,
            MONTHS[(self.month as usize + 11) % 12]
        )
    }
}

/// The time of day in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameTime {
    /// From 1, the day the world began.
    pub day: i64,
    pub hour: u32,
    pub minute: u32,
}

impl GameTime {
    /// `14:05`.
    pub fn time(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// From 19:00 to 6:00, when the sun is down.
    pub fn is_night(&self) -> bool {
        self.hour >= 19 || self.hour < 6
    }
}

/// The world's time of day from its clock, in ticks: 0 is 6:00 on the
/// first day, and a day is 24000 ticks.
pub fn game_time(ticks: i64) -> GameTime {
    let in_day = (ticks + 6000).rem_euclid(24_000) as u32;
    GameTime {
        day: ticks.div_euclid(24_000) + 1,
        hour: in_day / 1000,
        minute: in_day % 1000 * 60 / 1000,
    }
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Unix time `secs` in France.
pub fn local(secs: i64) -> Local {
    let (year, _, _) = civil(secs.div_euclid(86400));
    let summer = last_sunday(year, 3) * 86400 + 3600..last_sunday(year, 10) * 86400 + 3600;
    let offset = if summer.contains(&secs) { 7200 } else { 3600 };
    let secs = secs + offset;
    let (year, month, day) = civil(secs.div_euclid(86400));
    let time = secs.rem_euclid(86400);
    // 1970-01-01 was a Thursday.
    let weekday = (secs.div_euclid(86400) + 4).rem_euclid(7) as u32;
    Local {
        year,
        month,
        day,
        hour: (time / 3600) as u32,
        minute: (time % 3600 / 60) as u32,
        weekday,
    }
}

/// The day (days since 1970-01-01) of `month`'s last Sunday.
fn last_sunday(year: i64, month: u32) -> i64 {
    let last = days(year, month + 1, 1) - 1;
    // 1970-01-01 was a Thursday: day 3 is the first Sunday.
    last - (last - 3).rem_euclid(7)
}

/// Days since 1970-01-01 of a date (Howard Hinnant's `days_from_civil`).
fn days(year: i64, month: u32, day: u32) -> i64 {
    let (year, month) = if month > 12 {
        (year + 1, month - 12)
    } else {
        (year, month)
    };
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = (i64::from(month) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The date of day `days` since 1970-01-01 (`civil_from_days`).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_world_clock_starts_at_six() {
        assert_eq!(game_time(0).time(), "06:00");
        assert_eq!(game_time(6000).time(), "12:00");
        assert_eq!(game_time(18_000).time(), "00:00");
        assert_eq!(game_time(18_000).day, 1);
        assert_eq!(game_time(24_500).time(), "06:30");
        assert_eq!(game_time(24_500).day, 2);
        assert!(game_time(13_500).is_night() && !game_time(1000).is_night());
    }

    #[test]
    fn dates_round_trip() {
        for (y, m, d) in [(1970, 1, 1), (2000, 2, 29), (2026, 12, 12), (2027, 3, 1)] {
            assert_eq!(civil(days(y, m, d)), (y, m, d));
        }
        assert_eq!(days(1970, 1, 1), 0);
    }

    #[test]
    fn winter_and_summer_time() {
        // 2026-12-12 20:04 UTC is 21:04 in Paris.
        let winter = days(2026, 12, 12) * 86400 + 20 * 3600 + 4 * 60;
        assert_eq!(local(winter).short(), "12/12 21:04");
        assert_eq!(local(winter).time(), "21:04");
        assert_eq!(local(winter).date(), "samedi 12 décembre");
        // 2026-07-14 10:00 UTC is noon.
        let summer = days(2026, 7, 14) * 86400 + 10 * 3600;
        assert_eq!(local(summer).hour, 12);
        // Summer time 2026 starts on 29 March at 1:00 UTC.
        assert_eq!(last_sunday(2026, 3), days(2026, 3, 29));
        assert_eq!(last_sunday(2026, 10), days(2026, 10, 25));
        let switch = days(2026, 3, 29) * 86400 + 3600;
        assert_eq!(local(switch - 1).hour, 1);
        assert_eq!(local(switch).hour, 3);
    }
}
