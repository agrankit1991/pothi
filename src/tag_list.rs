// SPDX-License-Identifier: MIT OR Apache-2.0

//! The vault's tags as the Context panel lists them (D87): every tag
//! with how many notes carry it, and under the one the user opened, its
//! notes. The tags come from the index, so the list follows the notes as
//! saved.

use pothi_index::Index;
use pothi_vault::VaultPath;

/// How many of an opened tag's notes the panel lists; the vault search
/// lists the rest, by its tag filter (D84).
pub(crate) const SHOWN_NOTES: usize = 100;

/// One tag in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TagRow<'a> {
    /// The tag's name without the `#`.
    pub(crate) name: &'a str,
    /// How many notes carry it, or a tag nested in it.
    pub(crate) notes: usize,
    /// Its notes, while it is the tag opened.
    pub(crate) opened: Option<TaggedNotes<'a>>,
}

/// The notes listed under an opened tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaggedNotes<'a> {
    /// The first [`SHOWN_NOTES`] of them, in path order.
    pub(crate) shown: Vec<&'a VaultPath>,
    /// How many more carry the tag.
    pub(crate) more: usize,
}

/// Which tag of the list shows its notes: one at a time, so the list
/// stays short enough to read.
#[derive(Debug, Default)]
pub(crate) struct TagList {
    /// The opened tag's name, lowercased, as the index tells tags apart.
    opened: Option<String>,
}

impl TagList {
    /// Opens `tag` to show its notes, in the place of any tag open
    /// before; the tag that is open closes.
    pub(crate) fn toggle(&mut self, tag: &str) {
        let tag = tag.to_lowercase();
        self.opened = (self.opened.as_ref() != Some(&tag)).then_some(tag);
    }

    /// Closes the opened tag, for when the vault is closed or locked: a
    /// tag's name is note text.
    pub(crate) fn forget(&mut self) {
        self.opened = None;
    }

    /// The list for the tags `index` holds, by name.
    pub(crate) fn rows<'a>(&self, index: &'a Index) -> Vec<TagRow<'a>> {
        index
            .tags_in_use()
            .map(|tag| {
                let is_open = self.opened.as_deref() == Some(tag.name.to_lowercase().as_str());
                let opened = is_open.then(|| {
                    let mut shown = index.notes_tagged(tag.name);
                    let more = shown.len().saturating_sub(SHOWN_NOTES);
                    shown.truncate(SHOWN_NOTES);
                    TaggedNotes { shown, more }
                });
                TagRow {
                    name: tag.name,
                    notes: tag.notes,
                    opened,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
