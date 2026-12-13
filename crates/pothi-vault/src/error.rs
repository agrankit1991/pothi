// SPDX-License-Identifier: MIT OR Apache-2.0

//! What can go wrong in a vault, typed so the app can answer each case: a
//! conflict asks the user what to keep, anything else is reported.

use pothi_encryption::EncryptionError;
use std::io;

/// Why a string is not a [`VaultPath`](crate::VaultPath).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    /// The path names nothing.
    #[error("the path is empty")]
    Empty,
    /// A component is empty, `.` or `..`, or holds a NUL byte: the path could
    /// leave the vault or name something ambiguous.
    #[error("`{0}` is not a valid part of a path inside the vault")]
    Component(String),
}

/// A vault operation that failed.
///
/// Paths in messages are vault-relative or the vault folder itself; note
/// contents never appear.
#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    /// The folder to open as a vault is missing or is a file.
    #[error("{0} is not a folder")]
    NotAFolder(String),
    /// The path resolves outside the vault, through a symbolic link.
    #[error("{0} leads outside the vault")]
    OutsideVault(String),
    /// The note is a symbolic link, which Pothi neither writes through nor
    /// replaces.
    #[error("{0} is a link; Pothi only writes regular files")]
    Symlink(String),
    /// The path is a folder, pipe or device rather than a regular file.
    #[error("{0} is not a regular file")]
    NotAFile(String),
    /// The note has no write permission, which Pothi respects rather than
    /// replacing the file.
    #[error("{0} is read-only")]
    ReadOnly(String),
    /// The note's text on disk differs from what was read: another program
    /// changed it.
    #[error("{0} changed on disk since it was opened")]
    Changed(String),
    /// The note was deleted or moved on disk since it was read.
    #[error("{0} was deleted on disk since it was opened")]
    Deleted(String),
    /// Something is already at the path a note or folder was to be created
    /// at or renamed to; Pothi never replaces it.
    #[error("{0} already exists")]
    Exists(String),
    /// A folder was to move into itself or into one of its own folders.
    #[error("{0} can't move into itself")]
    IntoItself(String),
    /// The desktop's trash could not take the note or folder.
    #[error("{path} could not be moved to the trash: {reason}")]
    Trash {
        /// The vault-relative path.
        path: String,
        /// What the trash reported.
        reason: String,
    },
    /// The note's bytes are not UTF-8 text.
    #[error("{0} is not UTF-8 text")]
    NotText(String),
    /// The image is larger than Pothi reads (`MAX_IMAGE_BYTES`).
    #[error("{0} is too large to show")]
    TooLarge(String),
    /// The folder an encrypted vault was to be made in already holds
    /// something; Pothi never mixes a vault into other files.
    #[error("{0} is not empty")]
    NotEmpty(String),
    /// The folder to open as a plain vault is an encrypted one, which opens
    /// with its password.
    #[error("{0} is an encrypted vault")]
    Encrypted(String),
    /// A password was to be set on a plain vault, which has none.
    #[error("{0} is not an encrypted vault")]
    NotEncrypted(String),
    /// A key or file of an encrypted vault could not be unlocked, opened or
    /// sealed. `name` is the key file's name or the note's path in the
    /// vault.
    #[error("{name}: {source}")]
    Encryption {
        /// The key file's name, or the vault-relative path.
        name: String,
        /// What went wrong.
        #[source]
        source: EncryptionError,
    },
    /// The operating system refused to watch the vault for changes.
    #[error("changes made outside Pothi won't show: {0}")]
    Watch(String),
    /// The file system refused an operation.
    #[error("{path}: {source}")]
    Io {
        /// The vault-relative path, or the vault folder, involved.
        path: String,
        /// What the operating system reported.
        #[source]
        source: io::Error,
    },
}

impl VaultError {
    /// Whether the failure is a missing file or folder, so a caller can tell
    /// an entry deleted on disk from one it could not read.
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Io { source, .. } if source.kind() == io::ErrorKind::NotFound)
    }

    /// Whether the failure is a wrong password for an encrypted vault, so
    /// the app asks again where anything else is reported.
    #[must_use]
    pub fn is_wrong_password(&self) -> bool {
        matches!(
            self,
            Self::Encryption {
                source: EncryptionError::WrongPassword,
                ..
            }
        )
    }

    /// Whether the failure is a recovery key that is not the vault's, so
    /// the app asks again where anything else is reported.
    #[must_use]
    pub fn is_wrong_recovery_key(&self) -> bool {
        matches!(
            self,
            Self::Encryption {
                source: EncryptionError::WrongRecoveryKey,
                ..
            }
        )
    }

    /// What went wrong, without naming what it happened to: for a log
    /// record about an encrypted vault, whose notes' names are secret.
    #[must_use]
    pub fn without_subject(&self) -> String {
        let shown = self.to_string();
        let rest = shown.strip_prefix(self.subject()).unwrap_or(&shown);
        rest.trim_start_matches([':', ' ']).to_owned()
    }

    /// The path or name the message opens with.
    fn subject(&self) -> &str {
        match self {
            Self::NotAFolder(subject)
            | Self::OutsideVault(subject)
            | Self::Symlink(subject)
            | Self::NotAFile(subject)
            | Self::ReadOnly(subject)
            | Self::Changed(subject)
            | Self::Deleted(subject)
            | Self::Exists(subject)
            | Self::IntoItself(subject)
            | Self::NotText(subject)
            | Self::TooLarge(subject)
            | Self::NotEmpty(subject)
            | Self::Encrypted(subject)
            | Self::NotEncrypted(subject)
            | Self::Trash { path: subject, .. }
            | Self::Encryption { name: subject, .. }
            | Self::Io { path: subject, .. } => subject,
            Self::Watch(_) => "",
        }
    }

    /// Wraps an I/O failure on `path` with the path for the message.
    pub(crate) fn io(path: impl Into<String>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

#[cfg(test)]
mod tests;
