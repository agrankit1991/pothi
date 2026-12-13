// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for the crate root. As its child module they reach its
//! private items.

use super::*;
use std::collections::HashSet;
use std::sync::Mutex;

#[test]
fn every_item_is_worked_once_and_results_keep_their_order() {
    for length in [0, 1, SHARE - 1, SHARE, SHARE + 1, 10 * SHARE + 7] {
        let items: Vec<usize> = (0..length).collect();
        for threads in [1, 2, 5, 64] {
            let doubled = mapped_on(threads, &items, |item| item * 2);
            let expected: Vec<usize> = items.iter().map(|item| item * 2).collect();
            assert_eq!(doubled, expected, "{length} items on {threads} threads");
        }
    }
    assert_eq!(mapped(&[1, 2, 3], |item| item + 1), [2, 3, 4]);
}

#[test]
fn a_long_list_is_shared_between_threads_and_a_short_one_is_not() {
    let seen = Mutex::new(HashSet::new());
    let note = |_: &usize| {
        seen.lock().unwrap().insert(thread::current().id());
        // Long enough that one thread can't take every share before the
        // others start.
        thread::sleep(std::time::Duration::from_micros(200));
    };
    let items: Vec<usize> = (0..8 * SHARE).collect();
    mapped_on(4, &items, note);
    assert!(seen.lock().unwrap().len() > 1);
    assert!(!seen.lock().unwrap().contains(&thread::current().id()));

    seen.lock().unwrap().clear();
    mapped_on(4, &items[..SHARE], note);
    assert_eq!(
        *seen.lock().unwrap(),
        HashSet::from([thread::current().id()])
    );
}

#[test]
#[should_panic(expected = "item 70 failed")]
fn a_panic_in_the_work_reaches_the_caller() {
    let items: Vec<usize> = (0..70 + 4 * SHARE).collect();
    mapped_on(2, &items, |item| {
        assert!(*item != 70, "item 70 failed");
    });
}
