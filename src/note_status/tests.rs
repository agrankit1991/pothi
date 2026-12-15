// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `note_status.rs`. As its child module they reach its
//! private items.

use super::*;
use pothi_editor::{Action, Motion};

fn session(text: &str) -> Session {
    Session::new(text)
}

#[test]
fn words_hold_a_letter_or_a_digit() {
    assert_eq!(words_in("# A heading - with **bold** 42"), 5);
    assert_eq!(words_in("  -  *  >  "), 0);
    assert_eq!(words_in("well-known, isn't it"), 3);
    assert_eq!(words_in("खाना पकाना है"), 3);
}

#[test]
fn the_whole_text_is_counted_without_a_selection() {
    let status = NoteStatus::of(&session("# Title\n\nOne two\n- three"));
    assert_eq!(status.words, 4);
    assert!(!status.counts_selection);
    assert_eq!((status.line, status.column), (1, 1));
    assert_eq!(status.save, None);
}

#[test]
fn a_selection_counts_its_own_words_across_lines() {
    let mut session = session("one two three\nfour five");
    // Select from inside "two" to inside "four".
    session.edit(Action::MoveTo {
        position: Position::new(0, 5),
        select: false,
    });
    session.edit(Action::MoveTo {
        position: Position::new(1, 2),
        select: true,
    });
    let status = NoteStatus::of(&session);
    assert!(status.counts_selection);
    assert_eq!(status.words, 3);
    assert_eq!((status.line, status.column), (2, 3));
}

#[test]
fn the_column_counts_characters_not_bytes() {
    let mut session = session("खाना x");
    session.edit(Action::Move {
        motion: Motion::LineEnd,
        select: false,
    });
    let status = NoteStatus::of(&session);
    assert_eq!((status.line, status.column), (1, 7));
}

#[test]
fn whole_cells_selected_count_the_words_they_hold() {
    let mut session = session("| one two | three |\n|---|---|\n| four | five six |");
    session.edit(Action::MoveTo {
        position: Position::new(0, 12),
        select: false,
    });
    session.edit(Action::MoveTo {
        position: Position::new(2, 9),
        select: true,
    });
    // The second column's two cells in full, "three" and "five six",
    // without "four", which lies between the selection's ends.
    let status = NoteStatus::of(&session);
    assert_eq!((status.words, status.counts_selection), (3, true));
}
