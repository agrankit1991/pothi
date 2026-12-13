// SPDX-License-Identifier: MIT OR Apache-2.0

//! Changes to the vault's files that the user asks for from the file tree:
//! values that a form makes, the session schedules, and the app carries out
//! on the vault off the UI thread.

use pothi_vault::{Vault, VaultPath};

/// A change to the vault's files, asked for by the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileChange {
    /// Create an empty note, which then opens.
    CreateNote(VaultPath),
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
            Self::CreateNote(_) | Self::CreateFolder(_) | Self::Trash(_) => Some(path.clone()),
        }
    }
}

#[cfg(test)]
mod tests;
