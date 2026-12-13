// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `version_time.rs`.

use super::*;
use jiff::tz::Offset;
use std::time::{Duration, UNIX_EPOCH};

/// India's time zone, half an hour off the hour, so days start at 18:30 UTC.
fn india() -> TimeZone {
    TimeZone::fixed(Offset::from_seconds(5 * 3600 + 1800).unwrap())
}

/// The moment `hours` and `minutes` past midnight UTC on day 20,000 after
/// 1970 (2024-10-04).
fn utc(hours: u64, minutes: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_hours(24 * 20_000 + hours) + Duration::from_mins(minutes)
}

fn time(day: VersionDay, clock: &str) -> VersionTime {
    VersionTime {
        day,
        clock: clock.to_owned(),
    }
}

#[test]
fn recent_days_are_named_and_older_ones_dated_in_the_zone() {
    let now = utc(12, 0);
    assert_eq!(
        VersionTime::of(utc(10, 5), now, &india()),
        Some(time(VersionDay::Today, "15:35"))
    );
    // 18:29 UTC the day before is 23:59 yesterday in India.
    assert_eq!(
        VersionTime::of(utc(0, 0) - Duration::from_mins(5 * 60 + 31), now, &india()),
        Some(time(VersionDay::Yesterday, "23:59"))
    );
    assert_eq!(
        VersionTime::of(utc(0, 0) - Duration::from_hours(30), now, &TimeZone::UTC),
        Some(time(VersionDay::On("2024-10-02".to_owned()), "18:00"))
    );
    // A clock set back shows a later day by its date.
    assert_eq!(
        VersionTime::of(utc(48, 0), now, &TimeZone::UTC),
        Some(time(VersionDay::On("2024-10-06".to_owned()), "00:00"))
    );
}

#[test]
fn moments_past_the_calendar_have_no_name() {
    let far = UNIX_EPOCH + Duration::from_hours(24 * 365 * 9_000);
    assert_eq!(VersionTime::of(far, utc(12, 0), &TimeZone::UTC), None);
    assert_eq!(VersionTime::of(utc(12, 0), far, &TimeZone::UTC), None);
}
