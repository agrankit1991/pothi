// SPDX-License-Identifier: MIT OR Apache-2.0

//! The vault on disk: listing its notes, reading them, writing them without
//! ever leaving a note half-written or overwriting another program's changes
//! unasked, and creating, renaming and trashing notes and folders without
//! ever replacing or destroying one.

use crate::layout::{Layout, Plain};
use crate::{Entry, EntryKind, Tree, VaultError, VaultPath};
use pothi_encryption::EncryptionError;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The largest image Pothi reads (D55), 64 MiB: far above a phone photo or a
/// screenshot, while a stray huge file costs a bounded read.
pub const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;

/// The largest file read from disk for an image: the image, and room for
/// what a layout that seals files adds around it.
pub(crate) const MAX_STORED_BYTES: u64 = MAX_IMAGE_BYTES + 1024 * 1024;

/// A folder of markdown notes that Pothi works in.
///
/// Every path it takes is a [`VaultPath`], and every file it reads or writes
/// is checked to lie inside the folder after symbolic links are resolved.
/// Two vaults are equal when they are the same folder.
#[derive(Debug, Clone)]
pub struct Vault {
    /// The folder the user opened, canonical: absolute, with links
    /// resolved.
    folder: PathBuf,
    /// The folder the vault's entries are in, canonical too: `folder`
    /// itself, or a folder inside it in an encrypted vault.
    root: PathBuf,
    /// How entries are named and stored in that folder.
    layout: Arc<dyn Layout>,
}

impl PartialEq for Vault {
    fn eq(&self, other: &Self) -> bool {
        self.root == other.root
    }
}

impl Eq for Vault {}

impl Hash for Vault {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.root.hash(state);
    }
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
    /// Opens `folder` as a plain vault: a folder of notes any program can
    /// read.
    ///
    /// # Errors
    ///
    /// [`VaultError::Io`] when the folder can't be resolved (it is missing,
    /// say); [`VaultError::NotAFolder`] when it is a file; and
    /// [`VaultError::Encrypted`] when it is an encrypted vault
    /// ([`is_encrypted_at`](Self::is_encrypted_at)), which
    /// [`unlock`](Self::unlock) opens.
    pub fn open(folder: &Path) -> Result<Self, VaultError> {
        let shown = folder.display().to_string();
        let root = fs::canonicalize(folder).map_err(|source| VaultError::io(&shown, source))?;
        if !root.is_dir() {
            Err(VaultError::NotAFolder(shown))
        } else if Self::is_encrypted_at(&root) {
            Err(VaultError::Encrypted(shown))
        } else {
            Ok(Self {
                folder: root.clone(),
                root,
                layout: Arc::new(Plain),
            })
        }
    }

    /// The folder the user opened as this vault: absolute, with links
    /// resolved. It is what names the vault, to reopen it or show where it
    /// is.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The folder the vault's entries are in on disk: [`folder`](Self::folder)
    /// itself in a plain vault, a folder inside it in an encrypted one.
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
        let mut folder = self.root.clone();
        let mut names = Vec::new();
        for part in relative {
            let on_disk = folder.join(part);
            let listed = self.layout.entries(&folder).ok()?;
            names.push(listed.into_iter().find(|item| item.path == on_disk)?.name);
            folder = on_disk;
        }
        VaultPath::new(&names.join("/")).ok()
    }

    /// Where the entry at `path` is on disk, or would be, for showing it in
    /// the file manager or copying its path; `None` when the vault can't
    /// tell. In an encrypted vault it is a path of random names.
    #[must_use]
    pub fn disk_path(&self, path: &VaultPath) -> Option<PathBuf> {
        self.on_disk(path).ok()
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
            let listing = match self.layout.entries(&directory) {
                Ok(listing) => listing,
                Err(source) if folder.is_none() => {
                    return Err(VaultError::io(self.root.display().to_string(), source));
                }
                Err(_) => continue,
            };
            for item in listing {
                // Hidden entries and links stay out of the tree.
                if item.name.starts_with('.') || item.kind.is_symlink() {
                    continue;
                }
                // A name is one part of a path, whatever the layout lists.
                let named = match &folder {
                    Some(folder) => folder.join(&item.name).ok(),
                    None => VaultPath::new(&item.name)
                        .ok()
                        .filter(|path| path.parent().is_none()),
                };
                let Some(path) = named else {
                    continue;
                };
                if item.kind.is_dir() {
                    pending.push((item.path, Some(path.clone())));
                    entries.push(Entry {
                        path,
                        kind: EntryKind::Folder,
                    });
                } else if item.kind.is_file() && path.is_note() {
                    entries.push(Entry {
                        path,
                        kind: EntryKind::Note,
                    });
                } else if item.kind.is_file() && path.is_image() {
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
        let file = self.file_at(path)?;
        let bytes = self.contents_of(&file, path)?;
        let fingerprint = Fingerprint::of(&bytes);
        let text = String::from_utf8(bytes).map_err(|_| VaultError::NotText(path.to_string()))?;
        Ok(Note { text, fingerprint })
    }

    /// Reads the image at `path` as bytes, for showing it in a note that
    /// embeds it (D55), within the bounds of [`read_file`](Self::read_file).
    ///
    /// # Errors
    ///
    /// As [`read_file`](Self::read_file).
    pub fn read_image(&self, path: &VaultPath) -> Result<Vec<u8>, VaultError> {
        self.read_file(path)
    }

    /// Reads the note or image at `path` as bytes, whatever they are, for
    /// copying it out of the vault or comparing it with a copy (D74, D75):
    /// kept inside the vault and to regular files, and to
    /// [`MAX_IMAGE_BYTES`], so a huge or growing file costs a bounded read.
    ///
    /// # Errors
    ///
    /// [`VaultError::OutsideVault`], [`VaultError::NotAFile`] and
    /// [`VaultError::Io`] as for [`read`](Self::read), and
    /// [`VaultError::TooLarge`] for a file over [`MAX_IMAGE_BYTES`].
    pub fn read_file(&self, path: &VaultPath) -> Result<Vec<u8>, VaultError> {
        let file = self.file_at(path)?;
        // Read one byte past the limit, so a file that grew after the
        // check is still caught without reading all of it.
        let mut stored = Vec::new();
        File::open(&file)
            .and_then(|opened| opened.take(MAX_STORED_BYTES + 1).read_to_end(&mut stored))
            .map_err(io_at(path))?;
        if stored.len() as u64 > MAX_STORED_BYTES {
            return Err(VaultError::TooLarge(path.to_string()));
        }
        let bytes = self.layout.contents(stored).map_err(unreadable(path))?;
        if bytes.len() as u64 > MAX_IMAGE_BYTES {
            return Err(VaultError::TooLarge(path.to_string()));
        }
        Ok(bytes)
    }

    /// Whether the file at `path` holds exactly `contents`: how a copy
    /// brought into the vault is checked against its original (D74).
    /// `false` too when nothing readable is there.
    #[must_use]
    pub fn file_holds(&self, path: &VaultPath, contents: &[u8]) -> bool {
        self.read_file(path).is_ok_and(|stored| stored == contents)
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

    /// Saves `text` as the note at `path` as [`rewrite`](Self::rewrite)
    /// does, and only once the text it replaces is kept as a version: for
    /// a change made to many notes at once (replacing text across the
    /// vault), most of which the user never looked at, so that each of
    /// them can be taken back.
    ///
    /// # Errors
    ///
    /// Those of [`write`](Self::write), and those of
    /// [`keep_version`](Self::keep_version) when the version can't be
    /// kept; nothing is written then.
    pub fn rewrite_once_kept(
        &self,
        path: &VaultPath,
        text: &str,
        expected: Fingerprint,
    ) -> Result<Fingerprint, VaultError> {
        self.save(path, text, Some(expected), Keep::First)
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
        let target = self
            .layout
            .place(&folder, path.name())
            .map_err(io_at(path))?;
        let stored = self
            .layout
            .stored(path.name(), text.as_bytes())
            .map_err(unreadable(path))?;
        let existing = existing_note(path, &target)?;
        // Kept before the slow write, so the checks below still run just
        // before the rename. A version that can't be kept stops only a
        // save that asked for it first: elsewhere the note's own text
        // matters more.
        if existing.is_some()
            && let Err(error) = self.keep_replaced(path, &target, text, keep != Keep::WhenDue)
        {
            if keep == Keep::First {
                return Err(error);
            }
            self.warn(
                path,
                "the text this save replaces was not kept as a version",
                &error,
            );
        }

        let temporary = written_in(&folder, &stored).map_err(io_at(path))?;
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
            if Fingerprint::of(&self.contents_of(&target, path)?) != expected {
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
    /// its fingerprint, as [`create_file`](Self::create_file) creates any
    /// file.
    ///
    /// # Errors
    ///
    /// Those of [`create_file`](Self::create_file).
    pub fn create_note(&self, path: &VaultPath) -> Result<Fingerprint, VaultError> {
        self.create_file(path, b"")?;
        Ok(Fingerprint::of(b""))
    }

    /// Creates a file at `path` that holds `contents`: a new note, or a
    /// note or image brought into the vault. It never replaces anything: a
    /// note, folder or link already at `path` fails the call.
    ///
    /// The write is atomic: the contents go to a temporary file in the
    /// file's folder, are synced to disk, and take the name in one step
    /// that refuses a taken name, so a crash leaves the whole file or none.
    /// The file is readable and writable by its owner only, like a note
    /// created by saving.
    ///
    /// # Errors
    ///
    /// [`VaultError::Exists`] when something is already at `path`;
    /// [`VaultError::OutsideVault`] when its folder leads out of the vault;
    /// [`VaultError::Io`] when the folder is missing or the file can't be
    /// created.
    pub fn create_file(&self, path: &VaultPath, contents: &[u8]) -> Result<(), VaultError> {
        let folder = self.folder_of(path)?;
        let target = self
            .layout
            .place(&folder, path.name())
            .map_err(io_at(path))?;
        let stored = self
            .layout
            .stored(path.name(), contents)
            .map_err(unreadable(path))?;
        let temporary = written_in(&folder, &stored).map_err(io_at(path))?;
        temporary.as_file().sync_all().map_err(io_at(path))?;
        temporary
            .persist_noclobber(target)
            .map_err(|error| creation_error(path)(error.error))?;
        sync_folder(&folder);
        Ok(())
    }

    /// Creates an empty folder at `path` to file notes in. It never replaces
    /// anything already at `path`.
    ///
    /// # Errors
    ///
    /// As for [`create_note`](Self::create_note).
    pub fn create_folder(&self, path: &VaultPath) -> Result<(), VaultError> {
        let folder = self.folder_of(path)?;
        let target = self
            .layout
            .place(&folder, path.name())
            .map_err(io_at(path))?;
        fs::create_dir(&target).map_err(creation_error(path))?;
        if let Err(error) = self.layout.name_folder(&target, path.name()) {
            // A folder with no name would be lost to every listing.
            fs::remove_dir(&target).ok();
            return Err(VaultError::io(path.as_str(), error));
        }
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
        let source = self
            .layout
            .place(&source_folder, from.name())
            .map_err(io_at(from))?;
        let target_folder = self.folder_of(to)?;
        if target_folder.starts_with(&source) {
            return Err(VaultError::IntoItself(from.to_string()));
        }
        fs::symlink_metadata(&source).map_err(io_at(from))?;
        self.layout
            .rename(&source, &target_folder, to.name())
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    VaultError::Exists(to.to_string())
                } else {
                    VaultError::io(from.as_str(), error)
                }
            })?;
        sync_folder(&source_folder);
        sync_folder(&target_folder);
        if let Err(error) = self.move_versions(from, to) {
            self.warn(from, "its versions stay under its old path", &error);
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
        let folder = self.folder_of(path)?;
        let entry = self
            .layout
            .place(&folder, path.name())
            .map_err(io_at(path))?;
        fs::symlink_metadata(&entry).map_err(io_at(path))?;
        trash::delete(&entry).map_err(|error| VaultError::Trash {
            path: path.to_string(),
            reason: error.to_string(),
        })
    }

    /// The folder that holds the note at `path`, resolved now, so a folder
    /// (or the vault itself) replaced by a link to elsewhere is caught.
    fn folder_of(&self, path: &VaultPath) -> Result<PathBuf, VaultError> {
        let folder = match path.parent() {
            Some(parent) => self.on_disk(&parent).map_err(io_at(path))?,
            None => self.root.clone(),
        };
        let folder = fs::canonicalize(folder).map_err(io_at(path))?;
        if folder.starts_with(&self.root) {
            Ok(folder)
        } else {
            Err(VaultError::OutsideVault(path.to_string()))
        }
    }

    /// Where the entry at `path` is on disk, or would be, as the layout
    /// places each of its parts; links are not resolved.
    fn on_disk(&self, path: &VaultPath) -> io::Result<PathBuf> {
        path.as_str()
            .split('/')
            .try_fold(self.root.clone(), |folder, part| {
                self.layout.place(&folder, part)
            })
    }

    /// The regular file at `path` on disk, with links resolved and checked
    /// to lie inside the vault.
    fn file_at(&self, path: &VaultPath) -> Result<PathBuf, VaultError> {
        let placed = self.on_disk(path).map_err(io_at(path))?;
        let file = fs::canonicalize(placed).map_err(io_at(path))?;
        if !file.starts_with(&self.root) {
            return Err(VaultError::OutsideVault(path.to_string()));
        }
        if !fs::metadata(&file).map_err(io_at(path))?.is_file() {
            return Err(VaultError::NotAFile(path.to_string()));
        }
        Ok(file)
    }

    /// How the entry at `path` is named in a log record: by its path in a
    /// plain vault, and by no name in an encrypted one, whose names are
    /// secret (D52). Every record about a vault's entry names it through
    /// this.
    #[must_use]
    pub fn log_name<'a>(&self, path: &'a VaultPath) -> &'a str {
        if self.is_encrypted() {
            "an encrypted vault's entry"
        } else {
            path.as_str()
        }
    }

    /// How `error` reads in a log record: in full for a plain vault, and
    /// without the entry it names for an encrypted one (D52).
    #[must_use]
    pub fn log_text(&self, error: &VaultError) -> String {
        if self.is_encrypted() {
            error.without_subject()
        } else {
            error.to_string()
        }
    }

    /// Records that `what` happened to the entry at `path` because of
    /// `error`, without stopping the work it happened in.
    fn warn(&self, path: &VaultPath, what: &str, error: &VaultError) {
        let (name, reason) = (self.log_name(path), self.log_text(error));
        tracing::warn!(target: "pothi::vault", "{name}: {what}: {reason}");
    }

    /// What the file at `file` on disk holds, for the note at `path`.
    pub(super) fn contents_of(&self, file: &Path, path: &VaultPath) -> Result<Vec<u8>, VaultError> {
        let stored = fs::read(file).map_err(io_at(path))?;
        self.layout.contents(stored).map_err(unreadable(path))
    }
}

/// When a save keeps the text it replaces as a version (D53).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keep {
    /// When the note's newest version is old enough: the user's own saves.
    WhenDue,
    /// Every time: changes Pothi makes on its own, and overwrites.
    Always,
    /// Every time, and the save waits on it: a change to many notes at
    /// once is refused for a note whose text can't be kept.
    First,
}

/// A temporary file in `folder` that holds `stored`, to be synced and
/// renamed into place: the first half of an atomic write. Its name starts
/// with a dot, so no listing shows it, and dropping it removes it.
fn written_in(folder: &Path, stored: &[u8]) -> io::Result<tempfile::NamedTempFile> {
    let mut temporary = tempfile::Builder::new()
        .prefix(".")
        .suffix(".pothi-tmp")
        .tempfile_in(folder)?;
    temporary.write_all(stored)?;
    Ok(temporary)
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

/// Wraps a failure to seal or open the file of the note at `path`.
fn unreadable(path: &VaultPath) -> impl FnOnce(EncryptionError) -> VaultError + '_ {
    move |source| VaultError::Encryption {
        name: path.to_string(),
        source,
    }
}

/// Wraps an I/O failure on the note at `path`.
fn io_at(path: &VaultPath) -> impl FnOnce(io::Error) -> VaultError + '_ {
    move |source| VaultError::io(path.as_str(), source)
}

mod encrypted;
mod versions;

pub use versions::NoteVersion;

#[cfg(test)]
mod tests;
