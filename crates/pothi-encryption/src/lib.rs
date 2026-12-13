// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's vault encryption (D52, D56): what turns an encrypted vault's
//! files into notes and back, and nothing about where those files live.
//!
//! A vault has one [`VaultKey`]. It encrypts every file of the vault
//! ([`VaultKey::seal`]) and is itself kept on disk only locked: once under
//! the user's [`Password`] and once under a [`RecoveryKey`] the user wrote
//! down. Everything written is a standard age file (<https://age-encryption.org/v1>)
//! with a post-quantum key (ML-KEM-768 with X25519), so the `rage` command
//! reads a vault without Pothi.
//!
//! Secrets stay in memory: nothing here reads or writes a file, and the
//! types that hold a secret print none of it.

mod error;
mod password;
mod recovery_key;
mod sealed_file;
mod vault_key;

pub use error::EncryptionError;
pub use password::{Password, Stretching};
pub use recovery_key::RecoveryKey;
pub use sealed_file::SealedFile;
pub use vault_key::VaultKey;
