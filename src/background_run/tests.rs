// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `background_run.rs`.

use super::*;

#[test]
fn each_run_has_its_own_ticket_and_stops_alone() {
    let mut runs = Runs::default();
    let (first, second) = (runs.begin(), runs.begin());
    assert_ne!(first.ticket, second.ticket);
    assert!(!first.is_stopping());
    first.ask_to_stop();
    // The flag is shared with the copy the work holds.
    assert!(first.clone().is_stopping());
    assert!(!second.is_stopping());
}
