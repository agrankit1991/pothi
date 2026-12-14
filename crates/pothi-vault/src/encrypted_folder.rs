// SPDX-License-Identifier: MIT OR Apache-2.0

//! The folder an encrypted vault keeps on disk (D61, D62): the vault's key,
//! locked, and the folder its entries are in.
//!
//! ```text
//! <folder>/vault-key.age            the key, locked under the password
//! <folder>/vault-key.recovery.age   the key, locked under the recovery key
//! <folder>/files/                   the vault's entries, sealed
//! ```
//!
//! Both key files are age files (`pothi-encryption`). They are written as
//! notes are: a temporary file in the same folder, synced, then renamed
//! into place, never through a link.

use crate::VaultError;
use crate::vault::sync_folder;
use pothi_encryption::{EncryptionError, Password, RecoveryKey, Stretching, VaultKey};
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

/// The folder holding the vault's entries.
const FILES_FOLDER: &str = "files";

/// The largest key file Pothi reads; a real one is under 4 KiB.
const MAX_KEY_FILE_BYTES: u64 = 64 * 1024;

/// An encrypted vault's folder with its key out of the key file.
#[derive(Debug)]
pub(crate) struct Unlocked {
    /// The vault folder, canonical: absolute, with links resolved.
    pub(crate) folder: PathBuf,
    /// The folder the vault's entries are in, inside `folder`.
    pub(crate) files: PathBuf,
    /// The key that seals and opens the vault's entries.
    pub(crate) key: VaultKey,
}

/// Whether `folder` is an encrypted vault, so opening it asks for a
/// password where a plain folder opens at once.
pub(crate) fn holds_a_vault(folder: &Path) -> bool {
    fs::symlink_metadata(folder.join(KEY_FILE)).is_ok_and(|metadata| metadata.is_file())
}

/// Checks that a new encrypted vault can be made in `folder`, so a folder
/// in use is refused before the user is asked for a password. A folder
/// that is missing passes: [`create`] makes it. Nothing is made or
/// changed.
///
/// # Errors
///
/// [`VaultError::NotEmpty`] when the folder holds anything, a vault
/// included; [`VaultError::NotAFolder`] when it is a file;
/// [`VaultError::Io`] when it can't be read.
pub(crate) fn ensure_free(folder: &Path) -> Result<(), VaultError> {
    let shown = folder.display().to_string();
    match fs::read_dir(folder) {
        Ok(mut entries) => match entries.next() {
            Some(_) => Err(VaultError::NotEmpty(shown)),
            None => Ok(()),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotADirectory => {
            Err(VaultError::NotAFolder(shown))
        }
        Err(error) => Err(VaultError::io(&shown, error)),
    }
}

/// Makes `folder` a new encrypted vault with a fresh key locked under
/// `password`, and returns it unlocked with the recovery key, which is
/// stored nowhere.
///
/// `folder` is created when missing (its parent must exist) and must be
/// empty, so a vault never mixes with other files. Folders are made for
/// their owner only, and files likewise.
///
/// # Errors
///
/// [`VaultError::NotEmpty`] when the folder holds anything;
/// [`VaultError::NotAFolder`] when it is a file; [`VaultError::Io`] when
/// it can't be made or written; [`VaultError::Encryption`] when the key
/// can't be locked.
pub(crate) fn create(
    folder: &Path,
    password: &Password,
    stretching: Stretching,
) -> Result<(Unlocked, RecoveryKey), VaultError> {
    let shown = folder.display().to_string();
    match DirBuilder::new().mode(0o700).create(folder) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
            return Err(VaultError::io(&shown, error));
        }
        _ => {}
    }
    let root = resolved(folder)?;
    ensure_free(folder)?;
    let key = VaultKey::generate();
    let recovery = RecoveryKey::generate();
    let for_recovery = key
        .locked_for_recovery(&recovery)
        .map_err(encryption(RECOVERY_FILE))?;
    let locked = key
        .locked(password, stretching)
        .map_err(encryption(KEY_FILE))?;
    let files = root.join(FILES_FOLDER);
    DirBuilder::new()
        .mode(0o700)
        .create(&files)
        .map_err(io_at(FILES_FOLDER))?;
    written(&root, &for_recovery, RECOVERY_FILE)?
        .persist_noclobber(root.join(RECOVERY_FILE))
        .map_err(placing(RECOVERY_FILE))?;
    // The key file goes last: it is what marks the folder as a vault, so a
    // crash before it leaves a folder Pothi takes for no vault.
    written(&root, &locked, KEY_FILE)?
        .persist_noclobber(root.join(KEY_FILE))
        .map_err(placing(KEY_FILE))?;
    sync_folder(&root);
    let unlocked = Unlocked {
        folder: root,
        files,
        key,
    };
    Ok((unlocked, recovery))
}

/// Unlocks the vault in `folder` with its password.
///
/// # Errors
///
/// [`VaultError::Encryption`] holding [`EncryptionError::WrongPassword`]
/// for any other password, or another reason when the key file is damaged;
/// [`VaultError::Io`] when the folder, its key file or its files folder is
/// missing; [`VaultError::Symlink`], [`VaultError::NotAFile`],
/// [`VaultError::NotAFolder`] or [`VaultError::TooLarge`] when one of them
/// is something else.
pub(crate) fn unlock(folder: &Path, password: &Password) -> Result<Unlocked, VaultError> {
    let root = resolved(folder)?;
    let locked = read_within(&root.join(KEY_FILE), KEY_FILE, MAX_KEY_FILE_BYTES)?;
    let key = VaultKey::unlock(&locked, password).map_err(encryption(KEY_FILE))?;
    unlocked(root, key)
}

/// Unlocks the vault in `folder` with its recovery key, for a user who
/// lost the password.
///
/// # Errors
///
/// As [`unlock`], for the recovery file, with
/// [`EncryptionError::WrongRecoveryKey`] for another vault's key.
pub(crate) fn recover(folder: &Path, recovery: &RecoveryKey) -> Result<Unlocked, VaultError> {
    let root = resolved(folder)?;
    let locked = read_within(&root.join(RECOVERY_FILE), RECOVERY_FILE, MAX_KEY_FILE_BYTES)?;
    let key = VaultKey::recover(&locked, recovery).map_err(encryption(RECOVERY_FILE))?;
    unlocked(root, key)
}

/// Locks `key`, the key of the vault in `folder`, under a new `password`,
/// replacing the key file in one rename. The vault's entries and its
/// recovery key stay as they are, since the key itself is unchanged.
///
/// # Errors
///
/// [`VaultError::OutsideVault`] when `folder` no longer resolves to
/// itself; [`VaultError::Encryption`] when the key can't be locked;
/// [`VaultError::Io`] when the key file can't be written.
pub(crate) fn set_password(
    folder: &Path,
    key: &VaultKey,
    password: &Password,
    stretching: Stretching,
) -> Result<(), VaultError> {
    let shown = folder.display().to_string();
    let root = fs::canonicalize(folder).map_err(|error| VaultError::io(&shown, error))?;
    if root != folder {
        return Err(VaultError::OutsideVault(shown));
    }
    let locked = key
        .locked(password, stretching)
        .map_err(encryption(KEY_FILE))?;
    written(&root, &locked, KEY_FILE)?
        .persist(root.join(KEY_FILE))
        .map_err(placing(KEY_FILE))?;
    sync_folder(&root);
    Ok(())
}

/// The vault in `root` with `key`, provided its files folder is a real
/// folder: a link there would lead the vault's entries elsewhere.
fn unlocked(root: PathBuf, key: VaultKey) -> Result<Unlocked, VaultError> {
    let files = root.join(FILES_FOLDER);
    let metadata = fs::symlink_metadata(&files).map_err(io_at(FILES_FOLDER))?;
    if metadata.file_type().is_symlink() {
        Err(VaultError::Symlink(FILES_FOLDER.to_owned()))
    } else if metadata.is_dir() {
        Ok(Unlocked {
            folder: root,
            files,
            key,
        })
    } else {
        Err(VaultError::NotAFolder(FILES_FOLDER.to_owned()))
    }
}

/// `folder` resolved, provided it is a folder.
fn resolved(folder: &Path) -> Result<PathBuf, VaultError> {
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
        .suffix(".pothi-tmp")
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
