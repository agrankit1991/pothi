// SPDX-License-Identifier: MIT OR Apache-2.0

//! The split view (D96): a second note shown beside the open one. Each
//! note keeps its side of the window; the open note is the one edited,
//! and going to the note beside it makes that the open one, as any open
//! does, with the note left taking its place beside. This keeps which
//! note is beside and on which side, through opens, closed tabs and
//! renames.

use crate::file_change::FileChange;
use pothi_vault::VaultPath;

/// The note shown beside the open one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Beside {
    /// The note.
    pub(crate) note: VaultPath,
    /// Whether it shows left of the open note.
    pub(crate) is_left: bool,
}

/// Whether the window is split, and with which note.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct SplitView {
    beside: Option<Beside>,
    /// The note that was open when the view was last brought in line,
    /// which takes the place beside when the note there opens.
    open: Option<VaultPath>,
}

impl SplitView {
    /// The note shown beside the open one, while the window is split.
    pub(crate) fn beside(&self) -> Option<&Beside> {
        self.beside.as_ref()
    }

    /// Splits the window with `note` to the right of the open note.
    pub(crate) fn show(&mut self, note: VaultPath) {
        self.beside = Some(Beside {
            note,
            is_left: false,
        });
    }

    /// Ends the split: the open note has the window to itself.
    pub(crate) fn close(&mut self) {
        self.beside = None;
    }

    /// Brings the split in line with the note open now and the notes
    /// that have tabs, after anything may have changed them. When the
    /// note beside became the open one, the note left takes its place
    /// on the other side, so each note stays where it was. The split
    /// ends when no note is open, when the note beside lost its tab, and
    /// when the note left has none to come back to.
    pub(crate) fn follow(&mut self, open: Option<&VaultPath>, tabs: &[VaultPath]) {
        let left = std::mem::replace(&mut self.open, open.cloned());
        let Some(beside) = &mut self.beside else {
            return;
        };
        if open == Some(&beside.note) {
            match left.filter(|left| Some(left) != open && tabs.contains(left)) {
                Some(left) => {
                    beside.note = left;
                    beside.is_left = !beside.is_left;
                }
                None => self.beside = None,
            }
        } else if open.is_none() || !tabs.contains(&beside.note) {
            self.beside = None;
        }
    }

    /// Keeps the split in line with `change` to the vault's files: a
    /// renamed note stays beside under its new path. A note sent to the
    /// trash loses its tab, which [`follow`](Self::follow) sees.
    pub(crate) fn follow_change(&mut self, change: &FileChange) {
        if let Some(beside) = &mut self.beside
            && let Some(note) = change.follow(&beside.note)
        {
            beside.note = note;
        }
        self.open = self.open.take().and_then(|open| change.follow(&open));
    }
}

#[cfg(test)]
mod tests;
