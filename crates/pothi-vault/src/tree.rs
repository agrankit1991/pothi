// SPDX-License-Identifier: MIT OR Apache-2.0

//! The vault's folders and notes in the order a file tree shows them, and
//! which of them are visible while only some folders are expanded.

use crate::VaultPath;
use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::time::SystemTime;

/// What an [`Entry`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryKind {
    /// A folder, which can hold notes and folders.
    Folder,
    /// A markdown note.
    Note,
    /// An image Pothi shows in notes that embed it (D55).
    Image,
}

/// One folder or note in a vault.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Entry {
    /// Where the entry is in the vault.
    pub path: VaultPath,
    /// Whether it is a folder or a note.
    pub kind: EntryKind,
    /// When the file's contents last changed, for sorting by time (D107);
    /// `None` for a folder, and for a file whose time can't be told.
    pub modified: Option<SystemTime>,
}

/// The order a file tree shows a folder's files in (D107). In every
/// order a folder is followed by its contents and folders come before
/// files; names are compared ignoring letter case.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TreeOrder {
    /// Folders and files by name, A to Z.
    #[default]
    AToZ,
    /// Folders and files by name, Z to A.
    ZToA,
    /// Files by when they last changed, the latest first; folders by
    /// name, A to Z.
    NewestFirst,
    /// Files by when they last changed, the earliest first; folders by
    /// name, A to Z.
    OldestFirst,
}

impl TreeOrder {
    /// Every order, as a menu offers them.
    pub const ALL: [Self; 4] = [Self::AToZ, Self::ZToA, Self::NewestFirst, Self::OldestFirst];
}

/// Every folder and note of a vault, ordered as a file tree shows them: each
/// folder is followed by its contents, and within a folder, folders come
/// before files. A listing is ordered by name, A to Z
/// ([`from_entries`](Self::from_entries)), which is the order every reader
/// of the vault relies on; [`in_order`](Self::in_order) gives the same
/// entries in another order for showing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tree {
    entries: Vec<Entry>,
}

impl Tree {
    /// Orders `entries`, which may come in any order, as a file tree, by
    /// name from A to Z.
    #[must_use]
    pub fn from_entries(mut entries: Vec<Entry>) -> Self {
        entries.sort_by_cached_key(|entry| sort_key(entry, TreeOrder::AToZ));
        Self { entries }
    }

    /// The same entries as a file tree shows them in `order`. Files that
    /// changed at the same moment, and files whose time is not known,
    /// which come last, are ordered by name.
    #[must_use]
    pub fn in_order(&self, order: TreeOrder) -> Self {
        let mut entries = self.entries.clone();
        entries.sort_by_cached_key(|entry| sort_key(entry, order));
        Self { entries }
    }

    /// Every entry, in tree order.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The entries a file tree shows while exactly the folders in `expanded`
    /// are open: an entry shows when every folder above it is expanded.
    pub fn visible<'a>(
        &'a self,
        expanded: &'a BTreeSet<VaultPath>,
    ) -> impl Iterator<Item = &'a Entry> + 'a {
        self.entries.iter().filter(move |entry| {
            let mut above = entry.path.parent();
            while let Some(folder) = above {
                if !expanded.contains(&folder) {
                    return false;
                }
                above = folder.parent();
            }
            true
        })
    }

    /// What the entry at `path` is, if the tree holds it.
    #[must_use]
    pub fn kind_of(&self, path: &VaultPath) -> Option<EntryKind> {
        self.entries
            .iter()
            .find(|entry| entry.path == *path)
            .map(|entry| entry.kind)
    }
}

/// Where a name stands among the names of one folder: by its folded form,
/// then as written. Every key of one sort is of the same variant.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ByName {
    /// From A to Z.
    Forward((String, String)),
    /// From Z to A.
    Backward(Reverse<(String, String)>),
}

/// Where a file stands among the files of one folder by its time. Every
/// file's key of one sort is `Unordered`, or else one of the others, with
/// a file of unknown time after those whose time is known.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ByTime {
    /// The order does not go by time, or the entry is a folder.
    Unordered,
    /// The earliest first.
    Oldest(SystemTime),
    /// The latest first.
    Newest(Reverse<SystemTime>),
    /// The time is not known.
    Unknown,
}

/// Sorts depth-first: one `(rank, time, name)` triple per component of the
/// path, where only a file's own name (a note's or an image's) ranks after
/// folders and takes the file's time.
fn sort_key(entry: &Entry, order: TreeOrder) -> Vec<(u8, ByTime, ByName)> {
    let parts: Vec<&str> = entry.path.as_str().split('/').collect();
    let last = parts.len() - 1;
    parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            let is_file = index == last && entry.kind != EntryKind::Folder;
            let time = match (order, entry.modified) {
                (TreeOrder::OldestFirst, Some(modified)) if is_file => ByTime::Oldest(modified),
                (TreeOrder::NewestFirst, Some(modified)) if is_file => {
                    ByTime::Newest(Reverse(modified))
                }
                (TreeOrder::OldestFirst | TreeOrder::NewestFirst, None) if is_file => {
                    ByTime::Unknown
                }
                _ => ByTime::Unordered,
            };
            let name = (part.to_lowercase(), (*part).to_owned());
            let name = match order {
                TreeOrder::ZToA => ByName::Backward(Reverse(name)),
                TreeOrder::AToZ | TreeOrder::NewestFirst | TreeOrder::OldestFirst => {
                    ByName::Forward(name)
                }
            };
            (u8::from(is_file), time, name)
        })
        .collect()
}

#[cfg(test)]
mod tests;
