// SPDX-License-Identifier: MIT OR Apache-2.0

//! When an encrypted vault left alone locks itself (D56): after a stretch
//! with no key press and no click in Pothi, so notes do not stay readable
//! on screen and in memory once the user has walked away.

use serde::Deserialize;
use std::time::{Duration, Instant};

/// The minutes a vault stays unlocked without activity when the config
/// file names none.
pub(crate) const DEFAULT_MINUTES: u32 = 15;

/// The longest stretch the config file may ask for: a day.
const MOST_MINUTES: i64 = 24 * 60;

/// The `[encrypted_vaults]` section of the config file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(crate) struct EncryptedVaultSettings {
    /// The minutes without a key press or click after which an open
    /// encrypted vault locks, from 1 to 1440; [`DEFAULT_MINUTES`] when
    /// left out.
    pub(crate) lock_after_minutes: Option<i64>,
}

/// How long an encrypted vault may be left alone, and when it was last
/// used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IdleLock {
    limit: Duration,
    /// The last key press or click; `None` until the first is told.
    last_activity: Option<Instant>,
}

impl Default for IdleLock {
    fn default() -> Self {
        Self {
            limit: minutes(DEFAULT_MINUTES),
            last_activity: None,
        }
    }
}

impl IdleLock {
    /// The lock the settings describe, with what to tell the user when the
    /// setting can't be used and the default stands in.
    pub(crate) fn new(settings: &EncryptedVaultSettings) -> (Self, Option<String>) {
        let Some(asked) = settings.lock_after_minutes else {
            return (Self::default(), None);
        };
        match u32::try_from(asked) {
            Ok(asked) if (1..=MOST_MINUTES).contains(&i64::from(asked)) => (
                Self {
                    limit: minutes(asked),
                    last_activity: None,
                },
                None,
            ),
            _ => (
                Self::default(),
                Some(format!(
                    "encrypted_vaults.lock_after_minutes is {asked}: use 1 to {MOST_MINUTES}"
                )),
            ),
        }
    }

    /// This lock with `earlier`'s record of when the user was last
    /// active: a limit changed while Pothi runs starts no new wait.
    #[must_use]
    pub(crate) fn since(mut self, earlier: &Self) -> Self {
        self.last_activity = earlier.last_activity;
        self
    }

    /// The whole minutes the vault may be left alone, for showing the
    /// setting in use.
    pub(crate) fn minutes(&self) -> u32 {
        u32::try_from(self.limit.as_secs() / 60).unwrap_or(u32::MAX)
    }

    /// Takes in that the user pressed a key or clicked at `now`, or that a
    /// vault was unlocked then.
    pub(crate) fn active(&mut self, now: Instant) {
        self.last_activity = Some(now);
    }

    /// Whether the vault has been left alone for the whole limit at `now`.
    /// Never before any activity was told: the count starts at an unlock.
    pub(crate) fn is_due(&self, now: Instant) -> bool {
        self.last_activity
            .is_some_and(|last| now.saturating_duration_since(last) >= self.limit)
    }
}

fn minutes(count: u32) -> Duration {
    Duration::from_secs(u64::from(count) * 60)
}

#[cfg(test)]
mod tests;
