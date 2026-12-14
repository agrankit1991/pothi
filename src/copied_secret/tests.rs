// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;

fn secret(text: &str) -> SecretText {
    SecretText::from(text.to_owned())
}

/// A secret copied at `start` whose time has run out and whose check is
/// under way.
fn due(start: Instant) -> CopiedSecret {
    let mut copied = CopiedSecret::default();
    copied.copied(secret("the key"), start);
    assert!(copied.is_due(start + HOLD));
    copied
}

#[test]
fn a_copied_secret_is_due_off_once_after_its_time() {
    let start = Instant::now();
    let mut copied = CopiedSecret::default();
    assert!(!copied.is_held());
    assert!(!copied.is_due(start + HOLD), "nothing was copied");

    copied.copied(secret("the key"), start);
    assert!(copied.is_held());
    assert!(!copied.is_due(start + HOLD / 2));
    assert!(copied.is_held());
    assert!(copied.is_due(start + HOLD));
    // The check is under way: no timer, and no second read.
    assert!(!copied.is_held());
    assert!(!copied.is_due(start + HOLD * 2));
}

#[test]
fn the_clipboard_is_emptied_unless_it_shows_other_text() {
    let start = Instant::now();
    assert!(due(start).checked(Some(&secret("the key"))));
    assert!(due(start).checked(None), "it may still hold the key");
    assert!(due(start).checked(Some(&secret(""))));
    assert!(!due(start).checked(Some(&secret("a shopping list"))));

    // Either way the wait is over.
    let mut copied = due(start);
    assert!(copied.checked(None));
    assert!(!copied.checked(None));
    assert!(!copied.is_held());
}

#[test]
fn a_secret_copied_again_starts_its_time_over() {
    let start = Instant::now();
    let later = start + Duration::from_secs(20);
    let mut copied = CopiedSecret::default();
    copied.copied(secret("the key"), start);
    copied.copied(secret("the key"), later);
    assert!(!copied.is_due(start + HOLD));
    assert!(copied.is_due(later + HOLD));

    // A copy made while the clipboard is being read outlives that read.
    let mut copied = due(start);
    copied.copied(secret("the key"), later);
    assert!(!copied.checked(Some(&secret("the key"))));
    assert!(copied.is_held());
    assert!(copied.is_due(later + HOLD));
}

#[test]
fn a_read_nobody_asked_for_empties_nothing() {
    let mut copied = CopiedSecret::default();
    assert!(!copied.checked(None));
    assert!(!copied.checked(Some(&secret("the key"))));
}

#[test]
fn the_secret_is_never_printed() {
    let mut copied = CopiedSecret::default();
    copied.copied(secret("the key"), Instant::now());
    assert!(!format!("{copied:?}").contains("the key"));
}
