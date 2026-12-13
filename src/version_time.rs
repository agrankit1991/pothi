// SPDX-License-Identifier: MIT OR Apache-2.0

//! When a version of a note was kept, as the version history names it
//! (D53): the time of day in the computer's time zone, with "Today" or
//! "Yesterday" for recent days and the date (`2026-12-12`) for older ones.
//! Dates in that form read the same in every language, so only the two
//! words are translated.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use std::time::SystemTime;

/// The day part of a [`VersionTime`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VersionDay {
    /// The day it is now.
    Today,
    /// The day before.
    Yesterday,
    /// Another day, as `2026-12-12`.
    On(String),
}

/// When a version was kept, in a time zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VersionTime {
    /// Its day.
    pub(crate) day: VersionDay,
    /// Its time of day, as `21:04`.
    pub(crate) clock: String,
}

impl VersionTime {
    /// When `saved_at` was in `zone`, its day named from where `now` falls
    /// in the same zone; `None` for a moment past what the calendar holds
    /// (the year 9999).
    pub(crate) fn of(saved_at: SystemTime, now: SystemTime, zone: &TimeZone) -> Option<Self> {
        let at = Timestamp::try_from(saved_at)
            .ok()?
            .to_zoned_datetime(zone.clone());
        let today = Timestamp::try_from(now)
            .ok()?
            .to_zoned_datetime(zone.clone())
            .date();
        let date = at.date();
        let day = if date == today {
            VersionDay::Today
        } else if today.yesterday().is_ok_and(|yesterday| yesterday == date) {
            VersionDay::Yesterday
        } else {
            VersionDay::On(date.to_string())
        };
        Some(Self {
            day,
            clock: format!("{:02}:{:02}", at.hour(), at.minute()),
        })
    }
}

#[cfg(test)]
mod tests;
