// SPDX-License-Identifier: MIT OR Apache-2.0

//! Changes to the vault's files that the user asks for from the file tree:
//! values that a form makes, the session schedules, and the app carries out
//! on the vault off the UI thread.

use crate::note_template::TemplateValues;
use pothi_vault::{Vault, VaultError, VaultPath};

/// A change to the vault's files, asked for by the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileChange {
    /// Create an empty note, which then opens.
    CreateNote(VaultPath),
    /// Create a note that starts with a template's text (D94), in a
    /// folder made when it is missing; the note then opens. A note
    /// already there stays as it is and opens all the same.
    CreateFromTemplate {
        /// The note to create.
        note: VaultPath,
        /// The note whose text it starts with; without one, or when it
        /// can't be read, the note starts empty.
        template: Option<VaultPath>,
        /// What the template's placeholders stand for.
        values: TemplateValues,
    },
    /// Create an empty folder.
    CreateFolder(VaultPath),
    /// Rename a note or folder, which moves it when the new path lies in
    /// another folder.
    Rename {
        /// Where the entry is.
        from: VaultPath,
        /// Where it goes.
        to: VaultPath,
    },
    /// Move a note or folder to the desktop's trash.
    Trash(VaultPath),
}

impl FileChange {
    /// Makes the change on `vault`. It blocks on the disk, so the app runs it
    /// off the UI thread.
    ///
    /// # Errors
    ///
    /// The vault's failure, described for the user.
    pub(crate) fn run(&self, vault: &Vault) -> Result<(), String> {
        match self {
            Self::CreateNote(path) => vault.create_note(path).map(|_version| ()),
            Self::CreateFromTemplate {
                note,
                template,
                values,
            } => create_from_template(vault, note, template.as_ref(), values),
            Self::CreateFolder(path) => vault.create_folder(path),
            Self::Rename { from, to } => vault.rename(from, to),
            Self::Trash(path) => vault.move_to_trash(path),
        }
        .map_err(|error| error.to_string())
    }

    /// Whether the change moves files (notes, images, folders holding
    /// them), and so may turn links elsewhere (D54): a rename.
    pub(crate) fn moves_files(&self) -> bool {
        matches!(self, Self::Rename { .. })
    }

    /// Where `path` is once the change is made, for whatever refers to it
    /// (the open note, an open folder): somewhere new after a rename of it or
    /// of a folder above it, `None` once it went to the trash, and the same
    /// place otherwise.
    pub(crate) fn follow(&self, path: &VaultPath) -> Option<VaultPath> {
        match self {
            Self::Rename { from, to } => {
                Some(path.rebased(from, to).unwrap_or_else(|| path.clone()))
            }
            Self::Trash(trashed) if path.is_within(trashed) => None,
            Self::CreateNote(_)
            | Self::CreateFromTemplate { .. }
            | Self::CreateFolder(_)
            | Self::Trash(_) => Some(path.clone()),
        }
    }

    /// The note the change creates, which opens once it is made.
    pub(crate) fn created_note(&self) -> Option<&VaultPath> {
        match self {
            Self::CreateNote(note) | Self::CreateFromTemplate { note, .. } => Some(note),
            Self::CreateFolder(_) | Self::Rename { .. } | Self::Trash(_) => None,
        }
    }
}

/// Creates `note` holding `template`'s text with `values` filled in,
/// making the folders above it that are missing. A template that can't
/// be read gives an empty note, and a note already there stays as it
/// is: another program may have made it since the vault was listed.
fn create_from_template(
    vault: &Vault,
    note: &VaultPath,
    template: Option<&VaultPath>,
    values: &TemplateValues,
) -> Result<(), VaultError> {
    let mut folders: Vec<VaultPath> =
        std::iter::successors(note.parent(), VaultPath::parent).collect();
    folders.reverse();
    for folder in &folders {
        match vault.create_folder(folder) {
            Ok(()) | Err(VaultError::Exists(_)) => {}
            Err(error) => return Err(error),
        }
    }
    let text = template
        .and_then(|template| vault.read(template).ok())
        .map_or_else(String::new, |read| values.fill(&read.text));
    match vault.create_file(note, text.as_bytes()) {
        Ok(()) | Err(VaultError::Exists(_)) => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests;
