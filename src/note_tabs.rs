// SPDX-License-Identifier: MIT OR Apache-2.0

//! The notes open in tabs (D91): which notes have a tab, in the strip's
//! order, and the document of each tab that is not showing, kept as the
//! user left it, so coming back to a tab brings back its undo history,
//! its caret and its folds. Everything here lives only as long as the
//! vault is open, since the documents kept are note text: the session
//! starts over with none when a vault closes or locks.

use crate::file_change::FileChange;
use pothi_editor::Document;
use pothi_vault::{Fingerprint, VaultPath};

/// How many documents are kept for tabs not showing. A tab beyond them
/// keeps its place in the strip, and its note is read again when it
/// shows.
pub(crate) const KEPT_DOCUMENTS: usize = 16;

/// The document of a tab that is not showing.
#[derive(Debug)]
struct Kept {
    note: VaultPath,
    document: Document,
    /// The note on disk when the tab was left, which the document's text
    /// is equal to.
    fingerprint: Fingerprint,
}

/// The tabs: the notes that have one, and the documents kept for those
/// not showing.
#[derive(Debug, Default)]
pub(crate) struct NoteTabs {
    /// The notes with a tab, in the strip's order, each once.
    notes: Vec<VaultPath>,
    /// The documents kept, the one left longest ago first.
    kept: Vec<Kept>,
}

impl NoteTabs {
    /// The notes with a tab, in the strip's order.
    pub(crate) fn notes(&self) -> &[VaultPath] {
        &self.notes
    }

    /// Gives `note`, which now shows, a tab after the others unless it
    /// has one.
    pub(crate) fn opened(&mut self, note: &VaultPath) {
        if !self.notes.contains(note) {
            self.notes.push(note.clone());
        }
    }

    /// Keeps `document` for the tab of `note`, which is being left with
    /// nothing unsaved: its text is the note on disk at `fingerprint`.
    /// Nothing is kept for a note without a tab. Past
    /// [`KEPT_DOCUMENTS`], the document left longest ago is dropped.
    pub(crate) fn keep(&mut self, note: &VaultPath, document: Document, fingerprint: Fingerprint) {
        self.kept.retain(|kept| &kept.note != note);
        if !self.notes.contains(note) {
            return;
        }
        self.kept.push(Kept {
            note: note.clone(),
            document,
            fingerprint,
        });
        if self.kept.len() > KEPT_DOCUMENTS {
            self.kept.remove(0);
        }
    }

    /// Takes the document kept for the tab of `note`, which is about to
    /// show, with the fingerprint its text was on disk at: the caller
    /// compares it with the note as read now.
    pub(crate) fn take(&mut self, note: &VaultPath) -> Option<(Document, Fingerprint)> {
        let at = self.kept.iter().position(|kept| &kept.note == note)?;
        let kept = self.kept.remove(at);
        Some((kept.document, kept.fingerprint))
    }

    /// The document kept for the tab of `note`, as it was left: what the
    /// split view shows beside the open note (D96).
    pub(crate) fn kept(&self, note: &VaultPath) -> Option<&Document> {
        self.kept
            .iter()
            .find(|kept| &kept.note == note)
            .map(|kept| &kept.document)
    }

    /// Closes the tab of `note` and drops the document kept for it.
    pub(crate) fn close(&mut self, note: &VaultPath) {
        self.notes.retain(|open| open != note);
        self.kept.retain(|kept| &kept.note != note);
    }

    /// The tab that shows once the tab of `note` closes: the one after
    /// it, or the one before it when it is the last. `None` when it is
    /// the only tab or has none.
    pub(crate) fn heir_of(&self, note: &VaultPath) -> Option<&VaultPath> {
        let at = self.notes.iter().position(|open| open == note)?;
        self.notes
            .get(at + 1)
            .or_else(|| at.checked_sub(1).and_then(|before| self.notes.get(before)))
    }

    /// The tab one step from the tab of `note` along the strip, forward
    /// or back, going round at its ends. `None` when there is no other
    /// tab, or `note` has none.
    pub(crate) fn beside(&self, note: &VaultPath, forward: bool) -> Option<&VaultPath> {
        let count = self.notes.len();
        let at = self.notes.iter().position(|open| open == note)?;
        let step = if forward { 1 } else { count - 1 };
        self.notes
            .get((at + step) % count)
            .filter(|beside| *beside != note)
    }

    /// Keeps the tabs in line with `change`: a renamed note keeps its tab
    /// and its document under the new path, and a note sent to the trash
    /// loses both.
    pub(crate) fn follow(&mut self, change: &FileChange) {
        self.notes = self
            .notes
            .iter()
            .filter_map(|note| change.follow(note))
            .collect();
        self.kept = std::mem::take(&mut self.kept)
            .into_iter()
            .filter_map(|kept| {
                Some(Kept {
                    note: change.follow(&kept.note)?,
                    ..kept
                })
            })
            .collect();
    }

    /// Closes the tabs of notes that no longer exist, as `exists` tells:
    /// another program deleted or moved them.
    pub(crate) fn forget_missing(&mut self, exists: impl Fn(&VaultPath) -> bool) {
        self.notes.retain(|note| exists(note));
        self.kept.retain(|kept| exists(&kept.note));
    }
}

#[cfg(test)]
mod tests;
