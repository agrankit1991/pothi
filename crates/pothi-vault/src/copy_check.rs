// SPDX-License-Identifier: MIT OR Apache-2.0

//! Checking that a vault holds what a folder outside it holds (D74).
//!
//! After a folder's contents were brought into a vault, a [`CopyCheck`]
//! reads every note and image under the folder again and compares it with
//! the vault's file of the same path, byte for byte. Only a check that
//! found every one the same gives a [`CheckedFolder`], and only a
//! [`CheckedFolder`] moves the folder to the desktop's trash: nothing of
//! the originals is removed before their copies were read back.
//!
//! The check walks the folder as an import does (`import::kind_of`), so
//! what an import leaves out, hidden entries, links and other kinds of
//! file, is passed over here too; the import's report names those. The
//! work is one file or folder per [`CopyCheck::step`]. Nothing here writes
//! a log record, since a file's path in the folder is its path in the
//! vault.

use crate::import::{self, Taken};
use crate::{Vault, VaultError, VaultPath};
use std::fs;
use std::path::{Path, PathBuf};

/// How many differing files a report lists; the rest are only counted.
const LISTED_DIFFERING: usize = 100;

/// What a [`CopyCheck`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyCheckReport {
    /// How many notes and images are the same in the folder and the vault.
    pub same: usize,
    /// The first files that are not, each by its path from the folder, up
    /// to a fixed number of them: missing from the vault, different there,
    /// or unreadable in either place.
    pub differing: Vec<PathBuf>,
    /// How many files are not the same in all.
    pub differing_count: usize,
    /// The folder that was checked.
    folder: PathBuf,
}

impl CopyCheckReport {
    /// The folder as one whose every note and image the vault holds, when
    /// the check found no file that differs.
    #[must_use]
    pub fn checked_folder(&self) -> Option<CheckedFolder> {
        (self.differing_count == 0).then(|| CheckedFolder(self.folder.clone()))
    }

    fn differs(&mut self, from_folder: PathBuf) {
        self.differing_count += 1;
        if self.differing.len() < LISTED_DIFFERING {
            self.differing.push(from_folder);
        }
    }
}

/// A folder whose every note and image a vault was found to hold, byte for
/// byte, by a [`CopyCheck`]: the one thing that can send the folder to the
/// trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedFolder(PathBuf);

impl CheckedFolder {
    /// Where the folder is.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.0
    }

    /// Moves the folder, with all it holds, to the desktop's trash, from
    /// which its user can restore it. What it holds stays readable there
    /// until the trash is emptied.
    ///
    /// # Errors
    ///
    /// [`VaultError::Io`] when the folder is gone;
    /// [`VaultError::NotAFolder`] when a file or a link has taken its
    /// place; [`VaultError::Trash`] when the trash can't take it.
    pub fn move_to_trash(self) -> Result<(), VaultError> {
        let shown = self.0.display().to_string();
        let metadata = fs::symlink_metadata(&self.0).map_err(|source| VaultError::Io {
            path: shown.clone(),
            source,
        })?;
        if !metadata.is_dir() {
            return Err(VaultError::NotAFolder(shown));
        }
        trash::delete(&self.0).map_err(|error| VaultError::Trash {
            path: shown,
            reason: error.to_string(),
        })
    }
}

/// A file or folder still to compare.
#[derive(Debug)]
struct Pending {
    /// Where it is on disk.
    source: PathBuf,
    /// Its path starting at the folder checked.
    from_folder: PathBuf,
}

/// A check under way: the notes and images under a folder, each compared
/// with the vault's file of its path, one per [`step`](Self::step).
#[derive(Debug)]
pub struct CopyCheck {
    vault: Vault,
    /// What is still to compare; the last is next.
    pending: Vec<Pending>,
    report: CopyCheckReport,
}

impl CopyCheck {
    /// A check that `vault` holds, from its top level down, every note and
    /// image under `folder`.
    #[must_use]
    pub fn of(vault: Vault, folder: &Path) -> Self {
        let mut check = Self {
            vault,
            pending: Vec::new(),
            report: CopyCheckReport {
                same: 0,
                differing: Vec::new(),
                differing_count: 0,
                folder: folder.to_path_buf(),
            },
        };
        check.queue_entries(folder, Path::new(""));
        check
    }

    /// Compares the next file, or queues the next folder's entries.
    /// Returns whether there was one, so `false` says the check is done.
    pub fn step(&mut self) -> bool {
        let Some(next) = self.pending.pop() else {
            return false;
        };
        // A path the vault can't hold names nothing an import brought in.
        let Some(path) = next
            .from_folder
            .to_str()
            .and_then(|text| VaultPath::new(text).ok())
        else {
            return true;
        };
        if import::is_hidden(&path) {
            return true;
        }
        match import::kind_of(&next.source, &path) {
            Ok(Taken::Folder) => self.queue_entries(&next.source, &next.from_folder),
            Ok(Taken::File) => {
                let is_same = import::contents_of(&next.source)
                    .is_ok_and(|contents| self.vault.file_holds(&path, &contents));
                if is_same {
                    self.report.same += 1;
                } else {
                    self.report.differs(next.from_folder);
                }
            }
            Err(_) => {}
        }
        true
    }

    /// How many files were compared so far.
    #[must_use]
    pub fn compared(&self) -> usize {
        self.report.same + self.report.differing_count
    }

    /// What the check found, once it is done.
    #[must_use]
    pub fn into_report(self) -> CopyCheckReport {
        self.report
    }

    /// Queues the entries of the folder at `source`, which is `from_folder`
    /// from the folder checked. A folder that can't be read counts as one
    /// that differs: what it holds was not compared.
    fn queue_entries(&mut self, source: &Path, from_folder: &Path) {
        let Ok(entries) = fs::read_dir(source) else {
            self.report.differs(from_folder.to_path_buf());
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            self.pending.push(Pending {
                source: source.join(&name),
                from_folder: from_folder.join(&name),
            });
        }
    }
}

#[cfg(test)]
mod tests;
