// SPDX-License-Identifier: MIT OR Apache-2.0

//! The editing model: the markdown text, its caret and its selection, kept
//! together so every edit sees one consistent state.

use crate::history::{Edit, EditKind, History, end_of};
use crate::markdown::{self, TextStyle};
use std::sync::atomic::{AtomicU64, Ordering};
use unicode_segmentation::UnicodeSegmentation;

/// Addresses a spot in a [`Document`] in the units the text is stored in, so
/// positions slice lines directly.
///
/// `byte` lies on a character boundary of the line, and on a grapheme cluster
/// boundary whenever it comes from the editor's own motions. Positions order
/// by line, then byte, which is document order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub struct Position {
    /// Zero-based line index.
    pub line: usize,
    /// Byte offset into the line's text; the line break sits after the last
    /// byte.
    pub byte: usize,
}

impl Position {
    /// Builds a position, typically for [`Action::MoveTo`]; out-of-range
    /// values are clamped when the action is applied.
    #[must_use]
    pub const fn new(line: usize, byte: usize) -> Self {
        Self { line, byte }
    }
}

/// The caret motions that the text alone determines, so the model resolves
/// them without knowing how lines are laid out.
///
/// Motions that depend on layout (up, down, page up, page down) belong to the
/// widget, which resolves them and sends the result as [`Action::MoveTo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// One grapheme cluster back, or to the end of the previous line.
    Left,
    /// One grapheme cluster forward, or to the start of the next line.
    Right,
    /// To the start of the previous word.
    WordLeft,
    /// To the end of the next word.
    WordRight,
    /// To the start of the line.
    LineStart,
    /// To the end of the line.
    LineEnd,
    /// To the start of the document.
    DocumentStart,
    /// To the end of the document.
    DocumentEnd,
}

/// One requested change to a [`Document`], as a value (Command pattern).
///
/// Input handling produces actions and [`Document::perform`] applies them, so
/// each side is testable alone and actions are the natural unit for undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Replaces the selection, if any, with the text. `\n` and `\r\n` start
    /// new lines.
    Insert(String),
    /// Breaks the line at the caret, replacing the selection.
    Enter,
    /// Deletes the selection, or the grapheme cluster before the caret.
    Backspace,
    /// Deletes the selection, or the grapheme cluster after the caret.
    Delete,
    /// Moves the caret. With `select` the selection grows to the new caret;
    /// otherwise it collapses there.
    Move {
        /// Where to move.
        motion: Motion,
        /// Whether to extend the selection.
        select: bool,
    },
    /// Puts the caret at a position, clamped into the text. With `select` the
    /// selection grows to the new caret; otherwise it collapses there.
    MoveTo {
        /// The target; out-of-range values are clamped.
        position: Position,
        /// Whether to extend the selection.
        select: bool,
    },
    /// Selects the word (or the run of spaces or punctuation) at the caret.
    SelectWord,
    /// Selects the caret's line, including its line break when there is one.
    SelectLine,
    /// Selects the whole document.
    SelectAll,
    /// Takes back the last change: a word typed, a run of deletions, a
    /// paste. Does nothing when there is nothing to undo.
    Undo,
    /// Does the last undone change again. Does nothing after a new change.
    Redo,
}

/// Tells documents apart, so a view that is handed another document can
/// start afresh rather than keep the last one's scroll position. Every
/// [`Document::new`] gets an id no other document in this run has; a clone
/// keeps its original's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DocumentId(u64);

/// The last [`DocumentId`] given out.
static LAST_DOCUMENT_ID: AtomicU64 = AtomicU64::new(0);

/// Names one state of a [`Document`]'s text; see [`Document::text_id`].
/// Ids compare meaningfully only within one document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextId(u64);

/// The single owner of a note's text while it is edited, so that the text, the
/// selection and the markdown styling always agree.
///
/// The text is stored as lines, with a `\n` implied between neighbours; there
/// is always at least one line. The selection runs from the *anchor*, which
/// stays put, to the *head*, which is the caret; they coincide when the
/// selection is empty. Every text change re-derives the styling, which keeps
/// the document the one source of truth for both text and style.
#[derive(Debug, Clone)]
pub struct Document {
    id: DocumentId,
    lines: Vec<String>,
    anchor: Position,
    head: Position,
    styles: Vec<Vec<TextStyle>>,
    revision: u64,
    history: History,
    /// The line break the note was opened with, `\n` or `\r\n`, which
    /// [`Document::file_text`] writes back.
    line_ending: &'static str,
}

impl Document {
    /// Opens markdown text for editing, caret at the start.
    ///
    /// `\r\n` line breaks are read as `\n`, so notes written on Windows edit
    /// cleanly.
    #[must_use]
    pub fn new(text: &str) -> Self {
        let lines = lines_of_note(text);
        let styles = markdown::style_lines(&lines);
        Self {
            id: DocumentId(LAST_DOCUMENT_ID.fetch_add(1, Ordering::Relaxed) + 1),
            lines,
            anchor: Position::default(),
            head: Position::default(),
            styles,
            revision: 0,
            history: History::default(),
            line_ending: line_ending_of(text),
        }
    }

    /// The whole note as one string, for saving, copying or searching; lines
    /// are joined with `\n`.
    #[must_use]
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// The note as it goes back to disk: [`Document::text`] with the line
    /// break the note was opened with, so saving a note written on Windows
    /// keeps its `\r\n` endings instead of rewriting every line.
    #[must_use]
    pub fn file_text(&self) -> String {
        self.lines.join(self.line_ending)
    }

    /// Bounds line indices for per-line work; always at least one.
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// One line's text, for per-line work such as layout and hit-testing.
    ///
    /// # Panics
    ///
    /// If `index >= line_count()`.
    #[must_use]
    pub fn line(&self, index: usize) -> &str {
        &self.lines[index]
    }

    /// The style of each byte of one line, so the display layer can hide
    /// syntax and style text without parsing markdown itself.
    ///
    /// # Panics
    ///
    /// If `index >= line_count()`.
    pub(crate) fn line_styles(&self, index: usize) -> &[TextStyle] {
        &self.styles[index]
    }

    /// The caret, which is the moving end of the selection; edits and
    /// motions start here.
    #[must_use]
    pub fn head(&self) -> Position {
        self.head
    }

    /// The fixed end of the selection, where a Shift-extended selection
    /// started; it equals [`head`](Self::head) when the selection is empty.
    #[must_use]
    pub fn anchor(&self) -> Position {
        self.anchor
    }

    /// The selected range as `(start, end)` in document order, ready for
    /// slicing and highlighting; `None` when the selection is empty.
    #[must_use]
    pub fn selection(&self) -> Option<(Position, Position)> {
        (self.anchor != self.head).then(|| (self.anchor.min(self.head), self.anchor.max(self.head)))
    }

    /// The selected text for the clipboard, lines joined with `\n`; `None`
    /// when the selection is empty.
    #[must_use]
    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection()?;
        Some(self.text_between(start, end))
    }

    /// Which document this is; see [`DocumentId`].
    pub(crate) fn id(&self) -> DocumentId {
        self.id
    }

    /// A cheap change marker for caches: it advances with every text change,
    /// undo and redo included, and holds still while only the caret or
    /// selection moves.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Names the text as it stands, for telling whether it is still what
    /// was saved: two ids from one document are equal exactly when the text
    /// is, including when undo or redo returns to a saved state. A new
    /// document's id names the text it was opened with.
    #[must_use]
    pub fn text_id(&self) -> TextId {
        TextId(self.history.text_id())
    }

    /// The one entry point for changing the document, so every edit keeps
    /// text, selection and styling consistent. Out-of-range positions in the
    /// action are clamped into the text.
    pub fn perform(&mut self, action: Action) {
        match action {
            Action::Insert(text) => {
                let kind = if is_one_character(&text) {
                    EditKind::Typing
                } else {
                    EditKind::Other
                };
                self.replace_selection(&text, kind);
            }
            Action::Enter => self.replace_selection("\n", EditKind::Other),
            Action::Backspace => {
                let range = self
                    .selection()
                    .unwrap_or((self.step_left(self.head), self.head));
                self.delete(range, EditKind::Backspace);
            }
            Action::Delete => {
                let range = self
                    .selection()
                    .unwrap_or((self.head, self.step_right(self.head)));
                self.delete(range, EditKind::Delete);
            }
            Action::Move { motion, select } => {
                let target = match (motion, self.selection(), select) {
                    // Plain Left and Right first collapse a selection to its
                    // near end, as text fields do.
                    (Motion::Left, Some((start, _)), false) => start,
                    (Motion::Right, Some((_, end)), false) => end,
                    _ => self.motion_target(motion),
                };
                self.set_head(target, select);
            }
            Action::MoveTo { position, select } => {
                let position = self.clamp(position);
                self.set_head(position, select);
            }
            Action::SelectWord => {
                self.history.close_group();
                let (start, end) = self.segment_around(self.head);
                self.anchor = start;
                self.head = end;
            }
            Action::SelectLine => {
                self.history.close_group();
                let line = self.head.line;
                self.anchor = Position::new(line, 0);
                self.head = if line + 1 < self.lines.len() {
                    Position::new(line + 1, 0)
                } else {
                    Position::new(line, self.lines[line].len())
                };
            }
            Action::SelectAll => {
                self.history.close_group();
                self.anchor = Position::default();
                self.head = self.end();
            }
            Action::Undo => {
                if let Some(step) = self.history.undo() {
                    self.swap(step.start, &step.inserted, &step.removed);
                    (self.anchor, self.head) = step.before;
                    self.after_text_change();
                }
            }
            Action::Redo => {
                if let Some(step) = self.history.redo() {
                    self.swap(step.start, &step.removed, &step.inserted);
                    (self.anchor, self.head) = step.after;
                    self.after_text_change();
                }
            }
        }
    }

    /// The text from `start` to `end` (`start <= end`), lines joined with
    /// `\n`.
    fn text_between(&self, start: Position, end: Position) -> String {
        if start.line == end.line {
            return self.lines[start.line][start.byte..end.byte].to_owned();
        }
        let mut text = self.lines[start.line][start.byte..].to_owned();
        for line in &self.lines[start.line + 1..end.line] {
            text.push('\n');
            text.push_str(line);
        }
        text.push('\n');
        text.push_str(&self.lines[end.line][..end.byte]);
        text
    }

    /// Returns the position after the last character.
    fn end(&self) -> Position {
        let last = self.lines.len() - 1;
        Position::new(last, self.lines[last].len())
    }

    /// Moves the head, and the anchor too unless extending the selection.
    fn set_head(&mut self, position: Position, select: bool) {
        // A caret move ends the typing or deleting run undo groups together.
        self.history.close_group();
        self.head = position;
        if !select {
            self.anchor = position;
        }
    }

    /// Clamps a position into the text, onto a character boundary.
    fn clamp(&self, position: Position) -> Position {
        let line = position.line.min(self.lines.len() - 1);
        let text = &self.lines[line];
        let mut byte = position.byte.min(text.len());
        while !text.is_char_boundary(byte) {
            byte -= 1;
        }
        Position::new(line, byte)
    }

    /// Computes where a text-only motion takes the caret.
    fn motion_target(&self, motion: Motion) -> Position {
        let head = self.head;
        let line = &self.lines[head.line];
        match motion {
            Motion::Left => self.step_left(head),
            Motion::Right => self.step_right(head),
            Motion::WordLeft => match word_starts(line).filter(|s| *s < head.byte).last() {
                Some(start) => Position::new(head.line, start),
                None if head.byte > 0 => Position::new(head.line, 0),
                None => self.step_left(head),
            },
            Motion::WordRight => match word_ends(line).find(|e| *e > head.byte) {
                Some(end) => Position::new(head.line, end),
                None if head.byte < line.len() => Position::new(head.line, line.len()),
                None => self.step_right(head),
            },
            Motion::LineStart => Position::new(head.line, 0),
            Motion::LineEnd => Position::new(head.line, line.len()),
            Motion::DocumentStart => Position::default(),
            Motion::DocumentEnd => self.end(),
        }
    }

    /// Returns the position one grapheme cluster before `position`, crossing to
    /// the end of the previous line at a line start.
    fn step_left(&self, position: Position) -> Position {
        if position.byte > 0 {
            let before = &self.lines[position.line][..position.byte];
            let start = before
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i);
            Position::new(position.line, start)
        } else if position.line > 0 {
            let line = position.line - 1;
            Position::new(line, self.lines[line].len())
        } else {
            position
        }
    }

    /// Returns the position one grapheme cluster after `position`, crossing to
    /// the start of the next line at a line end.
    fn step_right(&self, position: Position) -> Position {
        let line = &self.lines[position.line];
        if position.byte < line.len() {
            let next = line[position.byte..]
                .graphemes(true)
                .next()
                .map_or(0, str::len);
            Position::new(position.line, position.byte + next)
        } else if position.line + 1 < self.lines.len() {
            Position::new(position.line + 1, 0)
        } else {
            position
        }
    }

    /// Returns the bounds of the word-boundary segment (a word, or a run of
    /// spaces or punctuation) that contains `position`.
    fn segment_around(&self, position: Position) -> (Position, Position) {
        let line = &self.lines[position.line];
        let (start, end) = line
            .split_word_bound_indices()
            .map(|(start, segment)| (start, start + segment.len()))
            .find(|(start, end)| *start <= position.byte && position.byte < *end)
            .or_else(|| {
                // At the line end, take the last segment.
                line.split_word_bound_indices()
                    .next_back()
                    .map(|(start, segment)| (start, start + segment.len()))
            })
            .unwrap_or((position.byte, position.byte));
        (
            Position::new(position.line, start),
            Position::new(position.line, end),
        )
    }

    /// Deletes the text in `(start, end)` (`start <= end`), leaves the caret at
    /// `start`, and restyles once. An empty range is a no-op, so the revision
    /// holds still.
    fn delete(&mut self, (start, end): (Position, Position), kind: EditKind) {
        if start != end {
            let before = (self.anchor, self.head);
            let removed = self.text_between(start, end);
            self.remove(start, end);
            let edit = Edit {
                start,
                removed,
                inserted: String::new(),
                before,
                after: (start, start),
            };
            self.history.record(edit, kind);
            self.after_text_change();
        }
    }

    /// Replaces the selection (if any) with `text`, puts the caret after it,
    /// and restyles once.
    fn replace_selection(&mut self, text: &str, kind: EditKind) {
        // Typed and pasted text gets `\n` breaks here, once, so the lines
        // and the undo record hold exactly the same text.
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let selection = self.selection();
        if selection.is_none() && text.is_empty() {
            return;
        }
        let before = (self.anchor, self.head);
        let mut removed = String::new();
        if let Some((start, end)) = selection {
            removed = self.text_between(start, end);
            self.remove(start, end);
        }
        let start = self.head;
        let end = self.insert_at(start, &text);
        self.anchor = end;
        self.head = end;
        let edit = Edit {
            start,
            removed,
            inserted: text,
            before,
            after: (end, end),
        };
        self.history.record(edit, kind);
        self.after_text_change();
    }

    /// Replaces `old`, which lies at `start`, with `new`: one undo or redo
    /// step. The caller sets the selection and restyles.
    fn swap(&mut self, start: Position, old: &str, new: &str) {
        self.remove(start, end_of(start, old));
        self.insert_at(start, new);
    }

    /// Removes the text from `start` to `end` (`start <= end`) and puts the
    /// caret at `start`. Restyling is left to the caller, which does it once
    /// per action.
    fn remove(&mut self, start: Position, end: Position) {
        if start.line == end.line {
            self.lines[start.line].replace_range(start.byte..end.byte, "");
        } else {
            let tail = self.lines[end.line][end.byte..].to_owned();
            let first = &mut self.lines[start.line];
            first.truncate(start.byte);
            first.push_str(&tail);
            self.lines.drain(start.line + 1..=end.line);
        }
        self.anchor = start;
        self.head = start;
    }

    /// Inserts `text`, whose line breaks are `\n`, at `position` and returns
    /// the position after it. Any other character, `\r` included, is line
    /// content. The caller owns updating the selection and the styling.
    fn insert_at(&mut self, position: Position, text: &str) -> Position {
        let mut pieces = text.split('\n').map(str::to_owned);
        let first = pieces.next().unwrap_or_default();
        let rest: Vec<String> = pieces.collect();

        let line = &mut self.lines[position.line];
        if rest.is_empty() {
            line.insert_str(position.byte, &first);
            return Position::new(position.line, position.byte + first.len());
        }

        // The text after the insertion point moves to the end of the last
        // inserted line.
        let tail = line.split_off(position.byte);
        line.push_str(&first);
        let mut new_lines = rest;
        let mut last = new_lines.pop().unwrap_or_default();
        let end = Position::new(position.line + new_lines.len() + 1, last.len());
        last.push_str(&tail);
        new_lines.push(last);
        let after = position.line + 1;
        self.lines.splice(after..after, new_lines);
        end
    }

    /// Re-derives the styling and bumps the revision after the text changed.
    fn after_text_change(&mut self) {
        self.styles = markdown::style_lines(&self.lines);
        self.revision += 1;
    }
}

/// The line break `text` uses, judged by its first one: `\r\n` or `\n`
/// (also for text with no line break at all).
fn line_ending_of(text: &str) -> &'static str {
    match text.find('\n') {
        Some(index) if text[..index].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// Whether `text` is one character as a person sees it (one grapheme
/// cluster) on one line: what a key press types, which undo groups by word.
fn is_one_character(text: &str) -> bool {
    !text.contains(['\n', '\r']) && text.graphemes(true).count() == 1
}

/// The lines of a note as read from disk: split at `\n`, with the `\r` of
/// each `\r\n` break dropped. A `\r` anywhere else, the last line's end
/// included, is the note's own content and stays.
fn lines_of_note(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let broken = lines.len() - 1;
    for line in &mut lines[..broken] {
        if line.ends_with('\r') {
            line.pop();
        }
    }
    lines
}

/// Returns the byte offsets where words (segments with a letter or digit) start.
fn word_starts(line: &str) -> impl Iterator<Item = usize> + '_ {
    words(line).map(|(start, _)| start)
}

/// Returns the byte offsets where words (segments with a letter or digit) end.
fn word_ends(line: &str) -> impl Iterator<Item = usize> + '_ {
    words(line).map(|(start, word)| start + word.len())
}

/// Returns the word-boundary segments that contain a letter or digit.
fn words(line: &str) -> impl Iterator<Item = (usize, &str)> + '_ {
    line.split_word_bound_indices()
        .filter(|(_, segment)| segment.chars().any(char::is_alphanumeric))
}

#[cfg(test)]
mod tests {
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
            let opened = "# Title\nsome **bold**\r\r\n text\n\nनमस्ते\rदुनिया\r";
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
                let action = match next(10) {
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
                    7 => {
                        [Action::SelectWord, Action::SelectLine, Action::SelectAll][next(3)].clone()
                    }
                    8 => Action::Undo,
                    _ => Action::Redo,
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
}
