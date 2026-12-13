// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `version_schedule.rs`. As its child module they reach its
//! private items.

use super::*;

/// Noon on day 20,000 after 1970 (a Saturday), so the days and weeks the
/// tests use are fixed.
fn now() -> SystemTime {
    UNIX_EPOCH + DAY * 20_000 + Duration::from_hours(12)
}

fn ago(days: u32, hours: u32) -> SystemTime {
    now() - DAY * days - Duration::from_hours(u64::from(hours))
}

#[test]
fn a_save_keeps_a_version_at_most_once_per_interval() {
    assert!(is_due(None, now()));
    assert!(!is_due(Some(now() - Duration::from_mins(4)), now()));
    assert!(is_due(Some(now() - INTERVAL), now()));
    // A version named a moment ahead is recent; the clock set back by as
    // much as the interval is not.
    assert!(!is_due(Some(now() + Duration::from_millis(2)), now()));
    assert!(is_due(Some(now() + INTERVAL), now()));
}

#[test]
fn every_version_stays_for_two_weeks() {
    let saved = [ago(0, 1), ago(0, 2), ago(13, 0), ago(13, 1), now() + DAY];
    assert_eq!(to_thin(&saved, now()), Vec::<usize>::new());
}

#[test]
fn up_to_three_months_the_newest_of_each_day_stays() {
    // Three on day 19,980 (hours 9 to 11), one on the day before.
    let saved = [ago(20, 2), ago(20, 1), ago(20, 3), ago(21, 0), ago(89, 0)];
    assert_eq!(to_thin(&saved, now()), [0, 2]);
}

#[test]
fn after_three_months_the_newest_of_each_week_stays() {
    // Days 19,900 and 19,901 share a week (Monday 19,898 to Sunday
    // 19,904); day 19,910 is in a later one.
    let saved = [ago(100, 0), ago(99, 0), ago(90, 0), ago(400, 0)];
    assert_eq!(to_thin(&saved, now()), [0]);
}

#[test]
fn equal_moments_keep_the_first() {
    let saved = [ago(30, 0), ago(30, 0)];
    assert_eq!(to_thin(&saved, now()), [1]);
}
