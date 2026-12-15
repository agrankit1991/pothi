// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `note_template.rs`. As its child module they reach
//! its private items.

use super::*;
use jiff::tz::Offset;
use std::time::{Duration, UNIX_EPOCH};

fn values() -> TemplateValues {
    TemplateValues {
        date: "2026-12-16".to_owned(),
        time: "21:04".to_owned(),
        title: "Plan".to_owned(),
    }
}

#[test]
fn placeholders_are_replaced_by_what_they_stand_for() {
    let filled = values().fill("# {{title}}\n\nOn {{date}} at {{ time }}, {{DATE}} again.\n");
    assert_eq!(
        filled,
        "# Plan\n\nOn 2026-12-16 at 21:04, 2026-12-16 again.\n"
    );
    assert_eq!(values().fill(""), "");
    assert_eq!(values().fill("no placeholders"), "no placeholders");
}

#[test]
fn other_names_and_stray_braces_stay_as_written() {
    assert_eq!(
        values().fill("{{author}} {{ }} {{date} {date}} }}{{ {{"),
        "{{author}} {{ }} {{date} {date}} }}{{ {{"
    );
    // Braces before a real placeholder do not hide it.
    assert_eq!(values().fill("{{{{date}}}}"), "{{2026-12-16}}");
    assert_eq!(values().fill("{{x {{title}}"), "{{x Plan");
}

#[test]
fn what_is_put_in_is_not_read_again() {
    let tricky = values().titled("{{date}}");
    assert_eq!(tricky.fill("{{title}} {{date}}"), "{{date}} 2026-12-16");
}

#[test]
fn the_values_are_the_moment_in_the_zone() {
    // 23:05 UTC on day 20,000 after 1970 (2024-10-04).
    let at = UNIX_EPOCH + Duration::from_hours(24 * 20_000 + 23) + Duration::from_mins(5);
    let utc = TemplateValues::at(at, &TimeZone::UTC, "Plan").unwrap();
    assert_eq!(
        utc,
        TemplateValues {
            date: "2024-10-04".to_owned(),
            time: "23:05".to_owned(),
            title: "Plan".to_owned(),
        }
    );
    // Past midnight in India's zone, half an hour off the hour.
    let india = TimeZone::fixed(Offset::from_seconds(5 * 3600 + 1800).unwrap());
    let there = TemplateValues::at(at, &india, "Plan").unwrap();
    assert_eq!(
        (there.date.as_str(), there.time.as_str()),
        ("2024-10-05", "04:35")
    );
    let far = UNIX_EPOCH + Duration::from_secs(400_000_000_000);
    assert_eq!(TemplateValues::at(far, &TimeZone::UTC, "Plan"), None);
}
