// SPDX-License-Identifier: MIT OR Apache-2.0

//! The vault's folders and notes in the order a file tree shows them, and
//! which of them are visible while only some folders are expanded.

use crate::VaultPath;
use std::collections::BTreeSet;

/// What an [`Entry`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryKind {
    /// A folder, which can hold notes and folders.
    Folder,
    /// A markdown note.
    Note,
}

/// One folder or note in a vault.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Entry {
    /// Where the entry is in the vault.
    pub path: VaultPath,
    /// Whether it is a folder or a note.
    pub kind: EntryKind,
}

/// Every folder and note of a vault, ordered as a file tree shows them: each
/// folder is followed by its contents, and within a folder, folders come
/// before notes, each sorted by name ignoring letter case.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tree {
    entries: Vec<Entry>,
}

impl Tree {
    /// Orders `entries`, which may come in any order, as a file tree.
    #[must_use]
    pub fn from_entries(mut entries: Vec<Entry>) -> Self {
        entries.sort_by_cached_key(sort_key);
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

/// Sorts depth-first: one `(rank, folded name, name)` triple per component,
/// where only a note's own name ranks after folders.
fn sort_key(entry: &Entry) -> Vec<(u8, String, String)> {
    let parts: Vec<&str> = entry.path.as_str().split('/').collect();
    let last = parts.len() - 1;
    parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            let rank = u8::from(index == last && entry.kind == EntryKind::Note);
            (rank, part.to_lowercase(), (*part).to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, kind: EntryKind) -> Entry {
        Entry {
            path: VaultPath::new(path).unwrap(),
            kind,
        }
    }

    fn tree() -> Tree {
        use EntryKind::{Folder, Note};
        Tree::from_entries(vec![
            entry("zebra.md", Note),
            entry("projects/plan.md", Note),
            entry("Apple.md", Note),
            entry("projects", Folder),
            entry("projects/archive", Folder),
            entry("projects/archive/old.md", Note),
            entry("inbox", Folder),
            entry("banana.md", Note),
        ])
    }

    fn paths<'a>(entries: impl Iterator<Item = &'a Entry>) -> Vec<&'a str> {
        entries.map(|entry| entry.path.as_str()).collect()
    }

    #[test]
    fn folders_come_first_then_notes_each_by_name_ignoring_case() {
        assert_eq!(
            paths(tree().entries().iter()),
            [
                "inbox",
                "projects",
                "projects/archive",
                "projects/archive/old.md",
                "projects/plan.md",
                "Apple.md",
                "banana.md",
                "zebra.md",
            ]
        );
    }

    #[test]
    fn only_entries_under_expanded_folders_are_visible() {
        let tree = tree();
        let mut expanded = BTreeSet::new();
        assert_eq!(
            paths(tree.visible(&expanded)),
            ["inbox", "projects", "Apple.md", "banana.md", "zebra.md"]
        );

        expanded.insert(VaultPath::new("projects").unwrap());
        assert_eq!(
            paths(tree.visible(&expanded)),
            [
                "inbox",
                "projects",
                "projects/archive",
                "projects/plan.md",
                "Apple.md",
                "banana.md",
                "zebra.md",
            ]
        );

        // A nested folder's contents need every folder above it open.
        expanded.insert(VaultPath::new("projects/archive").unwrap());
        expanded.remove(&VaultPath::new("projects").unwrap());
        assert!(!paths(tree.visible(&expanded)).contains(&"projects/archive/old.md"));
    }

    #[test]
    fn the_tree_knows_what_each_path_is() {
        let tree = tree();
        let kind = |path| tree.kind_of(&VaultPath::new(path).unwrap());
        assert_eq!(kind("projects"), Some(EntryKind::Folder));
        assert_eq!(kind("projects/plan.md"), Some(EntryKind::Note));
        assert_eq!(kind("missing.md"), None);
    }
}
