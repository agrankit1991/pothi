// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where going to a note by name leads, from a followed link or a name typed
//! in the quick switcher: the note it names, or the note to create when it
//! names none yet, so links and names can be written before their notes;
//! and the heading of a note a link leads to when it names one (D80).

use crate::note_spot::{NoteSpot, SpotInNote};
use pothi_index::Index;
use pothi_markdown::{Link, LinkForm};
use pothi_vault::{EntryKind, Tree, VaultPath};

/// What going to a note by name opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Destination {
    /// An existing note.
    Note(VaultPath),
    /// A note that does not exist yet, for the user to confirm before it is
    /// created: its name, and the folder it would go in (`None` is the
    /// vault's top).
    NewNote {
        /// The folder, one the tree lists.
        folder: Option<VaultPath>,
        /// The name, without `.md`.
        name: String,
    },
}

/// Where following `link`, written in the note `from`, leads; `None` for a
/// link within `from` itself, for embeds, and for a link to an image, which
/// shows only where a note embeds it (D55).
///
/// A link that resolves (D32) leads to its note; one that does not leads to
/// the [`new_note`] it names, placed from `from`'s folder.
pub(crate) fn destination(
    link: &Link,
    from: &VaultPath,
    index: &Index,
    tree: &Tree,
) -> Option<Destination> {
    if link.target.is_empty() || link.form == LinkForm::Embed {
        return None;
    }
    if let Some(file) = index.resolve(&link.target, from) {
        return (file != from && file.is_note()).then(|| Destination::Note(file.clone()));
    }
    new_note(&link.target, from.parent(), tree)
}

/// The spot following `link`, written in the note `from`, leads to when
/// the link names a heading (D80): the heading in the note the link
/// resolves to, or in `from` itself for a link without a note
/// (`[[#Heading]]`). `None` for a link that names no heading, for an
/// embed, and for a link whose note does not exist, which
/// [`destination`] leads to the note to create.
pub(crate) fn heading_spot(link: &Link, from: &VaultPath, index: &Index) -> Option<SpotInNote> {
    if link.form == LinkForm::Embed {
        return None;
    }
    let spot = link.heading.as_deref().and_then(NoteSpot::of_link)?;
    let note = if link.target.is_empty() {
        from
    } else {
        index
            .resolve(&link.target, from)
            .filter(|file| file.is_note())?
    };
    Some(SpotInNote {
        note: note.clone(),
        spot,
    })
}

/// The note to create for `target`, a name that may have folders before it,
/// when no note has that name: named by the target's last part (`.md` cut),
/// in the target's folder read from `here`, else from the vault's top,
/// whichever the tree lists first; when neither exists, in `here` itself
/// (`None` is the vault's top). `None` when the target names no note.
pub(crate) fn new_note(target: &str, here: Option<VaultPath>, tree: &Tree) -> Option<Destination> {
    let (folders, name) = match target.rsplit_once('/') {
        Some((folders, name)) => (Some(folders), name),
        None => (None, target),
    };
    let name = without_md(name.trim());
    if name.is_empty() {
        return None;
    }
    let folder = folders
        .and_then(|folders| {
            [
                folder_from(here.as_ref(), folders),
                folder_from(None, folders),
            ]
            .into_iter()
            .flatten()
            .find(|folder| tree.kind_of(folder) == Some(EntryKind::Folder))
        })
        .or(here);
    Some(Destination::NewNote {
        folder,
        name: name.to_owned(),
    })
}

/// `folders` (`/`-separated, `.` and `..` allowed) read from `start` (`None`
/// is the vault's top); `None` when it climbs above the vault, names the top
/// itself, or holds a part a vault path cannot.
fn folder_from(start: Option<&VaultPath>, folders: &str) -> Option<VaultPath> {
    let mut parts: Vec<&str> =
        start.map_or_else(Vec::new, |start| start.as_str().split('/').collect());
    for part in folders.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    VaultPath::new(&parts.join("/")).ok()
}

/// `name` without a final `.md`, in any letter case: a note's name, or its
/// path as the quick switcher matches it.
pub(crate) fn without_md(name: &str) -> &str {
    let cut = name.len().saturating_sub(3);
    match name.get(cut..) {
        Some(extension) if extension.eq_ignore_ascii_case(".md") => &name[..cut],
        _ => name,
    }
}

#[cfg(test)]
mod tests;
