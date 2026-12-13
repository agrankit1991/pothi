// SPDX-License-Identifier: MIT OR Apache-2.0

//! The key a user writes down when a vault is made, for the day the
//! password is forgotten (D56).

use crate::error::EncryptionError;
use age::pq;
use age::secrecy::ExposeSecret;
use zeroize::Zeroizing;

/// A second way into a vault: a random key shown once, when the vault is
/// made, to be written down and kept away from the computer. It is an age
/// identity, so the copy of the vault's key locked under it opens with
/// `rage` too, and its text ends in a checksum that catches a mistyped
/// character.
pub struct RecoveryKey {
    identity: pq::Identity,
}

impl RecoveryKey {
    /// Makes a new random key.
    #[must_use]
    pub fn generate() -> Self {
        Self {
            identity: pq::Identity::generate(),
        }
    }

    /// The key as the user writes it down: one word of capitals and
    /// digits starting `AGE-SECRET-KEY-PQ-1`. It is wiped from memory when
    /// dropped; the caller shows it and keeps no copy.
    #[must_use]
    pub fn written(&self) -> Zeroizing<String> {
        Zeroizing::new(self.identity.to_string().expose_secret().to_owned())
    }

    /// Reads a key back from what the user typed: spaces and line breaks
    /// anywhere are dropped and small letters read as capitals, since
    /// people copy a long key in groups.
    ///
    /// # Errors
    ///
    /// [`EncryptionError::NotARecoveryKey`] when the text is no key: a
    /// character is missing or mistyped.
    pub fn read(typed: &str) -> Result<Self, EncryptionError> {
        let written: Zeroizing<String> = Zeroizing::new(
            typed
                .chars()
                .filter(|character| !character.is_whitespace())
                .map(|character| character.to_ascii_uppercase())
                .collect(),
        );
        written
            .parse()
            .map(|identity| Self { identity })
            .map_err(|_| EncryptionError::NotARecoveryKey)
    }

    /// What a vault's key is encrypted to, so only this key opens it.
    pub(crate) fn recipient(&self) -> pq::Recipient {
        self.identity.to_public()
    }

    /// The identity that decrypts what was encrypted to
    /// [`recipient`](Self::recipient).
    pub(crate) fn identity(&self) -> &pq::Identity {
        &self.identity
    }
}

impl std::fmt::Debug for RecoveryKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("RecoveryKey(..)")
    }
}

#[cfg(test)]
mod tests;
