// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `recovery_key.rs`. As its child module they reach its
//! private items.

use super::*;

#[test]
fn a_key_reads_back_from_what_was_written_down() {
    let key = RecoveryKey::generate();
    let written = key.written();
    assert!(written.starts_with("AGE-SECRET-KEY-PQ-1"));
    assert!(
        written.len() < 100,
        "{} characters to write down",
        written.len()
    );
    eprintln!("recovery key: {} characters", written.len());
    assert!(
        written
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
    );
    let read = RecoveryKey::read(&written).unwrap();
    assert_eq!(*read.written(), *written);
    assert_eq!(read.recipient().to_string(), key.recipient().to_string());
}

#[test]
fn a_key_typed_in_groups_and_small_letters_still_reads() {
    let key = RecoveryKey::generate();
    let written = key.written();
    let typed: String = written
        .to_lowercase()
        .chars()
        .enumerate()
        .flat_map(|(index, character)| {
            let gap = (index % 5 == 4).then_some(if index % 2 == 0 { ' ' } else { '\n' });
            std::iter::once(character).chain(gap)
        })
        .collect();
    assert_ne!(typed, *written);
    assert_eq!(*RecoveryKey::read(&typed).unwrap().written(), *written);
}

#[test]
fn a_mistyped_key_is_not_a_key() {
    let written = RecoveryKey::generate().written();
    let last = written.chars().last().unwrap();
    let swapped = if last == 'Q' { 'P' } else { 'Q' };
    let mistyped = format!("{}{swapped}", &written[..written.len() - 1]);
    for typed in [
        "",
        "password",
        &written[..written.len() - 1],
        mistyped.as_str(),
        "AGE-SECRET-KEY-PQ-1",
    ] {
        assert_eq!(
            RecoveryKey::read(typed).err(),
            Some(EncryptionError::NotARecoveryKey)
        );
    }
}

#[test]
fn every_key_is_its_own_and_none_is_printed() {
    let (one, other) = (RecoveryKey::generate(), RecoveryKey::generate());
    assert_ne!(*one.written(), *other.written());
    assert_eq!(format!("{one:?}"), "RecoveryKey(..)");
}
