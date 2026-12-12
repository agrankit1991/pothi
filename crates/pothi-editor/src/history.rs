// SPDX-License-Identifier: MIT OR Apache-2.0

//! Undo and redo: the record of text changes, grouped the way people think
//! of them, so one undo takes back a word typed or a run of deletions rather
//! than a single character.

use crate::Position;
use std::collections::VecDeque;

/// One text change, as what was replaced by what, so it can be taken back
/// and done again without storing whole copies of the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edit {
    /// Where the change starts.
    pub(crate) start: Position,
    /// The text the change took out, lines joined with `\n`.
    pub(crate) removed: String,
    /// The text the change put in, lines joined with `\n`.
    pub(crate) inserted: String,
    /// The selection (anchor, head) before the change, restored by undo.
    pub(crate) before: (Position, Position),
    /// The selection (anchor, head) after the change, restored by redo.
    pub(crate) after: (Position, Position),
}

/// How an edit came about, which decides what it may be grouped with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditKind {
    /// One character typed at the caret.
    Typing,
    /// Backspace: deletes towards the start.
    Backspace,
    /// Delete: deletes towards the end.
    Delete,
    /// Anything else (paste, Enter, input-method text): always its own step.
    Other,
}

/// An undo step with the id of the text it leaves behind.
#[derive(Debug, Clone)]
struct Step {
    edit: Edit,
    /// Given when the step is recorded, and again whenever an edit joins
    /// it, so it names exactly one text.
    id: u64,
}

/// The undo and redo stacks of one document, which also name the text's
/// state: see [`History::text_id`].
#[derive(Debug, Clone, Default)]
pub(crate) struct History {
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    /// The kind of the newest step while more edits of that kind may join
    /// it; `None` once the caret moved or the step was undone.
    open: Option<EditKind>,
    /// The last id given out; ids are never reused.
    last_id: u64,
    /// The id of the newest step forgotten past [`History::LIMIT`], which
    /// names the text once everything left has been undone; 0 for the text
    /// the document started with.
    floor: u64,
}

impl History {
    /// How many steps undo can go back; older ones are forgotten, which
    /// bounds memory in long sessions.
    pub(crate) const LIMIT: usize = 1000;

    /// Records a change made by the user. A new change forgets what could be
    /// redone.
    pub(crate) fn record(&mut self, edit: Edit, kind: EditKind) {
        self.redo.clear();
        self.last_id += 1;
        let id = self.last_id;
        let joined = self.open == Some(kind)
            && self.undo.back_mut().is_some_and(|step| {
                let joins = step.edit.absorb(&edit, kind);
                if joins {
                    step.id = id;
                }
                joins
            });
        if !joined {
            self.undo.push_back(Step { edit, id });
            if self.undo.len() > Self::LIMIT
                && let Some(forgotten) = self.undo.pop_front()
            {
                self.floor = forgotten.id;
            }
        }
        self.open = (kind != EditKind::Other).then_some(kind);
    }

    /// Names the text as it stands: equal ids mean equal text, also when
    /// undo or redo returns to an earlier state. The id of a step is final
    /// once anything is recorded above it or it is undone, since only the
    /// newest open step takes in more edits, and taking one in gives it a
    /// fresh id.
    pub(crate) fn text_id(&self) -> u64 {
        self.undo.back().map_or(self.floor, |step| step.id)
    }

    /// Ends the current group, as when the caret moves: the next edit starts
    /// a new undo step.
    pub(crate) fn close_group(&mut self) {
        self.open = None;
    }

    /// Takes the newest step off the undo stack for the document to reverse;
    /// it becomes redoable.
    pub(crate) fn undo(&mut self) -> Option<Edit> {
        let step = self.undo.pop_back()?;
        let edit = step.edit.clone();
        self.redo.push(step);
        self.open = None;
        Some(edit)
    }

    /// Takes the newest undone step for the document to apply again; it
    /// becomes undoable.
    pub(crate) fn redo(&mut self) -> Option<Edit> {
        let step = self.redo.pop()?;
        let edit = step.edit.clone();
        self.undo.push_back(step);
        self.open = None;
        Some(edit)
    }
}

impl Edit {
    /// Joins `next` onto this step when they read as one action: characters
    /// typed in a row (a new step starts at each word), or a run of
    /// Backspace or Delete presses. Returns whether it joined.
    fn absorb(&mut self, next: &Self, kind: EditKind) -> bool {
        let joins = match kind {
            EditKind::Typing => {
                let starts_word = self.inserted.ends_with(char::is_whitespace)
                    && !next.inserted.starts_with(char::is_whitespace);
                next.removed.is_empty()
                    && next.start == end_of(self.start, &self.inserted)
                    && !starts_word
            }
            EditKind::Backspace => {
                self.inserted.is_empty()
                    && next.inserted.is_empty()
                    && end_of(next.start, &next.removed) == self.start
            }
            EditKind::Delete => {
                self.inserted.is_empty() && next.inserted.is_empty() && next.start == self.start
            }
            EditKind::Other => false,
        };
        if joins {
            if kind == EditKind::Backspace {
                self.removed.insert_str(0, &next.removed);
                self.start = next.start;
            } else {
                self.inserted.push_str(&next.inserted);
                self.removed.push_str(&next.removed);
            }
            self.after = next.after;
        }
        joins
    }
}

/// The position just after `text` when it is laid down from `start`.
pub(crate) fn end_of(start: Position, text: &str) -> Position {
    match text.rsplit_once('\n') {
        None => Position::new(start.line, start.byte + text.len()),
        Some((before, last)) => {
            Position::new(start.line + before.matches('\n').count() + 1, last.len())
        }
    }
}

#[cfg(test)]
mod tests {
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
}
