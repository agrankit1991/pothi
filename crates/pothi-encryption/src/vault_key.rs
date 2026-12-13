// SPDX-License-Identifier: MIT OR Apache-2.0

//! A vault's one key: made once, kept on disk only locked, and used to
//! seal and open every file of the vault (D56).

use crate::error::EncryptionError;
use crate::password::{MOST_LOG_N, Password, Stretching};
use crate::recovery_key::RecoveryKey;
use crate::sealed_file::SealedFile;
use age::secrecy::ExposeSecret;
use age::stream::StreamReader;
use age::{DecryptError, Decryptor, Encryptor, Identity, Recipient, pq, scrypt};
use std::io::{BufRead, BufReader, Read, Write};
use zeroize::Zeroizing;

/// How much of a file's plaintext is read to tell its name: what age
/// decrypts as one piece, which holds the name of any entry a person would
/// make.
const NAME_READ: u64 = 64 * 1024;

/// The key every file of one encrypted vault is sealed under: an age
/// post-quantum identity (ML-KEM-768 with X25519). It lives in memory
/// while the vault is unlocked and is never printed; on disk it exists
/// only [`locked`](Self::locked) under the password and
/// [`locked_for_recovery`](Self::locked_for_recovery).
pub struct VaultKey {
    identity: pq::Identity,
}

impl VaultKey {
    /// Makes the key of a new vault, from the system's randomness.
    #[must_use]
    pub fn generate() -> Self {
        Self {
            identity: pq::Identity::generate(),
        }
    }

    /// The key locked under `password`, as the bytes of the vault's key
    /// file: an age file encrypted to the passphrase, holding the key as
    /// an age identity file. `stretching` sets what each guess at the
    /// password costs; with [`Stretching::Full`] this takes about a
    /// second and 1 GiB of memory, so it belongs off the UI thread.
    ///
    /// # Errors
    ///
    /// [`EncryptionError::Sealing`] when encrypting fails.
    pub fn locked(
        &self,
        password: &Password,
        stretching: Stretching,
    ) -> Result<Vec<u8>, EncryptionError> {
        let mut recipient = scrypt::Recipient::new(password.secret());
        recipient.set_work_factor(stretching.log_n());
        encrypt(&recipient, &self.identity_file())
    }

    /// Unlocks a key from the bytes [`locked`](Self::locked) made. It
    /// takes as long as locking did, so it belongs off the UI thread.
    ///
    /// # Errors
    ///
    /// [`EncryptionError::WrongPassword`] for any other password, after
    /// the full work; [`EncryptionError::TooCostly`] when the bytes ask
    /// for more than twice the work [`Stretching::Full`] takes;
    /// [`EncryptionError::Damaged`] when they are no locked key.
    pub fn unlock(locked: &[u8], password: &Password) -> Result<Self, EncryptionError> {
        let decryptor = Decryptor::new_buffered(locked).map_err(|_| EncryptionError::Damaged)?;
        if !decryptor.is_scrypt() {
            return Err(EncryptionError::Damaged);
        }
        let mut identity = scrypt::Identity::new(password.secret());
        identity.set_max_work_factor(MOST_LOG_N);
        let key = decrypt(decryptor, &identity).map_err(|error| match error {
            EncryptionError::WrongKey => EncryptionError::WrongPassword,
            other => other,
        })?;
        Self::from_identity_file(&key)
    }

    /// The key locked under `recovery`, as the bytes of the vault's
    /// recovery file: an age file encrypted to the recovery key.
    ///
    /// # Errors
    ///
    /// [`EncryptionError::Sealing`] when encrypting fails.
    pub fn locked_for_recovery(&self, recovery: &RecoveryKey) -> Result<Vec<u8>, EncryptionError> {
        encrypt(&recovery.recipient(), &self.identity_file())
    }

    /// Unlocks a key from the bytes
    /// [`locked_for_recovery`](Self::locked_for_recovery) made, when the
    /// password is lost.
    ///
    /// # Errors
    ///
    /// [`EncryptionError::WrongRecoveryKey`] for another vault's recovery
    /// key; [`EncryptionError::Damaged`] when the bytes are no locked key.
    pub fn recover(locked: &[u8], recovery: &RecoveryKey) -> Result<Self, EncryptionError> {
        let decryptor = Decryptor::new_buffered(locked).map_err(|_| EncryptionError::Damaged)?;
        let key = decrypt(decryptor, recovery.identity()).map_err(|error| match error {
            EncryptionError::WrongKey => EncryptionError::WrongRecoveryKey,
            other => other,
        })?;
        Self::from_identity_file(&key)
    }

    /// Encrypts one file of the vault: `contents`, with `name` (what the
    /// file's user calls it) inside the ciphertext, since the file on disk
    /// has a random name. Every call gives different bytes.
    ///
    /// # Errors
    ///
    /// [`EncryptionError::Sealing`] when encrypting fails.
    pub fn seal(&self, name: &str, contents: &[u8]) -> Result<Vec<u8>, EncryptionError> {
        let plaintext = Zeroizing::new(SealedFile::plaintext(name, contents));
        encrypt(&self.identity.to_public(), &plaintext)
    }

    /// Decrypts a file [`seal`](Self::seal) made, giving back its name and
    /// contents. The whole file is checked: bytes changed or cut off
    /// anywhere fail.
    ///
    /// # Errors
    ///
    /// [`EncryptionError::WrongKey`] for a file of another vault;
    /// [`EncryptionError::Damaged`] for bytes that are no sealed file, or
    /// were changed since.
    pub fn open(&self, sealed: &[u8]) -> Result<SealedFile, EncryptionError> {
        let decryptor = Decryptor::new_buffered(sealed).map_err(|_| EncryptionError::Damaged)?;
        SealedFile::read(&decrypt(decryptor, &self.identity)?)
    }

    /// The name sealed in the file `sealed` reads, told from the file's
    /// start alone, so listing a vault costs the same for a large image as
    /// for a short note. At most the file's first 64 KiB of contents are
    /// decrypted, and no more of `sealed` is read than that takes.
    ///
    /// The name is authentic: age checks the part of the file it lies in on
    /// its own. The rest of the file is not looked at, so a file cut off or
    /// changed further on still tells its name and fails
    /// [`open`](Self::open).
    ///
    /// # Errors
    ///
    /// [`EncryptionError::WrongKey`] for a file of another vault;
    /// [`EncryptionError::Damaged`] for bytes that are no sealed file, that
    /// can't be read, or whose start was changed.
    pub fn name_of(&self, sealed: impl Read) -> Result<String, EncryptionError> {
        let decryptor = Decryptor::new_buffered(BufReader::new(sealed))
            .map_err(|_| EncryptionError::Damaged)?;
        let mut start = Zeroizing::new(Vec::new());
        reader(decryptor, &self.identity)?
            .take(NAME_READ)
            .read_to_end(&mut start)
            .map_err(|_| EncryptionError::Damaged)?;
        SealedFile::name_at_start(&start)
    }

    /// The key as an age identity file: its one line, as `rage -i` reads
    /// it.
    fn identity_file(&self) -> Zeroizing<Vec<u8>> {
        let mut file = Zeroizing::new(
            self.identity
                .to_string()
                .expose_secret()
                .as_bytes()
                .to_vec(),
        );
        file.push(b'\n');
        file
    }

    /// Reads the key back from its identity file.
    fn from_identity_file(file: &[u8]) -> Result<Self, EncryptionError> {
        std::str::from_utf8(file)
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .map(|identity| Self { identity })
            .ok_or(EncryptionError::Damaged)
    }
}

impl std::fmt::Debug for VaultKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("VaultKey(..)")
    }
}

/// `plaintext` as an age file only `recipient` opens.
fn encrypt(recipient: &dyn Recipient, plaintext: &[u8]) -> Result<Vec<u8>, EncryptionError> {
    let written = |encryptor: Encryptor| -> std::io::Result<Vec<u8>> {
        let mut writer = encryptor.wrap_output(Vec::new())?;
        writer.write_all(plaintext)?;
        writer.finish()
    };
    Encryptor::with_recipients(std::iter::once(recipient))
        .ok()
        .and_then(|encryptor| written(encryptor).ok())
        .ok_or(EncryptionError::Sealing)
}

/// A reader of what the age file behind `decryptor` holds, opened with
/// `identity`. It decrypts as it is read, 64 KiB at a time.
fn reader<R: BufRead>(
    decryptor: Decryptor<R>,
    identity: &dyn Identity,
) -> Result<StreamReader<R>, EncryptionError> {
    decryptor
        .decrypt(std::iter::once(identity))
        .map_err(|error| match error {
            DecryptError::NoMatchingKeys
            | DecryptError::DecryptionFailed
            | DecryptError::KeyDecryptionFailed => EncryptionError::WrongKey,
            DecryptError::ExcessiveWork { .. } => EncryptionError::TooCostly,
            _ => EncryptionError::Damaged,
        })
}

/// What the age file behind `decryptor` holds, opened with `identity`.
/// The plaintext is wiped from memory when dropped.
fn decrypt(
    decryptor: Decryptor<&[u8]>,
    identity: &dyn Identity,
) -> Result<Zeroizing<Vec<u8>>, EncryptionError> {
    let mut plaintext = Zeroizing::new(Vec::new());
    reader(decryptor, identity)?
        .read_to_end(&mut plaintext)
        .map_err(|_| EncryptionError::Damaged)?;
    Ok(plaintext)
}

#[cfg(test)]
mod tests;
