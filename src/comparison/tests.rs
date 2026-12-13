// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `comparison.rs`. As its child module they reach its
//! private items.

use super::*;

fn same(text: &str) -> Row {
    Row::Same(text.to_owned())
}

fn removed(text: &str) -> Row {
    Row::Removed(text.to_owned())
}

fn added(text: &str) -> Row {
    Row::Added(text.to_owned())
}

/// Puts the two texts back together from their comparison, to check that
/// no line is lost or invented.
fn rebuilt(lines: &[Line<'_>]) -> (Vec<String>, Vec<String>) {
    let mut old = Vec::new();
    let mut new = Vec::new();
    for line in lines {
        match line {
            Line::Same(text) => {
                old.push((*text).to_owned());
                new.push((*text).to_owned());
            }
            Line::Removed(text) => old.push((*text).to_owned()),
            Line::Added(text) => new.push((*text).to_owned()),
        }
    }
    (old, new)
}

#[test]
fn equal_texts_change_nothing() {
    for text in ["", "one", "one\ntwo\n", "a\r\nb"] {
        let comparison = Comparison::of(text, text);
        assert!(comparison.is_same(), "{text:?}");
        assert_eq!(comparison.rows, []);
    }
    // Line breaks aren't part of the lines.
    assert!(Comparison::of("a\r\nb", "a\nb").is_same());
}

#[test]
fn a_changed_line_shows_with_two_lines_around_it() {
    let now = "1\n2\n3\n4\n5\n6\n7\n8\n9";
    let version = "1\n2\n3\n4\nfive\n6\n7\n8\n9";
    let comparison = Comparison::of(now, version);
    assert_eq!(
        comparison.rows,
        [
            Row::Unchanged(2),
            same("3"),
            same("4"),
            removed("5"),
            added("five"),
            same("6"),
            same("7"),
            Row::Unchanged(2),
        ]
    );
    assert_eq!((comparison.added, comparison.removed), (1, 1));
}

#[test]
fn changes_close_together_share_their_context() {
    let comparison = Comparison::of("a\nb\nc\nd\ne", "a\nB\nc\nD\ne");
    assert_eq!(
        comparison.rows,
        [
            same("a"),
            removed("b"),
            added("B"),
            same("c"),
            removed("d"),
            added("D"),
            same("e"),
        ]
    );
}

#[test]
fn lines_only_one_text_holds_are_added_or_removed() {
    assert_eq!(Comparison::of("", "new").rows, [added("new")]);
    assert_eq!(Comparison::of("old", "").rows, [removed("old")]);
    let comparison = Comparison::of("a\nb", "a\nb\n");
    assert_eq!(comparison.rows, [same("a"), same("b"), added("")]);
}

#[test]
fn the_comparison_keeps_every_line_of_both_texts_in_order() {
    let old = ["x", "a", "b", "c", "a", "b", "b", "a"];
    let new = ["c", "b", "a", "b", "a", "c", "y"];
    let lines = diff_lines(&old, &new);
    let (rebuilt_old, rebuilt_new) = rebuilt(&lines);
    assert_eq!(rebuilt_old, old);
    assert_eq!(rebuilt_new, new);
    // The longest common run here is 4 lines long.
    let shared = lines
        .iter()
        .filter(|line| matches!(line, Line::Same(_)))
        .count();
    assert_eq!(shared, 4);
}

#[test]
fn pairs_past_the_bound_show_as_replaced_whole() {
    let old: Vec<String> = (0..2_001).map(|n| format!("old {n}")).collect();
    let new: Vec<String> = (0..2_001).map(|n| format!("new {n}")).collect();
    let old: Vec<&str> = old.iter().map(String::as_str).collect();
    let new: Vec<&str> = new.iter().map(String::as_str).collect();
    let lines = diff_lines(&old, &new);
    assert!(
        lines[..2_001]
            .iter()
            .all(|line| matches!(line, Line::Removed(_)))
    );
    assert!(
        lines[2_001..]
            .iter()
            .all(|line| matches!(line, Line::Added(_)))
    );
}

#[test]
fn long_comparisons_show_their_first_rows_and_count_the_rest() {
    let lines = |word: &str| -> String {
        let lines: Vec<String> = (0..300).map(|n| format!("{word} {n}")).collect();
        lines.join("\n") + "\n"
    };
    let (now, version) = (lines("now"), lines("then"));
    let comparison = Comparison::of(&now, &version);
    assert_eq!(comparison.rows.len(), MOST_ROWS);
    assert_eq!(comparison.rows_left_out, 600 + 1 - MOST_ROWS);
    assert_eq!((comparison.added, comparison.removed), (300, 300));
}
