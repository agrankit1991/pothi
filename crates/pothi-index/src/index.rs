// SPDX-License-Identifier: MIT OR Apache-2.0

//! The index itself: every note's outline, with lookups by path and by name
//! so resolving a link costs the same in a vault of ten notes or ten
//! thousand.

use crate::resolution::{ends_with_parts, last_part, note_path, note_suffix};
use pothi_markdown::{Link, Outline, outline};
use pothi_vault::{EntryKind, Tree, Vault, VaultPath};
use std::collections::{BTreeMap, HashMap};

/// Every note's outline at one moment, and which note each link points to.
#[derive(Debug, Default)]
pub struct Index {
    notes: BTreeMap<VaultPath, Outline>,
    /// Notes by their whole path, lowercased.
    by_path: HashMap<String, Vec<VaultPath>>,
    /// Notes by their file name (`plan.md`), lowercased.
    by_name: HashMap<String, Vec<VaultPath>>,
    /// For each note, the links in other notes that point to it, as the
    /// linking note and the link's position in its outline. Resolved once
    /// when the index is built, since listing backlinks would otherwise
    /// resolve every link in the vault each time.
    linked_from: HashMap<VaultPath, Vec<(VaultPath, usize)>>,
}

/// A link in one note that points to another, for a backlinks list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backlink<'a> {
    /// The note the link is in.
    pub from: &'a VaultPath,
    /// The link, with its place in that note.
    pub link: &'a Link,
}

impl Index {
    /// Indexes `notes`, each a path and its text: the pure core of reading a
    /// vault, also used to index text that is not on disk.
    pub fn new<T: AsRef<str>>(notes: impl IntoIterator<Item = (VaultPath, T)>) -> Self {
        let mut index = Self::default();
        for (path, text) in notes {
            let lower = path.as_str().to_lowercase();
            index
                .by_name
                .entry(last_part(&lower).to_owned())
                .or_default()
                .push(path.clone());
            index.by_path.entry(lower).or_default().push(path.clone());
            index.notes.insert(path, outline(text.as_ref()));
        }
        let mut linked_from: HashMap<VaultPath, Vec<(VaultPath, usize)>> = HashMap::new();
        for (from, outline) in &index.notes {
            for (position, link) in outline.links.iter().enumerate() {
                if let Some(to) = index.resolve(&link.target, from).filter(|to| *to != from) {
                    linked_from
                        .entry(to.clone())
                        .or_default()
                        .push((from.clone(), position));
                }
            }
        }
        index.linked_from = linked_from;
        index
    }

    /// Reads every note `tree` lists from `vault` and indexes it. Run it off
    /// the UI thread: it reads the whole vault. A note that cannot be read
    /// (not UTF-8, or gone since the listing) is indexed with nothing in it,
    /// so links to it still resolve.
    #[must_use]
    pub fn read(vault: &Vault, tree: &Tree) -> Self {
        Self::new(
            tree.entries()
                .iter()
                .filter(|entry| entry.kind == EntryKind::Note)
                .map(|entry| {
                    let text = vault
                        .read(&entry.path)
                        .map_or_else(|_| String::new(), |note| note.text);
                    (entry.path.clone(), text)
                }),
        )
    }

    /// The note a link in `from` points to, given its written `target`
    /// (`Link::target`); `None` when no note matches. An empty target is a
    /// link within `from` itself.
    ///
    /// Tried in order: a path from `from`'s folder, a path from the vault's
    /// top, then any note whose path ends with the target's parts, letter
    /// case ignored throughout. Among several matches the note written in
    /// the same letter case wins, then one in `from`'s folder, then the
    /// shortest path, then the first by path.
    #[must_use]
    pub fn resolve(&self, target: &str, from: &VaultPath) -> Option<&VaultPath> {
        if target.is_empty() {
            return self.notes.get_key_value(from).map(|(path, _)| path);
        }
        let folder = from.parent();
        for exact in [note_path(folder.as_ref(), target), note_path(None, target)]
            .into_iter()
            .flatten()
        {
            if let Some(found) = self.by_path.get(&exact.to_lowercase()) {
                return best(found, &exact, folder.as_ref());
            }
        }
        let suffix = note_suffix(target)?;
        let lower = suffix.to_lowercase();
        let matching = self
            .by_name
            .get(last_part(&lower))?
            .iter()
            .filter(|path| ends_with_parts(&path.as_str().to_lowercase(), &lower));
        best(matching, &suffix, folder.as_ref())
    }

    /// Every link in other notes that points to `note`, by the linking
    /// note's path and then by place in it.
    #[must_use]
    pub fn backlinks(&self, note: &VaultPath) -> Vec<Backlink<'_>> {
        self.linked_from
            .get(note)
            .into_iter()
            .flatten()
            .filter_map(|(from, position)| {
                let (from, outline) = self.notes.get_key_value(from)?;
                Some(Backlink {
                    from,
                    link: outline.links.get(*position)?,
                })
            })
            .collect()
    }
}

/// The best of several notes a target matches: written in `written`'s
/// letter case, then in `folder`, then the shortest, then the first by path.
fn best<'a>(
    candidates: impl IntoIterator<Item = &'a VaultPath>,
    written: &str,
    folder: Option<&VaultPath>,
) -> Option<&'a VaultPath> {
    candidates.into_iter().min_by_key(|path| {
        (
            !ends_with_parts(path.as_str(), written),
            path.parent().as_ref() != folder,
            path.depth(),
            path.as_str(),
        )
    })
}

#[cfg(test)]
mod tests;
