// SPDX-License-Identifier: MIT OR Apache-2.0

//! The file tree as the user sees it: the vault's listing, which folders are
//! open, which folder is selected, and which background scan the listing is
//! waiting for.

use crate::file_change::FileChange;
use crate::single_flight::{FlightTicket, SingleFlight};
use pothi_vault::{Entry, EntryKind, Tree, TreeOrder, VaultPath};
use std::collections::BTreeSet;
use std::mem;

/// What became of a scan's listing, and the scan to start after it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Scanned {
    /// Whether the listing was taken in, or the failure to show the user.
    pub(crate) outcome: Result<bool, String>,
    /// The scan to start now: the vault changed while this one ran.
    pub(crate) next: Option<FlightTicket>,
}

/// A folder the user clicked, and the note open at the time. The folder
/// stays selected only while that note stays open: opening another note
/// moves the selection to it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FolderSelection {
    folder: VaultPath,
    open_note: Option<VaultPath>,
}

/// What a row of the file tree draws before its entry's name, so a folder
/// tells whether it is open and an image stands out among the notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowMark {
    /// A closed folder's arrow, pointing at its name.
    ClosedFolder,
    /// An open folder's arrow, pointing down at its entries.
    OpenFolder,
    /// An image's icon.
    Image,
    /// An empty place: a note, which most rows are.
    Note,
}

impl RowMark {
    /// The mark's icon in the icon theme; `None` leaves the mark's place
    /// empty.
    pub(crate) fn icon_name(self) -> Option<&'static str> {
        match self {
            Self::ClosedFolder => Some("pan-end-symbolic"),
            Self::OpenFolder => Some("pan-down-symbolic"),
            Self::Image => Some("image-x-generic-symbolic"),
            Self::Note => None,
        }
    }
}

/// The vault's listing, the folders open in it and the selected folder.
#[derive(Debug, Default)]
pub(crate) struct Explorer {
    tree: Tree,
    /// The order the tree shows a folder's files in (D107).
    order: TreeOrder,
    /// The listing in that order, kept when it is not the listing's own.
    ordered: Option<Tree>,
    expanded: BTreeSet<VaultPath>,
    selection: Option<FolderSelection>,
    /// The scan under way, one at a time however often the vault changes.
    scans: SingleFlight,
    /// What is typed in the filter over the tree (D98).
    filter: String,
    /// While something is typed there: which entries of the listing
    /// show, by their place in it.
    filtered: Option<Vec<usize>>,
}

impl Explorer {
    /// Every folder and note of the vault, as last listed, in the
    /// listing's own order, which finding a note by name relies on.
    pub(crate) fn tree(&self) -> &Tree {
        &self.tree
    }

    /// The listing in the order the tree shows it.
    fn shown(&self) -> &Tree {
        self.ordered.as_ref().unwrap_or(&self.tree)
    }

    /// The order the tree shows a folder's files in.
    pub(crate) fn order(&self) -> TreeOrder {
        self.order
    }

    /// Shows the tree in `order` (D107), with the same folders open and
    /// the same filter typed.
    pub(crate) fn set_order(&mut self, order: TreeOrder) {
        self.order = order;
        self.reorder();
    }

    /// Puts the listing as it is in the tree's order, and works out anew
    /// which of its entries the filter shows.
    fn reorder(&mut self) {
        self.ordered = (self.order != TreeOrder::AToZ).then(|| self.tree.in_order(self.order));
        self.refilter();
    }

    /// The entries the tree shows: those whose folders are all open, or,
    /// while a filter is typed, those it finds with the folders above
    /// them, whichever folders are open.
    pub(crate) fn visible(&self) -> Box<dyn Iterator<Item = &Entry> + '_> {
        match &self.filtered {
            Some(found) => Box::new(found.iter().map(|&place| &self.shown().entries()[place])),
            None => Box::new(self.shown().visible(&self.expanded)),
        }
    }

    /// What is typed in the filter over the tree.
    pub(crate) fn filter(&self) -> &str {
        &self.filter
    }

    /// Takes what is typed in the filter (D98): the tree then shows the
    /// notes, images and folders whose names hold it, whatever the case
    /// of letters, under the folders they are in. Blanks alone filter
    /// nothing. Which folders are open is kept for when the filter is
    /// emptied.
    pub(crate) fn set_filter(&mut self, filter: String) {
        self.filter = filter;
        self.refilter();
    }

    /// Works out which entries the filter shows in the listing as it is.
    fn refilter(&mut self) {
        let wanted = self.filter.trim().to_lowercase();
        if wanted.is_empty() {
            self.filtered = None;
            return;
        }
        let entries = self.shown().entries();
        let found: Vec<bool> = entries
            .iter()
            .map(|entry| {
                let name = match entry.kind {
                    EntryKind::Note => entry.path.stem(),
                    EntryKind::Folder | EntryKind::Image => entry.path.name(),
                };
                name.to_lowercase().contains(&wanted)
            })
            .collect();
        let above: BTreeSet<VaultPath> = entries
            .iter()
            .zip(&found)
            .filter(|(_, found)| **found)
            .flat_map(|(entry, _)| std::iter::successors(entry.path.parent(), VaultPath::parent))
            .collect();
        let filtered = (0..entries.len())
            .filter(|&place| found[place] || above.contains(&entries[place].path))
            .collect();
        self.filtered = Some(filtered);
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

    /// Whether `folder` shows as open: it is open, or a filter is typed,
    /// under which every folder shown leads to what was found.
    pub(crate) fn is_expanded(&self, folder: &VaultPath) -> bool {
        self.filtered.is_some() || self.expanded.contains(folder)
    }

    /// What the row of `entry` draws before its name.
    pub(crate) fn mark(&self, entry: &Entry) -> RowMark {
        match entry.kind {
            EntryKind::Folder if self.is_expanded(&entry.path) => RowMark::OpenFolder,
            EntryKind::Folder => RowMark::ClosedFolder,
            EntryKind::Image => RowMark::Image,
            EntryKind::Note => RowMark::Note,
        }
    }

    /// Whether any folder is open, which is when closing them all changes
    /// what the tree shows.
    pub(crate) fn has_open_folders(&self) -> bool {
        !self.expanded.is_empty()
    }

    /// Closes every folder, leaving the vault's top level. The selected
    /// folder stays selected.
    pub(crate) fn collapse_all(&mut self) {
        self.expanded.clear();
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
            | FileChange::CreateFromTemplate { note: path, .. }
            | FileChange::CreateFolder(path)
            | FileChange::Rename { to: path, .. } => self.reveal(path),
            FileChange::Trash(_) => {}
        }
    }

    /// Asks for the vault to be listed again, after a change to its files.
    /// `Some` is the scan to start now. `None` says a scan is under way:
    /// its listing is dropped when it arrives, and the scan that answers
    /// this request starts then (see [`scanned`](Self::scanned)).
    pub(crate) fn request_scan(&mut self) -> Option<FlightTicket> {
        self.scans.request()
    }

    /// Takes in the `listing` of the scan `ticket` names, and says which
    /// scan to start next. A listing is dropped, failed or not, when the
    /// vault was asked to be listed again while its scan ran, since it may
    /// miss that change, and when its scan was given up. A selected folder
    /// missing from a listing taken in is no longer selected.
    ///
    /// A failure in the outcome is for the user; the tree stays as it was.
    pub(crate) fn scanned(
        &mut self,
        ticket: FlightTicket,
        listing: Result<Tree, String>,
    ) -> Scanned {
        let Some(landing) = self.scans.landed(ticket) else {
            return Scanned {
                outcome: Ok(false),
                next: None,
            };
        };
        let outcome = if landing.is_overtaken {
            Ok(false)
        } else {
            listing.map(|tree| {
                self.tree = tree;
                self.reorder();
                // A folder deleted outside Pothi can no longer take new
                // entries.
                self.selection
                    .take_if(|selection| self.tree.kind_of(&selection.folder).is_none());
                true
            })
        };
        Scanned {
            outcome,
            next: landing.next,
        }
    }

    /// Starts over with another vault's `tree`, every folder closed and none
    /// selected. Scans of the previous vault still on their way are dropped.
    pub(crate) fn reset(&mut self, tree: Tree) {
        self.tree = tree;
        self.expanded.clear();
        self.selection = None;
        self.scans.abandon();
        // What was typed was about the vault before.
        self.filter.clear();
        self.reorder();
    }
}

#[cfg(test)]
mod tests;
