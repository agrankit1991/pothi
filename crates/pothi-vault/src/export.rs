// SPDX-License-Identifier: MIT OR Apache-2.0

//! Copying notes, images and folders out of a vault as plain files (D75).
//!
//! An [`Export`] writes what a vault lists, one note or image, a folder
//! with all under it, or the whole vault, as one new entry of a folder
//! outside the vault. It never replaces anything: the entry gets a name
//! nothing has there (`Plan 1.md` beside `Plan.md`), and every file is
//! made new. What leaves an encrypted vault is readable by every program
//! that reaches it, so files are made private to their owner (`0600`,
//! folders `0700`), and whoever drives the export tells the user.
//!
//! The vault is read and never changed. The work is one file or folder per
//! [`Export::step`], so its driver can show how far it is and stop between
//! two steps. Nothing here writes a log record: a note's name outside the
//! vault is its name inside it, which an encrypted vault keeps secret.

use crate::{EntryKind, Vault, VaultError, VaultPath};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// How many entries that were not written a report lists; the rest are
/// only counted.
const LISTED_NOT_WRITTEN: usize = 100;

/// The highest number tried for an export whose name is taken.
const LAST_NUMBER: u32 = 99;

/// An entry an export could not write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotWritten {
    /// Where it was to be written.
    pub place: PathBuf,
    /// Why it was not; the text says how reading or writing failed.
    pub reason: String,
}

/// What an export wrote and what it did not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportReport {
    /// How many notes were written.
    pub notes: usize,
    /// How many images were written.
    pub images: usize,
    /// How many folders were made.
    pub folders: usize,
    /// The first entries not written, up to a fixed number of them.
    pub not_written: Vec<NotWritten>,
    /// How many entries were not written in all.
    pub not_written_count: usize,
}

impl ExportReport {
    /// How many files and folders were written.
    #[must_use]
    pub fn written(&self) -> usize {
        self.notes + self.images + self.folders
    }

    fn fail(&mut self, place: PathBuf, reason: String) {
        self.not_written_count += 1;
        if self.not_written.len() < LISTED_NOT_WRITTEN {
            self.not_written.push(NotWritten { place, reason });
        }
    }
}

/// A file or folder still to write.
#[derive(Debug, Clone)]
struct Pending {
    /// Where it goes outside the vault.
    place: PathBuf,
    /// The note or image to copy there; `None` makes a folder.
    file: Option<(VaultPath, EntryKind)>,
}

/// An export under way: entries of a vault, written outside it one per
/// [`step`](Self::step). A clone is a second export of the same entries
/// to the same place.
#[derive(Debug, Clone)]
pub struct Export {
    vault: Vault,
    /// The new file or folder everything is written as or into.
    target: PathBuf,
    /// What is still to write; the last is next.
    pending: Vec<Pending>,
    report: ExportReport,
}

impl Export {
    /// An export of the entry at `what` in `vault`, a note, an image or a
    /// folder with all under it, or of the whole vault for `None`, as one
    /// new entry of the folder `into` outside the vault: under the entry's
    /// own name, or the vault folder's name with `-exported` for the whole
    /// vault, numbered when that name is taken. Nothing is written before
    /// the first [`step`](Self::step).
    ///
    /// # Errors
    ///
    /// [`VaultError::Io`] when `into` can't be read or the vault can't be
    /// listed; [`VaultError::NotAFolder`] when `into` is a file;
    /// [`VaultError::IntoItself`] when `into` lies inside the vault's
    /// folder, where an export would mix into the vault;
    /// [`VaultError::Deleted`] when the vault has nothing at `what`;
    /// [`VaultError::Exists`] when every name tried is taken.
    pub fn of(vault: Vault, what: Option<&VaultPath>, into: &Path) -> Result<Self, VaultError> {
        let shown = || into.display().to_string();
        let into = fs::canonicalize(into).map_err(|source| VaultError::Io {
            path: shown(),
            source,
        })?;
        if !into.is_dir() {
            return Err(VaultError::NotAFolder(shown()));
        }
        if into.starts_with(vault.folder()) {
            return Err(VaultError::IntoItself(shown()));
        }
        let tree = vault.scan()?;
        let name = what.map_or_else(
            || {
                let folder = vault.folder().file_name().unwrap_or_default();
                format!("{}-exported", folder.to_string_lossy())
            },
            |path| path.name().to_owned(),
        );
        let is_file = match what.map(|path| (path, tree.kind_of(path))) {
            Some((path, None)) => return Err(VaultError::Deleted(path.to_string())),
            Some((_, Some(kind))) => kind != EntryKind::Folder,
            None => false,
        };
        let target = free_name(&into, &name, is_file).ok_or(VaultError::Exists(name))?;
        let mut pending = Vec::new();
        for entry in tree.entries() {
            // The entry's path from what is exported: empty for the entry
            // itself, `None` for one outside it.
            let within = match what {
                None => Some(entry.path.as_str()),
                Some(what) if entry.path == *what => Some(""),
                Some(what) => entry
                    .path
                    .as_str()
                    .strip_prefix(what.as_str())
                    .and_then(|rest| rest.strip_prefix('/')),
            };
            let Some(within) = within else { continue };
            pending.push(Pending {
                place: if within.is_empty() {
                    target.clone()
                } else {
                    target.join(within)
                },
                file: (entry.kind != EntryKind::Folder).then(|| (entry.path.clone(), entry.kind)),
            });
        }
        if what.is_none() {
            pending.insert(
                0,
                Pending {
                    place: target.clone(),
                    file: None,
                },
            );
        }
        // A tree lists each folder before what it holds; the last pending
        // entry is next.
        pending.reverse();
        Ok(Self {
            vault,
            target,
            pending,
            report: ExportReport::default(),
        })
    }

    /// The new file or folder the export writes, for telling the user
    /// where their notes go.
    #[must_use]
    pub fn target(&self) -> &Path {
        &self.target
    }

    /// Writes the next file or makes the next folder. Returns whether
    /// there was one, so `false` says the export is done.
    pub fn step(&mut self) -> bool {
        let Some(next) = self.pending.pop() else {
            return false;
        };
        let Some((path, kind)) = &next.file else {
            match DirBuilder::new().mode(0o700).create(&next.place) {
                Ok(()) => self.report.folders += 1,
                Err(error) => {
                    // Without the folder everything is written into, there
                    // is nowhere to write the rest.
                    if next.place == self.target {
                        self.pending.clear();
                    }
                    self.report.fail(next.place, error.to_string());
                }
            }
            return true;
        };
        let written = self
            .vault
            .read_file(path)
            .map_err(|error| error.to_string())
            .and_then(|contents| {
                write_new(&next.place, &contents).map_err(|error| error.to_string())
            });
        match written {
            Ok(()) if *kind == EntryKind::Note => self.report.notes += 1,
            Ok(()) => self.report.images += 1,
            Err(reason) => self.report.fail(next.place, reason),
        }
        true
    }

    /// What the export has done so far.
    #[must_use]
    pub fn report(&self) -> &ExportReport {
        &self.report
    }

    /// What the export did, once its driver is done with it.
    #[must_use]
    pub fn into_report(self) -> ExportReport {
        self.report
    }
}

/// Makes the file at `place` with `contents`, private to its owner. It
/// fails when anything is there already, a link included, so nothing is
/// ever replaced or written through.
fn write_new(place: &Path, contents: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(place)?;
    file.write_all(contents)
}

/// The first of `name`, then `name` numbered from 1, that nothing in
/// `folder` has: `Plan 1.md` for the file `Plan.md`, `Projects 1` for a
/// folder. `None` when every name tried is taken.
fn free_name(folder: &Path, name: &str, is_file: bool) -> Option<PathBuf> {
    let numbered = |number: u32| match name.rsplit_once('.') {
        Some((stem, extension)) if is_file => format!("{stem} {number}.{extension}"),
        _ => format!("{name} {number}"),
    };
    std::iter::once(name.to_owned())
        .chain((1..=LAST_NUMBER).map(numbered))
        .map(|candidate| folder.join(candidate))
        .find(|candidate| fs::symlink_metadata(candidate).is_err())
}

#[cfg(test)]
mod tests;
