// SPDX-License-Identifier: MIT OR Apache-2.0

//! When a note's earlier text is kept as a version, and which versions stay
//! as they age (D53, the user's schedule): every version for two weeks,
//! then the newest of each day up to three months, then the newest of each
//! week for good.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAY: Duration = Duration::from_hours(24);
/// The least time between two versions a save keeps on its own.
pub(crate) const INTERVAL: Duration = Duration::from_mins(5);
/// How long every version stays.
const EVERY_VERSION_FOR: Duration = Duration::from_hours(14 * 24);
/// How long the newest version of each day stays; past it, the newest of
/// each week.
const DAILY_FOR: Duration = Duration::from_hours(90 * 24);

/// Whether a save that replaces a note's text keeps that text, given when
/// the note's `newest` version was kept: when it has none, or when the
/// newest lies at least [`INTERVAL`] from `now` either way. A newest version
/// slightly ahead of `now` is recent (versions kept in one millisecond are
/// named a millisecond apart); one far ahead means the clock went back, and
/// must not stop versions for as long.
pub(crate) fn is_due(newest: Option<SystemTime>, now: SystemTime) -> bool {
    newest.is_none_or(|newest| {
        let apart = now
            .duration_since(newest)
            .unwrap_or_else(|ahead| ahead.duration());
        apart >= INTERVAL
    })
}

/// Which of the versions kept at the moments in `saved` (any order) to
/// remove at `now`, by their places in `saved`, in order. A version from
/// the future stays.
pub(crate) fn to_thin(saved: &[SystemTime], now: SystemTime) -> Vec<usize> {
    let mut newest_in = HashMap::new();
    for (index, at) in saved.iter().enumerate() {
        if let Some(bucket) = bucket(*at, now) {
            newest_in
                .entry(bucket)
                .and_modify(|kept: &mut usize| {
                    if saved[*kept] < *at {
                        *kept = index;
                    }
                })
                .or_insert(index);
        }
    }
    (0..saved.len())
        .filter(|index| {
            bucket(saved[*index], now).is_some_and(|bucket| newest_in.get(&bucket) != Some(index))
        })
        .collect()
}

/// How often a version kept at `at` is kept at `now`: `None` while every
/// version stays, otherwise the day or week (Monday to Sunday, UTC) of
/// which only the newest version stays.
fn bucket(at: SystemTime, now: SystemTime) -> Option<(Thinning, u64)> {
    let age = now.duration_since(at).unwrap_or_default();
    let day = at
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() / DAY.as_secs());
    if age < EVERY_VERSION_FOR {
        None
    } else if age < DAILY_FOR {
        Some((Thinning::Daily, day))
    } else {
        // 1 January 1970 was a Thursday, so weeks counted from three days
        // later start on Mondays.
        Some((Thinning::Weekly, (day + 3) / 7))
    }
}

/// The span of time of which only the newest version stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Thinning {
    Daily,
    Weekly,
}

#[cfg(test)]
mod tests;
