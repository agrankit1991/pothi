// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `tag.rs`. As its child module they reach its private
//! items.

use super::*;

fn tags(text: &str) -> Vec<&str> {
    tags_from(text, 0)
}

/// The tags in `text` from byte `start` on.
fn tags_from(text: &str, start: usize) -> Vec<&str> {
    tag_names(text, start..text.len())
        .into_iter()
        .map(|range| &text[range])
        .collect()
}

#[test]
fn tags_start_after_whitespace_and_run_over_tag_characters() {
    assert_eq!(
        tags("#idea and #project/pothi-app_2, done."),
        ["idea", "project/pothi-app_2"]
    );
    assert_eq!(tags("line\n#next\ttab #x"), ["next", "x"]);
    assert_eq!(tags("#खाना #café"), ["खाना", "café"]);
}

#[test]
fn a_hash_inside_a_word_alone_or_before_digits_only_is_no_tag() {
    assert_eq!(tags("issue#12 C# # #1984 ## #!"), [] as [&str; 0]);
    assert_eq!(tags("#y1984 #1984a"), ["y1984", "1984a"]);
}

#[test]
fn the_character_before_the_range_decides_whether_it_may_open_a_tag() {
    assert_eq!(tags_from("**bold**#no and #yes", 8), ["yes"]);
    assert_eq!(tags_from("> #quoted", 2), ["quoted"]);
}
