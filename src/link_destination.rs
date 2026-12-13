// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where following a link leads: the note it points to, or the note to
//! create when it points to none yet, so links can be written before the
//! notes they name.

use pothi_index::Index;
use pothi_markdown::{Link, LinkForm};
use pothi_vault::{EntryKind, Tree, VaultPath};

/// What following a link opens.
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
/// link within `from` itself and for embeds.
///
/// A link that resolves (D32) leads to its note. One that does not leads to
/// a new note named by the target's last part. Its folder is the target's
/// folder read from `from`'s folder, else from the vault's top, whichever
/// the tree lists first; when neither exists, `from`'s own folder.
pub(crate) fn destination(
    link: &Link,
    from: &VaultPath,
    index: &Index,
    tree: &Tree,
) -> Option<Destination> {
    if link.target.is_empty() || link.form == LinkForm::Embed {
        return None;
    }
    if let Some(note) = index.resolve(&link.target, from) {
        return (note != from).then(|| Destination::Note(note.clone()));
    }
    let (folders, name) = match link.target.rsplit_once('/') {
        Some((folders, name)) => (Some(folders), name),
        None => (None, link.target.as_str()),
    };
    let name = without_md(name.trim());
    if name.is_empty() {
        return None;
    }
    let here = from.parent();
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

/// `name` without a final `.md`, in any letter case.
fn without_md(name: &str) -> &str {
    let cut = name.len().saturating_sub(3);
    match name.get(cut..) {
        Some(extension) if extension.eq_ignore_ascii_case(".md") => &name[..cut],
        _ => name,
    }
}

#[cfg(test)]
mod tests;
