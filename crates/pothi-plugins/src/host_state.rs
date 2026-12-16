// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's side of a running plugin: what the plugin's imports reach.

use wasmtime::StoreLimits;

use crate::bindings::pothi::plugin::{note_edits, notes, types};
use crate::{LineEdit, Notes, bounds};

/// What a plugin's store holds for Pothi: the vault its imports reach and
/// the limit on the memory it may take.
pub(crate) struct HostState {
    /// The vault, as the app stands behind it.
    pub(crate) notes: Box<dyn Notes>,
    /// The limit on the plugin's memory.
    pub(crate) limits: StoreLimits,
}

/// What a plugin is told when it names something that is no note.
const NOT_A_NOTE: &str = "not a note of the vault";

/// What a plugin is told when an edit could never be one line's.
const NOT_ONE_LINE: &str = "the expected text is empty, or a text holds a line break";

impl notes::Host for HostState {
    fn open_tasks(&mut self) -> Vec<notes::Task> {
        let tasks = self.notes.open_tasks().into_iter();
        tasks
            .map(|task| notes::Task {
                note: task.note.as_str().to_owned(),
                line: task.line,
                text: task.text,
            })
            .collect()
    }

    fn note_text(&mut self, note: String) -> Result<String, String> {
        let note = bounds::note_named(&note).ok_or(NOT_A_NOTE)?;
        self.notes.note_text(&note)
    }
}

impl note_edits::Host for HostState {
    fn replace_on_line(
        &mut self,
        note: String,
        line: u32,
        expected: String,
        replacement: String,
    ) -> Result<(), String> {
        let note = bounds::note_named(&note).ok_or(NOT_A_NOTE)?;
        let edit = LineEdit::new(note, line, &expected, &replacement).ok_or(NOT_ONE_LINE)?;
        self.notes.replace_on_line(edit)
    }
}

impl types::Host for HostState {}
