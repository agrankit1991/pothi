// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `secret_text.rs`.

use super::*;

#[test]
fn secret_text_gives_its_text_and_prints_none_of_it() {
    let secret = SecretText::from("correct horse".to_owned());
    assert_eq!(secret.as_str(), "correct horse");
    assert_eq!(format!("{secret:?}"), "SecretText(..)");
    assert_eq!(secret.clone(), secret);

    let wiped_later = SecretText::from(Zeroizing::new("key".to_owned()));
    assert_eq!(wiped_later.as_str(), "key");
    assert_eq!(SecretText::default().as_str(), "");
}
