// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `reveal.rs`. As its child module they reach its
//! private items.

use super::*;

#[test]
fn a_request_names_a_line_of_its_own_document_only() {
    let document = Document::new("one\ntwo\nthree");
    let other = Document::new("one\ntwo\nthree");
    let reveal = Reveal::new(&document, 1);
    assert_eq!(reveal.line_in(&document), Some(1));
    assert_eq!(reveal.line_in(&other), None);
    assert_eq!(Reveal::new(&document, 99).line_in(&document), Some(2));
}

#[test]
fn every_request_has_its_own_ticket() {
    let document = Document::new("one");
    let first = Reveal::new(&document, 0);
    let second = Reveal::new(&document, 0);
    assert_ne!(first.ticket(), second.ticket());
    assert_ne!(first, second);
}
