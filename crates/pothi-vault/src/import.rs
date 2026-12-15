// SPDX-License-Identifier: MIT OR Apache-2.0

//! Bringing notes, images and folders from outside into a vault (D66).
//!
//! An [`Import`] copies: what it reads stays where it is, untouched. It
//! brings in what a vault lists, notes and images, and folders with all
//! they hold, each folder under its own name with its structure kept. It
//! never replaces anything in the vault: a file whose name is taken in its
//! folder is a [`Clash`], reported for its user to decide on, and
//! [`Import::beside`] then brings in the ones to keep under a numbered
//! name. Everything else it passes over is a [`LeftOut`] with its reason.
//!
//! The work is done one file or folder per [`Import::step`], so whoever
//! drives it can show how far it is and stop between two steps. Nothing
//! here writes a log record: a file's name outside the vault is its name
//! inside it, which an encrypted vault keeps secret.

use crate::{MAX_IMAGE_BYTES, Vault, VaultError, VaultPath};
use rustix::fs::{Mode, OFlags};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// How many left-out entries a report lists; the rest are only counted, so
/// a folder full of other files costs a bounded report.
const LISTED_LEFT_OUT: usize = 100;

/// The highest number tried for a file kept beside one of its name.
const LAST_NUMBER: u32 = 99;

/// A file an import did not bring in because the vault already has an
/// entry of its name in that folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash {
    /// The file outside the vault, with links resolved.
    pub source: PathBuf,
    /// Its path starting at the file or folder its user chose, such as
    /// `trip-notes/photos/lake.png`: the short name a report gives it.
    pub from_chosen: PathBuf,
    /// Where in the vault it was to go.
    pub path: VaultPath,
}

/// A file or folder an import passed over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    /// Where it is outside the vault.
    pub source: PathBuf,
    /// Its path starting at the file or folder its user chose, such as
    /// `trip-notes/tickets.pdf`: the short name a report gives it.
    pub from_chosen: PathBuf,
    /// Why it was passed over.
    pub reason: LeftOutReason,
}

/// Why an import passed over a file or folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftOutReason {
    /// Its name starts with a dot, which no vault lists.
    Hidden,
    /// It is a symbolic link found inside a folder; those are never
    /// followed.
    Link,
    /// It is neither a note, an image nor a folder.
    Unsupported,
    /// It is larger than the largest file a vault reads
    /// ([`MAX_IMAGE_BYTES`]).
    TooLarge,
    /// Its name is not text a vault path can hold.
    BadName,
    /// It lies inside the vault's own folder, or holds it.
    InsideVault,
    /// A folder whose name a file has in the vault, or a file to keep
    /// beside another when every numbered name is taken too.
    NameTaken,
    /// Reading it or writing its copy failed; the text says how.
    Failed(String),
}

/// What an import brought in and what it did not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// How many notes were brought in.
    pub notes: usize,
    /// How many images were brought in.
    pub images: usize,
    /// How many folders were created.
    pub folders: usize,
    /// The files whose name is taken, in the order they were met.
    pub clashes: Vec<Clash>,
    /// The first entries passed over, up to a fixed number of them.
    pub left_out: Vec<LeftOut>,
    /// How many entries were passed over in all.
    pub left_out_count: usize,
}

impl ImportReport {
    /// How many files and folders were brought in or created.
    #[must_use]
    pub fn brought_in(&self) -> usize {
        self.notes + self.images + self.folders
    }

    /// Adds what a later import of the same files did, such as the one
    /// that keeps clashing files under numbered names.
    pub fn absorb(&mut self, later: Self) {
        self.notes += later.notes;
        self.images += later.images;
        self.folders += later.folders;
        self.clashes.extend(later.clashes);
        self.left_out_count += later.left_out_count - later.left_out.len();
        for entry in later.left_out {
            self.leave_out(entry);
        }
    }

    fn leave_out(&mut self, entry: LeftOut) {
        self.left_out_count += 1;
        if self.left_out.len() < LISTED_LEFT_OUT {
            self.left_out.push(entry);
        }
    }
}

/// What an import does with a file whose name is taken in its folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnClash {
    /// Leaves it out and reports it as a [`Clash`].
    Report,
    /// Brings it in under the first free numbered name.
    Number,
}

/// A file or folder still to bring in.
#[derive(Debug)]
struct Pending {
    /// Where it is outside the vault.
    source: PathBuf,
    /// Its path starting at the file or folder its user chose.
    from_chosen: PathBuf,
    /// Where in the vault it goes.
    to: VaultPath,
    /// Whether its user named it: a link they named is followed to what
    /// it names, a link found inside a folder never is.
    is_chosen: bool,
}

/// An import under way: files and folders from outside a vault, copied in
/// one per [`step`](Self::step).
#[derive(Debug)]
pub struct Import {
    vault: Vault,
    on_clash: OnClash,
    /// What is still to bring in; the last is next.
    pending: Vec<Pending>,
    report: ImportReport,
}

impl Import {
    /// An import of `sources`, files and folders outside `vault`, into its
    /// folder `into`, or its top level for `None`. A file whose name is
    /// taken there is left out and reported as a [`Clash`].
    #[must_use]
    pub fn of(vault: Vault, sources: Vec<PathBuf>, into: Option<&VaultPath>) -> Self {
        let mut import = Self {
            vault,
            on_clash: OnClash::Report,
            pending: Vec::new(),
            report: ImportReport::default(),
        };
        // The last pending entry is next, so the first source goes in last.
        for source in sources.into_iter().rev() {
            // A source with no name of its own, such as `/`, is known by
            // its whole path.
            let from_chosen = source
                .file_name()
                .map_or_else(|| source.clone(), PathBuf::from);
            match source.file_name().and_then(|name| child(into, name)) {
                Some(to) => import.pending.push(Pending {
                    source,
                    from_chosen,
                    to,
                    is_chosen: true,
                }),
                None => import.report.leave_out(LeftOut {
                    source,
                    from_chosen,
                    reason: LeftOutReason::BadName,
                }),
            }
        }
        import
    }

    /// An import of everything the folder `folder` holds into the top
    /// level of `vault`, so the vault comes to hold what the folder holds,
    /// under the same paths (D74). A file whose name is taken is a
    /// [`Clash`]. A folder that can't be read is the one entry left out.
    #[must_use]
    pub fn contents(vault: Vault, folder: &Path) -> Self {
        let mut import = Self {
            vault,
            on_clash: OnClash::Report,
            pending: Vec::new(),
            report: ImportReport::default(),
        };
        if let Err(reason) = import.queue_entries(folder, Path::new(""), None) {
            import.report.leave_out(LeftOut {
                source: folder.to_path_buf(),
                from_chosen: folder.to_path_buf(),
                reason,
            });
        }
        import
    }

    /// An import of the files of `clashes` beside the entries that have
    /// their names: each comes in under the first free numbered name, such
    /// as `Plan 1.md` beside `Plan.md`, or under its own name when that
    /// has become free.
    #[must_use]
    pub fn beside(vault: Vault, clashes: Vec<Clash>) -> Self {
        Self {
            vault,
            on_clash: OnClash::Number,
            pending: clashes
                .into_iter()
                .rev()
                .map(|clash| Pending {
                    source: clash.source,
                    from_chosen: clash.from_chosen,
                    to: clash.path,
                    is_chosen: false,
                })
                .collect(),
            report: ImportReport::default(),
        }
    }

    /// Brings in the next file or folder; a folder's own entries wait for
    /// later steps. Returns whether there was one, so `false` says the
    /// import is done.
    pub fn step(&mut self) -> bool {
        let Some(next) = self.pending.pop() else {
            return false;
        };
        if let Err(reason) = self.bring(&next) {
            self.report.leave_out(LeftOut {
                source: next.source,
                from_chosen: next.from_chosen,
                reason,
            });
        }
        true
    }

    /// What the import has done so far.
    #[must_use]
    pub fn report(&self) -> &ImportReport {
        &self.report
    }

    /// What the import did, once its driver is done with it.
    #[must_use]
    pub fn into_report(self) -> ImportReport {
        self.report
    }

    /// Brings in the file or folder of `next`, or says why not.
    fn bring(&mut self, next: &Pending) -> Result<(), LeftOutReason> {
        if is_hidden(&next.to) {
            return Err(LeftOutReason::Hidden);
        }
        let source = if next.is_chosen {
            fs::canonicalize(&next.source).map_err(|error| failed(&error))?
        } else {
            next.source.clone()
        };
        let taken = kind_of(&source, &next.to)?;
        // A vault copied into itself would never end.
        let vault = self.vault.folder();
        if source.starts_with(vault) || vault.starts_with(&source) {
            return Err(LeftOutReason::InsideVault);
        }
        match taken {
            Taken::Folder => self.bring_folder(&source, next),
            Taken::File => self.bring_file(source, next),
        }
    }

    /// Makes the folder `folder` goes to, or takes the one already there,
    /// and queues the entries of `source`, where the folder is on disk, to
    /// go into it.
    fn bring_folder(&mut self, source: &Path, folder: &Pending) -> Result<(), LeftOutReason> {
        let to = &folder.to;
        match self.vault.create_folder(to) {
            Ok(()) => self.report.folders += 1,
            Err(VaultError::Exists(_)) if self.is_folder(to) => {}
            Err(VaultError::Exists(_)) => return Err(LeftOutReason::NameTaken),
            Err(error) => return Err(failed(&error)),
        }
        self.queue_entries(source, &folder.from_chosen, Some(to))
    }

    /// Queues the entries of the folder at `source` on disk, which is
    /// `from_chosen` from what its user chose, to go into the vault folder
    /// `into`, or the vault's top level for `None`.
    fn queue_entries(
        &mut self,
        source: &Path,
        from_chosen: &Path,
        into: Option<&VaultPath>,
    ) -> Result<(), LeftOutReason> {
        let mut names: Vec<_> = fs::read_dir(source)
            .map_err(|error| failed(&error))?
            .flatten()
            .map(|entry| entry.file_name())
            .collect();
        // Pending entries are taken from the end, so they are met by name.
        names.sort();
        for name in names.into_iter().rev() {
            let entry = source.join(&name);
            let from_chosen = from_chosen.join(&name);
            match child(into, &name) {
                Some(to) => self.pending.push(Pending {
                    source: entry,
                    from_chosen,
                    to,
                    is_chosen: false,
                }),
                None => self.report.leave_out(LeftOut {
                    source: entry,
                    from_chosen,
                    reason: LeftOutReason::BadName,
                }),
            }
        }
        Ok(())
    }

    /// Copies the note or image at `source`, where `file` is on disk, to
    /// where `file` goes, or to a numbered name beside it, or reports the
    /// clash.
    fn bring_file(&mut self, source: PathBuf, file: &Pending) -> Result<(), LeftOutReason> {
        let to = &file.to;
        // The name is settled before the file is read, so an import run
        // again over the same files reads none of them.
        let path = match self.on_clash {
            OnClash::Report if self.is_taken(to) => {
                self.report.clashes.push(Clash {
                    source,
                    from_chosen: file.from_chosen.clone(),
                    path: to.clone(),
                });
                return Ok(());
            }
            OnClash::Report => to.clone(),
            OnClash::Number => self.free_beside(to)?,
        };
        let contents = contents_of(&source)?;
        self.vault
            .create_file(&path, &contents)
            .map_err(|error| failed(&error))?;
        if path.is_note() {
            self.report.notes += 1;
        } else {
            self.report.images += 1;
        }
        Ok(())
    }

    /// `path` when the vault has nothing there, or the first numbered name
    /// beside it that is free.
    fn free_beside(&self, path: &VaultPath) -> Result<VaultPath, LeftOutReason> {
        if !self.is_taken(path) {
            return Ok(path.clone());
        }
        (1..=LAST_NUMBER)
            .filter_map(|number| numbered(path, number))
            .find(|candidate| !self.is_taken(candidate))
            .ok_or(LeftOutReason::NameTaken)
    }

    /// Whether the vault has a folder at `path`.
    fn is_folder(&self, path: &VaultPath) -> bool {
        self.vault
            .disk_path(path)
            .and_then(|place| fs::symlink_metadata(place).ok())
            .is_some_and(|metadata| metadata.is_dir())
    }

    /// Whether the vault has anything at `path`.
    fn is_taken(&self, path: &VaultPath) -> bool {
        self.vault
            .disk_path(path)
            .is_some_and(|place| fs::symlink_metadata(place).is_ok())
    }
}

/// How an import takes an entry it does not leave out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Taken {
    /// As a folder, whose entries are taken one by one.
    Folder,
    /// As a note or an image, copied.
    File,
}

/// Whether `path` names an entry no vault lists, by the dot its name
/// starts with.
pub(crate) fn is_hidden(path: &VaultPath) -> bool {
    path.name().starts_with('.')
}

/// How an import takes the entry at `source` on disk that goes to `to` in
/// the vault, or why it leaves it out: a link is never followed, and of
/// files only notes and images come in.
pub(crate) fn kind_of(source: &Path, to: &VaultPath) -> Result<Taken, LeftOutReason> {
    let metadata = fs::symlink_metadata(source).map_err(|error| failed(&error))?;
    if metadata.is_symlink() {
        Err(LeftOutReason::Link)
    } else if metadata.is_dir() {
        Ok(Taken::Folder)
    } else if metadata.is_file() && (to.is_note() || to.is_image()) {
        Ok(Taken::File)
    } else {
        Err(LeftOutReason::Unsupported)
    }
}

/// The path of the entry called `name` in the vault folder `into`, or at
/// the top level for `None`; `None` when the name is not text a vault
/// path can hold.
fn child(into: Option<&VaultPath>, name: &OsStr) -> Option<VaultPath> {
    let name = name.to_str()?;
    match into {
        Some(folder) => folder.join(name).ok(),
        None => VaultPath::new(name).ok(),
    }
}

/// `path` with `number` before its extension: `Plan 1.md` for `Plan.md`.
fn numbered(path: &VaultPath, number: u32) -> Option<VaultPath> {
    let (stem, extension) = path.name().rsplit_once('.')?;
    child(
        path.parent().as_ref(),
        OsStr::new(&format!("{stem} {number}.{extension}")),
    )
}

/// What the file at `source` holds, when it is within the size of any file
/// a vault reads. It is opened as itself, never through a link put in its
/// place, and without waiting should it have become a pipe.
pub(crate) fn contents_of(source: &Path) -> Result<Vec<u8>, LeftOutReason> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = rustix::fs::open(source, flags, Mode::empty())
        .map(File::from)
        .map_err(|error| failed(&error))?;
    let mut contents = Vec::new();
    file.take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut contents)
        .map_err(|error| failed(&error))?;
    if contents.len() as u64 > MAX_IMAGE_BYTES {
        return Err(LeftOutReason::TooLarge);
    }
    Ok(contents)
}

/// A failure to read a source or write its copy, as the reason it is left
/// out.
fn failed(error: &dyn std::error::Error) -> LeftOutReason {
    LeftOutReason::Failed(error.to_string())
}

#[cfg(test)]
mod tests;
