// SPDX-License-Identifier: MIT OR Apache-2.0

//! The sections folded in each note of the vault, so a note shown again
//! comes back folded as it was left (D58). The record lives only as long
//! as the session: nothing about it is written to disk.

use crate::file_change::FileChange;
use pothi_vault::VaultPath;
use std::collections::HashMap;

/// The lines of the folded headings in each note that has any.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct NoteFolds {
    folded: HashMap<VaultPath, Vec<usize>>,
}

impl NoteFolds {
    /// Records `headings`, the lines of the headings folded in `note`, as
    /// the note is left; a note left with nothing folded is forgotten.
    pub(crate) fn remember(&mut self, note: &VaultPath, headings: &[usize]) {
        if headings.is_empty() {
            self.folded.remove(note);
        } else {
            self.folded.insert(note.clone(), headings.to_vec());
        }
    }

    /// The lines of the headings folded in `note` when it was last left;
    /// none for a note never folded.
    pub(crate) fn of(&self, note: &VaultPath) -> &[usize] {
        self.folded.get(note).map_or(&[], Vec::as_slice)
    }

    /// Keeps the record in line with `change`: a renamed note's folds move
    /// with it, and those of a note sent to the trash go.
    pub(crate) fn follow(&mut self, change: &FileChange) {
        self.folded = std::mem::take(&mut self.folded)
            .into_iter()
            .filter_map(|(note, headings)| Some((change.follow(&note)?, headings)))
            .collect();
    }
}

#[cfg(test)]
mod tests;
