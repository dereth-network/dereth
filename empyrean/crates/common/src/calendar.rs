//! Not ACE: each era's calendar, the start of its game time (`Timers.PortalYearTicks`).
//!
//! The client shows the date from the game time the server sends, through the region record's
//! game-time table. Every era keeps AC1's table: day 0 of year 10 P.Y. begins 3,600 s before game
//! time 0, a day is 7,620 s, a year 360 days, and its seasons begin every 30 days from Morningthaw
//! (Leafcull at day 210).
//!
//! An era starts its game time one of two ways ([`Calendar`]): ACE's, the seconds since the retail
//! servers closed, or at a day of its own chosen for the world's launch, game time running on with
//! real time from there. The launch is the moment `[era] launched_at` gives, else the start the
//! world's pack carries ([`WorldCalendar`]).

use serde::{Deserialize, Serialize};

use crate::dotnet::datetime::DotNetDateTime;

/// The seconds of a day.
pub const DAY_SECONDS: f64 = 7620.0;

/// The days of a year.
pub const DAYS_IN_A_YEAR: i32 = 360;

/// The year of game time 0.
pub const ZERO_YEAR: i32 = 10;

/// The seconds into its year that game time 0 is.
pub const ZERO_TIME_OF_YEAR: f64 = 3600.0;

/// The day of the year Leafcull begins, counted from 0.
pub const LEAFCULL: i32 = 210;

/// How an era's game time starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Calendar {
    /// ACE's: the seconds since the retail servers closed (`DerethDateTime.UtcNowToEMUTime`).
    SinceRetailClosed,
    /// At the world's launch (`[era] launched_at`), game time is `at_launch`; it runs on with real
    /// time from there.
    FromLaunch { at_launch: f64 },
}

/// The game time at which day `day` (from 0) of year `year` begins.
#[must_use]
pub const fn day_begins(year: i32, day: i32) -> f64 {
    (year - ZERO_YEAR) as f64 * DAYS_IN_A_YEAR as f64 * DAY_SECONDS + day as f64 * DAY_SECONDS
        - ZERO_TIME_OF_YEAR
}

/// The year, the day of the year (from 0) and the seconds into the day that game time `t` is, as
/// the client reads it.
#[must_use]
pub fn date_of(t: f64) -> (i32, i32, f64) {
    let year_seconds = f64::from(DAYS_IN_A_YEAR) * DAY_SECONDS;
    let y = t + ZERO_TIME_OF_YEAR;
    let years = (y / year_seconds).floor();
    let into_year = y - years * year_seconds;
    let day = (into_year / DAY_SECONDS).floor();
    #[allow(clippy::cast_possible_truncation)]
    (
        years as i32 + ZERO_YEAR,
        day as i32,
        into_year - day * DAY_SECONDS,
    )
}

impl Calendar {
    /// Whether the era's game time starts at the world's launch, which its configuration must
    /// then give.
    #[must_use]
    pub const fn needs_launch(self) -> bool {
        matches!(self, Self::FromLaunch { .. })
    }

    /// The game time at `now` of a world started at its launch `launched_at`; `None` for ACE's
    /// calendar, which reads its own clock.
    #[must_use]
    pub fn from_launch(self, now: DotNetDateTime, launched_at: DotNetDateTime) -> Option<f64> {
        match self {
            Self::SinceRetailClosed => None,
            Self::FromLaunch { at_launch } => Some(at_launch + (now - launched_at).total_seconds()),
        }
    }
}

/// A moment in UTC as a configuration writes it: `YYYY-MM-DDTHH:MM:SS`, with `Z` after it or not,
/// `T` or a space between the day and the time, or a day alone for its midnight.
///
/// # Errors
/// Text that is not such a moment, as a sentence.
pub fn parse_utc(text: &str) -> Result<DotNetDateTime, String> {
    let bad = || format!("{text:?} is not a moment in UTC, as 2026-12-01T00:00:00Z");
    let t = text.trim();
    let t = t.strip_suffix('Z').unwrap_or(t);
    let (day, time) = match t.split_once(['T', ' ']) {
        Some((d, h)) => (d, Some(h)),
        None => (t, None),
    };
    let numbers = |s: &str, sep: char, n: usize| -> Option<Vec<i32>> {
        let parts: Vec<&str> = s.split(sep).collect();
        (parts.len() == n
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
        .then(|| parts.iter().filter_map(|p| p.parse().ok()).collect())
        .filter(|v: &Vec<i32>| v.len() == n)
    };
    let d = numbers(day, '-', 3).ok_or_else(bad)?;
    let h = match time {
        Some(time) => numbers(time, ':', 3).ok_or_else(bad)?,
        None => vec![0, 0, 0],
    };
    let days_in = |y: i32, m: i32| match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let ok = (1..=9999).contains(&d[0])
        && (1..=12).contains(&d[1])
        && (1..=days_in(d[0], d[1])).contains(&d[2])
        && (0..24).contains(&h[0])
        && (0..60).contains(&h[1])
        && (0..60).contains(&h[2]);
    if !ok {
        return Err(bad());
    }
    Ok(DotNetDateTime::new_hms(d[0], d[1], d[2], h[0], h[1], h[2]))
}

/// Not ACE (V568): when a world's calendar starts, as its world repository says, carried in its
/// `world.pack`: the launch of a world whose era's calendar starts at it, unless the operator's
/// `[era] launched_at` gives another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldCalendar {
    /// The moment in UTC (`2026-12-01T00:00:00Z`).
    pub starts_at: String,
}

impl WorldCalendar {
    /// The calendar a world file (`world.toml`) gives: its `[calendar] starts_at`, else the first
    /// moment of the month its base opens (`[base] month`); `None` when it names neither.
    ///
    /// # Errors
    /// A file that is not TOML, or a start that is not a moment in UTC.
    pub fn of_world_file(text: &str) -> Result<Option<Self>, String> {
        let world: toml::Table = text.parse().map_err(|e| format!("{e}"))?;
        let named = |table: &str, key: &str| {
            world
                .get(table)
                .and_then(|t| t.get(key))
                .and_then(toml::Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        let Some(starts_at) = named("calendar", "starts_at")
            .or_else(|| named("base", "month").map(|m| format!("{m}-01T00:00:00Z")))
        else {
            return Ok(None);
        };
        let calendar = Self { starts_at };
        calendar.check()?;
        Ok(Some(calendar))
    }

    /// The moment the calendar starts.
    ///
    /// # Errors
    /// A start that is not a moment in UTC.
    pub fn start(&self) -> Result<DotNetDateTime, String> {
        parse_utc(&self.starts_at)
    }

    /// # Errors
    /// A start that is not a moment in UTC.
    pub fn check(&self) -> Result<(), String> {
        self.start()
            .map(|_| ())
            .map_err(|why| format!("the calendar's start: {why}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Divergence: V568
    /// A world file's calendar starts at its `[calendar] starts_at`, else at the first moment of the
    /// month its base opens; a world naming neither has none, and a start that is not a moment in
    /// UTC is refused.
    #[test]
    fn a_world_files_calendar_starts_at_its_starts_at_else_the_month_its_base_opens() {
        let start = |text: &str| WorldCalendar::of_world_file(text).map(|c| c.map(|c| c.starts_at));
        assert_eq!(
            start(
                "[base]\nmonth = \"2026-12\"\n[calendar]\nstarts_at = \"2026-12-05T18:00:00Z\"\n"
            ),
            Ok(Some("2026-12-05T18:00:00Z".to_owned()))
        );
        // Not launched yet: the month the base opens.
        assert_eq!(
            start("[base]\nmonth = \"2026-12\"\n[calendar]\nstarts_at = \"\"\n"),
            Ok(Some("2026-12-01T00:00:00Z".to_owned()))
        );
        assert_eq!(
            start("key = \"w\"\n[calendar]\ntable = \"ac1\"\n"),
            Ok(None)
        );
        let refused = start("[calendar]\nstarts_at = \"December\"\n").unwrap_err();
        assert!(refused.contains("is not a moment in UTC"), "{refused}");
        assert_eq!(
            WorldCalendar {
                starts_at: "2026-12-01T00:00:00Z".into()
            }
            .start(),
            Ok(DotNetDateTime::new_hms(2026, 12, 1, 0, 0, 0))
        );
    }
}
