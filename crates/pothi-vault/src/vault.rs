// SPDX-License-Identifier: MIT OR Apache-2.0

//! The vault on disk: listing its notes, reading them, writing them without
//! ever leaving a note half-written or overwriting another program's changes
//! unasked, and creating, renaming and trashing notes and folders without
//! ever replacing or destroying one.

use crate::{Entry, EntryKind, Tree, VaultError, VaultPath};
use rustix::fs::{CWD, RenameFlags};
use rustix::io::Errno;
use std::fs::{self, File, OpenOptions};
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// The largest image Pothi reads (D55), 64 MiB: far above a phone photo or a
/// screenshot, while a stray huge file costs a bounded read.
pub const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;

/// A folder of markdown notes that Pothi works in.
///
/// Every path it takes is a [`VaultPath`], and every file it reads or writes
/// is checked to lie inside the folder after symbolic links are resolved.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Vault {
    /// The vault folder, canonical: absolute, with links resolved.
    root: PathBuf,
}

/// A fingerprint of a note's bytes as read or written, to tell later whether
/// the note on disk is still the same.
///
/// Fingerprints compare only within one run of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint {
    length: usize,
    hash: u64,
}

impl Fingerprint {
    /// The fingerprint of `bytes` as they are on disk.
    pub(crate) fn of(bytes: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        hasher.write(bytes);
        Self {
            length: bytes.len(),
            hash: hasher.finish(),
        }
    }
}

/// A note's text, with the fingerprint to hand back when saving it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The note's markdown.
    pub text: String,
    /// What the note on disk was when read.
    pub fingerprint: Fingerprint,
}

impl Vault {
    /// Opens `folder` as a vault.
    ///
    /// # Errors
    ///
    /// [`VaultError::Io`] when the folder can't be resolved (it is missing,
    /// say), and [`VaultError::NotAFolder`] when it is a file.
    pub fn open(folder: &Path) -> Result<Self, VaultError> {
        let shown = folder.display().to_string();
        let root = fs::canonicalize(folder).map_err(|source| VaultError::io(&shown, source))?;
        if root.is_dir() {
            Ok(Self { root })
        } else {
            Err(VaultError::NotAFolder(shown))
        }
    }

    /// The vault folder: absolute, with links resolved.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The vault path of `file`, a path on disk, when it lies inside the
    /// vault; for opening a note named on the command line.
    #[must_use]
    pub fn locate(&self, file: &Path) -> Option<VaultPath> {
        let real = fs::canonicalize(file).ok()?;
        let relative = real.strip_prefix(&self.root).ok()?;
        let parts: Option<Vec<&str>> = relative.iter().map(|part| part.to_str()).collect();
        VaultPath::new(&parts?.join("/")).ok()
    }

    /// Lists the vault's folders and markdown notes.
    ///
    /// Hidden entries (names starting with `.`, such as `.git` or
    /// `.obsidian`), symbolic links, names that are not UTF-8 and other kinds
    /// of file are left out. A subfolder that can't be read is left out with
    /// its contents.
    ///
    /// # Errors
    ///
    /// [`VaultError::Io`] when the vault folder itself can't be read.
    pub fn scan(&self) -> Result<Tree, VaultError> {
        let mut entries = Vec::new();
        // Folders wait as paths, not open handles: each is read to the end
        // before the next opens, so a vault with thousands of folders never
        // runs into the limit on open files.
        let mut pending = vec![(self.root.clone(), None::<VaultPath>)];
        while let Some((directory, folder)) = pending.pop() {
            let listing = match fs::read_dir(&directory) {
                Ok(listing) => listing,
                Err(source) if folder.is_none() => {
                    return Err(VaultError::io(self.root.display().to_string(), source));
                }
                Err(_) => continue,
            };
            for item in listing.flatten() {
                let Some(path) = entry_path(&item, folder.as_ref()) else {
                    continue;
                };
                let Ok(file_type) = item.file_type() else {
                    continue;
                };
                if file_type.is_dir() {
                    pending.push((item.path(), Some(path.clone())));
                    entries.push(Entry {
                        path,
                        kind: EntryKind::Folder,
                    });
                } else if file_type.is_file() && path.is_note() {
                    entries.push(Entry {
                        path,
                        kind: EntryKind::Note,
                    });
                } else if file_type.is_file() && path.is_image() {
                    entries.push(Entry {
                        path,
                        kind: EntryKind::Image,
                    });
                }
            }
        }
        Ok(Tree::from_entries(entries))
    }

    /// Reads the note at `path`.
    ///
    /// # Errors
    ///
    /// [`VaultError::OutsideVault`] when a symbolic link leads out of the
    /// vault, [`VaultError::NotAFile`] for a folder, pipe or device (reading
    /// a pipe would wait forever), [`VaultError::NotText`] when the bytes are
    /// not UTF-8, and [`VaultError::Io`] when the file can't be read.
    pub fn read(&self, path: &VaultPath) -> Result<Note, VaultError> {
        let file = fs::canonicalize(path.under(&self.root)).map_err(io_at(path))?;
        if !file.starts_with(&self.root) {
            return Err(VaultError::OutsideVault(path.to_string()));
        }
        if !fs::metadata(&file).map_err(io_at(path))?.is_file() {
            return Err(VaultError::NotAFile(path.to_string()));
        }
        let bytes = fs::read(&file).map_err(io_at(path))?;
        let fingerprint = Fingerprint::of(&bytes);
        let text = String::from_utf8(bytes).map_err(|_| VaultError::NotText(path.to_string()))?;
        Ok(Note { text, fingerprint })
    }

    /// Reads the image at `path` as bytes, for showing it in a note that
    /// embeds it (D55): kept inside the vault and to regular files as notes
    /// are, and to [`MAX_IMAGE_BYTES`], so a huge or growing file costs a
    /// bounded read.
    ///
    /// # Errors
    ///
    /// [`VaultError::OutsideVault`], [`VaultError::NotAFile`] and
    /// [`VaultError::Io`] as for [`read`](Self::read), and
    /// [`VaultError::TooLarge`] for a file over [`MAX_IMAGE_BYTES`].
    pub fn read_image(&self, path: &VaultPath) -> Result<Vec<u8>, VaultError> {
        let file = fs::canonicalize(path.under(&self.root)).map_err(io_at(path))?;
        if !file.starts_with(&self.root) {
            return Err(VaultError::OutsideVault(path.to_string()));
        }
        if !fs::metadata(&file).map_err(io_at(path))?.is_file() {
            return Err(VaultError::NotAFile(path.to_string()));
        }
        // Read one byte past the limit, so a file that grew after the
        // check above is still caught without reading all of it.
        let mut bytes = Vec::new();
        File::open(&file)
            .and_then(|opened| opened.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes))
            .map_err(io_at(path))?;
        if bytes.len() as u64 > MAX_IMAGE_BYTES {
            return Err(VaultError::TooLarge(path.to_string()));
        }
        Ok(bytes)
    }

    /// Saves `text` as the note at `path`, provided the note on disk is still
    /// the `expected` fingerprint that was read. Returns the new fingerprint.
    /// The text it replaces is kept as a version when one is due (D53).
    ///
    /// # Errors
    ///
    /// [`VaultError::Changed`] or [`VaultError::Deleted`] when the note on
    /// disk changed or vanished since it was read (nothing is written; save
    /// with [`overwrite`](Self::overwrite) when the user chooses to), plus the
    /// errors of [`overwrite`](Self::overwrite).
    pub fn write(
        &self,
        path: &VaultPath,
        text: &str,
        expected: Fingerprint,
    ) -> Result<Fingerprint, VaultError> {
        self.save(path, text, Some(expected), Keep::WhenDue)
    }

    /// Saves `text` as the note at `path` as [`write`](Self::write) does,
    /// for a change Pothi makes to a note on its own (a restored version,
    /// links updated by a rename), so the text it replaces is always kept
    /// as a version first and the change can be taken back.
    ///
    /// # Errors
    ///
    /// Those of [`write`](Self::write).
    pub fn rewrite(
        &self,
        path: &VaultPath,
        text: &str,
        expected: Fingerprint,
    ) -> Result<Fingerprint, VaultError> {
        self.save(path, text, Some(expected), Keep::Always)
    }

    /// Saves `text` as the note at `path` whatever is on disk now, creating
    /// the note when it is missing. Returns the new fingerprint.
    ///
    /// The text it replaces is kept as a version first (D53), since it may
    /// be another program's change Pothi never showed; [`write`](Self::write)
    /// keeps it only when a version is due. A version that can't be kept is
    /// logged and the save goes on.
    ///
    /// The write is atomic: the text goes to a temporary file in the note's
    /// folder, is synced to disk, and replaces the note in one rename, so a
    /// crash leaves either the old note or the new one. The checks on the
    /// note on disk run after the slow part, just before the rename, so
    /// another program's change can slip in only between a few system calls.
    /// A replaced note keeps its permission bits; a created one is readable
    /// and writable by its owner only. The rename gives the note a new file,
    /// so other hard links to it keep the old text, and its owner, extended
    /// attributes and ACLs are those of a new file.
    ///
    /// # Errors
    ///
    /// [`VaultError::OutsideVault`] when the note's folder, or the vault
    /// folder itself, now leads out of the vault; [`VaultError::Symlink`] when
    /// the note is a symbolic link; [`VaultError::NotAFile`] when it is a
    /// folder, pipe or device; [`VaultError::ReadOnly`] when it has no write
    /// permission; and [`VaultError::Io`] when the folder is missing or a
    /// write fails.
    pub fn overwrite(&self, path: &VaultPath, text: &str) -> Result<Fingerprint, VaultError> {
        self.save(path, text, None, Keep::Always)
    }

    /// Writes `text` as the note at `path`, when the note on disk is still
    /// `expected` (any note for `None`), keeping the text it replaces as
    /// `keep` says.
    fn save(
        &self,
        path: &VaultPath,
        text: &str,
        expected: Option<Fingerprint>,
        keep: Keep,
    ) -> Result<Fingerprint, VaultError> {
        let folder = self.folder_of(path)?;
        let target = folder.join(path.name());
        let existing = existing_note(path, &target)?;
        // Kept before the slow write, so the checks below still run just
        // before the rename. A version that can't be kept never stops the
        // save: the note's own text matters more.
        if existing.is_some()
            && let Err(error) = self.keep_replaced(path, &target, text, keep == Keep::Always)
        {
            tracing::warn!(
                target: "pothi::vault",
                "{path}: the text this save replaces was not kept as a version: {error}"
            );
        }

        let mut temporary = tempfile::Builder::new()
            .prefix(".")
            .suffix(".pothi-tmp")
            .tempfile_in(&folder)
            .map_err(io_at(path))?;
        temporary.write_all(text.as_bytes()).map_err(io_at(path))?;
        if let Some(metadata) = &existing {
            let permissions = metadata.permissions();
            temporary
                .as_file()
                .set_permissions(permissions)
                .map_err(io_at(path))?;
        }
        temporary.as_file().sync_all().map_err(io_at(path))?;

        // The text is safely on disk; now check the note as close to the
        // rename as possible. Returning drops the temporary file.
        let existing = existing_note(path, &target)?;
        if let Some(expected) = expected {
            if existing.is_none() {
                return Err(VaultError::Deleted(path.to_string()));
            }
            if Fingerprint::of(&fs::read(&target).map_err(io_at(path))?) != expected {
                return Err(VaultError::Changed(path.to_string()));
            }
        }
        temporary
            .persist(&target)
            .map_err(|error| VaultError::io(path.as_str(), error.error))?;
        sync_folder(&folder);
        Ok(Fingerprint::of(text.as_bytes()))
    }

    /// Creates an empty note at `path` for the user to write in, and returns
    /// its fingerprint. It never replaces anything: a note, folder or link
    /// already at `path` fails the call. The note is readable and writable by
    /// its owner only, like a note created by saving.
    ///
    /// # Errors
    ///
    /// [`VaultError::Exists`] when something is already at `path`;
    /// [`VaultError::OutsideVault`] when its folder leads out of the vault;
    /// [`VaultError::Io`] when the folder is missing or the note can't be
    /// created.
    pub fn create_note(&self, path: &VaultPath) -> Result<Fingerprint, VaultError> {
        let folder = self.folder_of(path)?;
        let note = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(folder.join(path.name()))
            .map_err(creation_error(path))?;
        note.sync_all().map_err(io_at(path))?;
        sync_folder(&folder);
        Ok(Fingerprint::of(b""))
    }

    /// Creates an empty folder at `path` to file notes in. It never replaces
    /// anything already at `path`.
    ///
    /// # Errors
    ///
    /// As for [`create_note`](Self::create_note).
    pub fn create_folder(&self, path: &VaultPath) -> Result<(), VaultError> {
        let folder = self.folder_of(path)?;
        fs::create_dir(folder.join(path.name())).map_err(creation_error(path))?;
        sync_folder(&folder);
        Ok(())
    }

    /// Renames the note or folder at `from` to `to`, which moves it when
    /// `to` lies in another folder; a folder's contents go with it, and so
    /// do the versions kept of every note moved (D53). Nothing
    /// already at `to` is ever replaced, and the entry itself moves, never a
    /// file that a link points to.
    ///
    /// # Errors
    ///
    /// [`VaultError::Exists`] when something is already at `to`;
    /// [`VaultError::IntoItself`] when `to` lies inside the folder `from`;
    /// [`VaultError::OutsideVault`] when either folder leads out of the
    /// vault; [`VaultError::Io`] when `from` or `to`'s folder is missing or
    /// the rename fails.
    pub fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), VaultError> {
        let source_folder = self.folder_of(from)?;
        let source = source_folder.join(from.name());
        let target_folder = self.folder_of(to)?;
        if target_folder.starts_with(&source) {
            return Err(VaultError::IntoItself(from.to_string()));
        }
        fs::symlink_metadata(&source).map_err(io_at(from))?;
        rename_without_replacing(&source, &target_folder.join(to.name())).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                VaultError::Exists(to.to_string())
            } else {
                VaultError::io(from.as_str(), error)
            }
        })?;
        sync_folder(&source_folder);
        sync_folder(&target_folder);
        if let Err(error) = self.move_versions(from, to) {
            tracing::warn!(
                target: "pothi::vault",
                "the versions of {from} stay under its old path: {error}"
            );
        }
        Ok(())
    }

    /// Moves the note or folder at `path` to the desktop's trash, so that
    /// deleting in Pothi can be undone from the file manager; a folder's
    /// contents go with it. The entry itself moves, never a file that a link
    /// points to.
    ///
    /// # Errors
    ///
    /// [`VaultError::OutsideVault`] when its folder leads out of the vault;
    /// [`VaultError::Io`] when nothing is at `path`; [`VaultError::Trash`]
    /// when the trash can't take it.
    pub fn move_to_trash(&self, path: &VaultPath) -> Result<(), VaultError> {
        let entry = self.folder_of(path)?.join(path.name());
        fs::symlink_metadata(&entry).map_err(io_at(path))?;
        trash::delete(&entry).map_err(|error| VaultError::Trash {
            path: path.to_string(),
            reason: error.to_string(),
        })
    }

    /// The folder that holds the note at `path`, resolved now, so a folder
    /// (or the vault itself) replaced by a link to elsewhere is caught.
    fn folder_of(&self, path: &VaultPath) -> Result<PathBuf, VaultError> {
        let folder = path
            .parent()
            .map_or_else(|| self.root.clone(), |parent| parent.under(&self.root));
        let folder = fs::canonicalize(folder).map_err(io_at(path))?;
        if folder.starts_with(&self.root) {
            Ok(folder)
        } else {
            Err(VaultError::OutsideVault(path.to_string()))
        }
    }
}

/// When a save keeps the text it replaces as a version (D53).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keep {
    /// When the note's newest version is old enough: the user's own saves.
    WhenDue,
    /// Every time: changes Pothi makes on its own, and overwrites.
    Always,
}

/// Makes a change to `folder`'s entries (a rename into it, a new file)
/// durable. Some systems can't sync a folder; the change is made either way.
pub(crate) fn sync_folder(folder: &Path) {
    if let Ok(handle) = File::open(folder) {
        handle.sync_all().ok();
    }
}

/// Maps a failure to create `path`: something already there is
/// [`VaultError::Exists`], anything else an I/O failure.
fn creation_error(path: &VaultPath) -> impl FnOnce(io::Error) -> VaultError + '_ {
    move |error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            VaultError::Exists(path.to_string())
        } else {
            VaultError::io(path.as_str(), error)
        }
    }
}

/// Renames `source` to `target` unless something is at `target`, which
/// fails with [`io::ErrorKind::AlreadyExists`]. The kernel checks and
/// renames in one step; a file system that can't (`renameat2` refuses the
/// flag with `EINVAL`) gets [`rename_after_checking`].
fn rename_without_replacing(source: &Path, target: &Path) -> io::Result<()> {
    match rustix::fs::renameat_with(CWD, source, CWD, target, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(errno) if errno == Errno::INVAL || errno == Errno::NOSYS => {
            rename_after_checking(source, target)
        }
        Err(errno) => Err(errno.into()),
    }
}

/// An ordinary rename after checking that nothing is at `target`, for file
/// systems that can't refuse to replace. Only a file another program
/// creates at `target` between the check and the rename gets replaced.
fn rename_after_checking(source: &Path, target: &Path) -> io::Result<()> {
    match fs::symlink_metadata(target) {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => fs::rename(source, target),
        Err(error) => Err(error),
    }
}

/// What is at `target` now, provided Pothi may replace it: nothing, or a
/// regular file with write permission.
fn existing_note(path: &VaultPath, target: &Path) -> Result<Option<fs::Metadata>, VaultError> {
    match fs::symlink_metadata(target) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(VaultError::Symlink(path.to_string()))
        }
        Ok(metadata) if !metadata.is_file() => Err(VaultError::NotAFile(path.to_string())),
        Ok(metadata) if metadata.permissions().readonly() => {
            Err(VaultError::ReadOnly(path.to_string()))
        }
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(VaultError::io(path.as_str(), error)),
    }
}

/// The vault path of a listed item, when it belongs in the tree: not hidden,
/// not a link, and named in UTF-8.
fn entry_path(item: &fs::DirEntry, folder: Option<&VaultPath>) -> Option<VaultPath> {
    let name = item.file_name();
    let name = name.to_str()?;
    if name.starts_with('.') || item.file_type().ok()?.is_symlink() {
        return None;
    }
    match folder {
        Some(folder) => folder.join(name).ok(),
        None => VaultPath::new(name).ok(),
    }
}

/// Wraps an I/O failure on the note at `path`.
fn io_at(path: &VaultPath) -> impl FnOnce(io::Error) -> VaultError + '_ {
    move |source| VaultError::io(path.as_str(), source)
}

mod versions;

pub use versions::NoteVersion;

#[cfg(test)]
mod tests;
