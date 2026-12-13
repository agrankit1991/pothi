// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `history.rs`. As its child module they reach its
//! private items.

use super::*;

fn at(line: usize, byte: usize) -> Position {
    Position::new(line, byte)
}

/// An edit at `start` with the caret collapsed before and after it.
fn edit(start: Position, removed: &str, inserted: &str) -> Edit {
    let after = end_of(start, inserted);
    Edit {
        start,
        removed: removed.into(),
        inserted: inserted.into(),
        before: (end_of(start, removed), end_of(start, removed)),
        after: (after, after),
    }
}

fn typed(history: &mut History, from: usize, text: &str) {
    for (offset, character) in text.char_indices() {
        history.record(
            edit(at(0, from + offset), "", &character.to_string()),
            EditKind::Typing,
        );
    }
}

#[test]
fn the_end_of_text_crosses_lines() {
    assert_eq!(end_of(at(2, 3), "abc"), at(2, 6));
    assert_eq!(end_of(at(2, 3), "ab\ncd\nxyz"), at(4, 3));
    assert_eq!(end_of(at(2, 3), "\n"), at(3, 0));
}

#[test]
fn typing_groups_by_word() {
    let mut history = History::default();
    typed(&mut history, 0, "hello world");
    let last = history.undo().unwrap();
    assert_eq!((last.start, last.inserted.as_str()), (at(0, 6), "world"));
    let first = history.undo().unwrap();
    assert_eq!((first.start, first.inserted.as_str()), (at(0, 0), "hello "));
    assert_eq!(first.after, (at(0, 6), at(0, 6)));
    assert_eq!(history.undo(), None);
}

#[test]
fn typing_elsewhere_or_after_a_caret_move_starts_a_step() {
    let mut history = History::default();
    typed(&mut history, 0, "ab");
    typed(&mut history, 5, "c");
    history.close_group();
    typed(&mut history, 6, "d");
    let steps: Vec<String> = std::iter::from_fn(|| history.undo())
        .map(|step| step.inserted)
        .collect();
    assert_eq!(steps, ["d", "c", "ab"]);
}

#[test]
fn backspace_and_delete_runs_are_one_step() {
    let mut history = History::default();
    // "abc|" then three Backspaces.
    for byte in (0..3).rev() {
        let removed = &"abc"[byte..=byte];
        history.record(edit(at(0, byte), removed, ""), EditKind::Backspace);
    }
    let step = history.undo().unwrap();
    assert_eq!((step.start, step.removed.as_str()), (at(0, 0), "abc"));
    // Undo puts the caret back where the first Backspace was pressed.
    assert_eq!(step.before, (at(0, 3), at(0, 3)));

    // "|abc" then three Deletes.
    for character in ["a", "b", "c"] {
        history.record(edit(at(0, 0), character, ""), EditKind::Delete);
    }
    let step = history.undo().unwrap();
    assert_eq!((step.start, step.removed.as_str()), (at(0, 0), "abc"));
}

#[test]
fn other_edits_and_mixed_kinds_stay_apart() {
    let mut history = History::default();
    history.record(edit(at(0, 0), "", "pasted"), EditKind::Other);
    history.record(edit(at(0, 6), "", "more"), EditKind::Other);
    typed(&mut history, 10, "x");
    history.record(edit(at(0, 10), "x", ""), EditKind::Backspace);
    // Separate Backspaces that aren't adjacent don't join either.
    history.record(edit(at(0, 2), "s", ""), EditKind::Backspace);
    history.record(edit(at(0, 4), "t", ""), EditKind::Delete);
    history.record(edit(at(0, 6), "e", ""), EditKind::Delete);
    assert_eq!(std::iter::from_fn(|| history.undo()).count(), 7);
}

#[test]
fn undo_and_redo_move_steps_between_the_stacks() {
    let mut history = History::default();
    typed(&mut history, 0, "a");
    assert_eq!(history.redo(), None);
    let step = history.undo().unwrap();
    assert_eq!(history.redo(), Some(step.clone()));
    assert_eq!(history.undo(), Some(step));

    // A new edit forgets the redo stack.
    typed(&mut history, 0, "b");
    assert_eq!(history.redo(), None);
}

#[test]
fn redone_steps_do_not_absorb_new_typing() {
    let mut history = History::default();
    typed(&mut history, 0, "ab");
    history.undo();
    history.redo();
    typed(&mut history, 2, "c");
    assert_eq!(history.undo().unwrap().inserted, "c");
}

#[test]
fn the_text_id_follows_undo_and_redo() {
    let mut history = History::default();
    assert_eq!(history.text_id(), 0);
    typed(&mut history, 0, "a");
    let first = history.text_id();
    typed(&mut history, 1, "b");
    let joined = history.text_id();
    assert_ne!(joined, first, "taking in an edit names a new text");
    history.undo();
    assert_eq!(history.text_id(), 0);
    history.redo();
    assert_eq!(history.text_id(), joined);
    // Redo closed the group, so this is a step of its own.
    typed(&mut history, 2, "c");
    assert_ne!(history.text_id(), joined);
    history.undo();
    assert_eq!(history.text_id(), joined);
}

#[test]
fn forgotten_steps_leave_their_id_as_the_floor() {
    let mut history = History::default();
    for step in 0..=History::LIMIT {
        history.record(edit(at(step, 0), "", "\n"), EditKind::Other);
    }
    while history.undo().is_some() {}
    // Everything left is undone, but the first step was forgotten, so
    // the text is not the one the document started with.
    assert_ne!(history.text_id(), 0);
}

#[test]
fn the_oldest_steps_are_forgotten_past_the_limit() {
    let mut history = History::default();
    for step in 0..=History::LIMIT {
        history.record(edit(at(0, step), "", "x"), EditKind::Other);
    }
    let steps = std::iter::from_fn(|| history.undo()).count();
    assert_eq!(steps, History::LIMIT);
}
