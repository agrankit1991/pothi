// SPDX-License-Identifier: MIT OR Apache-2.0

//! The editor's commands and the shortcuts it answers (D43): the editor
//! takes the chords the app's keymap binds to its commands, and leaves
//! every other shortcut to the app.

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
}

impl EditorCommand {
    /// Every editor command, for listing them in settings and checking
    /// keymaps against them.
    pub const ALL: [Self; 20] = [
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
        }
    }

    /// The command a keymap names by `id`.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.id() == id)
    }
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
