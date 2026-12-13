// SPDX-License-Identifier: MIT OR Apache-2.0

//! The notes opened in this run, newest first, so the quick switcher can
//! offer them before anything is typed (D36). The list lives only as long as
//! the session: nothing about it is written to disk.

use crate::file_change::FileChange;
use pothi_vault::VaultPath;

/// How many notes the list remembers; the switcher shows fewer.
const LIMIT: usize = 50;

/// The notes opened in this run, newest first, each once.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct RecentNotes {
    notes: Vec<VaultPath>,
}

impl RecentNotes {
    /// Puts `note` first, as the note just shown; the oldest drops off once
    /// the list is full.
    pub(crate) fn opened(&mut self, note: &VaultPath) {
        self.notes.retain(|recent| recent != note);
        self.notes.insert(0, note.clone());
        self.notes.truncate(LIMIT);
    }

    /// Keeps the list in line with `change`: renamed notes move with it and
    /// notes sent to the trash leave.
    pub(crate) fn follow(&mut self, change: &FileChange) {
        self.notes = self
            .notes
            .iter()
            .filter_map(|note| change.follow(note))
            .collect();
    }

    /// The notes, newest first.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &VaultPath> {
        self.notes.iter()
    }
}

#[cfg(test)]
mod tests;
