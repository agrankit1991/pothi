// SPDX-License-Identifier: MIT OR Apache-2.0

//! The index itself: every note's outline and every image's path (D55),
//! with lookups by path and by name so resolving a link costs the same in a
//! vault of ten notes or ten thousand.

use crate::resolution::{
    ends_with_parts, file_paths, file_suffixes, last_part, relative_path, without_md,
};
use pothi_markdown::{Heading, Link, Outline, outline};
use pothi_parallel_map::mapped;
use pothi_vault::{Entry, EntryKind, Fingerprint, Tree, Vault, VaultPath};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::Arc;

/// How much of a link's line a backlink shows, in bytes on each side of the
/// link: enough to read the sentence it sits in.
const CONTEXT_BEFORE: usize = 80;
const CONTEXT_AFTER: usize = 120;

/// Every note's outline at one moment, and which file (a note or an image)
/// each link points to.
///
/// An index is never edited. One read after another
/// ([`read`](Self::read)) shares with it whatever the change left as it
/// was, so indexing a large vault again costs little more than reading its
/// files.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Index {
    /// Every file a link can name, in path order. A file's place in this
    /// list is its number, which the rest of the index names it by.
    files: Vec<Indexed>,
    /// File numbers by whole path, lowercased.
    by_path: HashMap<String, Vec<usize>>,
    /// File numbers by file name (`plan.md`, `shot.png`), lowercased.
    by_name: HashMap<String, Vec<usize>>,
    /// For each file, by number, the links in other notes that point to it,
    /// by the linking note's path and then by place in it. Collected when
    /// the index is built, since listing backlinks would otherwise look at
    /// every link in the vault each time.
    linked_from: Vec<Vec<LinkPlace>>,
    /// The notes that carry each tag, by the tag's name lowercased, so
    /// listing the vault's tags reads no note.
    by_tag: BTreeMap<String, Tagged>,
    /// The numbers of the notes that hold a task not yet done, in path
    /// order, so listing the vault's open tasks looks at no other note.
    with_open_tasks: Vec<usize>,
}

/// A task not yet done, for a list of the vault's (D97).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenTask<'a> {
    /// The note it is in.
    pub note: &'a VaultPath,
    /// Its line in the note, from 0, as the editor numbers lines.
    pub line: usize,
    /// What its line holds after the checkbox, as written.
    pub text: &'a str,
}

/// The notes that carry one tag.
#[derive(Debug, PartialEq, Eq)]
struct Tagged {
    /// The tag's name as the first note that carries it writes it.
    written: String,
    /// The notes' numbers, in path order, each once.
    notes: Vec<usize>,
}

/// A tag some note of the vault carries, for a list of the vault's tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagInUse<'a> {
    /// The tag's name without the `#`, as the first note by path that
    /// carries it writes it.
    pub name: &'a str,
    /// How many notes carry it, or a tag nested in it.
    pub notes: usize,
}

/// `tag` after each tag it is nested in: `work`, then `work/urgent`. A
/// part that names nothing (a `/` at either end, or two in a row) gives
/// no tag.
fn with_parents(tag: &str) -> impl Iterator<Item = &str> {
    tag.match_indices('/')
        .map(|(end, _)| &tag[..end])
        .chain(std::iter::once(tag))
        .filter(|name| !name.is_empty() && !name.ends_with('/'))
}

/// One file as the index holds it.
#[derive(Debug, PartialEq, Eq)]
struct Indexed {
    /// Where the file is in the vault.
    path: VaultPath,
    /// What its text holds.
    contents: Arc<Contents>,
    /// The number of the file each of its links points to, by the link's
    /// position in the outline; `None` for a link to no file. It follows
    /// from the note's text and the vault's set of paths alone.
    targets: Arc<[Option<usize>]>,
}

/// What a file's text holds, which follows from the text alone: an image's
/// is empty.
#[derive(Debug, Default, PartialEq, Eq)]
struct Contents {
    /// The text on disk these were read from; `None` when the text did not
    /// come from disk or could not be read.
    fingerprint: Option<Fingerprint>,
    /// The note's headings, links and tags.
    outline: Outline,
    /// Each link's line, by the link's position in the outline, for showing
    /// a backlink without reading the note again.
    contexts: Vec<String>,
    /// The note's tasks not yet done (D97): each one's line, from 0, and
    /// its text.
    open_tasks: Vec<(usize, String)>,
}

impl Contents {
    /// Reads `text`, which is on disk as `fingerprint` says.
    fn of(text: &str, fingerprint: Option<Fingerprint>) -> Self {
        let outline = outline(text);
        let contexts = outline
            .links
            .iter()
            .map(|link| context(text, &link.range))
            .collect();
        // Tasks come in the note's order, so one walk down the text
        // counts each one's line.
        let (mut line, mut counted_to) = (0, 0);
        let open_tasks = outline
            .tasks
            .iter()
            .filter_map(|task| {
                let start = task.checkbox.start;
                line += text[counted_to..start].matches('\n').count();
                counted_to = start;
                (!task.is_done).then(|| (line, task.text.clone()))
            })
            .collect();
        Self {
            fingerprint,
            outline,
            contexts,
            open_tasks,
        }
    }
}

/// Where a link is: a note and the link's position in that note's outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LinkPlace {
    /// The number of the note the link is in.
    from: usize,
    /// The link's position in that note's outline.
    position: usize,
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
        let files = texts
            .into_iter()
            .map(|(path, text)| (path, Arc::new(Contents::of(text.as_ref(), None))))
            .collect();
        Self::built(files, &Self::default())
    }

    /// Reads every note `tree` lists from `vault` and indexes it, with every
    /// image it lists (D55). Run it off the UI thread: it reads the whole
    /// vault. A note that cannot be read (not UTF-8, or gone since the
    /// listing) is indexed with nothing in it, so links to it still resolve.
    /// Notes are read and their links resolved on all of the machine's cores.
    ///
    /// `previous` is the index read before, or an empty one. The result is
    /// what a first read gives; the previous index only saves work (D63): a
    /// note whose text on disk is the one it was read from is not parsed
    /// again, and when no file came, went or moved either, its links are not
    /// resolved again.
    #[must_use]
    pub fn read(vault: &Vault, tree: &Tree, previous: &Self) -> Self {
        let files: Vec<&Entry> = tree
            .entries()
            .iter()
            .filter(|entry| entry.kind != EntryKind::Folder)
            .collect();
        let contents = mapped(&files, |entry| match entry.kind {
            EntryKind::Note => vault.read(&entry.path).map_or_else(
                |_| Arc::default(),
                |note| previous.contents_of(&entry.path, &note.text, note.fingerprint),
            ),
            EntryKind::Image | EntryKind::Folder => Arc::default(),
        });
        let files = files
            .into_iter()
            .map(|entry| entry.path.clone())
            .zip(contents)
            .collect();
        Self::built(files, previous)
    }

    /// What the note at `path` holds, given its `text` as on disk now: this
    /// index's own record when it was read from the same text, a new one
    /// otherwise.
    fn contents_of(&self, path: &VaultPath, text: &str, fingerprint: Fingerprint) -> Arc<Contents> {
        self.number_of(path)
            .map(|number| &self.files[number].contents)
            .filter(|contents| contents.fingerprint == Some(fingerprint))
            .map_or_else(
                || Arc::new(Contents::of(text, Some(fingerprint))),
                Arc::clone,
            )
    }

    /// The index of `files`, each a path and what its text holds, sharing
    /// with `previous` the link targets of every note it holds unchanged
    /// when both list the same paths.
    fn built(files: BTreeMap<VaultPath, Arc<Contents>>, previous: &Self) -> Self {
        let mut index = Self::default();
        for (number, (path, contents)) in files.into_iter().enumerate() {
            let lower = path.as_str().to_lowercase();
            index
                .by_name
                .entry(last_part(&lower).to_owned())
                .or_default()
                .push(number);
            index.by_path.entry(lower).or_default().push(number);
            index.files.push(Indexed {
                path,
                contents,
                targets: Arc::default(),
            });
        }
        // Links are resolved once every file is known, since a file listed
        // later can change where an earlier note's link points. For the same
        // reason a note's targets are taken from `previous` only when the
        // two list the very same paths, which also gives every file the
        // number it had.
        let same_paths = index.files.len() == previous.files.len()
            && index
                .files
                .iter()
                .zip(&previous.files)
                .all(|(file, before)| file.path == before.path);
        let numbered: Vec<(usize, &Indexed)> = index.files.iter().enumerate().collect();
        let targets = mapped(&numbered, |&(number, file)| {
            previous
                .files
                .get(number)
                .filter(|before| same_paths && Arc::ptr_eq(&before.contents, &file.contents))
                .map_or_else(
                    || index.targets_of(file),
                    |before| Arc::clone(&before.targets),
                )
        });
        // Walking the notes in path order lists each file's backlinks in
        // that order.
        let mut linked_from = vec![Vec::new(); index.files.len()];
        for (from, targets) in targets.iter().enumerate() {
            for (position, to) in targets.iter().enumerate() {
                if let Some(to) = to.filter(|to| *to != from) {
                    linked_from[to].push(LinkPlace { from, position });
                }
            }
        }
        for (file, targets) in index.files.iter_mut().zip(targets) {
            file.targets = targets;
        }
        index.linked_from = linked_from;
        index.with_open_tasks = (0..index.files.len())
            .filter(|&number| !index.files[number].contents.open_tasks.is_empty())
            .collect();
        for (number, file) in index.files.iter().enumerate() {
            let tags = &file.contents.outline.tags;
            for name in tags.iter().flat_map(|tag| with_parents(tag)) {
                let tagged = index
                    .by_tag
                    .entry(name.to_lowercase())
                    .or_insert_with(|| Tagged {
                        written: name.to_owned(),
                        notes: Vec::new(),
                    });
                // Numbers come in order, so a note that names a tag twice
                // is the last one listed.
                if tagged.notes.last() != Some(&number) {
                    tagged.notes.push(number);
                }
            }
        }
        index
    }

    /// Every tag the vault's notes carry, by name whatever its letters'
    /// case, each with how many notes carry it. A nested tag counts for
    /// the tags it is nested in too: a note tagged `work/urgent` is one of
    /// `work`'s, as the vault search's tag filter reads it (D84).
    pub fn tags_in_use(&self) -> impl Iterator<Item = TagInUse<'_>> {
        self.by_tag.values().map(|tagged| TagInUse {
            name: &tagged.written,
            notes: tagged.notes.len(),
        })
    }

    /// Every task of the vault not yet done (D97), note after note in
    /// path order and in each note's own order. Only notes that hold one
    /// are looked at, so a caller that shows the first few stops early at
    /// little cost.
    pub fn open_tasks(&self) -> impl Iterator<Item = OpenTask<'_>> {
        self.with_open_tasks.iter().flat_map(|&number| {
            let file = &self.files[number];
            file.contents
                .open_tasks
                .iter()
                .map(|(line, text)| OpenTask {
                    note: &file.path,
                    line: *line,
                    text,
                })
        })
    }

    /// The notes that carry `tag` (its name without the `#`, letter case
    /// ignored) or a tag nested in it, in path order. None for a tag no
    /// note carries.
    #[must_use]
    pub fn notes_tagged(&self, tag: &str) -> Vec<&VaultPath> {
        self.by_tag
            .get(&tag.to_lowercase())
            .into_iter()
            .flat_map(|tagged| &tagged.notes)
            .map(|&number| &self.files[number].path)
            .collect()
    }

    /// The number of the file each link in `file` points to, resolved
    /// against the files this index lists.
    fn targets_of(&self, file: &Indexed) -> Arc<[Option<usize>]> {
        file.contents
            .outline
            .links
            .iter()
            .map(|link| self.resolved(&link.target, &file.path))
            .collect()
    }

    /// The number of the file at `path`, when the index lists it.
    fn number_of(&self, path: &VaultPath) -> Option<usize> {
        self.files.binary_search_by(|file| file.path.cmp(path)).ok()
    }

    /// The headings of `note`, in its order, for offering them where a
    /// link to one is written. None for an image and for a file the index
    /// does not hold.
    #[must_use]
    pub fn headings(&self, note: &VaultPath) -> &[Heading] {
        self.number_of(note)
            .and_then(|number| self.files.get(number))
            .map_or(&[], |file| file.contents.outline.headings.as_slice())
    }

    /// The tags `note` carries, for telling notes apart by tag: those its
    /// frontmatter names, then those written in its text, each without
    /// `#`, as written. None for an image and for a file the index does
    /// not hold.
    #[must_use]
    pub fn tags(&self, note: &VaultPath) -> &[String] {
        self.number_of(note)
            .and_then(|number| self.files.get(number))
            .map_or(&[], |file| file.contents.outline.tags.as_slice())
    }

    /// The other names `note`'s frontmatter gives it (D88), as written, for
    /// finding the note by one of them. None for an image and for a file
    /// the index does not hold.
    #[must_use]
    pub fn aliases(&self, note: &VaultPath) -> &[String] {
        self.number_of(note)
            .and_then(|number| self.files.get(number))
            .map_or(&[], |file| file.contents.outline.aliases.as_slice())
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
        self.resolved(target, from)
            .map(|number| &self.files[number].path)
    }

    /// [`resolve`](Self::resolve), giving the file's number.
    fn resolved(&self, target: &str, from: &VaultPath) -> Option<usize> {
        if target.is_empty() {
            return self.number_of(from);
        }
        let folder = from.parent();
        for exact in file_paths(folder.as_ref(), target)
            .into_iter()
            .chain(file_paths(None, target))
        {
            if let Some(found) = self.by_path.get(&exact.to_lowercase()) {
                return self.best(found.iter().copied(), &exact, folder.as_ref());
            }
        }
        file_suffixes(target).into_iter().find_map(|suffix| {
            let lower = suffix.to_lowercase();
            let matching = self
                .by_name
                .get(last_part(&lower))?
                .iter()
                .copied()
                .filter(|&number| {
                    ends_with_parts(&self.files[number].path.as_str().to_lowercase(), &lower)
                });
            self.best(matching, &suffix, folder.as_ref())
        })
    }

    /// The best of several files a target matches, by number: written in
    /// `written`'s letter case, then in `folder`, then the shortest, then
    /// the first by path (numbers are in path order).
    fn best(
        &self,
        candidates: impl IntoIterator<Item = usize>,
        written: &str,
        folder: Option<&VaultPath>,
    ) -> Option<usize> {
        candidates.into_iter().min_by_key(|&number| {
            let path = &self.files[number].path;
            (
                !ends_with_parts(path.as_str(), written),
                path.parent().as_ref() != folder,
                path.depth(),
                number,
            )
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
            let is_unique = same_name.iter().all(|&other| {
                let other = &self.files[other].path;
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
        self.number_of(note)
            .and_then(|number| self.linked_from.get(number))
            .into_iter()
            .flatten()
            .filter_map(|place| {
                let from = self.files.get(place.from)?;
                Some(Backlink {
                    from: &from.path,
                    link: from.contents.outline.links.get(place.position)?,
                    context: from.contents.contexts.get(place.position)?,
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

#[cfg(test)]
mod tests;
