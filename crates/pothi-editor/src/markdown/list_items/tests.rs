// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `list_items.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::markdown::style_lines;
use pothi_highlight::CodeHighlights;

/// The list item on each line of `note`.
fn items_of(note: &str) -> Vec<Option<ListItem>> {
    let lines: Vec<String> = note.split('\n').map(str::to_owned).collect();
    style_lines(&lines, &mut CodeHighlights::default()).items
}

fn item(marker: Range<usize>, content: usize, last_line: usize, is_first: bool) -> ListItem {
    ListItem {
        marker,
        task: None,
        content,
        last_line,
        is_first,
    }
}

#[test]
fn each_item_is_kept_by_its_marker_line_with_its_text_and_extent() {
    let items = items_of("- one\n- two\n    - nested\n  more two\n\n10) ten");
    assert_eq!(items[0], Some(item(0..1, 2, 0, true)));
    assert_eq!(items[1], Some(item(0..1, 2, 3, false)));
    assert_eq!(items[2], Some(item(4..5, 6, 3, true)));
    assert_eq!(items[3], None);
    assert_eq!(items[4], None);
    assert_eq!(items[5], Some(item(0..3, 4, 5, true)));
}

#[test]
fn tasks_keep_their_checkbox_and_text_after_it() {
    let items = items_of("- [ ] open\n- [x] done\n1. [X] numbered");
    let open = items[0].clone().unwrap();
    assert_eq!(
        open.task,
        Some(Task {
            range: 2..5,
            is_done: false
        })
    );
    assert_eq!(open.content, 6);
    assert!(items[1].as_ref().unwrap().task.as_ref().unwrap().is_done);
    let numbered = items[2].clone().unwrap();
    assert_eq!(numbered.marker, 0..2);
    assert_eq!(numbered.task.unwrap().range, 3..6);
}

#[test]
fn empty_items_end_at_their_line_end_and_wide_gaps_count_one_space() {
    let items = items_of("- \n-\n-      code");
    assert_eq!(items[0].as_ref().unwrap().content, 2);
    assert_eq!(items[1].as_ref().unwrap().content, 1);
    assert_eq!(items[2].as_ref().unwrap().content, 2);
}

#[test]
fn items_in_quotes_and_nested_on_one_line_are_found() {
    let items = items_of("> - quoted\n- - inner");
    assert_eq!(items[0].as_ref().unwrap().marker, 2..3);
    // The outer item of `- - inner` is the line's.
    assert_eq!(items[1].as_ref().unwrap().marker, 0..1);
}

#[test]
fn list_syntax_in_code_and_a_checkbox_below_its_marker_are_not_items() {
    let items = items_of("```\n- no\n```\n-\n  [ ] later");
    assert_eq!(items[1], None);
    let bare = items[3].clone().unwrap();
    assert_eq!(bare.task, None);
    assert_eq!(bare.last_line, 4);
}

#[test]
fn markers_and_checkboxes_are_styled_for_the_preview() {
    let lines = ["- a".to_owned(), "1. b".to_owned(), "- [x] c".to_owned()];
    let bytes = style_lines(&lines, &mut CodeHighlights::default()).bytes;
    assert_eq!(bytes[0][0].list_marker, ListMarker::Bullet);
    assert!(!bytes[0][0].markup);
    assert_eq!(bytes[1][0].list_marker, ListMarker::Number);
    assert_eq!(bytes[1][1].list_marker, ListMarker::Number);
    assert_eq!(bytes[1][2].list_marker, ListMarker::None);
    // A task's bullet and `[x]` hide; its `[` carries the checkbox.
    assert!(bytes[2][..5].iter().all(|style| style.markup));
    assert_eq!(bytes[2][2].task, TaskBox::Done);
    assert!(bytes[2][6].task_done);
    assert!(!bytes[2][5].task_done);
}

#[test]
fn a_marker_that_is_no_list_marker_is_skipped() {
    assert_eq!(marker_at("a", 0), None);
    assert_eq!(marker_at("12", 0), None);
    assert_eq!(marker_at("", 0), None);
}

#[test]
fn indentation_starts_after_quote_markers() {
    assert_eq!(indentation("> > - a"), 4..4);
    assert_eq!(indentation("   >   x"), 5..7);
    assert_eq!(indentation("\t- a"), 0..1);
    assert_eq!(indentation("    "), 0..4);
    assert_eq!(indentation(""), 0..0);
}

#[test]
fn a_bare_marker_under_an_items_text_counts_as_an_empty_item() {
    let items = items_of("- a\n    - \n  - [x]\n  -x\n```\n- \n```");
    assert_eq!(items[1], Some(item(4..5, 6, 1, true)));
    let task = items[2].clone().unwrap();
    assert_eq!(
        task.task,
        Some(Task {
            range: 4..7,
            is_done: true
        })
    );
    assert_eq!(task.content, 7);
    // Text after the marker, or code, is no empty item.
    assert_eq!(items[3], None);
    assert_eq!(items[5], None);
}

#[test]
fn an_empty_checkbox_markdown_reads_as_text_is_an_empty_task() {
    // An ordered marker other than 1 can't interrupt a paragraph, so these
    // lines are the item's text to markdown, and empty tasks to Pothi.
    let text = "- a\n  2. [ ]\n  3. [x]";
    let items = items_of(text);
    let open = items[1].clone().unwrap();
    assert_eq!(
        open.task,
        Some(Task {
            range: 5..8,
            is_done: false
        })
    );
    assert_eq!((open.marker, open.content), (2..4, 8));
    let done = items[2].clone().unwrap();
    assert_eq!(
        done.task,
        Some(Task {
            range: 5..8,
            is_done: true
        })
    );
}
