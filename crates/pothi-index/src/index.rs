// SPDX-License-Identifier: MIT OR Apache-2.0

//! The index itself: every note's outline and every image's path (D55),
//! with lookups by path and by name so resolving a link costs the same in a
//! vault of ten notes or ten thousand.

use crate::resolution::{
    ends_with_parts, file_paths, file_suffixes, last_part, relative_path, without_md,
};
use pothi_markdown::{Link, Outline, outline};
use pothi_vault::{EntryKind, Tree, Vault, VaultPath};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

/// How much of a link's line a backlink shows, in bytes on each side of the
/// link: enough to read the sentence it sits in.
const CONTEXT_BEFORE: usize = 80;
const CONTEXT_AFTER: usize = 120;

/// Every note's outline at one moment, and which file (a note or an image)
/// each link points to.
#[derive(Debug, Default)]
pub struct Index {
    /// Every file a link can name, with its outline; an image's is empty.
    notes: BTreeMap<VaultPath, Outline>,
    /// Files by their whole path, lowercased.
    by_path: HashMap<String, Vec<VaultPath>>,
    /// Files by their file name (`plan.md`, `shot.png`), lowercased.
    by_name: HashMap<String, Vec<VaultPath>>,
    /// For each note, the links in other notes that point to it. Resolved
    /// once when the index is built, since listing backlinks would otherwise
    /// resolve every link in the vault each time.
    linked_from: HashMap<VaultPath, Vec<Linked>>,
}

/// A link that points to another note, as the index keeps it.
#[derive(Debug)]
struct Linked {
    /// The note the link is in.
    from: VaultPath,
    /// The link's position in that note's outline.
    position: usize,
    /// The link's line, for showing it without reading the note again.
    context: String,
}

/// A link in one note that points to another, for a backlinks list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backlink<'a> {
    /// The note the link is in.
    pub from: &'a VaultPath,
    /// The link, with its place in that note.
    pub link: &'a Link,
    /// The line the link sits on, trimmed; a long line is cut to the part
    /// around the link, with `...` where it was cut.
    pub context: &'a str,
}

impl Index {
    /// Indexes `notes`, each a path and its text: the pure core of reading a
    /// vault, also used to index text that is not on disk. An image is
    /// given with no text, since a link can name it but it holds none.
    pub fn new<T: AsRef<str>>(notes: impl IntoIterator<Item = (VaultPath, T)>) -> Self {
        // In path order, a path given twice keeping its last text.
        let texts: BTreeMap<VaultPath, T> = notes.into_iter().collect();
        let mut index = Self::default();
        for (path, text) in &texts {
            let lower = path.as_str().to_lowercase();
            index
                .by_name
                .entry(last_part(&lower).to_owned())
                .or_default()
                .push(path.clone());
            index.by_path.entry(lower).or_default().push(path.clone());
            index.notes.insert(path.clone(), outline(text.as_ref()));
        }
        // Links are resolved once every note is known, since a note listed
        // later can change where an earlier note's link points. Walking the
        // notes in path order lists each note's backlinks in that order.
        let mut linked_from: HashMap<VaultPath, Vec<Linked>> = HashMap::new();
        for (from, text) in &texts {
            let Some(outline) = index.notes.get(from) else {
                continue;
            };
            for (position, link) in outline.links.iter().enumerate() {
                if let Some(to) = index.resolve(&link.target, from).filter(|to| *to != from) {
                    linked_from.entry(to.clone()).or_default().push(Linked {
                        from: from.clone(),
                        position,
                        context: context(text.as_ref(), &link.range),
                    });
                }
            }
        }
        index.linked_from = linked_from;
        index
    }

    /// Reads every note `tree` lists from `vault` and indexes it, with every
    /// image it lists (D55). Run it off the UI thread: it reads the whole
    /// vault. A note that cannot be read (not UTF-8, or gone since the
    /// listing) is indexed with nothing in it, so links to it still resolve.
    #[must_use]
    pub fn read(vault: &Vault, tree: &Tree) -> Self {
        Self::new(tree.entries().iter().filter_map(|entry| {
            let text = match entry.kind {
                EntryKind::Note => vault
                    .read(&entry.path)
                    .map_or_else(|_| String::new(), |note| note.text),
                EntryKind::Image => String::new(),
                EntryKind::Folder => return None,
            };
            Some((entry.path.clone(), text))
        }))
    }

    /// The file (a note or an image) a link in `from` points to, given its
    /// written `target` (`Link::target`); `None` when no file matches. An
    /// empty target is a link within `from` itself.
    ///
    /// Tried in order: a path from `from`'s folder, a path from the vault's
    /// top, then any file whose path ends with the target's parts, letter
    /// case ignored throughout; at each step the target as written comes
    /// before the target with `.md` added (`resolution::file_paths`). Among
    /// several matches the file written in the same letter case wins, then
    /// one in `from`'s folder, then the shortest path, then the first by
    /// path.
    #[must_use]
    pub fn resolve(&self, target: &str, from: &VaultPath) -> Option<&VaultPath> {
        if target.is_empty() {
            return self.notes.get_key_value(from).map(|(path, _)| path);
        }
        let folder = from.parent();
        for exact in file_paths(folder.as_ref(), target)
            .into_iter()
            .chain(file_paths(None, target))
        {
            if let Some(found) = self.by_path.get(&exact.to_lowercase()) {
                return best(found, &exact, folder.as_ref());
            }
        }
        file_suffixes(target).into_iter().find_map(|suffix| {
            let lower = suffix.to_lowercase();
            let matching = self
                .by_name
                .get(last_part(&lower))?
                .iter()
                .filter(|path| ends_with_parts(&path.as_str().to_lowercase(), &lower));
            best(matching, &suffix, folder.as_ref())
        })
    }

    /// The shortest target a link written in `from` can use for `note` (a
    /// note or an image), for inserting a link to it (D38): the fewest
    /// trailing parts of its path, from its name alone up, that no other
    /// file's path ends with and that [`resolve`](Self::resolve) reads back
    /// to `note`; when none does (a file of the same name beside `from`
    /// shadows it), its path written from `from`'s folder. A note's target
    /// leaves out `.md` unless that would name another file (a note
    /// `Shot.png.md` beside an image `Shot.png`); an image's keeps its
    /// extension.
    #[must_use]
    pub fn link_target(&self, note: &VaultPath, from: &VaultPath) -> String {
        let lower = note.as_str().to_lowercase();
        let same_name = self
            .by_name
            .get(last_part(&lower))
            .map_or(&[][..], Vec::as_slice);
        let written = without_md(note.as_str());
        let parts: Vec<&str> = written.split('/').collect();
        let lower_parts: Vec<&str> = lower.split('/').collect();
        for count in 1..=parts.len() {
            let suffix = lower_parts[lower_parts.len() - count..].join("/");
            let is_unique = same_name.iter().all(|other| {
                other == note || !ends_with_parts(&other.as_str().to_lowercase(), &suffix)
            });
            let target = parts[parts.len() - count..].join("/");
            if is_unique && self.resolve(&target, from) == Some(note) {
                return target;
            }
        }
        let relative = relative_path(from.parent().as_ref(), note.as_str());
        let short = without_md(&relative);
        if self.resolve(short, from) == Some(note) {
            short.to_owned()
        } else {
            relative
        }
    }

    /// Every link in other notes that points to `note`, by the linking
    /// note's path and then by place in it.
    #[must_use]
    pub fn backlinks(&self, note: &VaultPath) -> Vec<Backlink<'_>> {
        self.linked_from
            .get(note)
            .into_iter()
            .flatten()
            .filter_map(|linked| {
                let (from, outline) = self.notes.get_key_value(&linked.from)?;
                Some(Backlink {
                    from,
                    link: outline.links.get(linked.position)?,
                    context: &linked.context,
                })
            })
            .collect()
    }
}

/// The line of `text` holding `link`, trimmed; a long line keeps about
/// [`CONTEXT_BEFORE`] bytes before the link and [`CONTEXT_AFTER`] after it,
/// marked `...` where cut. A range off the text gives an empty context.
fn context(text: &str, link: &Range<usize>) -> String {
    let (Some(before), Some(after)) = (text.get(..link.start), text.get(link.end..)) else {
        return String::new();
    };
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    let line_end = after
        .find('\n')
        .map_or(text.len(), |newline| link.end + newline);
    let start = text.floor_char_boundary(link.start.saturating_sub(CONTEXT_BEFORE).max(line_start));
    let end = text.ceil_char_boundary((link.end + CONTEXT_AFTER).min(line_end));
    let mut shown = String::new();
    if start > line_start {
        shown.push_str("...");
    }
    shown.push_str(&text[start..end]);
    if end < line_end {
        shown.push_str("...");
    }
    shown.trim().to_owned()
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
