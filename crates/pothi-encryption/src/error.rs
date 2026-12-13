// SPDX-License-Identifier: MIT OR Apache-2.0

//! Why locking, unlocking, sealing or opening did not happen.

/// Why an encrypted vault's key or file could not be used. The messages
/// name no path and no secret, so they are safe to log.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EncryptionError {
    /// The password does not unlock this key. Reported only after the full
    /// work of turning the password into a key, so every guess costs the
    /// same.
    #[error("the password is wrong")]
    WrongPassword,
    /// The recovery key does not unlock this key.
    #[error("the recovery key does not belong to this vault")]
    WrongRecoveryKey,
    /// The text is not a recovery key: a character was left out or
    /// mistyped (the key carries a checksum).
    #[error("this is not a recovery key")]
    NotARecoveryKey,
    /// The file was sealed under another vault's key.
    #[error("the file belongs to another vault")]
    WrongKey,
    /// The bytes are not what Pothi wrote: cut short, changed, or never an
    /// encrypted file of a vault.
    #[error("the file is damaged or was not written by Pothi")]
    Damaged,
    /// The locked key asks for more work to unlock than a key locked on
    /// any ordinary computer would, as a file crafted to stall Pothi does.
    #[error("unlocking this key would take an unreasonable amount of work")]
    TooCostly,
    /// Encrypting failed; the system could not supply what it needs.
    #[error("encrypting failed")]
    Sealing,
}
