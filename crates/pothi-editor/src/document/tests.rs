// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `document.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::markup_edits::{HeadingLevel, Markup};
use crate::table_changes::{ColumnChange, RowChange};
use std::ops::RangeInclusive;

fn at(document: &Document) -> (usize, usize) {
    (document.head().line, document.head().byte)
}

fn move_by(document: &mut Document, motion: Motion) {
    document.perform(Action::Move {
        motion,
        select: false,
    });
}

#[test]
fn a_notes_lines_are_numbered_as_its_document_numbers_them() {
    for text in ["", "one", "a\r\nb\n", "a\rb\r\n\r\nc\r", "\n\n", "last\r"] {
        let document = Document::new(text);
        let lines: Vec<&str> = note_lines(text).collect();
        let kept: Vec<&str> = (0..document.line_count())
            .map(|line| document.line(line))
            .collect();
        assert_eq!(lines, kept, "{text:?}");
    }
    assert_eq!(note_lines("a\r\nb\r").collect::<Vec<_>>(), ["a", "b\r"]);
}

#[test]
fn crlf_reads_as_lf_and_there_is_always_a_line() {
    assert_eq!(Document::new("a\r\nb").text(), "a\nb");
    assert_eq!(Document::new("").line_count(), 1);
}

#[test]
fn a_note_goes_back_to_disk_with_its_own_line_breaks() {
    let mut windows = Document::new("a\r\nb\r\n");
    windows.perform(Action::Insert("x\ny".into()));
    assert_eq!(windows.file_text(), "x\r\nya\r\nb\r\n");
    assert_eq!(windows.text(), "x\nya\nb\n");
    assert_eq!(Document::new("a\nb\r\n").file_text(), "a\nb\n");
    assert_eq!(Document::new("one line").file_text(), "one line");
    assert_eq!(
        Document::new("abc\r").file_text(),
        "abc\r",
        "a final \\r is content"
    );
    assert_eq!(Document::new("a\r\r\nb").file_text(), "a\r\r\nb");
}

#[test]
fn a_lone_carriage_return_in_a_note_survives_undo_and_redo() {
    // The review's case: the `\r` ending line 0 was dropped on replay,
    // and the next undo panicked on positions that no longer existed.
    let mut document = Document::new("a\r\r\nb");
    let opened = document.text_id();
    document.perform(Action::MoveTo {
        position: Position::new(0, 2),
        select: false,
    });
    document.perform(Action::Insert("x".into()));
    document.perform(Action::Backspace);
    document.perform(Action::SelectAll);
    document.perform(Action::Delete);
    document.perform(Action::Undo);
    assert_eq!(document.text(), "a\r\nb");
    document.perform(Action::Undo);
    document.perform(Action::Undo);
    assert_eq!(document.text(), "a\r\nb");
    assert_eq!(document.text_id(), opened);
    assert_eq!(document.file_text(), "a\r\r\nb");

    let mut mac = Document::new("one\rtwo");
    mac.perform(Action::MoveTo {
        position: Position::new(0, 4),
        select: false,
    });
    mac.perform(Action::Enter);
    mac.perform(Action::SelectAll);
    mac.perform(Action::Backspace);
    mac.perform(Action::Undo);
    mac.perform(Action::Undo);
    assert_eq!(mac.file_text(), "one\rtwo");
}

#[test]
fn a_text_read_again_changes_only_where_it_differs_and_keeps_the_caret() {
    let mut document = Document::new("# One\nfirst\n# Two\nsecond line");
    document.perform(Action::MoveTo {
        position: Position::new(3, 6),
        select: false,
    });
    // A change before the caret moves it with its text.
    document.perform(Action::Reread(
        "# One\nfirst\nadded\n# Two\nsecond line".into(),
    ));
    assert_eq!(
        (document.text().as_str(), at(&document)),
        ("# One\nfirst\nadded\n# Two\nsecond line", (4, 6))
    );
    // A change after it leaves it where it is.
    document.perform(Action::Reread(
        "# One\nfirst\nadded\n# Two\nsecond line\nlast".into(),
    ));
    assert_eq!(at(&document), (4, 6));
    // A caret inside what changed goes to the end of the new text there.
    document.perform(Action::Reread(
        "# One\nfirst\nadded\n# Two\nthird\nlast".into(),
    ));
    assert_eq!(at(&document), (4, 5));

    // Each is one step that undo takes back, caret included.
    document.perform(Action::Undo);
    assert_eq!(
        (document.text().as_str(), at(&document)),
        ("# One\nfirst\nadded\n# Two\nsecond line\nlast", (4, 6))
    );
    // The same text again is no step at all.
    let id = document.text_id();
    document.perform(Action::Reread(document.text()));
    assert_eq!(document.text_id(), id);
}

#[test]
fn a_text_read_again_is_read_as_a_note_is_opened() {
    // The file's line break is the one written back, and a `\r` that ends
    // no line stays the note's own.
    let mut document = Document::new("one\ntwo");
    let theirs = "one\r\ntwo\rtoo\r\nthree\r";
    document.perform(Action::Reread(theirs.into()));
    assert_eq!(document.text(), "one\ntwo\rtoo\nthree\r");
    assert_eq!(document.file_text(), theirs);
    assert_eq!(document.line_count(), Document::new(theirs).line_count());

    // Only the line breaks changing is no edit, yet the break is taken.
    let mut document = Document::new("one\ntwo");
    let id = document.text_id();
    document.perform(Action::Reread("one\r\ntwo".into()));
    assert_eq!(document.text_id(), id);
    assert_eq!(document.file_text(), "one\r\ntwo");
}

#[test]
fn a_text_read_again_keeps_its_folds() {
    let mut document = Document::new("# One\nfirst\n# Two\nsecond");
    document.perform(Action::ToggleFold { line: 2 });
    document.perform(Action::Reread("# One\nfirst\nmore\n# Two\nsecond".into()));
    assert_eq!(document.folded_headings(), [3]);
    assert!(document.is_hidden(4));
}

#[test]
fn texts_differ_in_one_span_that_never_splits_a_character() {
    let span = |old: &str, new: &str| {
        let (span, inserted) = super::differing_span(old, new);
        let rebuilt = format!("{}{inserted}{}", &old[..span.start], &old[span.end..]);
        assert_eq!(rebuilt, new);
        (span, inserted.to_owned())
    };
    assert_eq!(span("same", "same"), (4..4, String::new()));
    assert_eq!(span("", "new"), (0..0, "new".into()));
    assert_eq!(span("old", ""), (0..3, String::new()));
    assert_eq!(span("one two", "one 2 two"), (4..4, "2 ".into()));
    // A repeated run is shared once: the start takes it, the end the rest.
    assert_eq!(span("aaa", "aa"), (2..3, String::new()));
    assert_eq!(span("aa", "aaa"), (2..2, "a".into()));
    // `é` and `è` share their first byte, `न` and `म` their first two and
    // `स्ते` ends as `स्थे` does: the span takes whole characters.
    assert_eq!(span("café", "cafè"), (3..5, "è".into()));
    assert_eq!(span("नम", "मम"), (0..3, "म".into()));
    assert_eq!(span("xé", "yé"), (0..1, "y".into()));
    assert_eq!(span("€", "₭"), (0..3, "₭".into()));
}

#[test]
fn replacing_everything_is_one_step_that_undo_takes_back_with_the_caret() {
    let mut document = Document::new("one\ntwo");
    document.perform(Action::MoveTo {
        position: Position::new(1, 1),
        select: false,
    });
    document.perform(Action::Insert("w".into()));
    document.perform(Action::ReplaceAll("x".into()));
    assert_eq!((document.text().as_str(), at(&document)), ("x", (0, 0)));
    // Typing and the one-character text stay separate steps.
    document.perform(Action::Undo);
    assert_eq!(
        (document.text().as_str(), at(&document)),
        ("one\ntwwo", (1, 2))
    );
    document.perform(Action::Redo);
    assert_eq!(document.text(), "x");

    document.perform(Action::ReplaceAll("a\r\nb".into()));
    assert_eq!(document.text(), "a\nb");
    let id = document.text_id();
    document.perform(Action::ReplaceAll("a\nb".into()));
    assert_eq!(document.text_id(), id);
    document.perform(Action::Undo);
    assert_eq!(document.text(), "x");
}

#[test]
fn replacing_ranges_is_one_step_and_the_caret_keeps_its_place() {
    let text = "see [[Plan]] here\nand [[Plan#Steps]] there";
    let edits = vec![
        (6..10, "Roadmap".to_owned()),
        (24..28, "Roadmap".to_owned()),
    ];
    // A caret after both ranges shifts with them.
    let mut document = Document::new(text);
    document.perform(Action::MoveTo {
        position: Position::new(1, 20),
        select: false,
    });
    document.perform(Action::ReplaceRanges(edits.clone()));
    assert_eq!(
        document.text(),
        "see [[Roadmap]] here\nand [[Roadmap#Steps]] there"
    );
    assert_eq!(at(&document), (1, 23));
    document.perform(Action::Undo);
    assert_eq!((document.text().as_str(), at(&document)), (text, (1, 20)));
    document.perform(Action::Redo);
    assert_eq!(at(&document), (1, 23));

    // A selection from inside the first range to before the second: the
    // end inside moves to the range's end, the other shifts by the first.
    let mut document = Document::new(text);
    document.perform(Action::MoveTo {
        position: Position::new(0, 8),
        select: false,
    });
    document.perform(Action::MoveTo {
        position: Position::new(1, 2),
        select: true,
    });
    document.perform(Action::ReplaceRanges(edits));
    assert_eq!(
        document.selection(),
        Some((Position::new(0, 13), Position::new(1, 2)))
    );
}

#[test]
fn ranges_out_of_order_overlapping_or_off_the_text_change_nothing() {
    let text = "नोट [[Plan]]";
    for edits in [
        vec![],
        vec![(12..14, "a".to_owned()), (2..4, "b".to_owned())],
        vec![(10..14, "a".to_owned()), (12..16, "b".to_owned())],
        vec![(14..99, "a".to_owned())],
        vec![(1..2, "a".to_owned())],
    ] {
        let mut document = Document::new(text);
        let id = document.text_id();
        document.perform(Action::ReplaceRanges(edits.clone()));
        assert_eq!(
            (document.text().as_str(), document.text_id()),
            (text, id),
            "{edits:?}"
        );
    }
}

#[test]
fn typed_and_pasted_line_breaks_all_become_new_lines() {
    let mut document = Document::new("");
    document.perform(Action::Insert("a\r\r\nb".into()));
    assert_eq!(document.text(), "a\n\nb");
    document.perform(Action::Undo);
    document.perform(Action::Redo);
    assert_eq!(document.text(), "a\n\nb");
    let before = document.text_id();
    document.perform(Action::Insert("\r".into()));
    assert_eq!(document.text(), "a\n\nb\n", "a lone \\r breaks the line");
    assert_ne!(document.text_id(), before);
    document.perform(Action::Undo);
    assert_eq!(document.text_id(), before);
}

#[test]
fn typing_inserts_at_the_caret_and_bumps_the_revision() {
    let mut document = Document::new("ac");
    document.perform(Action::MoveTo {
        position: Position::new(0, 1),
        select: false,
    });
    document.perform(Action::Insert("b".into()));
    assert_eq!(document.text(), "abc");
    assert_eq!(at(&document), (0, 2));
    assert_eq!(document.revision(), 1);
}

#[test]
fn enter_splits_and_backspace_joins() {
    let mut document = Document::new("ab");
    document.perform(Action::MoveTo {
        position: Position::new(0, 1),
        select: false,
    });
    document.perform(Action::Enter);
    assert_eq!(document.text(), "a\nb");
    assert_eq!(at(&document), (1, 0));
    document.perform(Action::Backspace);
    assert_eq!(document.text(), "ab");
    assert_eq!(at(&document), (0, 1));
}

#[test]
fn delete_at_line_end_joins_the_next_line() {
    let mut document = Document::new("a\nb");
    document.perform(Action::MoveTo {
        position: Position::new(0, 1),
        select: false,
    });
    document.perform(Action::Delete);
    assert_eq!(document.text(), "ab");
}

#[test]
fn multiline_paste_replaces_the_selection() {
    let mut document = Document::new("one two three");
    document.perform(Action::MoveTo {
        position: Position::new(0, 4),
        select: false,
    });
    document.perform(Action::MoveTo {
        position: Position::new(0, 7),
        select: true,
    });
    assert_eq!(document.selected_text().as_deref(), Some("two"));
    document.perform(Action::Insert("x\r\ny\nz".into()));
    assert_eq!(document.text(), "one x\ny\nz three");
    assert_eq!(at(&document), (2, 1));
}

#[test]
fn selection_across_lines_reads_and_deletes() {
    let mut document = Document::new("abc\ndef\nghi");
    document.perform(Action::MoveTo {
        position: Position::new(0, 1),
        select: false,
    });
    document.perform(Action::MoveTo {
        position: Position::new(2, 2),
        select: true,
    });
    assert_eq!(document.selected_text().as_deref(), Some("bc\ndef\ngh"));
    document.perform(Action::Backspace);
    assert_eq!(document.text(), "ai");
    assert_eq!(document.selection(), None);
}

#[test]
fn left_and_right_collapse_a_selection_first() {
    let mut document = Document::new("abcd");
    document.perform(Action::MoveTo {
        position: Position::new(0, 1),
        select: false,
    });
    document.perform(Action::MoveTo {
        position: Position::new(0, 3),
        select: true,
    });
    assert_eq!(document.anchor(), Position::new(0, 1));
    move_by(&mut document, Motion::Left);
    assert_eq!(at(&document), (0, 1));
    assert_eq!(document.selection(), None);

    document.perform(Action::MoveTo {
        position: Position::new(0, 3),
        select: true,
    });
    move_by(&mut document, Motion::Right);
    assert_eq!(at(&document), (0, 3));
    assert_eq!(document.selection(), None);
}

#[test]
fn devanagari_moves_and_deletes_by_grapheme_cluster() {
    // Under Unicode's Indic conjunct rule (GB9c), which unicode-segmentation
    // implements, "नमस्ते" is three clusters: न, म, and the conjunct स्ते.
    let mut document = Document::new("नमस्ते");
    move_by(&mut document, Motion::LineEnd);
    move_by(&mut document, Motion::Left);
    assert_eq!(&document.line(0)[document.head().byte..], "स्ते");
    move_by(&mut document, Motion::LineEnd);
    document.perform(Action::Backspace);
    assert_eq!(document.text(), "नम");
    assert!(document.line(0).is_char_boundary(document.head().byte));
}

#[test]
fn word_motions_skip_spaces_and_punctuation() {
    let mut document = Document::new("one, two  three");
    move_by(&mut document, Motion::WordRight);
    assert_eq!(at(&document), (0, 3));
    move_by(&mut document, Motion::WordRight);
    assert_eq!(at(&document), (0, 8));
    move_by(&mut document, Motion::WordLeft);
    assert_eq!(at(&document), (0, 5));
    move_by(&mut document, Motion::WordLeft);
    assert_eq!(at(&document), (0, 0));
}

#[test]
fn horizontal_motions_cross_line_ends() {
    let mut document = Document::new("ab\ncd");
    move_by(&mut document, Motion::LineEnd);
    move_by(&mut document, Motion::Right);
    assert_eq!(at(&document), (1, 0));
    move_by(&mut document, Motion::Left);
    assert_eq!(at(&document), (0, 2));
    move_by(&mut document, Motion::DocumentEnd);
    assert_eq!(at(&document), (1, 2));
    move_by(&mut document, Motion::LineStart);
    move_by(&mut document, Motion::Right);
    assert_eq!(at(&document), (1, 1));
    move_by(&mut document, Motion::DocumentStart);
    assert_eq!(at(&document), (0, 0));
}

#[test]
fn motions_stop_at_the_document_edges() {
    let mut document = Document::new(
        "ab
cd",
    );
    move_by(&mut document, Motion::Left);
    assert_eq!(at(&document), (0, 0));
    move_by(&mut document, Motion::DocumentEnd);
    move_by(&mut document, Motion::Right);
    assert_eq!(at(&document), (1, 2));
}

#[test]
fn word_motions_fall_back_to_line_edges_then_cross_lines() {
    let mut document = Document::new("  ab  \nnext");
    document.perform(Action::MoveTo {
        position: Position::new(0, 1),
        select: false,
    });
    move_by(&mut document, Motion::WordLeft);
    assert_eq!(at(&document), (0, 0), "no word before: line start");

    document.perform(Action::MoveTo {
        position: Position::new(0, 5),
        select: false,
    });
    move_by(&mut document, Motion::WordRight);
    assert_eq!(at(&document), (0, 6), "no word after: line end");
    move_by(&mut document, Motion::WordRight);
    assert_eq!(at(&document), (1, 0), "at the line end: next line");
    move_by(&mut document, Motion::WordLeft);
    assert_eq!(at(&document), (0, 6), "at the line start: previous line");
}

#[test]
fn move_to_clamps_out_of_range_and_mid_character_positions() {
    let mut document = Document::new("क");
    document.perform(Action::MoveTo {
        position: Position::new(9, 2),
        select: false,
    });
    assert_eq!(at(&document), (0, 0));
    document.perform(Action::MoveTo {
        position: Position::new(0, 99),
        select: false,
    });
    assert_eq!(at(&document), (0, "क".len()));
}

#[test]
fn select_word_and_line() {
    let mut document = Document::new("hello world\nnext");
    document.perform(Action::MoveTo {
        position: Position::new(0, 8),
        select: false,
    });
    document.perform(Action::SelectWord);
    assert_eq!(document.selected_text().as_deref(), Some("world"));
    document.perform(Action::SelectLine);
    assert_eq!(document.selected_text().as_deref(), Some("hello world\n"));
}

#[test]
fn selecting_at_a_line_end_takes_the_last_word_and_the_last_line_ends_at_its_text() {
    let mut document = Document::new("hello world\nnext");
    document.perform(Action::MoveTo {
        position: Position::new(0, 11),
        select: false,
    });
    document.perform(Action::SelectWord);
    assert_eq!(document.selected_text().as_deref(), Some("world"));

    document.perform(Action::MoveTo {
        position: Position::new(1, 2),
        select: false,
    });
    document.perform(Action::SelectLine);
    assert_eq!(document.selected_text().as_deref(), Some("next"));
    assert_eq!(at(&document), (1, 4));
}

#[test]
fn edits_with_nothing_to_change_leave_the_revision_alone() {
    let mut document = Document::new("ab");
    document.perform(Action::Backspace);
    document.perform(Action::Insert(String::new()));
    move_by(&mut document, Motion::DocumentEnd);
    document.perform(Action::Delete);
    assert_eq!(document.text(), "ab");
    assert_eq!(document.revision(), 0);
}

#[test]
fn editing_restyles_the_text() {
    let mut document = Document::new("bold");
    assert!(!document.line_styles(0)[0].strong);
    document.perform(Action::SelectAll);
    document.perform(Action::Insert("**bold**".into()));
    assert!(document.line_styles(0)[2].strong);
}

fn type_each(document: &mut Document, text: &str) {
    for character in text.graphemes(true) {
        document.perform(Action::Insert(character.into()));
    }
}

#[test]
fn undo_takes_back_typing_a_word_at_a_time_and_redo_brings_it_back() {
    let mut document = Document::new("");
    type_each(&mut document, "hello world");
    document.perform(Action::Undo);
    assert_eq!(document.text(), "hello ");
    assert_eq!(at(&document), (0, 6));
    document.perform(Action::Undo);
    assert_eq!(document.text(), "");
    let revision = document.revision();
    document.perform(Action::Undo);
    assert_eq!(document.revision(), revision, "nothing left to undo");

    document.perform(Action::Redo);
    document.perform(Action::Redo);
    assert_eq!(document.text(), "hello world");
    assert_eq!(at(&document), (0, 11));
    let revision = document.revision();
    document.perform(Action::Redo);
    assert_eq!(document.revision(), revision, "nothing left to redo");
}

#[test]
fn undo_restores_the_selection_a_paste_replaced() {
    let mut document = Document::new("one two three");
    document.perform(Action::MoveTo {
        position: Position::new(0, 4),
        select: false,
    });
    document.perform(Action::SelectWord);
    document.perform(Action::Insert("2\r\nand a half".into()));
    assert_eq!(document.text(), "one 2\nand a half three");
    document.perform(Action::Undo);
    assert_eq!(document.text(), "one two three");
    assert_eq!(document.selected_text().as_deref(), Some("two"));
    document.perform(Action::Redo);
    assert_eq!(document.text(), "one 2\nand a half three");
    assert_eq!(at(&document), (1, 10));
}

#[test]
fn deletion_runs_undo_as_one_step_and_a_caret_move_splits_typing() {
    let mut document = Document::new("abc def");
    move_by(&mut document, Motion::DocumentEnd);
    for _ in 0..3 {
        document.perform(Action::Backspace);
    }
    assert_eq!(document.text(), "abc ");
    document.perform(Action::Undo);
    assert_eq!(document.text(), "abc def");

    move_by(&mut document, Motion::DocumentStart);
    document.perform(Action::Delete);
    document.perform(Action::Delete);
    document.perform(Action::Undo);
    assert_eq!(document.text(), "abc def");

    type_each(&mut document, "xy");
    move_by(&mut document, Motion::DocumentEnd);
    type_each(&mut document, "z");
    document.perform(Action::Undo);
    assert_eq!(document.text(), "xyabc def");
    document.perform(Action::Enter);
    document.perform(Action::Undo);
    assert_eq!(document.text(), "xyabc def");
}

#[test]
fn a_new_edit_after_undo_forgets_the_redo() {
    let mut document = Document::new("");
    type_each(&mut document, "ab");
    document.perform(Action::Undo);
    type_each(&mut document, "c");
    document.perform(Action::Redo);
    assert_eq!(document.text(), "c");
}

#[test]
fn devanagari_typed_by_cluster_undoes_cleanly() {
    let mut document = Document::new("");
    type_each(&mut document, "नमस्ते दुनिया");
    document.perform(Action::Undo);
    assert_eq!(document.text(), "नमस्ते ");
    document.perform(Action::Undo);
    assert_eq!(document.text(), "");
}

/// Thousands of mixed edits, caret moves and selections, then undo back
/// to the start and redo to the end: the recorded positions must stay
/// exact through every combination, or undo would corrupt the note.
#[test]
fn undoing_back_to_a_text_gives_back_its_id() {
    let mut document = Document::new("plan");
    let opened = document.text_id();
    document.perform(Action::Insert("x".into()));
    let saved = document.text_id();
    assert_ne!(saved, opened);
    document.perform(Action::Insert("y".into()));
    assert_ne!(document.text_id(), saved, "a joined edit is a new text");
    document.perform(Action::Move {
        motion: Motion::DocumentEnd,
        select: false,
    });
    assert_ne!(
        document.text_id(),
        saved,
        "moving the caret changes nothing"
    );
    document.perform(Action::Undo);
    assert_eq!(document.text_id(), opened);
    document.perform(Action::Redo);
    assert_eq!(document.text(), "xyplan");
    document.perform(Action::Insert(" more".into()));
    document.perform(Action::Undo);
    assert_eq!(document.text(), "xyplan");
    assert_ne!(document.text_id(), opened);
}

/// What folding promises after every action: the caret and the selection's
/// other end lie on shown lines, and every fold sits on a heading that can
/// fold.
fn assert_folds_hold(document: &Document, seed: u64) {
    for end in [document.head(), document.anchor()] {
        assert!(
            !document.is_hidden(end.line),
            "seed {seed}: the selection ends on a hidden line"
        );
    }
    for heading in document.folded_headings() {
        assert_eq!(
            document.fold_at(*heading),
            Some(Fold::Folded),
            "seed {seed}: a fold without its heading"
        );
    }
    assert!(!document.is_hidden(document.last_shown_line()));
}

/// What a caret moved into a table promises (D71): after an action that
/// left the text as it was at `revision`, a caret is in a cell, or on a
/// line that is no row, or in the table shown as its markdown, which is
/// remembered only while the caret is in it.
fn assert_caret_settled(document: &Document, revision: u64, seed: u64) {
    if document.source_table.is_some() {
        assert!(
            document.is_in_source_table(),
            "seed {seed}: a table the caret left still shows as markdown"
        );
        return;
    }
    if document.revision() == revision && document.selection().is_none() {
        assert_eq!(
            document.tables().settled(document.head()),
            document.head(),
            "seed {seed}: a caret moved into a table is in no cell"
        );
    }
}

/// `text` with `piece` in place of what lies between two offsets, each
/// moved back to a character boundary: a note as another program might
/// leave it.
fn spliced(text: &str, cuts: [usize; 2], piece: &str) -> String {
    let mut cuts = cuts.map(|cut| text.floor_char_boundary(cut));
    cuts.sort_unstable();
    format!("{}{piece}{}", &text[..cuts[0]], &text[cuts[1]..])
}

/// What reading a note again promises: the document holds the text, and
/// writes back the file, that opening `reread` afresh gives.
fn assert_reads_as_opened(document: &Document, reread: Option<&Document>, seed: u64) {
    if let Some(opened) = reread {
        assert_eq!(
            (document.text(), document.file_text()),
            (opened.text(), opened.file_text()),
            "seed {seed}: a text read again is the text opened afresh"
        );
    }
}

/// The pieces the seeded test types and splices in.
const INSERTS: [&str; 16] = [
    "a",
    " ",
    "स्ते",
    "x\ny",
    "\r\n",
    "word ",
    "",
    "é",
    "\r",
    "\r\r\n",
    "a\rb",
    "|",
    " | ",
    "\n|-|-|\n",
    "a\tb",
    "x\ty\n\tz\n",
];

/// What the seeded test does to tables: a few of the changes to rows and
/// columns, and the table shown as its markdown.
const TABLE_ACTIONS: [Action; 7] = [
    Action::ChangeTable(TableChange::Row(RowChange::InsertBelow)),
    Action::ChangeTable(TableChange::Row(RowChange::MoveUp)),
    Action::ChangeTable(TableChange::Row(RowChange::Delete)),
    Action::ChangeTable(TableChange::Column(ColumnChange::InsertLeft)),
    Action::ChangeTable(TableChange::Column(ColumnChange::MoveRight)),
    Action::ChangeTable(TableChange::Column(ColumnChange::Delete)),
    Action::ShowTableSource,
];

/// The motions the seeded test moves the caret by.
const MOTIONS: [Motion; 6] = [
    Motion::Left,
    Motion::Right,
    Motion::WordLeft,
    Motion::WordRight,
    Motion::LineStart,
    Motion::LineEnd,
];

/// What the seeded test formats with: styles, a link and a heading.
const FORMAT_ACTIONS: [Action; 4] = [
    Action::Format(Formatting::Markup(Markup::Strong)),
    Action::Format(Formatting::Markup(Markup::Emphasis)),
    Action::Format(Formatting::Link),
    Action::Format(Formatting::Heading(HeadingLevel::ALL[1])),
];

#[test]
fn any_sequence_of_edits_undoes_to_the_start_and_redoes_to_the_end() {
    let inserts = INSERTS;
    for seed in 0..40_u64 {
        // Lone `\r`s are note content: mid-line, ending a line, and last.
        let opened = "# Title\nsome **bold**\r\r\n text\n- [ ] task\n    1. one\n\nनमस्ते\rदुनिया\r\n## Part\nbody\n\nUnder\n---\nmore\n\n| a | b |\n|---|---|\n| 1 | **2** |\n| 3\n\n# Last\nend";
        let mut document = Document::new(opened);
        let original = document.text();
        let original = original.as_str();
        let mut texts =
            std::collections::HashMap::from([(document.text_id(), original.to_owned())]);
        let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let mut next = |bound: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(state >> 33).unwrap() % bound
        };
        for _ in 0..150 {
            let action = match next(19) {
                0 | 1 => Action::Insert(inserts[next(inserts.len())].into()),
                2 => Action::Enter,
                3 => Action::Backspace,
                4 => Action::Delete,
                5 => Action::MoveTo {
                    position: Position::new(next(23), next(30)),
                    select: next(2) == 0,
                },
                6 => Action::Move {
                    motion: MOTIONS[next(MOTIONS.len())],
                    select: next(2) == 0,
                },
                7 => [Action::SelectWord, Action::SelectLine, Action::SelectAll][next(3)].clone(),
                8 => Action::Undo,
                9 => Action::Redo,
                10 => Action::Indent,
                11 => Action::Outdent,
                12 => {
                    let text = document.text();
                    let mut cuts: Vec<usize> = (0..4)
                        .map(|_| text.floor_char_boundary(next(text.len() + 1)))
                        .collect();
                    cuts.sort_unstable();
                    Action::ReplaceRanges(vec![
                        (cuts[0]..cuts[1], inserts[next(inserts.len())].into()),
                        (cuts[2]..cuts[3], inserts[next(inserts.len())].into()),
                    ])
                }
                13 => Action::ToggleTask { line: next(9) },
                14 => Action::ToggleFold { line: next(16) },
                15 => {
                    let text = document.file_text();
                    let cuts = [next(text.len() + 1), next(text.len() + 1)];
                    Action::Reread(spliced(&text, cuts, inserts[next(inserts.len())]))
                }
                16 => TABLE_ACTIONS[next(TABLE_ACTIONS.len())].clone(),
                17 => FORMAT_ACTIONS[next(FORMAT_ACTIONS.len())].clone(),
                _ => Action::Fold {
                    headings: vec![next(16), next(16)],
                },
            };
            let is_fold = matches!(action, Action::ToggleFold { .. } | Action::Fold { .. });
            let before = (document.text_id(), document.revision());
            let reread = match &action {
                Action::Reread(text) => Some(Document::new(text)),
                _ => None,
            };
            document.perform(action);
            assert_reads_as_opened(&document, reread.as_ref(), seed);
            if is_fold {
                assert_eq!(
                    (document.text_id(), document.revision()),
                    before,
                    "seed {seed}: folding leaves the text alone"
                );
            }
            assert_folds_hold(&document, seed);
            assert_caret_settled(&document, before.1, seed);
            // An id seen before must name the same text as it did then.
            let text = document.text();
            let named = texts
                .entry(document.text_id())
                .or_insert_with(|| text.clone());
            assert_eq!(*named, text, "seed {seed}: one id, two texts");
        }
        // Steps undone at the end are redone by "redo all" below, so
        // they count as part of the end state.
        for _ in 0..History::LIMIT {
            document.perform(Action::Redo);
        }
        let end = document.text();
        for _ in 0..History::LIMIT {
            document.perform(Action::Undo);
        }
        assert_eq!(document.text(), original, "seed {seed}: undo all");
        for _ in 0..History::LIMIT {
            document.perform(Action::Redo);
        }
        assert_eq!(document.text(), end, "seed {seed}: redo all");
    }
}

#[test]
fn deleting_by_word_takes_the_rest_of_a_word_each_way_as_one_step() {
    let mut document = Document::new("one two three");
    document.perform(Action::MoveTo {
        position: Position::new(0, 6),
        select: false,
    });
    document.perform(Action::DeleteWordBackward);
    assert_eq!(document.text(), "one o three");
    assert_eq!(at(&document), (0, 4));
    document.perform(Action::DeleteWordForward);
    assert_eq!(document.text(), "one  three");
    document.perform(Action::Undo);
    assert_eq!(document.text(), "one o three");
    document.perform(Action::Undo);
    assert_eq!(document.text(), "one two three");
}

#[test]
fn deleting_by_word_takes_a_selection_alone_and_crosses_line_ends() {
    let mut document = Document::new("ab cd\nef");
    document.perform(Action::MoveTo {
        position: Position::new(0, 1),
        select: false,
    });
    document.perform(Action::MoveTo {
        position: Position::new(0, 4),
        select: true,
    });
    document.perform(Action::DeleteWordBackward);
    assert_eq!(document.text(), "ad\nef");
    document.perform(Action::MoveTo {
        position: Position::new(1, 0),
        select: false,
    });
    document.perform(Action::DeleteWordBackward);
    assert_eq!(document.text(), "adef");
    document.perform(Action::MoveTo {
        position: Position::new(0, 4),
        select: false,
    });
    document.perform(Action::DeleteWordForward);
    assert_eq!(document.text(), "adef", "nothing after the end");
}

#[test]
fn code_highlights_follow_edits_and_code_lines_follow_blocks() {
    use pothi_highlight::TokenKind;
    let mut document = Document::new("```rust\nlet x = 1;\n```\nafter");
    assert_eq!(document.line_styles(1)[0].token, TokenKind::Keyword);
    assert!(document.code_line(1).is_some());
    assert_eq!(document.code_line(3), None);
    // Opening a comment before the code turns the rest of the line into one.
    document.perform(Action::MoveTo {
        position: Position::new(1, 0),
        select: false,
    });
    document.perform(Action::Insert("/* ".to_owned()));
    assert!(
        document.line_styles(1)[3..]
            .iter()
            .all(|style| style.token == TokenKind::Comment)
    );
    // Removing the closing fence leaves the block running to the end.
    document.perform(Action::MoveTo {
        position: Position::new(2, 0),
        select: false,
    });
    document.perform(Action::MoveTo {
        position: Position::new(2, 3),
        select: true,
    });
    document.perform(Action::Backspace);
    assert!(document.code_line(3).is_some_and(|line| line.is_last));
}

#[test]
fn list_edits_are_one_undo_step_each_and_ticking_leaves_the_caret_be() {
    let mut document = Document::new("- a\n- b\n    - c");
    document.perform(Action::MoveTo {
        position: Position::new(1, 3),
        select: false,
    });
    document.perform(Action::Indent);
    assert_eq!(document.text(), "- a\n    - b\n        - c");
    assert_eq!(at(&document), (1, 7));
    document.perform(Action::Enter);
    assert_eq!(document.text(), "- a\n    - b\n    - \n        - c");
    // Before the marker, Backspace takes the whole level.
    document.perform(Action::MoveTo {
        position: Position::new(2, 4),
        select: false,
    });
    document.perform(Action::Backspace);
    assert_eq!(document.text(), "- a\n    - b\n- \n        - c");
    document.perform(Action::Undo);
    document.perform(Action::Undo);
    assert_eq!(document.text(), "- a\n    - b\n        - c");
    document.perform(Action::Outdent);
    assert_eq!(document.text(), "- a\n- b\n    - c");
    document.perform(Action::Undo);
    document.perform(Action::Undo);
    assert_eq!(document.text(), "- a\n- b\n    - c");

    document.perform(Action::ToggleTask { line: 0 });
    assert_eq!(document.text(), "- [ ] a\n- b\n    - c");
    document.perform(Action::ToggleTask { line: 0 });
    assert_eq!(document.text(), "- [x] a\n- b\n    - c");
    // The caret stays where the undos put it, on another line.
    assert_eq!(at(&document), (1, 3));
    document.perform(Action::Undo);
    assert_eq!(document.text(), "- [ ] a\n- b\n    - c");
}

#[test]
fn list_actions_that_change_nothing_record_nothing() {
    let mut document = Document::new("- a\n```\ncode\n```");
    let id = document.text_id();
    document.perform(Action::Indent);
    document.perform(Action::Outdent);
    document.perform(Action::ToggleTask { line: 2 });
    document.perform(Action::ToggleTask { line: 9 });
    assert_eq!(document.text_id(), id);
    // Enter on an empty item that has nothing left to take: no change.
    let mut empty = Document::new("- ");
    empty.perform(Action::MoveTo {
        position: Position::new(0, 2),
        select: false,
    });
    empty.perform(Action::Enter);
    assert_eq!(empty.text(), "");
}

/// A note with sections: line 0 `# One`, 3 `## Two`, 6 `# Three`.
const SECTIONS: &str = "# One\nalpha\nbeta\n## Two\ngamma\ndelta\n# Three\nomega";

/// Which lines of `document` are hidden, as `x` (hidden) and `.` (shown).
fn hidden(document: &Document) -> String {
    (0..document.line_count())
        .map(|line| if document.is_hidden(line) { 'x' } else { '.' })
        .collect()
}

fn toggle_fold(document: &mut Document, line: usize) {
    document.perform(Action::ToggleFold { line });
}

fn move_to(document: &mut Document, line: usize, byte: usize) {
    document.perform(Action::MoveTo {
        position: Position::new(line, byte),
        select: false,
    });
}

#[test]
fn folding_a_heading_hides_its_section_and_leaves_the_text_alone() {
    let mut document = Document::new(SECTIONS);
    let opened = (document.text_id(), document.revision());
    assert_eq!(document.fold_at(0), Some(Fold::Open));
    assert_eq!(document.fold_at(1), None);
    assert_eq!(document.fold_at(99), None);
    toggle_fold(&mut document, 3);
    assert_eq!(hidden(&document), "....xx..");
    assert_eq!(document.fold_at(3), Some(Fold::Folded));
    assert_eq!(document.folded_headings(), [3]);
    toggle_fold(&mut document, 0);
    assert_eq!(
        hidden(&document),
        ".xxxxx..",
        "up to the next heading of its level"
    );
    assert_eq!(document.text(), SECTIONS);
    assert_eq!((document.text_id(), document.revision()), opened);
    toggle_fold(&mut document, 0);
    assert_eq!(
        hidden(&document),
        "....xx..",
        "the fold inside shows folded again"
    );
    toggle_fold(&mut document, 3);
    assert_eq!(hidden(&document), "........");
    toggle_fold(&mut document, 1);
    toggle_fold(&mut document, 99);
    assert_eq!(
        document.folded_headings(),
        [0_usize; 0],
        "text folds nothing"
    );
}

#[test]
fn a_heading_with_nothing_under_it_does_not_fold() {
    let mut document = Document::new("# One\n## Two\n## Three");
    assert_eq!(document.fold_at(0), Some(Fold::Open));
    assert_eq!(document.fold_at(1), None);
    assert_eq!(document.fold_at(2), None);
    toggle_fold(&mut document, 1);
    toggle_fold(&mut document, 2);
    assert_eq!(hidden(&document), "...");
}

#[test]
fn folding_around_the_caret_moves_it_to_the_end_of_the_heading() {
    let mut document = Document::new(SECTIONS);
    move_to(&mut document, 4, 2);
    document.perform(Action::MoveTo {
        position: Position::new(5, 3),
        select: true,
    });
    toggle_fold(&mut document, 3);
    assert_eq!(at(&document), (3, 6));
    assert_eq!(document.selection(), None, "the selection goes with it");
    // A caret outside the section stays put.
    move_to(&mut document, 1, 2);
    toggle_fold(&mut document, 6);
    assert_eq!(at(&document), (1, 2));
    // A selection reaching into the section from outside closes too.
    document.perform(Action::MoveTo {
        position: Position::new(7, 1),
        select: true,
    });
    assert_eq!(
        hidden(&document),
        "....xx..",
        "selecting into a fold shows it, and the other stays"
    );
    toggle_fold(&mut document, 6);
    assert_eq!(at(&document), (6, 7));
    assert_eq!(document.selection(), None);
}

#[test]
fn the_caret_steps_over_a_folded_section() {
    let mut document = Document::new(SECTIONS);
    toggle_fold(&mut document, 3);
    move_to(&mut document, 3, 6);
    move_by(&mut document, Motion::Right);
    assert_eq!(at(&document), (6, 0), "past the section");
    move_by(&mut document, Motion::Left);
    assert_eq!(at(&document), (3, 6), "back to the heading's end");
    move_by(&mut document, Motion::WordRight);
    assert_eq!(at(&document), (6, 0));
    move_by(&mut document, Motion::WordLeft);
    assert_eq!(at(&document), (3, 6));
    assert_eq!(hidden(&document), "....xx..", "stepping over opens nothing");
    // Selecting over the fold takes the hidden lines with it.
    document.perform(Action::Move {
        motion: Motion::Right,
        select: true,
    });
    assert_eq!(
        document.selected_text().as_deref(),
        Some("\ngamma\ndelta\n")
    );
    assert_eq!(hidden(&document), "....xx..");
}

#[test]
fn a_section_folded_to_the_notes_end_stops_the_caret_at_its_heading() {
    let mut document = Document::new(SECTIONS);
    toggle_fold(&mut document, 6);
    move_by(&mut document, Motion::DocumentEnd);
    assert_eq!(at(&document), (6, 7));
    move_by(&mut document, Motion::Right);
    assert_eq!(at(&document), (6, 7));
    assert_eq!(document.last_shown_line(), 6);
    assert_eq!(hidden(&document), ".......x");
}

#[test]
fn shown_lines_are_found_past_folded_sections() {
    let mut document = Document::new(SECTIONS);
    assert_eq!(document.next_shown_line(3), Some(4));
    assert_eq!(document.previous_shown_line(6), Some(5));
    assert_eq!(document.last_shown_line(), 7);
    toggle_fold(&mut document, 3);
    assert_eq!(document.next_shown_line(3), Some(6));
    assert_eq!(document.next_shown_line(2), Some(3));
    assert_eq!(document.previous_shown_line(6), Some(3));
    assert_eq!(document.previous_shown_line(0), None);
    assert_eq!(document.next_shown_line(7), None);
    toggle_fold(&mut document, 6);
    assert_eq!(document.next_shown_line(6), None, "hidden to the end");
}

#[test]
fn a_fold_command_finds_the_heading_above_the_caret() {
    let document =
        Document::new("intro\n# One\nalpha\n## Two\n## Three\ngamma\n\nUnder\n===\nlast");
    assert_eq!(document.section_heading(0), None, "above the first heading");
    assert_eq!(document.section_heading(1), Some(1));
    assert_eq!(document.section_heading(2), Some(1));
    assert_eq!(
        document.section_heading(3),
        None,
        "nothing under that heading"
    );
    assert_eq!(document.section_heading(5), Some(4));
    assert_eq!(document.section_heading(6), Some(4));
    assert_eq!(
        document.section_heading(8),
        Some(7),
        "on a heading's underline"
    );
    assert_eq!(document.section_heading(9), Some(7));
    assert_eq!(document.section_heading(99), Some(7));
}

#[test]
fn a_heading_underlined_folds_from_below_its_underline() {
    let mut document = Document::new("Title\n===\nbody\nmore");
    toggle_fold(&mut document, 0);
    assert_eq!(hidden(&document), "..xx");
    move_to(&mut document, 1, 3);
    move_by(&mut document, Motion::Right);
    assert_eq!(at(&document), (1, 3), "the underline ends the shown text");
}

#[test]
fn typing_in_and_above_a_folded_heading_keeps_it_folded() {
    let mut document = Document::new(SECTIONS);
    toggle_fold(&mut document, 3);
    move_to(&mut document, 3, 6);
    document.perform(Action::Insert("!".into()));
    assert_eq!(hidden(&document), "....xx..");
    move_to(&mut document, 1, 0);
    document.perform(Action::Insert("new\nlines\n".into()));
    assert_eq!(hidden(&document), "......xx..");
    assert_eq!(document.folded_headings(), [5]);
    document.perform(Action::Undo);
    assert_eq!(hidden(&document), "....xx..");
    // A line break before the heading's first byte moves it down, folded.
    move_to(&mut document, 3, 0);
    document.perform(Action::Enter);
    assert_eq!(document.folded_headings(), [4]);
    assert_eq!(hidden(&document), ".....xx..");
    // Joining it back up keeps it too.
    document.perform(Action::Backspace);
    assert_eq!(document.folded_headings(), [3]);
}

#[test]
fn an_edit_that_reaches_into_a_folded_section_shows_it() {
    // Enter at the heading's end starts a line inside the section.
    let mut document = Document::new(SECTIONS);
    toggle_fold(&mut document, 3);
    move_to(&mut document, 3, 6);
    document.perform(Action::Enter);
    assert_eq!(at(&document), (4, 0));
    assert_eq!(hidden(&document), ".........");

    // Backspace at the start of the line after the section joins it to
    // the section's last line.
    let mut document = Document::new(SECTIONS);
    toggle_fold(&mut document, 3);
    move_to(&mut document, 6, 0);
    document.perform(Action::Backspace);
    assert_eq!(document.line(5), "delta# Three");
    assert_eq!(hidden(&document), ".......");

    // Undoing a change made inside a section shows where it happened.
    let mut document = Document::new(SECTIONS);
    move_to(&mut document, 4, 0);
    document.perform(Action::Insert("x".into()));
    move_to(&mut document, 0, 0);
    toggle_fold(&mut document, 3);
    document.perform(Action::Undo);
    assert_eq!(document.text(), SECTIONS);
    assert_eq!(hidden(&document), "........");
}

#[test]
fn a_heading_that_stops_being_one_shows_its_section() {
    let mut document = Document::new(SECTIONS);
    toggle_fold(&mut document, 3);
    move_to(&mut document, 3, 0);
    document.perform(Action::Delete);
    document.perform(Action::Delete);
    document.perform(Action::Delete);
    assert_eq!(document.line(3), "Two");
    assert_eq!(hidden(&document), "........");
    assert_eq!(document.folded_headings(), [0_usize; 0]);
    document.perform(Action::Undo);
    assert_eq!(hidden(&document), "........", "a fold let go stays open");
}

#[test]
fn putting_the_caret_or_a_selection_inside_a_fold_shows_it() {
    let mut document = Document::new(SECTIONS);
    toggle_fold(&mut document, 0);
    toggle_fold(&mut document, 3);
    toggle_fold(&mut document, 6);
    assert_eq!(hidden(&document), ".xxxxx.x");
    move_to(&mut document, 4, 1);
    assert_eq!(at(&document), (4, 1));
    assert_eq!(hidden(&document), ".......x", "both folds around it opened");
    document.perform(Action::SelectAll);
    assert_eq!(hidden(&document), "........");
    assert_eq!(document.selected_text().as_deref(), Some(SECTIONS));
    // Selecting a folded heading's line reaches the hidden line under it.
    toggle_fold(&mut document, 6);
    move_to(&mut document, 6, 2);
    document.perform(Action::SelectLine);
    assert_eq!(hidden(&document), "........");
}

#[test]
fn a_notes_folds_are_put_back_in_one_step() {
    let mut document = Document::new(SECTIONS);
    move_to(&mut document, 7, 3);
    document.perform(Action::Fold {
        headings: vec![6, 3, 1, 99, 3],
    });
    assert_eq!(document.folded_headings(), [3, 6]);
    assert_eq!(hidden(&document), "....xx.x");
    assert_eq!(at(&document), (6, 7), "the caret left the folded section");
    document.perform(Action::Fold { headings: vec![0] });
    assert_eq!(hidden(&document), ".xxxxx..", "every other fold opened");
    document.perform(Action::Fold { headings: vec![] });
    assert_eq!(hidden(&document), "........");
}

#[test]
fn links_rewritten_inside_a_folded_section_leave_it_folded() {
    let mut document = Document::new("# One\nsee [[old]]\n# Two\nend");
    toggle_fold(&mut document, 0);
    move_to(&mut document, 3, 0);
    document.perform(Action::ReplaceRanges(vec![(12..15, "new/place".into())]));
    assert_eq!(document.line(1), "see [[new/place]]");
    assert_eq!(hidden(&document), ".x..");
}

/// A table between two lines of text: `ab` and `c` over `x` and `y`.
const GRID: &str = "above\n| ab | c |\n|---|---|\n| x | y |\n\nbelow";

fn select_to(document: &mut Document, line: usize, byte: usize) {
    document.perform(Action::MoveTo {
        position: Position::new(line, byte),
        select: true,
    });
}

fn extend_by(document: &mut Document, motion: Motion) {
    document.perform(Action::Move {
        motion,
        select: true,
    });
}

fn selected(document: &Document) -> ((usize, usize), (usize, usize)) {
    let (anchor, head) = (document.anchor(), document.head());
    ((anchor.line, anchor.byte), (head.line, head.byte))
}

#[test]
fn a_caret_moved_into_a_table_lands_in_a_cell() {
    let mut document = Document::new(GRID);
    // On a pipe, in the padding, past the row: the nearest cell.
    move_to(&mut document, 1, 0);
    assert_eq!(at(&document), (1, 2));
    move_to(&mut document, 1, 5);
    assert_eq!(at(&document), (1, 7));
    move_to(&mut document, 3, 9);
    assert_eq!(at(&document), (3, 7));
    // On the `|---|` row: the header.
    move_to(&mut document, 2, 3);
    assert_eq!(at(&document), (1, 8));
    assert!(document.cell_in_use().is_some());
    // Outside the table nothing is moved.
    move_to(&mut document, 0, 3);
    assert_eq!(at(&document), (0, 3));
    assert_eq!(document.cell_in_use(), None);
    assert_eq!(document.revision(), 0, "settling changes no text");
}

#[test]
fn arrows_step_from_cell_to_cell_and_out_of_the_table() {
    let mut document = Document::new(GRID);
    move_to(&mut document, 0, 5);
    let mut stops = vec![at(&document)];
    for _ in 0..9 {
        move_by(&mut document, Motion::Right);
        stops.push(at(&document));
    }
    let across = [
        (0, 5),
        (1, 2),
        (1, 3),
        (1, 4),
        (1, 7),
        (1, 8),
        (3, 2),
        (3, 3),
        (3, 6),
        (3, 7),
    ];
    assert_eq!(stops, across);
    move_by(&mut document, Motion::Right);
    assert_eq!(at(&document), (4, 0), "out to the line under the table");
    let mut back = vec![at(&document)];
    for _ in 0..10 {
        move_by(&mut document, Motion::Left);
        back.push(at(&document));
    }
    back.reverse();
    assert_eq!(back[..10], across);
}

#[test]
fn line_and_word_motions_stay_in_the_cell() {
    let mut document = Document::new("| one two | three |\n|---|---|");
    move_to(&mut document, 0, 4);
    move_by(&mut document, Motion::LineEnd);
    assert_eq!(at(&document), (0, 9));
    move_by(&mut document, Motion::LineEnd);
    assert_eq!(at(&document), (0, 9), "End at the text's end stays");
    move_by(&mut document, Motion::LineStart);
    assert_eq!(at(&document), (0, 2));
    move_by(&mut document, Motion::LineStart);
    assert_eq!(at(&document), (0, 2));
    move_by(&mut document, Motion::WordRight);
    assert_eq!(at(&document), (0, 5));
    move_by(&mut document, Motion::WordRight);
    assert_eq!(at(&document), (0, 9));
    // From the text's edge a word motion steps to the next cell.
    move_by(&mut document, Motion::WordRight);
    assert_eq!(at(&document), (0, 12));
    move_by(&mut document, Motion::WordLeft);
    assert_eq!(at(&document), (0, 9));
    move_by(&mut document, Motion::WordLeft);
    assert_eq!(at(&document), (0, 6));
    // The note's ends are reached as from anywhere.
    move_by(&mut document, Motion::DocumentEnd);
    assert_eq!(at(&document), (0, 17), "the header, from the rule row");
}

#[test]
fn typing_in_a_cell_stays_in_the_cell() {
    let mut document = Document::new(GRID);
    move_to(&mut document, 3, 3);
    for piece in ["1", " ", "2"] {
        document.perform(Action::Insert(piece.into()));
        assert!(document.cell_in_use().is_some(), "after {piece:?}");
    }
    assert_eq!(document.line(3), "| x1 2 | y |");
    // A pipe is written so that it ends no cell, and a line break as a
    // space, since a row is one line.
    document.perform(Action::Insert("|".into()));
    document.perform(Action::Insert("a\nb|c".into()));
    assert_eq!(document.line(3), "| x1 2\\|a b\\|c | y |");
    assert_eq!(document.line_count(), 6);
    assert_eq!(document.cell_in_use().map(|cell| cell.column), Some(0));
    // Outside a table the same text is typed as it is.
    move_to(&mut document, 0, 5);
    document.perform(Action::Insert("|".into()));
    assert_eq!(document.line(0), "above|");
}

#[test]
fn deleting_in_a_cell_takes_nothing_outside_it() {
    let mut document = Document::new(GRID);
    let text = document.text();
    move_to(&mut document, 3, 2);
    document.perform(Action::Backspace);
    document.perform(Action::DeleteWordBackward);
    move_to(&mut document, 3, 3);
    document.perform(Action::Delete);
    document.perform(Action::DeleteWordForward);
    assert_eq!(
        document.text(),
        text,
        "at a cell's edges nothing is deleted"
    );
    document.perform(Action::Backspace);
    assert_eq!(document.line(3), "|  | y |");
    assert_eq!(at(&document), (3, 2));
    assert!(
        document.cell_in_use().is_some(),
        "the emptied cell keeps the caret"
    );
    // Word deletions end at the cell's text.
    let mut words = Document::new("| one two | three |\n|---|---|");
    move_to(&mut words, 0, 6);
    words.perform(Action::DeleteWordForward);
    assert_eq!(words.line(0), "| one  | three |");
    words.perform(Action::DeleteWordBackward);
    assert_eq!(words.line(0), "|  | three |");
    // A space typed after a cell's text is deleted from where it left
    // the caret.
    let mut spaced = Document::new(GRID);
    move_to(&mut spaced, 3, 3);
    spaced.perform(Action::Insert(" ".into()));
    assert_eq!(at(&spaced), (3, 4));
    spaced.perform(Action::Backspace);
    assert_eq!(spaced.line(3), "| x | y |");
}

#[test]
fn tab_and_shift_tab_select_cell_after_cell() {
    let mut document = Document::new(GRID);
    move_to(&mut document, 1, 3);
    document.perform(Action::Indent);
    assert_eq!(selected(&document), ((1, 7), (1, 8)));
    document.perform(Action::Indent);
    assert_eq!(selected(&document), ((3, 2), (3, 3)));
    document.perform(Action::Outdent);
    assert_eq!(selected(&document), ((1, 7), (1, 8)));
    document.perform(Action::Outdent);
    document.perform(Action::Outdent);
    assert_eq!(
        selected(&document),
        ((1, 2), (1, 4)),
        "the first cell stays"
    );
    assert_eq!(document.revision(), 0);
    // Typing replaces the selected cell's text.
    document.perform(Action::Insert("z".into()));
    assert_eq!(document.line(1), "| z | c |");
}

#[test]
fn tab_past_the_last_cell_and_enter_in_the_last_row_add_a_row() {
    let mut document = Document::new(GRID);
    move_to(&mut document, 3, 7);
    document.perform(Action::Indent);
    assert_eq!(document.line(4), "|  |  |");
    assert_eq!(selected(&document), ((4, 2), (4, 2)));
    assert_eq!(document.cell_in_use().map(|cell| cell.column), Some(0));
    document.perform(Action::Insert("n".into()));
    document.perform(Action::Indent);
    assert_eq!(selected(&document), ((4, 6), (4, 6)));
    // Enter goes down the column, and adds a row under the last.
    move_to(&mut document, 1, 7);
    document.perform(Action::Enter);
    assert_eq!(selected(&document), ((3, 6), (3, 7)));
    document.perform(Action::Enter);
    assert_eq!(selected(&document), ((4, 6), (4, 6)));
    document.perform(Action::Enter);
    assert_eq!(document.line(5), "|  |  |");
    assert_eq!(selected(&document), ((5, 5), (5, 5)));
    assert_eq!(
        document.line(6),
        "",
        "the line under the table is still there"
    );
    // Each added row is one step to undo.
    document.perform(Action::Undo);
    assert_eq!(document.line(5), "");
    assert_eq!(selected(&document), ((4, 6), (4, 6)));
}

#[test]
fn tab_in_a_short_row_gives_it_the_cells_it_lacks() {
    let mut document = Document::new("| a | b | c |\n|---|---|---|\n| x");
    move_to(&mut document, 2, 3);
    document.perform(Action::Indent);
    assert_eq!(document.line(2), "| x |  |  |");
    assert_eq!(document.cell_in_use().map(|cell| cell.column), Some(1));
    document.perform(Action::Indent);
    assert_eq!(document.cell_in_use().map(|cell| cell.column), Some(2));
    document.perform(Action::Undo);
    assert_eq!(document.line(2), "| x");
}

#[test]
fn a_table_typed_by_hand_gets_its_first_row_from_enter() {
    let mut document = Document::new("| a | b |\n");
    move_to(&mut document, 1, 0);
    for piece in ["|", "-", "-", "|", "-"] {
        document.perform(Action::Insert(piece.into()));
    }
    // The rule row is being typed: the caret stays on it, in no cell.
    assert_eq!(document.line(1), "|--|-");
    assert!(document.table_row(1).is_some());
    assert_eq!(at(&document), (1, 5));
    assert_eq!(document.cell_in_use(), None);
    document.perform(Action::Insert("-|".into()));
    document.perform(Action::Enter);
    assert_eq!(document.text(), "| a | b |\n|--|--|\n|  |  |");
    assert_eq!(at(&document), (2, 2));
    assert!(document.cell_in_use().is_some());
    // With a selection, and on any other line, Enter is a line break.
    let mut plain = Document::new("| a | b |\n|--|--|");
    move_to(&mut plain, 1, 0);
    assert_eq!(
        at(&plain),
        (0, 7),
        "a caret moved onto the rule row leaves it"
    );
}

/// The lines and columns of the cells the selection takes whole.
fn cells(document: &Document) -> Option<(RangeInclusive<usize>, RangeInclusive<usize>)> {
    document
        .selected_cells()
        .map(|cells| (cells.lines, cells.columns))
}

#[test]
fn a_selection_drawn_out_of_a_cell_takes_whole_cells() {
    let mut document = Document::new(GRID);
    move_to(&mut document, 1, 3);
    extend_by(&mut document, Motion::Right);
    assert_eq!(selected(&document), ((1, 3), (1, 4)));
    assert!(document.cell_in_use().is_some());
    assert_eq!(cells(&document), None);
    // From the text's edge the selection takes the cell beside it too.
    extend_by(&mut document, Motion::Right);
    assert_eq!(selected(&document), ((1, 3), (1, 7)));
    assert_eq!(document.cell_in_use(), None);
    assert_eq!(cells(&document), Some((1..=1, 0..=1)));
    assert!(document.is_in_grid());
    // The row ends there, so the selection stays.
    extend_by(&mut document, Motion::Right);
    extend_by(&mut document, Motion::LineEnd);
    assert_eq!(selected(&document), ((1, 3), (1, 7)));
    // Back in its own cell it is a selection of text again, which stops
    // at the cell's edge where the row has no cell before it.
    extend_by(&mut document, Motion::Left);
    assert_eq!(selected(&document), ((1, 3), (1, 2)));
    assert_eq!(cells(&document), None);
    extend_by(&mut document, Motion::Left);
    assert_eq!(selected(&document), ((1, 3), (1, 2)));
    // Within the cell, Shift+Home and Shift+End stop at its text.
    extend_by(&mut document, Motion::LineEnd);
    assert_eq!(selected(&document), ((1, 3), (1, 4)));
    extend_by(&mut document, Motion::LineStart);
    assert_eq!(selected(&document), ((1, 3), (1, 2)));
    // A selection drawn with the pointer onto a pipe of another row rests
    // in the nearest cell and takes the cells between.
    select_to(&mut document, 3, 0);
    assert_eq!(selected(&document), ((1, 3), (3, 2)));
    assert_eq!(cells(&document), Some((1..=3, 0..=0)));
    // From whole cells Shift+arrows go cell by cell, and Shift+End and
    // Shift+Home to the row's ends.
    extend_by(&mut document, Motion::WordRight);
    assert_eq!(cells(&document), Some((1..=3, 0..=1)));
    extend_by(&mut document, Motion::LineStart);
    assert_eq!(cells(&document), Some((1..=3, 0..=0)));
    extend_by(&mut document, Motion::LineEnd);
    assert_eq!(selected(&document), ((1, 3), (3, 6)));
    // A selection that leaves the table is one of text, which no grid
    // shows.
    select_to(&mut document, 5, 2);
    assert_eq!(selected(&document), ((1, 3), (5, 2)));
    assert_eq!(cells(&document), None);
    assert!(!document.is_in_grid());
    extend_by(&mut document, Motion::DocumentStart);
    assert_eq!(selected(&document), ((1, 3), (0, 0)));
    // Left and Right give whole cells up at their ends, inside a cell.
    select_to(&mut document, 3, 6);
    move_by(&mut document, Motion::Right);
    assert_eq!(at(&document), (3, 6));
    assert!(document.cell_in_use().is_some());
}

#[test]
fn whole_cells_are_copied_emptied_and_typed_over() {
    let mut document = Document::new(GRID);
    move_to(&mut document, 1, 2);
    select_to(&mut document, 3, 6);
    assert_eq!(cells(&document), Some((1..=3, 0..=1)));
    assert_eq!(document.selected_text().as_deref(), Some("ab\tc\nx\ty"));

    // A press on one of the cells lands on the selection; one on a cell
    // between its ends that it leaves out does not.
    move_to(&mut document, 1, 7);
    select_to(&mut document, 3, 6);
    assert_eq!(cells(&document), Some((1..=3, 1..=1)));
    assert!(document.selection_holds(Position::new(1, 8)));
    assert!(document.selection_holds(Position::new(3, 6)));
    assert!(!document.selection_holds(Position::new(3, 2)));
    assert!(!document.selection_holds(Position::new(2, 1)));
    assert!(!document.selection_holds(Position::new(0, 1)));

    // Delete empties them as one step, and they stay selected.
    document.perform(Action::Delete);
    assert_eq!(document.line(1), "| ab |  |");
    assert_eq!(document.line(2), "|---|---|");
    assert_eq!(document.line(3), "| x |  |");
    assert_eq!(cells(&document), Some((1..=3, 1..=1)));
    // Empty cells have nothing more to give.
    let revision = document.revision();
    document.perform(Action::Backspace);
    document.perform(Action::DeleteWordBackward);
    assert_eq!(document.revision(), revision);
    document.perform(Action::Undo);
    assert_eq!(document.text(), GRID);
    assert_eq!(cells(&document), Some((1..=3, 1..=1)));
    document.perform(Action::Backspace);
    assert_eq!(document.line(3), "| x |  |");
    document.perform(Action::Undo);

    // Text typed goes into the cell the selection ends in, in place of
    // its text, written as a cell holds it.
    document.perform(Action::Insert("z|".into()));
    assert_eq!(document.line(1), "| ab | c |");
    assert_eq!(document.line(3), "| x | z\\| |");
    assert!(document.cell_in_use().is_some());
}

#[test]
fn tab_and_enter_move_on_from_the_cell_whole_cells_end_in() {
    let mut document = Document::new(GRID);
    move_to(&mut document, 1, 2);
    select_to(&mut document, 1, 7);
    assert_eq!(cells(&document), Some((1..=1, 0..=1)));
    document.perform(Action::Outdent);
    assert_eq!(selected(&document), ((1, 2), (1, 4)));
    select_to(&mut document, 1, 7);
    document.perform(Action::Enter);
    assert_eq!(selected(&document), ((3, 6), (3, 7)));
    assert_eq!(document.text(), GRID);
}

#[test]
fn rows_and_columns_of_selected_cells_change_together() {
    let table = "| a | b | c |\n|---|---|---|\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |\n| 7 | 8 | 9 |";
    let mut document = Document::new(table);
    let down = TableChange::Row(RowChange::MoveDown);
    assert!(!document.can_change_table(down));
    move_to(&mut document, 2, 2);
    select_to(&mut document, 3, 6);
    assert!(document.can_change_table(down));
    document.perform(Action::ChangeTable(down));
    assert_eq!(
        document.text(),
        "| a | b | c |\n|---|---|---|\n| 7 | 8 | 9 |\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |"
    );
    // The cells that moved are the ones still selected.
    assert_eq!(cells(&document), Some((3..=4, 0..=1)));
    assert_eq!(document.selected_text().as_deref(), Some("1\t2\n4\t5"));
    assert!(!document.can_change_table(down));

    let right = TableChange::Column(ColumnChange::MoveRight);
    document.perform(Action::ChangeTable(right));
    assert_eq!(cells(&document), Some((3..=4, 1..=2)));
    assert_eq!(document.selected_text().as_deref(), Some("1\t2\n4\t5"));

    document.perform(Action::ChangeTable(TableChange::Row(RowChange::Delete)));
    assert_eq!(
        document.text(),
        "| c | a | b |\n|---|---|---|\n| 9 | 7 | 8 |"
    );
    assert_eq!(cells(&document), None);
    assert!(document.is_in_cell());
    // Each change is one step to undo.
    document.perform(Action::Undo);
    document.perform(Action::Undo);
    document.perform(Action::Undo);
    assert_eq!(document.text(), table);
    assert_eq!(cells(&document), Some((2..=3, 0..=1)));
}

#[test]
fn cells_copied_from_a_grid_paste_as_cells() {
    let table = "| a | b | c |\n|---|---|---|\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |";
    let mut document = Document::new(table);
    move_to(&mut document, 2, 2);
    select_to(&mut document, 3, 6);
    let copied = document.selected_text().unwrap();
    assert_eq!(copied, "1\t2\n4\t5");

    // With the caret in a cell the block starts there, and is one step
    // to undo.
    move_to(&mut document, 2, 6);
    document.perform(Action::Insert(copied));
    assert_eq!(
        document.text(),
        "| a | b | c |\n|---|---|---|\n| 1 | 1 | 2 |\n| 4 | 4 | 5 |"
    );
    assert_eq!(cells(&document), Some((2..=3, 1..=2)));
    document.perform(Action::Undo);
    assert_eq!(document.text(), table);

    // Over whole cells it starts at their first row and column,
    // whichever way they were selected.
    move_to(&mut document, 3, 10);
    select_to(&mut document, 2, 6);
    document.perform(Action::Insert("x\ty".to_owned()));
    assert_eq!(
        document.text(),
        "| a | b | c |\n|---|---|---|\n| 1 | x | y |\n| 4 | 5 | 6 |"
    );
    assert_eq!(cells(&document), Some((2..=2, 1..=2)));

    // Lines without a tab are a column of cells while cells are selected.
    move_to(&mut document, 2, 2);
    select_to(&mut document, 3, 2);
    document.perform(Action::Insert("p\nq\n".to_owned()));
    assert_eq!(
        document.text(),
        "| a | b | c |\n|---|---|---|\n| p | x | y |\n| q | 5 | 6 |"
    );
    assert_eq!(cells(&document), Some((2..=3, 0..=0)));

    // With the caret in one cell they are that cell's text.
    move_to(&mut document, 2, 2);
    document.perform(Action::Insert("m\nn".to_owned()));
    assert!(document.text().contains("| m np | x | y |"));

    // A block that reaches past the table's end gives it rows.
    move_to(&mut document, 3, 11);
    document.perform(Action::Insert("7\tlost\n8".to_owned()));
    assert!(document.text().ends_with("| q | 5 | 7 |\n|  |  | 8 |"));
    assert_eq!(cells(&document), Some((3..=4, 2..=2)));
}

#[test]
fn text_with_tabs_is_plain_text_outside_a_grid() {
    let mut document = Document::new("plain\n\n| a | b |\n|---|---|\n| 1 | 2 |");
    document.perform(Action::Insert("x\ty".to_owned()));
    assert!(document.text().starts_with("x\typlain\n"));
    // A table shown as its markdown takes it as text too.
    move_to(&mut document, 4, 2);
    document.perform(Action::ShowTableSource);
    document.perform(Action::Insert("p\tq".to_owned()));
    assert!(document.text().ends_with("| p\tq1 | 2 |"));
}

#[test]
fn the_table_of_selected_cells_shows_as_markdown_when_asked() {
    let mut document = Document::new(GRID);
    assert!(!document.is_in_grid());
    move_to(&mut document, 1, 2);
    select_to(&mut document, 3, 6);
    assert!(document.is_in_grid());
    assert!(!document.is_in_cell());
    document.perform(Action::ShowTableSource);
    assert_eq!(cells(&document), None);
    assert!(!document.is_in_grid());
    // The same ends now hold the text between them, and go on as in any
    // text.
    assert_eq!(selected(&document), ((1, 2), (3, 6)));
    assert_eq!(
        document.selected_text().as_deref(),
        Some("ab | c |\n|---|---|\n| x | ")
    );
    extend_by(&mut document, Motion::Right);
    assert_eq!(selected(&document), ((1, 2), (3, 7)));
    document.perform(Action::Delete);
    assert_eq!(document.line(1), "|  |");
}

#[test]
fn a_word_and_a_line_selected_in_a_cell_end_with_its_text() {
    let mut document = Document::new("| one two | c |\n|---|---|\n|  | y |");
    move_to(&mut document, 0, 7);
    document.perform(Action::SelectWord);
    assert_eq!(selected(&document), ((0, 6), (0, 9)));
    document.perform(Action::SelectLine);
    assert_eq!(selected(&document), ((0, 2), (0, 9)));
    // In an empty cell there is nothing to select, and the caret stays.
    move_to(&mut document, 2, 2);
    document.perform(Action::SelectWord);
    assert_eq!(selected(&document), ((2, 2), (2, 2)));
    document.perform(Action::SelectLine);
    assert_eq!(selected(&document), ((2, 2), (2, 2)));
}

#[test]
fn a_table_row_never_becomes_a_task() {
    let mut document = Document::new(GRID);
    document.perform(Action::ToggleTask { line: 3 });
    assert_eq!(document.text(), GRID);
    document.perform(Action::ToggleTask { line: 5 });
    assert_eq!(document.line(5), "- [ ] below");
}

#[test]
fn an_edit_that_leaves_the_caret_outside_a_cell_leaves_it_there() {
    // A selection from above the table to its first pipe replaced by a
    // line break and a pipe: the caret is after the pipe, where typing
    // goes on, until a motion settles it.
    let mut document = Document::new(GRID);
    move_to(&mut document, 0, 5);
    select_to(&mut document, 1, 1);
    assert_eq!(selected(&document), ((0, 5), (1, 1)));
    document.perform(Action::Insert("\n| ".into()));
    assert_eq!(document.line(1), "|  ab | c |");
    assert_eq!(at(&document), (1, 2));
    assert_eq!(document.cell_in_use(), None);
    document.perform(Action::Undo);
    assert_eq!(selected(&document), ((0, 5), (1, 1)));
    move_by(&mut document, Motion::Right);
    assert!(document.cell_in_use().is_some());
}

#[test]
fn a_change_to_a_table_is_one_undo_step_with_the_caret_in_a_cell() {
    let mut document = Document::new(GRID);
    move_to(&mut document, 3, 2);
    let below = TableChange::Row(RowChange::InsertBelow);
    assert!(document.is_in_cell());
    assert!(document.can_change_table(below));
    document.perform(Action::ChangeTable(below));
    assert_eq!(
        document.text(),
        "above\n| ab | c |\n|---|---|\n| x | y |\n|  |  |\n\nbelow"
    );
    assert_eq!(at(&document), (4, 2));
    assert!(document.is_in_cell());

    document.perform(Action::ChangeTable(TableChange::Column(
        ColumnChange::InsertRight,
    )));
    assert_eq!(
        document.text(),
        "above\n| ab |  | c |\n|---|---|---|\n| x |  | y |\n|  |  |  |\n\nbelow"
    );
    assert_eq!(at(&document), (4, 5));

    document.perform(Action::Undo);
    document.perform(Action::Undo);
    assert_eq!(document.text(), GRID);
    assert_eq!(at(&document), (3, 2));
}

#[test]
fn a_change_that_does_not_apply_changes_nothing() {
    let mut document = Document::new(GRID);
    // In the header, which stays the first row.
    move_to(&mut document, 1, 2);
    let delete = TableChange::Row(RowChange::Delete);
    assert!(!document.can_change_table(delete));
    let revision = document.revision();
    document.perform(Action::ChangeTable(delete));
    assert_eq!(document.revision(), revision);

    // Outside any table.
    move_to(&mut document, 0, 2);
    assert!(!document.is_in_cell());
    for change in TableChange::ALL {
        assert!(!document.can_change_table(change));
        document.perform(Action::ChangeTable(change));
    }
    document.perform(Action::ShowTableSource);
    assert_eq!(document.revision(), revision);
    assert_eq!(document.text(), GRID);
}

#[test]
fn a_table_shown_as_markdown_takes_the_caret_anywhere_until_it_leaves() {
    let mut document = Document::new(GRID);
    move_to(&mut document, 3, 2);
    document.perform(Action::ShowTableSource);
    assert!(!document.is_in_cell());
    assert_eq!(document.cell_in_use(), None);
    assert_eq!(document.text(), GRID);

    // On a pipe and on the rule row, where a grid never leaves a caret.
    move_to(&mut document, 3, 0);
    assert_eq!(at(&document), (3, 0));
    move_to(&mut document, 2, 1);
    assert_eq!(at(&document), (2, 1));
    // A pipe typed there is a pipe, and no change is made to rows.
    move_to(&mut document, 3, 9);
    document.perform(Action::Insert(" z |".into()));
    assert_eq!(document.line(3), "| x | y | z |");
    document.perform(Action::ChangeTable(TableChange::Row(RowChange::Delete)));
    assert_eq!(document.line(3), "| x | y | z |");

    // Away from the table and back, it is a grid again.
    move_to(&mut document, 0, 0);
    move_to(&mut document, 3, 0);
    assert_eq!(at(&document), (3, 2));
    assert!(document.is_in_cell());
}

#[test]
fn a_position_is_held_by_the_selection_it_lies_in() {
    let mut document = Document::new("one two\nthree");
    assert!(!document.selection_holds(Position::new(0, 0)));
    move_to(&mut document, 1, 2);
    select_to(&mut document, 0, 4);
    assert!(document.selection_holds(Position::new(0, 4)));
    assert!(document.selection_holds(Position::new(0, 7)));
    assert!(document.selection_holds(Position::new(1, 2)));
    assert!(!document.selection_holds(Position::new(0, 3)));
    assert!(!document.selection_holds(Position::new(1, 3)));
}

#[test]
fn a_document_tells_whether_undo_and_redo_have_a_step() {
    let mut document = Document::new("a");
    assert!(!document.can_undo() && !document.can_redo());
    document.perform(Action::Insert("b".into()));
    assert!(document.can_undo() && !document.can_redo());
    document.perform(Action::Undo);
    assert!(!document.can_undo() && document.can_redo());
    document.perform(Action::Redo);
    assert!(document.can_undo() && !document.can_redo());
}

/// `document` with the bytes `from..to` of `line` selected.
fn selecting(text: &str, line: usize, from: usize, to: usize) -> Document {
    let mut document = Document::new(text);
    document.perform(Action::MoveTo {
        position: Position::new(line, from),
        select: false,
    });
    document.perform(Action::MoveTo {
        position: Position::new(line, to),
        select: true,
    });
    document
}

#[test]
fn formatting_styles_the_selection_and_undoes_in_one_step() {
    let mut document = selecting("plain word here", 0, 6, 10);
    document.perform(Action::Format(Formatting::Markup(Markup::Strong)));
    assert_eq!(document.text(), "plain **word** here");
    assert_eq!(document.selected_text().as_deref(), Some("word"));
    document.perform(Action::Format(Formatting::Markup(Markup::Emphasis)));
    assert_eq!(document.text(), "plain ***word*** here");
    document.perform(Action::Format(Formatting::Markup(Markup::Strong)));
    assert_eq!(document.text(), "plain *word* here");
    document.perform(Action::Undo);
    assert_eq!(document.text(), "plain ***word*** here");
    document.perform(Action::Undo);
    document.perform(Action::Undo);
    assert_eq!(document.text(), "plain word here");
    assert!(!document.can_undo());
}

#[test]
fn a_link_and_a_heading_are_made_where_the_caret_is() {
    let mut document = selecting("see docs\nnext", 0, 4, 8);
    document.perform(Action::Format(Formatting::Link));
    assert_eq!(document.text(), "see [docs]()\nnext");
    assert_eq!(at(&document), (0, 11));
    document.perform(Action::Insert("https://example.org".into()));
    assert_eq!(document.text(), "see [docs](https://example.org)\nnext");

    document.perform(Action::MoveTo {
        position: Position::new(1, 2),
        select: false,
    });
    let second = Formatting::Heading(HeadingLevel::ALL[1]);
    document.perform(Action::Format(second));
    assert_eq!(document.line(1), "## next");
    assert_eq!(at(&document), (1, 5));
    document.perform(Action::Format(second));
    assert_eq!(document.line(1), "next");
    assert_eq!(at(&document), (1, 2));
}

#[test]
fn text_in_a_tables_cell_is_styled_within_the_cell() {
    let mut document = selecting("| a | b |\n|---|---|\n| one | two |", 2, 2, 5);
    assert!(document.is_in_grid());
    document.perform(Action::Format(Formatting::Markup(Markup::Code)));
    assert_eq!(document.line(2), "| `one` | two |");
    assert_eq!(document.selected_text().as_deref(), Some("one"));
    assert!(document.is_in_grid());
}

#[test]
fn formatting_leaves_whole_cells_and_lines_of_another_kind_alone() {
    let table = "| a | b |\n|---|---|\n| one | two |";
    let mut cells = selecting(table, 2, 2, 8);
    assert!(cells.selects_whole_cells());
    for formatting in Formatting::ALL {
        cells.perform(Action::Format(formatting));
    }
    assert_eq!(cells.text(), table);

    // A heading is made of no table row, list item or line of code.
    let text = "| a | b |\n|---|---|\n| one | two |\n\n- item\n\n```\ncode\n```";
    for line in [2, 4, 7] {
        let mut document = Document::new(text);
        document.perform(Action::MoveTo {
            position: Position::new(line, 2),
            select: false,
        });
        document.perform(Action::Format(Formatting::Heading(HeadingLevel::ALL[0])));
        assert_eq!(document.text(), text, "line {line}");
    }

    let mut lines = selecting("one two\nthree", 0, 4, 7);
    lines.perform(Action::MoveTo {
        position: Position::new(1, 3),
        select: true,
    });
    lines.perform(Action::Format(Formatting::Markup(Markup::Strong)));
    assert_eq!(lines.text(), "one two\nthree");
    assert!(!lines.can_undo());
}
