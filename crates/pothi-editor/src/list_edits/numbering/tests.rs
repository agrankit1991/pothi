// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `numbering.rs`. As its child module they reach its
//! private items.

use super::*;

#[test]
fn a_numbered_marker_is_up_to_nine_digits_a_delimiter_and_a_space() {
    let marker = numbered("  12) twelve").unwrap();
    assert_eq!(
        (marker.width, marker.digits, marker.number, marker.delimiter),
        (2, 2..4, 12, b')')
    );
    assert_eq!(numbered("> \t3.").map(|marker| marker.width), Some(4));
    for line in ["1.x", "- 1. a", "1234567890. ten", ". a", "a. b", "", "1"] {
        assert!(numbered(line).is_none(), "{line:?}");
    }
}

#[test]
fn a_tab_reaches_the_next_stop_and_other_characters_take_a_column() {
    assert_eq!(columns(""), 0);
    assert_eq!(columns("\t"), 4);
    assert_eq!(columns("  \t"), 4);
    assert_eq!(columns("> \t"), 4);
    assert_eq!(columns("    \t"), 8);
}
