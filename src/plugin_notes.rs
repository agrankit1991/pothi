// SPDX-License-Identifier: MIT OR Apache-2.0

//! The vault as the app shows it to a running plugin (D101).

use pothi_index::Index;
use pothi_plugins::{LineEdit, Notes, Task};
use pothi_vault::{Vault, VaultPath};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The most tasks a plugin is told of. Each is copied into the plugin's
/// memory, which is bounded.
pub(crate) const TASKS_TOLD: usize = 10_000;

/// What a plugin is told when a note cannot be read. It names nothing:
/// the plugin named the note.
const UNREAD: &str = "the note cannot be read";

/// What a plugin is told when its edit does not fit the note's text.
const STALE: &str = "the line does not hold the expected text exactly once";

/// What the app knows of the vault at the moment a plugin is called: the
/// index, and the open note as the editor holds it, which may be ahead of
/// its file.
#[derive(Debug, Clone, Default)]
pub(crate) struct VaultView {
    /// The vault's index.
    pub(crate) index: Arc<Index>,
    /// The open note and its text in the editor.
    pub(crate) open: Option<(VaultPath, String)>,
}

/// What a plugin's calls read and leave behind.
#[derive(Debug, Default)]
struct Seen {
    /// The vault as of the call being made.
    view: VaultView,
    /// The edits the plugin asked for and the app has yet to make.
    asked: Vec<LineEdit>,
}

/// The vault behind a running plugin's imports. The app shows it the
/// vault's state before each call ([`PluginNotes::show`]) and collects
/// the edits the plugin asked for after it ([`PluginNotes::take_asked`]):
/// an edit is checked here against the note's text and made by the app,
/// in the editor for the open note, so a plugin never writes behind the
/// editor's back.
#[derive(Debug, Clone)]
pub(crate) struct PluginNotes {
    /// The vault notes that are not open are read from.
    vault: Vault,
    /// Shared with the app, which fills and empties it around a call.
    seen: Arc<Mutex<Seen>>,
}

impl PluginNotes {
    /// The notes of `vault`, with nothing shown yet.
    pub(crate) fn new(vault: Vault) -> Self {
        Self {
            vault,
            seen: Arc::default(),
        }
    }

    /// What is shared with the app. A call that panicked while holding it
    /// leaves it as it was, which is still what the app last showed.
    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Shows the plugin the vault as `view` holds it, for the calls that
    /// follow.
    pub(crate) fn show(&self, view: VaultView) {
        self.seen().view = view;
    }

    /// The edits the plugin asked for since they were last taken.
    pub(crate) fn take_asked(&self) -> Vec<LineEdit> {
        std::mem::take(&mut self.seen().asked)
    }

    /// The text of `note`: the editor's for the open note, the file's
    /// for any other.
    fn text_of(&self, note: &VaultPath) -> Result<String, String> {
        let open = self.seen().view.open.clone();
        match open {
            Some((open, text)) if open == *note => Ok(text),
            _ => {
                let read = self.vault.read(note).map_err(|_| UNREAD.to_owned())?;
                Ok(read.text)
            }
        }
    }
}

impl Notes for PluginNotes {
    fn open_tasks(&mut self) -> Vec<Task> {
        let index = Arc::clone(&self.seen().view.index);
        index
            .open_tasks()
            .filter_map(|task| {
                Some(Task {
                    note: task.note.clone(),
                    line: u32::try_from(task.line).ok()?,
                    text: task.text.to_owned(),
                })
            })
            .take(TASKS_TOLD)
            .collect()
    }

    fn note_text(&mut self, note: &VaultPath) -> Result<String, String> {
        self.text_of(note)
    }

    fn replace_on_line(&mut self, edit: LineEdit) -> Result<(), String> {
        let text = self.text_of(edit.note())?;
        edit.place_in(&text).ok_or(STALE)?;
        self.seen().asked.push(edit);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
