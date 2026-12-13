// SPDX-License-Identifier: MIT OR Apache-2.0

//! The file tree as the user sees it: the vault's listing, which folders are
//! open, which folder is selected, and which background scan the listing is
//! waiting for.

use crate::file_change::FileChange;
use pothi_vault::{Entry, EntryKind, Tree, VaultPath};
use std::collections::BTreeSet;
use std::mem;

/// Names one scan of the vault, so only the newest listing is taken in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScanTicket(u64);

/// A folder the user clicked, and the note open at the time. The folder
/// stays selected only while that note stays open: opening another note
/// moves the selection to it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FolderSelection {
    folder: VaultPath,
    open_note: Option<VaultPath>,
}

/// The vault's listing, the folders open in it and the selected folder.
#[derive(Debug, Default)]
pub(crate) struct Explorer {
    tree: Tree,
    expanded: BTreeSet<VaultPath>,
    selection: Option<FolderSelection>,
    /// The newest scan asked for; listings from older scans are dropped.
    last_scan: u64,
}

impl Explorer {
    /// Every folder and note of the vault, as last listed.
    pub(crate) fn tree(&self) -> &Tree {
        &self.tree
    }

    /// The entries the tree shows: those whose folders are all open.
    pub(crate) fn visible(&self) -> impl Iterator<Item = &Entry> {
        self.tree.visible(&self.expanded)
    }

    /// The shown entry whose row lies `offset` below the top of the first
    /// row, with rows `pitch` apart from top to top, for telling what the
    /// pointer is over (D57). `None` under the last row; an offset above
    /// the first row counts as the first.
    pub(crate) fn entry_at(&self, offset: f32, pitch: f32) -> Option<&Entry> {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the quotient is clamped to zero or more, and a float cast saturates"
        )]
        let row = (offset / pitch).max(0.0) as usize;
        self.visible().nth(row)
    }

    /// Whether `folder` is open.
    pub(crate) fn is_expanded(&self, folder: &VaultPath) -> bool {
        self.expanded.contains(folder)
    }

    /// Opens a closed folder, or closes an open one.
    pub(crate) fn toggle(&mut self, folder: VaultPath) {
        if !self.expanded.remove(&folder) {
            self.expanded.insert(folder);
        }
    }

    /// Takes in a click on `entry`, with `open_note` open: a folder becomes
    /// the selected one, and a note moves the selection to itself.
    pub(crate) fn select(&mut self, entry: &Entry, open_note: Option<&VaultPath>) {
        self.selection = (entry.kind == EntryKind::Folder).then(|| FolderSelection {
            folder: entry.path.clone(),
            open_note: open_note.cloned(),
        });
    }

    /// The folder the user is working in, where new notes and folders from
    /// the header go: the selected folder, else the open note's folder;
    /// `None` is the vault's top level.
    pub(crate) fn working_folder(&self, open_note: Option<&VaultPath>) -> Option<VaultPath> {
        match self.selected_folder(open_note) {
            Some(folder) => Some(folder.clone()),
            None => open_note.and_then(VaultPath::parent),
        }
    }

    /// The entry the tree highlights: the selected folder, else the open
    /// note.
    pub(crate) fn highlighted<'a>(
        &'a self,
        open_note: Option<&'a VaultPath>,
    ) -> Option<&'a VaultPath> {
        self.selected_folder(open_note).or(open_note)
    }

    /// The selected folder, while the note open when it was clicked is
    /// still the open one.
    fn selected_folder(&self, open_note: Option<&VaultPath>) -> Option<&VaultPath> {
        self.selection
            .as_ref()
            .filter(|selection| selection.open_note.as_ref() == open_note)
            .map(|selection| &selection.folder)
    }

    /// Opens every folder above `path`, so that it shows.
    pub(crate) fn reveal(&mut self, path: &VaultPath) {
        let mut above = path.parent();
        while let Some(folder) = above {
            above = folder.parent();
            self.expanded.insert(folder);
        }
    }

    /// Keeps the tree in line with a change made on disk: an open or selected
    /// folder keeps its state under its new name, a trashed one is
    /// forgotten, and a created or moved entry shows. The listing itself
    /// changes with the next scan.
    pub(crate) fn follow(&mut self, change: &FileChange) {
        self.expanded = mem::take(&mut self.expanded)
            .into_iter()
            .filter_map(|folder| change.follow(&folder))
            .collect();
        // The open note follows the same change in the session, so the
        // note recorded with the selection follows it too.
        self.selection = self.selection.take().and_then(|selection| {
            Some(FolderSelection {
                folder: change.follow(&selection.folder)?,
                open_note: selection.open_note.and_then(|note| change.follow(&note)),
            })
        });
        match change {
            FileChange::CreateNote(path)
            | FileChange::CreateFolder(path)
            | FileChange::Rename { to: path, .. } => self.reveal(path),
            FileChange::Trash(_) => {}
        }
    }

    /// Whether `ticket` names the newest scan, so work started with it (an
    /// index read alongside the listing) still applies.
    pub(crate) fn is_newest(&self, ticket: ScanTicket) -> bool {
        ticket == ScanTicket(self.last_scan)
    }

    /// Starts listing the vault again; the listing to take in is the one
    /// this ticket names.
    pub(crate) fn start_scan(&mut self) -> ScanTicket {
        self.last_scan += 1;
        ScanTicket(self.last_scan)
    }

    /// Takes in a scan's `listing` if it answers the newest scan. A listing
    /// overtaken by a later scan is dropped, failed or not, since it may
    /// miss a change made since. A selected folder missing from the listing
    /// is no longer selected.
    ///
    /// # Errors
    ///
    /// The newest scan's failure, for the user; the tree stays as it was.
    pub(crate) fn scanned(
        &mut self,
        ticket: ScanTicket,
        listing: Result<Tree, String>,
    ) -> Result<bool, String> {
        if !self.is_newest(ticket) {
            return Ok(false);
        }
        self.tree = listing?;
        // A folder deleted outside Pothi can no longer take new entries.
        self.selection
            .take_if(|selection| self.tree.kind_of(&selection.folder).is_none());
        Ok(true)
    }

    /// Starts over with another vault's `tree`, every folder closed and none
    /// selected. Scans of the previous vault still on their way are dropped.
    pub(crate) fn reset(&mut self, tree: Tree) {
        self.tree = tree;
        self.expanded.clear();
        self.selection = None;
        self.last_scan += 1;
    }
}

#[cfg(test)]
mod tests;
