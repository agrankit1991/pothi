// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where a folder of readable notes is encrypted to (D74): a new encrypted
//! vault beside it, so the folder itself is never written to. The app
//! makes the vault, copies the folder's contents in and checks them
//! (`import_flow.rs`); this module settles the two places before a
//! password is asked for.

use pothi_vault::{Vault, VaultError};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// How many names are tried for the new vault before giving up.
const NAMES_TRIED: u32 = 99;

/// A folder to encrypt and the folder its encrypted vault is made in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderEncryption {
    /// The folder of readable notes, as it really is on disk, links
    /// resolved.
    pub(crate) source: PathBuf,
    /// The new vault's folder beside it, missing or empty.
    pub(crate) vault: PathBuf,
}

/// Why a folder can't be encrypted.
#[derive(Debug)]
pub(crate) enum Refusal {
    /// It can't be read as a folder; the error says how.
    Unreadable(VaultError),
    /// It is an encrypted vault already.
    AlreadyEncrypted(PathBuf),
    /// Nothing can be made beside it: it has no parent folder or no name,
    /// or every name tried for the vault is taken.
    NoPlaceBeside(PathBuf),
}

impl FolderEncryption {
    /// Settles where `folder` is encrypted to: the first of
    /// `<name>-encrypted`, `<name>-encrypted-2` and so on beside it that is
    /// missing or empty. Nothing is made or changed.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when `folder` is no readable folder, is an encrypted
    /// vault, or has no free place beside it.
    pub(crate) fn of(folder: &Path) -> Result<Self, Refusal> {
        let shown = || folder.display().to_string();
        let source = std::fs::canonicalize(folder).map_err(|source| {
            Refusal::Unreadable(VaultError::Io {
                path: shown(),
                source,
            })
        })?;
        if !source.is_dir() {
            return Err(Refusal::Unreadable(VaultError::NotAFolder(shown())));
        }
        if Vault::is_encrypted_at(&source) {
            return Err(Refusal::AlreadyEncrypted(source));
        }
        let place = source.parent().zip(source.file_name());
        let vault = place.and_then(|(parent, name)| {
            (1..=NAMES_TRIED)
                .map(|number| parent.join(vault_name(name.to_os_string(), number)))
                .find(|candidate| Vault::ensure_free_for_encrypted(candidate).is_ok())
        });
        match vault {
            Some(vault) => Ok(Self { source, vault }),
            None => Err(Refusal::NoPlaceBeside(source)),
        }
    }
}

/// The `number`th name tried for the vault of a folder called `name`.
fn vault_name(mut name: OsString, number: u32) -> OsString {
    name.push("-encrypted");
    if number > 1 {
        name.push(format!("-{number}"));
    }
    name
}

#[cfg(test)]
mod tests;
