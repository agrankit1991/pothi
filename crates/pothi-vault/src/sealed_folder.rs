// SPDX-License-Identifier: MIT OR Apache-2.0

//! An encrypted vault's folder on disk (D56, D61): the vault's key, kept
//! locked, and every file of the vault sealed under a random name, so the
//! folder tells a reader how many files there are and how large, and
//! nothing else.
//!
//! ```text
//! <folder>/vault-key.age            the key, locked under the password
//! <folder>/vault-key.recovery.age   the key, locked under the recovery key
//! <folder>/files/<24 letters>.age   one sealed file each
//! ```
//!
//! Each of them is an age file (`pothi-encryption`). Writes keep the
//! vault's rules for notes: a temporary file in the same folder, synced,
//! then renamed into place; nothing is written through a link; a new file
//! never replaces another.

use crate::VaultError;
use crate::vault::{Fingerprint, MAX_IMAGE_BYTES, sync_folder};
use pothi_encryption::{EncryptionError, Password, RecoveryKey, SealedFile, Stretching, VaultKey};
use std::fs::{self, DirBuilder, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

/// The key locked under the password. Its presence marks a folder as an
/// encrypted vault.
const KEY_FILE: &str = "vault-key.age";

/// The key locked under the recovery key.
const RECOVERY_FILE: &str = "vault-key.recovery.age";

/// The folder holding the sealed files.
const FILES_FOLDER: &str = "files";

/// What every sealed file's name ends in.
const SEALED_SUFFIX: &str = ".age";

/// How a file being written is named until it is renamed into place; the
/// same as for plain notes.
const TEMPORARY_SUFFIX: &str = ".pothi-tmp";

/// How many random letters and digits name a sealed file: 62^24, about
/// 143 bits, so two files never share a name by chance.
const NAME_LENGTH: usize = 24;

/// The largest key file Pothi reads; a real one is under 4 KiB.
const MAX_KEY_FILE_BYTES: u64 = 64 * 1024;

/// The largest sealed file Pothi reads: the largest image it shows
/// ([`MAX_IMAGE_BYTES`]) with room for what sealing adds.
pub const MAX_SEALED_BYTES: u64 = MAX_IMAGE_BYTES + 1024 * 1024;

/// The random name one sealed file has on disk, which says nothing of the
/// file inside. It is what messages and logs name an encrypted vault's
/// files by.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SealedName(String);

impl SealedName {
    /// The name in `file_name`, when it is a sealed file's: letters and
    /// digits, then `.age`.
    fn from_file_name(file_name: &str) -> Option<Self> {
        let letters = file_name.strip_suffix(SEALED_SUFFIX)?;
        let valid = !letters.is_empty() && letters.bytes().all(|byte| byte.is_ascii_alphanumeric());
        valid.then(|| Self(letters.to_owned()))
    }

    /// The file's name on disk.
    fn file_name(&self) -> String {
        format!("{}{SEALED_SUFFIX}", self.0)
    }
}

impl std::fmt::Display for SealedName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// An encrypted vault's folder, unlocked: it holds the vault's key in
/// memory, and seals and opens the vault's files with it. Dropping it
/// forgets the key, which is how a vault locks.
///
/// It knows files by their random names only. Which note is under which
/// name is learned by opening each file ([`read`](Self::read) gives the
/// path sealed inside) and is the caller's to keep.
#[derive(Debug)]
pub struct SealedFolder {
    /// The vault folder, canonical: absolute, with links resolved.
    root: PathBuf,
    key: VaultKey,
}

impl SealedFolder {
    /// Whether `folder` is an encrypted vault, so opening it asks for a
    /// password where a plain folder opens at once.
    #[must_use]
    pub fn holds_a_vault(folder: &Path) -> bool {
        fs::symlink_metadata(folder.join(KEY_FILE)).is_ok_and(|metadata| metadata.is_file())
    }

    /// Makes `folder` a new encrypted vault with a fresh key locked under
    /// `password`, and returns it unlocked with the recovery key, which is
    /// stored nowhere: the caller shows it to the user once.
    ///
    /// `folder` is created when missing (its parent must exist) and must be
    /// empty, so a vault never mixes with other files. Folders are made for
    /// their owner only, and files likewise. With [`Stretching::Full`] this
    /// takes about a second, so it belongs off the UI thread.
    ///
    /// # Errors
    ///
    /// [`VaultError::NotEmpty`] when the folder holds anything;
    /// [`VaultError::NotAFolder`] when it is a file; [`VaultError::Io`]
    /// when it can't be made or written; [`VaultError::Encryption`] when
    /// the key can't be locked.
    pub fn create(
        folder: &Path,
        password: &Password,
        stretching: Stretching,
    ) -> Result<(Self, RecoveryKey), VaultError> {
        let shown = folder.display().to_string();
        match DirBuilder::new().mode(0o700).create(folder) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                return Err(VaultError::io(&shown, error));
            }
            _ => {}
        }
        let root = opened(folder)?;
        let mut entries = fs::read_dir(&root).map_err(|error| VaultError::io(&shown, error))?;
        if entries.next().is_some() {
            return Err(VaultError::NotEmpty(shown));
        }

        let key = VaultKey::generate();
        let recovery = RecoveryKey::generate();
        let for_recovery = key
            .locked_for_recovery(&recovery)
            .map_err(encryption(RECOVERY_FILE))?;
        let locked = key
            .locked(password, stretching)
            .map_err(encryption(KEY_FILE))?;
        DirBuilder::new()
            .mode(0o700)
            .create(root.join(FILES_FOLDER))
            .map_err(io_at(FILES_FOLDER))?;
        written(&root, &for_recovery, RECOVERY_FILE)?
            .persist_noclobber(root.join(RECOVERY_FILE))
            .map_err(placing(RECOVERY_FILE))?;
        // The key file goes last: it is what marks the folder as a vault,
        // so a crash before it leaves a folder Pothi takes for no vault.
        written(&root, &locked, KEY_FILE)?
            .persist_noclobber(root.join(KEY_FILE))
            .map_err(placing(KEY_FILE))?;
        sync_folder(&root);
        Ok((Self { root, key }, recovery))
    }

    /// Unlocks the vault in `folder` with its password. It takes as long
    /// as locking did (about a second), so it belongs off the UI thread.
    ///
    /// # Errors
    ///
    /// [`VaultError::Encryption`] holding
    /// [`EncryptionError::WrongPassword`] for any other password
    /// ([`VaultError::is_wrong_password`]), or another reason when the key
    /// file is damaged; [`VaultError::Io`] when the folder or its key file
    /// is missing; [`VaultError::Symlink`], [`VaultError::NotAFile`] or
    /// [`VaultError::TooLarge`] when the key file is no ordinary key file.
    pub fn unlock(folder: &Path, password: &Password) -> Result<Self, VaultError> {
        let root = opened(folder)?;
        let locked = read_within(&root.join(KEY_FILE), KEY_FILE, MAX_KEY_FILE_BYTES)?;
        let key = VaultKey::unlock(&locked, password).map_err(encryption(KEY_FILE))?;
        Ok(Self { root, key })
    }

    /// Unlocks the vault in `folder` with its recovery key, for a user who
    /// lost the password; [`set_password`](Self::set_password) then gives
    /// the vault a new one.
    ///
    /// # Errors
    ///
    /// As [`unlock`](Self::unlock), for the recovery file, with
    /// [`EncryptionError::WrongRecoveryKey`] for another vault's key.
    pub fn recover(folder: &Path, recovery: &RecoveryKey) -> Result<Self, VaultError> {
        let root = opened(folder)?;
        let locked = read_within(&root.join(RECOVERY_FILE), RECOVERY_FILE, MAX_KEY_FILE_BYTES)?;
        let key = VaultKey::recover(&locked, recovery).map_err(encryption(RECOVERY_FILE))?;
        Ok(Self { root, key })
    }

    /// Locks the vault's key under a new `password`, replacing the key
    /// file in one rename. The vault's files and its recovery key stay as
    /// they are, since the key itself is unchanged.
    ///
    /// # Errors
    ///
    /// [`VaultError::Encryption`] when the key can't be locked;
    /// [`VaultError::Io`] when the key file can't be written.
    pub fn set_password(
        &self,
        password: &Password,
        stretching: Stretching,
    ) -> Result<(), VaultError> {
        let root = self.root_as_opened()?;
        let locked = self
            .key
            .locked(password, stretching)
            .map_err(encryption(KEY_FILE))?;
        written(&root, &locked, KEY_FILE)?
            .persist(root.join(KEY_FILE))
            .map_err(placing(KEY_FILE))?;
        sync_folder(&root);
        Ok(())
    }

    /// The names of the vault's sealed files, in order. Anything else in
    /// the folder (links, folders, temporary files, files named otherwise)
    /// is left out.
    ///
    /// # Errors
    ///
    /// [`VaultError::Io`] when the files folder can't be read, and the
    /// errors of a files folder that is a link or no folder.
    pub fn names(&self) -> Result<Vec<SealedName>, VaultError> {
        let files = self.files()?;
        let mut names: Vec<SealedName> = fs::read_dir(&files)
            .map_err(io_at(FILES_FOLDER))?
            .filter_map(Result::ok)
            .filter(|item| item.file_type().is_ok_and(|kind| kind.is_file()))
            .filter_map(|item| SealedName::from_file_name(item.file_name().to_str()?))
            .collect();
        names.sort();
        Ok(names)
    }

    /// Opens the sealed file `name`: its path in the vault, its contents,
    /// and the fingerprint to hand back when replacing it.
    ///
    /// # Errors
    ///
    /// [`VaultError::Encryption`] when the file belongs to another vault
    /// or is damaged; [`VaultError::Io`] when it is missing
    /// ([`VaultError::is_not_found`]); [`VaultError::Symlink`],
    /// [`VaultError::NotAFile`] or [`VaultError::TooLarge`] when it is no
    /// ordinary sealed file.
    pub fn read(&self, name: &SealedName) -> Result<(SealedFile, Fingerprint), VaultError> {
        let target = self.files()?.join(name.file_name());
        let sealed = read_within(&target, &name.0, MAX_SEALED_BYTES)?;
        let file = self.key.open(&sealed).map_err(encryption(&name.0))?;
        Ok((file, Fingerprint::of(&sealed)))
    }

    /// Seals `contents` as a new file of the vault at `path`, under a new
    /// random name, and returns that name with the file's fingerprint. It
    /// never replaces a file.
    ///
    /// # Errors
    ///
    /// [`VaultError::Encryption`] when sealing fails; [`VaultError::Io`]
    /// when the file can't be written.
    pub fn add(
        &self,
        path: &str,
        contents: &[u8],
    ) -> Result<(SealedName, Fingerprint), VaultError> {
        const NEW_FILE: &str = "a new file";
        let files = self.files()?;
        let sealed = self
            .key
            .seal(path, contents)
            .map_err(encryption(NEW_FILE))?;
        let temporary = written(&files, &sealed, NEW_FILE)?;
        // The temporary file's own random letters name the sealed file, so
        // one source of randomness serves both and the name is already
        // known to be free in this folder.
        let letters = temporary.path().file_name().unwrap_or_default();
        let name = SealedName(
            letters
                .to_string_lossy()
                .trim_start_matches('.')
                .trim_end_matches(TEMPORARY_SUFFIX)
                .to_owned(),
        );
        temporary
            .persist_noclobber(files.join(name.file_name()))
            .map_err(placing(&name.0))?;
        sync_folder(&files);
        Ok((name, Fingerprint::of(&sealed)))
    }

    /// Seals `contents` at `path` in place of the sealed file `name`,
    /// provided the file on disk is still the `expected` fingerprint (any
    /// file, or none, for `None`). Returns the new fingerprint. A note
    /// saved or renamed keeps its random name this way.
    ///
    /// The write is atomic, and the file on disk is checked after the slow
    /// part, just before the rename, as for plain notes.
    ///
    /// # Errors
    ///
    /// [`VaultError::Changed`] or [`VaultError::Deleted`] when the file
    /// changed or vanished since it was read (nothing is written);
    /// [`VaultError::Symlink`] or [`VaultError::NotAFile`] when something
    /// else is at its name; [`VaultError::Encryption`] when sealing fails;
    /// [`VaultError::Io`] when the file can't be written.
    pub fn replace(
        &self,
        name: &SealedName,
        path: &str,
        contents: &[u8],
        expected: Option<Fingerprint>,
    ) -> Result<Fingerprint, VaultError> {
        let files = self.files()?;
        let target = files.join(name.file_name());
        let sealed = self.key.seal(path, contents).map_err(encryption(&name.0))?;
        let temporary = written(&files, &sealed, &name.0)?;

        let on_disk = match read_within(&target, &name.0, MAX_SEALED_BYTES) {
            Ok(bytes) => Some(Fingerprint::of(&bytes)),
            Err(error) if error.is_not_found() => None,
            Err(error) => return Err(error),
        };
        match (expected, on_disk) {
            (Some(_), None) => return Err(VaultError::Deleted(name.to_string())),
            (Some(expected), Some(found)) if expected != found => {
                return Err(VaultError::Changed(name.to_string()));
            }
            _ => {}
        }
        temporary.persist(&target).map_err(placing(&name.0))?;
        sync_folder(&files);
        Ok(Fingerprint::of(&sealed))
    }

    /// The vault folder, provided it still resolves where it was opened: a
    /// folder replaced by a link to elsewhere is refused.
    fn root_as_opened(&self) -> Result<PathBuf, VaultError> {
        let shown = self.root.display().to_string();
        let root = fs::canonicalize(&self.root).map_err(|error| VaultError::io(&shown, error))?;
        if root == self.root {
            Ok(root)
        } else {
            Err(VaultError::OutsideVault(shown))
        }
    }

    /// The folder of sealed files, checked to be a real folder inside the
    /// vault at the moment of use.
    fn files(&self) -> Result<PathBuf, VaultError> {
        let files = self.root_as_opened()?.join(FILES_FOLDER);
        let metadata = fs::symlink_metadata(&files).map_err(io_at(FILES_FOLDER))?;
        if metadata.file_type().is_symlink() {
            Err(VaultError::Symlink(FILES_FOLDER.to_owned()))
        } else if metadata.is_dir() {
            Ok(files)
        } else {
            Err(VaultError::NotAFolder(FILES_FOLDER.to_owned()))
        }
    }
}

/// `folder` resolved, provided it is a folder.
fn opened(folder: &Path) -> Result<PathBuf, VaultError> {
    let shown = folder.display().to_string();
    let root = fs::canonicalize(folder).map_err(|error| VaultError::io(&shown, error))?;
    if root.is_dir() {
        Ok(root)
    } else {
        Err(VaultError::NotAFolder(shown))
    }
}

/// The bytes of the regular file at `file`, at most `limit` of them;
/// `shown` names it in errors. A link is refused, never followed, and one
/// byte past the limit is read so a file that grows meanwhile is caught.
fn read_within(file: &Path, shown: &str, limit: u64) -> Result<Vec<u8>, VaultError> {
    let metadata = fs::symlink_metadata(file).map_err(io_at(shown))?;
    if metadata.file_type().is_symlink() {
        return Err(VaultError::Symlink(shown.to_owned()));
    }
    if !metadata.is_file() {
        return Err(VaultError::NotAFile(shown.to_owned()));
    }
    let mut bytes = Vec::new();
    File::open(file)
        .and_then(|opened| opened.take(limit + 1).read_to_end(&mut bytes))
        .map_err(io_at(shown))?;
    if bytes.len() as u64 > limit {
        return Err(VaultError::TooLarge(shown.to_owned()));
    }
    Ok(bytes)
}

/// A temporary file in `folder` holding `bytes`, synced to disk and ready
/// to be renamed into place; dropped, it removes itself. Its owner alone
/// reads and writes it. `shown` names what is being written in errors.
fn written(folder: &Path, bytes: &[u8], shown: &str) -> Result<NamedTempFile, VaultError> {
    let mut temporary = tempfile::Builder::new()
        .prefix(".")
        .suffix(TEMPORARY_SUFFIX)
        .rand_bytes(NAME_LENGTH)
        .tempfile_in(folder)
        .map_err(io_at(shown))?;
    temporary.write_all(bytes).map_err(io_at(shown))?;
    temporary.as_file().sync_all().map_err(io_at(shown))?;
    Ok(temporary)
}

/// Wraps an I/O failure on the file or folder named `name`.
fn io_at(name: &str) -> impl FnOnce(io::Error) -> VaultError + '_ {
    move |source| VaultError::io(name, source)
}

/// Wraps a failure to rename a written temporary file into place as
/// `name`.
fn placing(name: &str) -> impl FnOnce(tempfile::PersistError) -> VaultError + '_ {
    move |error| VaultError::io(name, error.error)
}

/// Wraps an encryption failure on the file named `name`.
fn encryption(name: &str) -> impl FnOnce(EncryptionError) -> VaultError + '_ {
    move |source| VaultError::Encryption {
        name: name.to_owned(),
        source,
    }
}

#[cfg(test)]
mod tests;
