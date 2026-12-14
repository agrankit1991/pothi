// SPDX-License-Identifier: MIT OR Apache-2.0

//! Encrypted vaults (D52, D62): making one, unlocking it, and giving it a
//! new password. Once unlocked it is a [`Vault`] like any other; only its
//! layout on disk differs.

use super::Vault;
use crate::VaultError;
use crate::encrypted_folder::{self, Unlocked};
use crate::layout::Sealed;
use pothi_encryption::{Password, RecoveryKey, Stretching};
use std::path::Path;
use std::sync::Arc;

impl Vault {
    /// Whether `folder` is an encrypted vault, so opening it asks for a
    /// password where a plain folder opens at once.
    #[must_use]
    pub fn is_encrypted_at(folder: &Path) -> bool {
        encrypted_folder::holds_a_vault(folder)
    }

    /// Checks that a new encrypted vault can be made in `folder`, so the
    /// user hears of a folder in use when they pick it, before a password
    /// is asked for. A folder that is missing passes, since
    /// [`Vault::create_encrypted`] makes it. Nothing is made or changed.
    ///
    /// # Errors
    ///
    /// [`VaultError::NotEmpty`] when the folder holds anything, a vault
    /// included; [`VaultError::NotAFolder`] when it is a file;
    /// [`VaultError::Io`] when it can't be read.
    pub fn ensure_free_for_encrypted(folder: &Path) -> Result<(), VaultError> {
        encrypted_folder::ensure_free(folder)
    }

    /// Makes `folder` a new encrypted vault with a fresh key locked under
    /// `password`, and returns it unlocked with its recovery key, which is
    /// stored nowhere: the caller shows it to the user once.
    ///
    /// `folder` is created when missing (its parent must exist) and must be
    /// empty, so a vault never mixes with other files. With
    /// [`Stretching::Full`] this takes about a second, so it belongs off
    /// the UI thread.
    ///
    /// # Errors
    ///
    /// [`VaultError::NotEmpty`] when the folder holds anything;
    /// [`VaultError::NotAFolder`] when it is a file; [`VaultError::Io`]
    /// when it can't be made or written; [`VaultError::Encryption`] when
    /// the key can't be locked.
    pub fn create_encrypted(
        folder: &Path,
        password: &Password,
        stretching: Stretching,
    ) -> Result<(Self, RecoveryKey), VaultError> {
        let (unlocked, recovery) = encrypted_folder::create(folder, password, stretching)?;
        Ok((Self::sealed(unlocked), recovery))
    }

    /// Unlocks the encrypted vault in `folder` with its password. It takes
    /// as long as locking did (about a second), so it belongs off the UI
    /// thread. Dropping the vault and every clone of it forgets the key,
    /// which is how a vault locks.
    ///
    /// # Errors
    ///
    /// [`VaultError::Encryption`] for a wrong password
    /// ([`VaultError::is_wrong_password`]) or a damaged key file;
    /// [`VaultError::Io`] when the folder, its key file or its files folder
    /// is missing; [`VaultError::Symlink`], [`VaultError::NotAFile`],
    /// [`VaultError::NotAFolder`] or [`VaultError::TooLarge`] when one of
    /// them is something else.
    pub fn unlock(folder: &Path, password: &Password) -> Result<Self, VaultError> {
        encrypted_folder::unlock(folder, password).map(Self::sealed)
    }

    /// Unlocks the encrypted vault in `folder` with its recovery key, for a
    /// user who lost the password; [`set_password`](Self::set_password)
    /// then gives the vault a new one.
    ///
    /// # Errors
    ///
    /// As [`unlock`](Self::unlock), for the recovery file, with
    /// [`pothi_encryption::EncryptionError::WrongRecoveryKey`] for another
    /// vault's key.
    pub fn recover(folder: &Path, recovery: &RecoveryKey) -> Result<Self, VaultError> {
        encrypted_folder::recover(folder, recovery).map(Self::sealed)
    }

    /// Whether the vault's names and files are sealed on disk. Such a
    /// vault's note names are secret: they belong in no log record and no
    /// file outside the vault.
    #[must_use]
    pub fn is_encrypted(&self) -> bool {
        self.layout.key().is_some()
    }

    /// Locks the vault's key under a new `password`, replacing the key file
    /// in one rename. The vault's notes and its recovery key stay as they
    /// are.
    ///
    /// # Errors
    ///
    /// [`VaultError::NotEncrypted`] for a plain vault;
    /// [`VaultError::Encryption`] when the key can't be locked;
    /// [`VaultError::Io`] or [`VaultError::OutsideVault`] when the key
    /// file can't be written where the vault was opened.
    pub fn set_password(
        &self,
        password: &Password,
        stretching: Stretching,
    ) -> Result<(), VaultError> {
        let key = self
            .layout
            .key()
            .ok_or_else(|| VaultError::NotEncrypted(self.folder.display().to_string()))?;
        encrypted_folder::set_password(&self.folder, key, password, stretching)
    }

    /// The vault over an unlocked folder.
    fn sealed(unlocked: Unlocked) -> Self {
        Self {
            folder: unlocked.folder,
            root: unlocked.files,
            layout: Arc::new(Sealed::new(unlocked.key)),
        }
    }
}

#[cfg(test)]
mod tests;
