// SPDX-License-Identifier: MIT OR Apache-2.0

//! The forms behind Pothi's file dialogs: what the user fills in to create,
//! rename, move or trash a note or folder, checked as they type, and turned
//! into a [`FileChange`] once nothing stands in its way.

use crate::file_change::FileChange;
use pothi_vault::{Entry, EntryKind, Tree, VaultPath};
use std::iter;

/// What a form is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// A new note, named by the user.
    NewNote,
    /// A new folder, named by the user.
    NewFolder,
    /// A new name or folder for an existing note or folder.
    Rename(Entry),
    /// Moving a note or folder to the trash, once the user confirms.
    Trash(Entry),
}

/// Why a form can't be submitted yet, shown to the user as they type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    /// No name yet.
    Empty,
    /// The name holds `/`, which would make it a path.
    Slash,
    /// The name holds a control character, such as a pasted line break.
    Control,
    /// The name starts with `.`, which hides a file; the tree leaves hidden
    /// files out.
    Hidden,
    /// Something in the chosen folder already has the name.
    Taken,
    /// The entry already has this name and folder.
    Unchanged,
}

/// A file dialog's state: its purpose, the name as typed and the folder
/// chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileForm {
    purpose: Purpose,
    /// The name as typed, without the extension the form keeps
    /// ([`FileForm::kept_extension`]).
    name: String,
    /// The folder the entry goes in; `None` is the vault's top level.
    folder: Option<VaultPath>,
}

impl FileForm {
    /// A form for a new note in `folder`, named by the user.
    pub(crate) fn new_note(folder: Option<VaultPath>) -> Self {
        Self {
            purpose: Purpose::NewNote,
            name: String::new(),
            folder,
        }
    }

    /// A form for a new folder in `folder`, named by the user.
    pub(crate) fn new_folder(folder: Option<VaultPath>) -> Self {
        Self {
            purpose: Purpose::NewFolder,
            name: String::new(),
            folder,
        }
    }

    /// A form for renaming or moving `entry`, starting from its own name and
    /// folder.
    pub(crate) fn rename(entry: Entry) -> Self {
        let (name, folder) = (entry.path.name().to_owned(), entry.path.parent());
        Self::about(name, folder, Purpose::Rename(entry))
    }

    /// A form that asks the user to confirm moving `entry` to the trash.
    pub(crate) fn trash(entry: Entry) -> Self {
        let (name, folder) = (entry.path.name().to_owned(), entry.path.parent());
        Self::about(name, folder, Purpose::Trash(entry))
    }

    /// A form about an existing entry named `name` in `folder`, starting
    /// from the name without the extension the form keeps.
    fn about(name: String, folder: Option<VaultPath>, purpose: Purpose) -> Self {
        let mut form = Self {
            name: String::new(),
            folder,
            purpose,
        };
        form.name = match form.kept_extension() {
            Some(extension) => without_extension(&name, &extension).to_owned(),
            None => name,
        };
        form
    }

    /// What the form is for.
    pub(crate) fn purpose(&self) -> &Purpose {
        &self.purpose
    }

    /// The name as typed.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Takes in what the user typed.
    pub(crate) fn set_name(&mut self, name: String) {
        self.name = name;
    }

    /// Takes in the folder at `index` of [`Self::folder_choices`], as a
    /// dropdown reports the user's pick; an index past the end changes
    /// nothing.
    pub(crate) fn choose_folder(&mut self, tree: &Tree, index: usize) {
        if let Some(folder) = self.folder_choices(tree).into_iter().nth(index) {
            self.folder = folder;
        }
    }

    /// Where the chosen folder sits in [`Self::folder_choices`], for the
    /// dropdown to show it picked; `None` once that folder left the tree.
    pub(crate) fn folder_index(&self, tree: &Tree) -> Option<usize> {
        self.folder_choices(tree)
            .iter()
            .position(|folder| folder.as_ref() == self.folder.as_ref())
    }

    /// The extension the entry's name keeps whatever is typed: `md` for a
    /// note, an image's own (D55), none for a folder. A typed name that
    /// already ends with it does not get it twice.
    pub(crate) fn kept_extension(&self) -> Option<String> {
        match &self.purpose {
            Purpose::NewNote => Some("md".to_owned()),
            Purpose::NewFolder => None,
            Purpose::Rename(entry) | Purpose::Trash(entry) => match entry.kind {
                EntryKind::Note => Some("md".to_owned()),
                EntryKind::Image => entry.path.extension().map(str::to_owned),
                EntryKind::Folder => None,
            },
        }
    }

    /// Why the form can't be submitted against the vault's `tree`, if
    /// anything stands in the way.
    pub(crate) fn problem(&self, tree: &Tree) -> Option<Problem> {
        match (self.target(), &self.purpose) {
            (Err(problem), _) => Some(problem),
            (Ok(_), Purpose::Trash(_)) => None,
            (Ok(target), Purpose::Rename(entry)) if target == entry.path => {
                Some(Problem::Unchanged)
            }
            (Ok(target), _) if tree.kind_of(&target).is_some() => Some(Problem::Taken),
            (Ok(_), _) => None,
        }
    }

    /// The change the form asks for, once nothing stands in its way.
    pub(crate) fn change(&self, tree: &Tree) -> Option<FileChange> {
        if self.problem(tree).is_some() {
            return None;
        }
        let target = self.target().ok()?;
        Some(match &self.purpose {
            Purpose::NewNote => FileChange::CreateNote(target),
            Purpose::NewFolder => FileChange::CreateFolder(target),
            Purpose::Rename(entry) => FileChange::Rename {
                from: entry.path.clone(),
                to: target,
            },
            Purpose::Trash(entry) => FileChange::Trash(entry.path.clone()),
        })
    }

    /// The folders the entry can go in, the vault's top level (`None`)
    /// first, then every folder in tree order. A folder being moved can't go
    /// inside itself, so it and the folders within it are left out.
    pub(crate) fn folder_choices(&self, tree: &Tree) -> Vec<Option<VaultPath>> {
        let moving = match &self.purpose {
            Purpose::Rename(entry) if entry.kind == EntryKind::Folder => Some(&entry.path),
            _ => None,
        };
        folder_choices(tree, moving)
    }

    /// The path the entry would have, or why the name can't be used. The
    /// kept extension is added once: a typed `plan.md` stays `plan.md`.
    fn target(&self) -> Result<VaultPath, Problem> {
        if let Purpose::Trash(entry) = &self.purpose {
            return Ok(entry.path.clone());
        }
        let name = self.name.trim();
        let problem = if name.is_empty() {
            Some(Problem::Empty)
        } else if name.contains('/') {
            Some(Problem::Slash)
        } else if name.chars().any(char::is_control) {
            Some(Problem::Control)
        } else if name.starts_with('.') {
            Some(Problem::Hidden)
        } else {
            None
        };
        if let Some(problem) = problem {
            return Err(problem);
        }
        let file_name = match self.kept_extension() {
            Some(extension) => format!("{}.{extension}", without_extension(name, &extension)),
            None => name.to_owned(),
        };
        // The checks above leave nothing `VaultPath` refuses: no `/`, no NUL
        // (a control character), and no `.` or `..` (a leading dot).
        match &self.folder {
            Some(folder) => folder.join(&file_name),
            None => VaultPath::new(&file_name),
        }
        .map_err(|_| Problem::Control)
    }
}

/// The folders of `tree` an entry can go in, for a dropdown: the vault's top
/// level (`None`) first, then every folder in tree order. With `moving`, a
/// folder on its way to another place, that folder and the folders within
/// it are left out, since a folder can't go inside itself.
pub(crate) fn folder_choices(tree: &Tree, moving: Option<&VaultPath>) -> Vec<Option<VaultPath>> {
    let folders = tree.entries().iter().filter(|entry| {
        entry.kind == EntryKind::Folder && !moving.is_some_and(|moved| entry.path.is_within(moved))
    });
    iter::once(None)
        .chain(folders.map(|entry| Some(entry.path.clone())))
        .collect()
}

/// The folder a new note or folder made from `entry`'s menu goes in: the
/// folder itself, or the folder holding the note or image.
pub(crate) fn folder_for_new(entry: &Entry) -> Option<VaultPath> {
    match entry.kind {
        EntryKind::Folder => Some(entry.path.clone()),
        EntryKind::Note | EntryKind::Image => entry.path.parent(),
    }
}

/// `name` without a trailing `.` and `extension` in any letter case, so a
/// typed extension is not doubled.
fn without_extension<'a>(name: &'a str, extension: &str) -> &'a str {
    let split = name.len().saturating_sub(extension.len() + 1);
    match name.split_at_checked(split) {
        Some((stem, end))
            if !stem.is_empty()
                && end.starts_with('.')
                && end[1..].eq_ignore_ascii_case(extension) =>
        {
            stem
        }
        _ => name,
    }
}

#[cfg(test)]
mod tests;
