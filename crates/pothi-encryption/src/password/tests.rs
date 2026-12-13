// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `password.rs`. As its child module they reach its
//! private items.

use super::*;
use age::secrecy::ExposeSecret;

#[test]
fn a_password_is_kept_exactly_and_never_printed() {
    let password = Password::new(" Correct horse ".to_owned());
    assert_eq!(password.secret().expose_secret(), " Correct horse ");
    assert_eq!(format!("{password:?}"), "Password(..)");
}

#[test]
fn full_stretching_costs_far_more_than_minimal_and_stays_unlockable() {
    assert_eq!(Stretching::Minimal.log_n(), 10);
    assert_eq!(Stretching::Full.log_n(), 20);
    assert!(Stretching::Full.log_n() <= MOST_LOG_N);
}
