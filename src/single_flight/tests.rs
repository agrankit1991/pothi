// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `single_flight.rs`. As its child module they reach its
//! private items.

use super::*;

#[test]
fn a_request_with_nothing_under_way_starts_a_run() {
    let mut work = SingleFlight::default();

    let run = work.request().expect("a run to start");

    assert_eq!(
        work.landed(run),
        Some(Landing {
            is_overtaken: false,
            next: None
        })
    );
    // With that run over, the next request starts another.
    assert!(work.request().is_some());
}

#[test]
fn requests_during_a_run_start_one_more_run_after_it() {
    let mut work = SingleFlight::default();
    let first = work.request().expect("a run to start");

    // A burst of requests starts nothing while the run is under way.
    assert_eq!(work.request(), None);
    assert_eq!(work.request(), None);
    assert_eq!(work.request(), None);

    let landing = work.landed(first).expect("the run under way");
    assert!(landing.is_overtaken);
    let second = landing.next.expect("one more run");
    assert_ne!(second, first);
    // The burst is answered by that one run.
    assert_eq!(
        work.landed(second),
        Some(Landing {
            is_overtaken: false,
            next: None
        })
    );
}

#[test]
fn a_run_lands_once() {
    let mut work = SingleFlight::default();
    let run = work.request().expect("a run to start");
    assert!(work.landed(run).is_some());

    assert_eq!(work.landed(run), None);
}

#[test]
fn a_run_given_up_never_lands_and_nothing_follows_it() {
    let mut work = SingleFlight::default();
    let given_up = work.request().expect("a run to start");
    assert_eq!(work.request(), None);

    work.abandon();

    assert_eq!(work.landed(given_up), None);
    // Work starts afresh, and the old run still can't land on it.
    let fresh = work.request().expect("a run to start");
    assert_eq!(work.landed(given_up), None);
    assert_eq!(
        work.landed(fresh),
        Some(Landing {
            is_overtaken: false,
            next: None
        })
    );
}

#[test]
fn giving_up_with_nothing_under_way_changes_nothing() {
    let mut work = SingleFlight::default();

    work.abandon();

    assert!(work.request().is_some());
}
