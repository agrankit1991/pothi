// SPDX-License-Identifier: MIT OR Apache-2.0

//! The editor's commands and the shortcuts it answers (D43): the editor
//! takes the chords the app's keymap binds to its commands, and leaves
//! every other shortcut to the app.

use crate::document::{Action, Document, Motion};
use crate::markup_edits::Formatting;
use crate::table_changes::{CellAlignment, ColumnChange, RowChange, TableChange};
use pothi_keymap::{Chord, Keymap};
use std::collections::HashMap;

/// Something the editor does for a shortcut. Keymaps name each command by
/// its [`id`](Self::id), so ids stay once shipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditorCommand {
    /// Takes back the last change.
    Undo,
    /// Does the last undone change again.
    Redo,
    /// Moves the selection to the clipboard.
    Cut,
    /// Copies the selection to the clipboard.
    Copy,
    /// Inserts the clipboard's text.
    Paste,
    /// Selects the whole note.
    SelectAll,
    /// Moves the caret to the start of the word before it.
    WordLeft,
    /// Moves the caret to the end of the word after it.
    WordRight,
    /// Grows the selection to the start of the word before the caret.
    SelectWordLeft,
    /// Grows the selection to the end of the word after the caret.
    SelectWordRight,
    /// Moves the caret to the start of its line, as Home does; a command
    /// so that a keyboard without Home can be given a shortcut for it
    /// (D113).
    LineStart,
    /// Moves the caret to the end of its line, as End does.
    LineEnd,
    /// Grows the selection to the start of the caret's line.
    SelectToLineStart,
    /// Grows the selection to the end of the caret's line.
    SelectToLineEnd,
    /// Moves the caret to the start of the note.
    DocumentStart,
    /// Moves the caret to the end of the note.
    DocumentEnd,
    /// Grows the selection to the start of the note.
    SelectToDocumentStart,
    /// Grows the selection to the end of the note.
    SelectToDocumentEnd,
    /// Deletes the selection, or the rest of the word before the caret.
    DeleteWordBackward,
    /// Deletes the selection, or the rest of the word after the caret.
    DeleteWordForward,
    /// Nests the list items the selection touches one level deeper (D51).
    Indent,
    /// Moves the list items the selection touches one level out (D51).
    Outdent,
    /// Ticks or unticks the task on the caret's line, or makes the line a
    /// task (D51).
    ToggleTask,
    /// Folds the section the caret is in under its heading, or shows it
    /// again when the caret is on a folded heading (D58).
    ToggleFold,
    /// Changes the rows or columns of the table the caret is in (D71).
    Table(TableChange),
    /// Shows the table the caret is in as its markdown until the caret
    /// leaves it (D71).
    ShowTableSource,
    /// Formats the text at the selection (D78): a style, a link or a
    /// heading.
    Format(Formatting),
}

impl EditorCommand {
    /// Every editor command, for listing them in settings and checking
    /// keymaps against them.
    pub const ALL: [Self; 50] = [
        Self::Undo,
        Self::Redo,
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::SelectAll,
        Self::WordLeft,
        Self::WordRight,
        Self::SelectWordLeft,
        Self::SelectWordRight,
        Self::LineStart,
        Self::LineEnd,
        Self::SelectToLineStart,
        Self::SelectToLineEnd,
        Self::DocumentStart,
        Self::DocumentEnd,
        Self::SelectToDocumentStart,
        Self::SelectToDocumentEnd,
        Self::DeleteWordBackward,
        Self::DeleteWordForward,
        Self::Indent,
        Self::Outdent,
        Self::ToggleTask,
        Self::ToggleFold,
        Self::Table(TableChange::Row(RowChange::InsertAbove)),
        Self::Table(TableChange::Row(RowChange::InsertBelow)),
        Self::Table(TableChange::Row(RowChange::MoveUp)),
        Self::Table(TableChange::Row(RowChange::MoveDown)),
        Self::Table(TableChange::Row(RowChange::Delete)),
        Self::Table(TableChange::Column(ColumnChange::InsertLeft)),
        Self::Table(TableChange::Column(ColumnChange::InsertRight)),
        Self::Table(TableChange::Column(ColumnChange::MoveLeft)),
        Self::Table(TableChange::Column(ColumnChange::MoveRight)),
        Self::Table(TableChange::Column(ColumnChange::Delete)),
        Self::Table(TableChange::Column(ColumnChange::Align(
            CellAlignment::Default,
        ))),
        Self::Table(TableChange::Column(ColumnChange::Align(
            CellAlignment::Left,
        ))),
        Self::Table(TableChange::Column(ColumnChange::Align(
            CellAlignment::Center,
        ))),
        Self::Table(TableChange::Column(ColumnChange::Align(
            CellAlignment::Right,
        ))),
        Self::ShowTableSource,
        Self::Format(Formatting::ALL[0]),
        Self::Format(Formatting::ALL[1]),
        Self::Format(Formatting::ALL[2]),
        Self::Format(Formatting::ALL[3]),
        Self::Format(Formatting::ALL[4]),
        Self::Format(Formatting::ALL[5]),
        Self::Format(Formatting::ALL[6]),
        Self::Format(Formatting::ALL[7]),
        Self::Format(Formatting::ALL[8]),
        Self::Format(Formatting::ALL[9]),
        Self::Format(Formatting::ALL[10]),
    ];

    /// The command's id in keymaps, such as `editor.undo`.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Undo => "editor.undo",
            Self::Redo => "editor.redo",
            Self::Cut => "editor.cut",
            Self::Copy => "editor.copy",
            Self::Paste => "editor.paste",
            Self::SelectAll => "editor.select-all",
            Self::WordLeft => "editor.word-left",
            Self::WordRight => "editor.word-right",
            Self::SelectWordLeft => "editor.select-word-left",
            Self::SelectWordRight => "editor.select-word-right",
            Self::LineStart => "editor.line-start",
            Self::LineEnd => "editor.line-end",
            Self::SelectToLineStart => "editor.select-to-line-start",
            Self::SelectToLineEnd => "editor.select-to-line-end",
            Self::DocumentStart => "editor.document-start",
            Self::DocumentEnd => "editor.document-end",
            Self::SelectToDocumentStart => "editor.select-to-document-start",
            Self::SelectToDocumentEnd => "editor.select-to-document-end",
            Self::DeleteWordBackward => "editor.delete-word-backward",
            Self::DeleteWordForward => "editor.delete-word-forward",
            Self::Indent => "editor.indent",
            Self::Outdent => "editor.outdent",
            Self::ToggleTask => "editor.toggle-task",
            Self::ToggleFold => "editor.toggle-fold",
            Self::Table(change) => change.id(),
            Self::ShowTableSource => "editor.table-show-markdown",
            Self::Format(formatting) => formatting.id(),
        }
    }

    /// The command a keymap names by `id`.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.id() == id)
    }

    /// How the command is carried out on `document`, for whatever runs
    /// it: the editor for a shortcut, the app for a menu entry. Commands
    /// that act where the caret is (a task, a fold) read it from
    /// `document`.
    #[must_use]
    pub fn step(self, document: &Document) -> CommandStep {
        let moved = |motion, select| Action::Move { motion, select };
        CommandStep::Perform(match self {
            Self::Undo => Action::Undo,
            Self::Redo => Action::Redo,
            Self::Cut => return CommandStep::Copy { cut: true },
            Self::Copy => return CommandStep::Copy { cut: false },
            Self::Paste => return CommandStep::Paste,
            Self::SelectAll => Action::SelectAll,
            Self::WordLeft => moved(Motion::WordLeft, false),
            Self::WordRight => moved(Motion::WordRight, false),
            Self::SelectWordLeft => moved(Motion::WordLeft, true),
            Self::SelectWordRight => moved(Motion::WordRight, true),
            Self::LineStart => moved(Motion::LineStart, false),
            Self::LineEnd => moved(Motion::LineEnd, false),
            Self::SelectToLineStart => moved(Motion::LineStart, true),
            Self::SelectToLineEnd => moved(Motion::LineEnd, true),
            Self::DocumentStart => moved(Motion::DocumentStart, false),
            Self::DocumentEnd => moved(Motion::DocumentEnd, false),
            Self::SelectToDocumentStart => moved(Motion::DocumentStart, true),
            Self::SelectToDocumentEnd => moved(Motion::DocumentEnd, true),
            Self::DeleteWordBackward => Action::DeleteWordBackward,
            Self::DeleteWordForward => Action::DeleteWordForward,
            Self::Indent => Action::Indent,
            Self::Outdent => Action::Outdent,
            Self::ToggleTask => Action::ToggleTask {
                line: document.head().line,
            },
            Self::ToggleFold => match document.section_heading(document.head().line) {
                Some(line) => Action::ToggleFold { line },
                None => return CommandStep::Nothing,
            },
            Self::Table(change) => Action::ChangeTable(change),
            Self::ShowTableSource => Action::ShowTableSource,
            Self::Format(formatting) => Action::Format(formatting),
        })
    }
}

/// How an [`EditorCommand`] is carried out; see [`EditorCommand::step`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandStep {
    /// The document performs this action.
    Perform(Action),
    /// The selected text goes to the clipboard, and with `cut` it is then
    /// deleted from the note ([`Action::Backspace`]). Nothing happens
    /// while nothing is selected.
    Copy {
        /// Whether the selection leaves the note.
        cut: bool,
    },
    /// The clipboard's text is inserted ([`Action::Insert`]).
    Paste,
    /// The command has nothing to act on where the caret is.
    Nothing,
}

/// The shortcuts an editor answers, taken from the app's keymap.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shortcuts {
    chords: HashMap<Chord, Shortcut>,
}

/// What a bound chord means to the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shortcut {
    /// The editor runs this command.
    Editor(EditorCommand),
    /// Another command has the chord: the editor leaves the press alone,
    /// so it reaches the app and types nothing.
    Elsewhere,
}

impl Shortcuts {
    /// The shortcuts `keymap` gives the editor: its commands' chords, and
    /// every other bound chord marked as the app's.
    #[must_use]
    pub fn new(keymap: &Keymap) -> Self {
        let chords = keymap
            .iter()
            .map(|(chord, command)| {
                let shortcut =
                    EditorCommand::from_id(command).map_or(Shortcut::Elsewhere, Shortcut::Editor);
                (*chord, shortcut)
            })
            .collect();
        Self { chords }
    }

    /// What `chord` means to the editor; `None` when nothing is bound to it.
    pub(crate) fn get(&self, chord: &Chord) -> Option<Shortcut> {
        self.chords.get(chord).copied()
    }
}

#[cfg(test)]
mod tests;
