// SPDX-License-Identifier: MIT OR Apache-2.0

//! The file tree as the user sees it: the vault's listing, which folders are
//! open, and which background scan the listing is waiting for.

use crate::file_change::FileChange;
use pothi_vault::{Entry, Tree, VaultPath};
use std::collections::BTreeSet;
use std::mem;

/// Names one scan of the vault, so only the newest listing is taken in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScanTicket(u64);

/// The vault's listing and the folders open in it.
#[derive(Debug, Default)]
pub(crate) struct Explorer {
    tree: Tree,
    expanded: BTreeSet<VaultPath>,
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

    /// Opens every folder above `path`, so that it shows.
    pub(crate) fn reveal(&mut self, path: &VaultPath) {
        let mut above = path.parent();
        while let Some(folder) = above {
            above = folder.parent();
            self.expanded.insert(folder);
        }
    }

    /// Keeps the tree in line with a change made on disk: an open folder
    /// stays open under its new name, a trashed one is forgotten, and a
    /// created or moved entry shows. The listing itself changes with the
    /// next scan.
    pub(crate) fn follow(&mut self, change: &FileChange) {
        self.expanded = mem::take(&mut self.expanded)
            .into_iter()
            .filter_map(|folder| change.follow(&folder))
            .collect();
        match change {
            FileChange::CreateNote(path)
            | FileChange::CreateFolder(path)
            | FileChange::Rename { to: path, .. } => self.reveal(path),
            FileChange::Trash(_) => {}
        }
    }

    /// Starts listing the vault again; the listing to take in is the one
    /// this ticket names.
    pub(crate) fn start_scan(&mut self) -> ScanTicket {
        self.last_scan += 1;
        ScanTicket(self.last_scan)
    }

    /// Takes in a scan's `listing` if it answers the newest scan. A listing
    /// overtaken by a later scan is dropped, failed or not, since it may
    /// miss a change made since.
    ///
    /// # Errors
    ///
    /// The newest scan's failure, for the user; the tree stays as it was.
    pub(crate) fn scanned(
        &mut self,
        ticket: ScanTicket,
        listing: Result<Tree, String>,
    ) -> Result<bool, String> {
        if ticket != ScanTicket(self.last_scan) {
            return Ok(false);
        }
        self.tree = listing?;
        Ok(true)
    }

    /// Starts over with another vault's `tree`, every folder closed. Scans
    /// of the previous vault still on their way are dropped.
    pub(crate) fn reset(&mut self, tree: Tree) {
        self.tree = tree;
        self.expanded.clear();
        self.last_scan += 1;
    }
}

#[cfg(test)]
mod tests;
