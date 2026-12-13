// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `document.rs`. As its child module they reach its
//! private items.

use super::*;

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

#[test]
fn any_sequence_of_edits_undoes_to_the_start_and_redoes_to_the_end() {
    let inserts = [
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
    ];
    for seed in 0..40_u64 {
        // Lone `\r`s are note content: mid-line, ending a line, and last.
        let opened = "# Title\nsome **bold**\r\r\n text\n- [ ] task\n    1. one\n\nनमस्ते\rदुनिया\r";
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
            let action = match next(14) {
                0 | 1 => Action::Insert(inserts[next(inserts.len())].into()),
                2 => Action::Enter,
                3 => Action::Backspace,
                4 => Action::Delete,
                5 => Action::MoveTo {
                    position: Position::new(next(8), next(30)),
                    select: next(2) == 0,
                },
                6 => Action::Move {
                    motion: [
                        Motion::Left,
                        Motion::Right,
                        Motion::WordLeft,
                        Motion::WordRight,
                    ][next(4)],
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
                _ => Action::ToggleTask { line: next(9) },
            };
            document.perform(action);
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
