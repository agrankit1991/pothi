// SPDX-License-Identifier: MIT OR Apache-2.0

//! The layout of an encrypted vault (D62): the same tree of folders and
//! files as its notes, every entry under a random name, with the name its
//! user gave it sealed inside.
//!
//! A file's name travels in its ciphertext with its contents
//! (`pothi_encryption::SealedFile`). A folder's name is in a small sealed
//! file inside the folder, [`FOLDER_NAME_FILE`], so it moves with the
//! folder. Other programs see the tree's shape, sizes and times, and no
//! name or content.
//!
//! Telling a name means opening a file, so each folder's names are kept in
//! memory once told, and told again only for entries that changed on disk.
//! Nothing of it is written anywhere.

use super::{Layout, Listed, rename_without_replacing};
use crate::vault::MAX_STORED_BYTES;
use pothi_encryption::{EncryptionError, VaultKey};
use pothi_parallel_map::mapped;
use rustix::rand::{GetRandomFlags, getrandom};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

/// The file inside a folder that holds the folder's sealed name. Its form
/// can never be an entry's random name.
pub(crate) const FOLDER_NAME_FILE: &str = "folder-name.age";

/// How many letters and digits name an entry on disk: 120 random bits, so
/// two entries never share a name by chance.
const NAME_LENGTH: usize = 24;

/// The alphabet of random names (RFC 4648 base32, lowercase): safe on
/// every file system, whatever its letter case rules.
const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// Every entry sits under a random name and every file holds sealed bytes.
pub(crate) struct Sealed {
    /// The vault's key, which seals and opens every name and file.
    key: VaultKey,
    /// The names told so far, by the folder's path on disk.
    folders: Mutex<HashMap<PathBuf, Names>>,
}

/// The entries of one folder whose names have been told.
#[derive(Debug, Clone, Default)]
struct Names {
    /// Each entry by its random name on disk.
    told: HashMap<String, Told>,
    /// The random name of the entry each user-given name belongs to.
    by_name: HashMap<String, String>,
}

impl Names {
    /// Takes `entry` under `name` and says so, or leaves it out when
    /// another entry of the folder has the name. An entry told before,
    /// as when a listing and a lookup of one folder run together, is the
    /// same entry and is taken again.
    fn take(&mut self, entry: &Found, name: &str) -> bool {
        if self
            .by_name
            .get(name)
            .is_some_and(|holder| *holder != entry.disk)
        {
            let disk = &entry.disk;
            tracing::warn!(
                target: "pothi::vault",
                "the sealed entry {disk} has the name of another in its folder and is left out"
            );
            return false;
        }
        self.by_name.insert(name.to_owned(), entry.disk.clone());
        self.told.insert(
            entry.disk.clone(),
            Told {
                stamp: entry.stamp,
                name: name.to_owned(),
            },
        );
        true
    }
}

/// One entry's name, with what the file that holds it looked like when it
/// was read.
#[derive(Debug, Clone)]
struct Told {
    stamp: Stamp,
    name: String,
}

/// An entry found on disk while listing a folder.
struct Found {
    /// Its random name.
    disk: String,
    kind: fs::FileType,
    path: PathBuf,
    /// The file its name is sealed in: itself, or a folder's name file.
    named_in: PathBuf,
    /// What that file looks like now.
    stamp: Stamp,
    /// When a file's contents last changed; a folder has none.
    modified: Option<SystemTime>,
    /// Its name, when it was told before and the file is unchanged.
    name: Option<String>,
}

impl Found {
    /// The entry under the random name `disk` in `folder`, carrying its
    /// name when `before` told it and the file it is sealed in is
    /// unchanged. `None` for what is neither a file nor a folder, and for
    /// a folder with no name file.
    fn at(folder: &Path, disk: String, kind: fs::FileType, before: &Names) -> Option<Self> {
        let path = folder.join(&disk);
        let named_in = if kind.is_dir() {
            path.join(FOLDER_NAME_FILE)
        } else if kind.is_file() {
            path.clone()
        } else {
            return None;
        };
        let metadata = fs::symlink_metadata(&named_in).ok()?;
        let stamp = metadata.is_file().then(|| Stamp::of(&metadata))?;
        let modified = kind.is_file().then(|| metadata.modified().ok()).flatten();
        let name = before
            .told
            .get(&disk)
            .filter(|told| told.stamp == stamp)
            .map(|told| told.name.clone());
        Some(Self {
            disk,
            kind,
            path,
            named_in,
            stamp,
            modified,
            name,
        })
    }
}

/// What tells a file on disk from a later one at the same path: a save or
/// a rename puts a new file there, with another inode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    inode: u64,
    length: u64,
    modified: (i64, i64),
}

impl Stamp {
    fn of(metadata: &fs::Metadata) -> Self {
        Self {
            inode: metadata.ino(),
            length: metadata.size(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
        }
    }
}

impl std::fmt::Debug for Sealed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Sealed")
    }
}

impl Sealed {
    /// The layout of the vault whose files `key` opens.
    pub(crate) fn new(key: VaultKey) -> Self {
        Self {
            key,
            folders: Mutex::default(),
        }
    }

    /// The names told so far. A panic elsewhere while they were held leaves
    /// them usable: every change to them is one insert or one removal.
    fn folders(&self) -> MutexGuard<'_, HashMap<PathBuf, Names>> {
        self.folders.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where the entry called `name` is in `folder`, going by the names
    /// told so far.
    fn known(&self, folder: &Path, name: &str) -> Option<PathBuf> {
        let folders = self.folders();
        let disk = folders.get(folder)?.by_name.get(name)?;
        Some(folder.join(disk))
    }

    /// The name told for the entry under the random name `disk` in
    /// `folder`, when the folder was listed since it last changed.
    fn told(&self, folder: &Path, disk: &std::ffi::OsStr) -> Option<String> {
        let folders = self.folders();
        let told = folders.get(folder)?.told.get(disk.to_str()?)?;
        Some(told.name.clone())
    }

    /// Makes the next lookup in `folder` list it again.
    fn forget(&self, folder: &Path) {
        self.folders().remove(folder);
    }

    /// The names of `found`, in their order: the one an entry carries, or
    /// the one told now from its file. Telling a name costs a key step, so
    /// the names not yet told are told on every core. `None` for an entry
    /// whose name can't be told.
    fn names_of(&self, found: &[Found]) -> Vec<Option<String>> {
        let untold: Vec<&Found> = found.iter().filter(|entry| entry.name.is_none()).collect();
        let mut told = mapped(&untold, |entry| match self.name_in(&entry.named_in) {
            Ok(name) => Some(name),
            Err(error) => {
                let disk = &entry.disk;
                tracing::debug!(
                    target: "pothi::vault",
                    "the sealed entry {disk} is left out: {error}"
                );
                None
            }
        })
        .into_iter();
        found
            .iter()
            .map(|entry| match &entry.name {
                Some(name) => Some(name.clone()),
                None => told.next().flatten(),
            })
            .collect()
    }

    /// Tells the names of the entries that came to `folder` since its
    /// names were told, and keeps the names already told as they are: what
    /// looking one name up needs, at the cost of reading the folder's list
    /// and opening only what is new in it. A folder whose names were never
    /// told is listed in full.
    fn tell_newcomers(&self, folder: &Path) -> io::Result<()> {
        if !self.folders().contains_key(folder) {
            return self.entries(folder).map(drop);
        }
        // The names already told are passed over without a copy or a look
        // at their files, so a folder of thousands costs one read of its
        // list.
        let mut unknown: Vec<(String, fs::FileType)> = {
            let folders = self.folders();
            let told = folders.get(folder).map(|names| &names.told);
            fs::read_dir(folder)?
                .flatten()
                .filter_map(|item| {
                    let disk = item.file_name();
                    let disk = disk.to_str()?;
                    let is_new =
                        told.is_none_or(|told| !told.contains_key(disk)) && is_random_name(disk);
                    is_new.then_some((disk.to_owned(), item.file_type().ok()?))
                })
                .collect()
        };
        unknown.sort_by(|one, other| one.0.cmp(&other.0));
        let newcomers: Vec<Found> = unknown
            .into_iter()
            .filter_map(|(disk, kind)| Found::at(folder, disk, kind, &Names::default()))
            .collect();
        let names = self.names_of(&newcomers);
        let mut folders = self.folders();
        let known = folders.entry(folder.to_path_buf()).or_default();
        for (entry, name) in newcomers.iter().zip(names) {
            if let Some(name) = name {
                known.take(entry, &name);
            }
        }
        Ok(())
    }

    /// The name sealed in the file at `file`, told from the file's start,
    /// so a large file costs no more than a small one.
    fn name_in(&self, file: &Path) -> io::Result<String> {
        self.key.name_of(File::open(file)?).map_err(invalid)
    }

    /// What the file at `file` holds, when it is within the size of any
    /// file a vault reads.
    fn contents_at(&self, file: &Path) -> io::Result<Vec<u8>> {
        let mut stored = Vec::new();
        File::open(file)?
            .take(MAX_STORED_BYTES + 1)
            .read_to_end(&mut stored)?;
        if stored.len() as u64 > MAX_STORED_BYTES {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(self.key.open(&stored).map_err(invalid)?.contents)
    }

    /// Writes `name` and `contents`, sealed, to a temporary file in
    /// `folder`, synced and ready to be renamed into place.
    fn written(
        &self,
        folder: &Path,
        name: &str,
        contents: &[u8],
    ) -> io::Result<tempfile::NamedTempFile> {
        let sealed = self.key.seal(name, contents).map_err(invalid)?;
        let mut temporary = tempfile::Builder::new()
            .prefix(".")
            .suffix(".pothi-tmp")
            .tempfile_in(folder)?;
        temporary.write_all(&sealed)?;
        temporary.as_file().sync_all()?;
        Ok(temporary)
    }
}

impl Layout for Sealed {
    /// Entries Pothi did not make (any name that is not a random name),
    /// links, folders with no name file and files this vault's key can't
    /// open are left out. Of two entries with one name, the first by random
    /// name is listed.
    fn entries(&self, folder: &Path) -> io::Result<Vec<Listed>> {
        let before = self.folders().get(folder).cloned().unwrap_or_default();
        let found: Vec<Found> = random_named(folder)?
            .into_iter()
            .filter_map(|(disk, kind)| Found::at(folder, disk, kind, &before))
            .collect();
        let mut names = Names::default();
        let mut listed = Vec::new();
        for (entry, name) in found.iter().zip(self.names_of(&found)) {
            let Some(name) = name else {
                continue;
            };
            if names.take(entry, &name) {
                listed.push(Listed {
                    name,
                    path: entry.path.clone(),
                    kind: entry.kind,
                    modified: entry.modified,
                });
            }
        }
        self.folders().insert(folder.to_path_buf(), names);
        Ok(listed)
    }

    /// A name not among those told is looked for among the entries that
    /// came to the folder since, before it counts as free: another program
    /// may have brought it. The names already told are trusted until the
    /// folder is next listed, so a folder of many entries costs a new name
    /// one read of its list.
    fn place(&self, folder: &Path, name: &str) -> io::Result<PathBuf> {
        if let Some(place) = self.known(folder, name) {
            return Ok(place);
        }
        self.tell_newcomers(folder)?;
        match self.known(folder, name) {
            Some(place) => Ok(place),
            None => Ok(folder.join(random_name()?)),
        }
    }

    fn key(&self) -> Option<&VaultKey> {
        Some(&self.key)
    }

    fn stored<'a>(&self, name: &str, contents: &'a [u8]) -> Result<Cow<'a, [u8]>, EncryptionError> {
        self.key.seal(name, contents).map(Cow::Owned)
    }

    fn contents(&self, stored: Vec<u8>) -> Result<Vec<u8>, EncryptionError> {
        Ok(self.key.open(&stored)?.contents)
    }

    /// A folder that has a name keeps it.
    fn name_folder(&self, folder: &Path, name: &str) -> io::Result<()> {
        let placed = self
            .written(folder, name, b"")?
            .persist_noclobber(folder.join(FOLDER_NAME_FILE));
        match placed {
            Err(error) if error.error.kind() != io::ErrorKind::AlreadyExists => Err(error.error),
            _ => Ok(()),
        }
    }

    /// The entry keeps its random name: it moves first when `folder` is
    /// another folder, then its sealed name is written again when `name` is
    /// another name. A failure between the two leaves it moved under its
    /// old name.
    fn rename(&self, source: &Path, folder: &Path, name: &str) -> io::Result<()> {
        let (Some(parent), Some(disk)) = (source.parent(), source.file_name()) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let metadata = fs::symlink_metadata(source)?;
        if !metadata.is_dir() && !metadata.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.entries(folder)?;
        if self
            .known(folder, name)
            .is_some_and(|taken| fs::symlink_metadata(taken).is_ok())
        {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let keeps_its_name = self.told(parent, disk).as_deref() == Some(name);
        let target = folder.join(disk);
        if folder != parent {
            rename_without_replacing(source, &target)?;
            self.forget(parent);
        }
        self.forget(folder);
        if keeps_its_name {
            return Ok(());
        }
        let renamed = if metadata.is_dir() {
            self.written(&target, name, b"")?
                .persist(target.join(FOLDER_NAME_FILE))
        } else {
            let contents = self.contents_at(&target)?;
            let temporary = self.written(folder, name, &contents)?;
            temporary
                .as_file()
                .set_permissions(metadata.permissions())?;
            temporary.persist(&target)
        };
        renamed.map(drop).map_err(|error| error.error)
    }

    /// The folder's own name file goes with it, and comes back when the
    /// folder can't be removed after all.
    fn remove_empty_folder(&self, folder: &Path) -> io::Result<()> {
        let name_file = folder.join(FOLDER_NAME_FILE);
        if fs::read_dir(folder)?
            .flatten()
            .any(|item| item.file_name() != FOLDER_NAME_FILE)
        {
            return Err(io::ErrorKind::DirectoryNotEmpty.into());
        }
        let name = self.name_in(&name_file);
        match fs::remove_file(&name_file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let removed = fs::remove_dir(folder);
        if removed.is_err()
            && let Ok(name) = name
        {
            self.name_folder(folder, &name).ok();
        }
        self.forget(folder);
        removed
    }
}

/// The entries of `folder` named as this layout names them, each with its
/// kind, by name: the order that decides which of two entries with one
/// sealed name is listed.
fn random_named(folder: &Path) -> io::Result<Vec<(String, fs::FileType)>> {
    let mut on_disk: Vec<(String, fs::FileType)> = fs::read_dir(folder)?
        .flatten()
        .filter_map(|item| {
            let disk = item.file_name().to_str()?.to_owned();
            is_random_name(&disk).then_some((disk, item.file_type().ok()?))
        })
        .collect();
    on_disk.sort_by(|one, other| one.0.cmp(&other.0));
    Ok(on_disk)
}

/// Whether `name` has the form of an entry's random name.
fn is_random_name(name: &str) -> bool {
    // The letters and digits of `ALPHABET`, as ranges: this runs for every
    // entry of every folder listed.
    name.len() == NAME_LENGTH
        && name
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'2'..=b'7'))
}

/// A new random name for an entry, from the operating system's random
/// numbers.
fn random_name() -> io::Result<String> {
    let mut random = [0_u8; NAME_LENGTH];
    let mut filled = 0;
    while filled < random.len() {
        filled += getrandom(&mut random[filled..], GetRandomFlags::empty())?;
    }
    Ok(random
        .iter()
        .map(|byte| char::from(ALPHABET[usize::from(byte % 32)]))
        .collect())
}

/// An encryption failure as an I/O failure: the file's bytes are not what
/// this vault's key seals.
fn invalid(error: EncryptionError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

#[cfg(test)]
mod tests;
