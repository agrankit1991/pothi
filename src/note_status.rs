// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the status bar tells about the open note (D37): whether it is
//! saved, where the caret is, and how many words it or the selection holds.

use crate::session::{SaveState, Session};
use pothi_editor::{Document, Position};

/// The facts the status bar shows, read from the session as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NoteStatus {
    /// How the open note stands against the disk; `None` with no note open.
    pub(crate) save: Option<SaveState>,
    /// The caret's line, counted from 1.
    pub(crate) line: usize,
    /// The caret's column in characters, counted from 1.
    pub(crate) column: usize,
    /// The words in the selection while there is one, else in the text.
    pub(crate) words: usize,
    /// Whether `words` counts the selection.
    pub(crate) counts_selection: bool,
}

impl NoteStatus {
    /// The status of `session`'s text. Words are counted line by line, so
    /// the text is never copied; only whole cells of a table are, which
    /// are few.
    pub(crate) fn of(session: &Session) -> Self {
        let document = session.document();
        let head = document.head();
        let column = document
            .line(head.line)
            .get(..head.byte)
            .map_or(0, |before| before.chars().count());
        let (start, end, counts_selection) = if let Some((start, end)) = document.selection() {
            (start, end, true)
        } else {
            let last = document.line_count() - 1;
            let end = Position::new(last, document.line(last).len());
            (Position::new(0, 0), end, false)
        };
        // Whole cells of a table hold less than the text between the
        // selection's ends.
        let words = if document.selects_whole_cells() {
            document.selected_text().as_deref().map_or(0, words_in)
        } else {
            words_between(document, start, end)
        };
        Self {
            save: session.save_state(),
            line: head.line + 1,
            column: column + 1,
            words,
            counts_selection,
        }
    }
}

/// The words of `document` from `start` to `end`; a word the range cuts
/// through counts.
fn words_between(document: &Document, start: Position, end: Position) -> usize {
    (start.line..=end.line)
        .map(|index| {
            let line = document.line(index);
            let from = if index == start.line { start.byte } else { 0 };
            let to = if index == end.line {
                end.byte
            } else {
                line.len()
            };
            line.get(from..to).map_or(0, words_in)
        })
        .sum()
}

/// The words in `text`: runs between whitespace that hold a letter or a
/// digit, so markdown marks such as `#`, `-` and `**` standing alone are not
/// words.
fn words_in(text: &str) -> usize {
    text.split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .count()
}

#[cfg(test)]
mod tests;
