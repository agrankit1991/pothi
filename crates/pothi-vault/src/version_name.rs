// SPDX-License-Identifier: MIT OR Apache-2.0

//! Names of version files (D53): the moment a version was kept, in UTC to
//! the millisecond, such as `2026-12-13T21-04-05.123Z.md`. Names sort by
//! time and read the same on every machine; hyphens stand in for colons,
//! which some file systems and sync tools refuse.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MILLIS_PER_DAY: u64 = 86_400_000;
const SUFFIX: &str = "Z.md";
/// The length of a name without its suffix: `2026-12-13T21-04-05.123`.
const STEM_LENGTH: usize = 23;

/// The file name for a version kept at `at`. A moment before 1970 is named
/// as 1970 began, and one after 9999 as 9999 ends, so every name has the
/// same shape.
pub(crate) fn file_name(at: SystemTime) -> String {
    let last = days_from_civil(10_000, 1, 1) * MILLIS_PER_DAY - 1;
    let millis = at.duration_since(UNIX_EPOCH).map_or(0, |since| {
        u64::try_from(since.as_millis()).map_or(last, |millis| millis.min(last))
    });
    let (year, month, day) = civil_from_days(millis / MILLIS_PER_DAY);
    let in_day = millis % MILLIS_PER_DAY;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}-{:02}-{:02}.{:03}{SUFFIX}",
        in_day / 3_600_000,
        in_day / 60_000 % 60,
        in_day / 1000 % 60,
        in_day % 1000
    )
}

/// When the version file named `name` was kept; `None` for a name
/// [`file_name`] would not give, so other files are left alone.
pub(crate) fn time_of(name: &str) -> Option<SystemTime> {
    let stem = name.strip_suffix(SUFFIX)?;
    if stem.len() != STEM_LENGTH || !stem.is_ascii() {
        return None;
    }
    let number = |from: usize, to: usize| -> Option<u64> {
        let digits = &stem[from..to];
        digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| digits.parse().ok())
            .flatten()
    };
    let year = number(0, 4).filter(|year| *year >= 1970)?;
    let month = number(5, 7).filter(|month| (1..=12).contains(month))?;
    let day = number(8, 10).filter(|day| (1..=31).contains(day))?;
    let millis = days_from_civil(year, month, day) * MILLIS_PER_DAY
        + number(11, 13)? * 3_600_000
        + number(14, 16)? * 60_000
        + number(17, 19)? * 1000
        + number(20, 23)?;
    let at = UNIX_EPOCH + Duration::from_millis(millis);
    // Only the canonical spelling counts: this turns away 30 February,
    // hour 25 and separators other than the ones `file_name` writes.
    (file_name(at) == name).then_some(at)
}

/// The UTC date `days` after 1 January 1970, as year, month and day
/// (Howard Hinnant's `civil_from_days`, for days on or after 1970).
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

/// The days from 1 January 1970 to the UTC date `year`-`month`-`day`, for
/// dates on or after 1970 (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: u64, month: u64, day: u64) -> u64 {
    let year = year - u64::from(month <= 2);
    let era = year / 400;
    let year_of_era = year - era * 400;
    let month_from_march = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests;
