// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `idle_lock.rs`.

use super::*;

fn settings(minutes: i64) -> EncryptedVaultSettings {
    EncryptedVaultSettings {
        lock_after_minutes: Some(minutes),
    }
}

#[test]
fn a_vault_left_alone_for_the_limit_is_due_and_activity_starts_the_count_again() {
    let mut lock = IdleLock::default();
    assert_eq!(lock.limit, Duration::from_mins(15));
    let start = Instant::now();
    assert!(
        !lock.is_due(start + Duration::from_secs(100_000)),
        "nothing is counted before an unlock"
    );

    lock.active(start);
    assert!(!lock.is_due(start));
    assert!(!lock.is_due(start + Duration::from_secs(15 * 60 - 1)));
    assert!(lock.is_due(start + Duration::from_mins(15)));

    lock.active(start + Duration::from_secs(600));
    assert!(!lock.is_due(start + Duration::from_mins(15)));
    assert!(lock.is_due(start + Duration::from_mins(25)));
    // A moment before the last activity, as late ticks can carry, is not
    // after it.
    assert!(!lock.is_due(start));
}

#[test]
fn the_limit_comes_from_the_settings_within_a_day() {
    assert_eq!(
        IdleLock::new(&EncryptedVaultSettings::default()),
        (IdleLock::default(), None)
    );
    for (asked, seconds) in [(1, 60), (5, 300), (1440, 86_400)] {
        let (lock, problem) = IdleLock::new(&settings(asked));
        assert_eq!(lock.limit, Duration::from_secs(seconds));
        assert_eq!(problem, None);
    }
    for refused in [0, -5, 1441, i64::MAX] {
        let (lock, problem) = IdleLock::new(&settings(refused));
        assert_eq!(lock, IdleLock::default(), "{refused}");
        assert_eq!(
            problem,
            Some(format!(
                "encrypted_vaults.lock_after_minutes is {refused}: use 1 to 1440"
            ))
        );
    }
}

#[test]
fn a_changed_limit_keeps_counting_from_the_last_activity() {
    let start = Instant::now();
    let mut lock = IdleLock::default();
    lock.active(start);
    assert_eq!(lock.minutes(), 15);
    let (shorter, problem) = IdleLock::new(&settings(5));
    assert_eq!(problem, None);
    let shorter = shorter.since(&lock);
    assert_eq!(shorter.minutes(), 5);
    assert!(!shorter.is_due(start + Duration::from_mins(4)));
    assert!(shorter.is_due(start + Duration::from_mins(5)));
    // A lock that has seen no activity passes none on.
    let untouched = IdleLock::new(&settings(5)).0.since(&IdleLock::default());
    assert!(!untouched.is_due(start + Duration::from_mins(50)));
}
