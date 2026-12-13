// SPDX-License-Identifier: MIT OR Apache-2.0

//! What one encrypted file of a vault holds once opened, and how that is
//! laid out before encryption. An encrypted vault's files have random
//! names (D56), so each carries its own path inside its ciphertext.

use crate::error::EncryptionError;

/// The first bytes of every file's plaintext, naming the layout and its
/// version, so a later layout can be told from this one.
const HEADER: &str = "pothi-file 1 ";

/// One file of an encrypted vault, decrypted: where it belongs in the
/// vault and what it holds.
///
/// Before encryption it is laid out as text a person recovering a note
/// with `rage` can read: a line `pothi-file 1 <n>`, where `n` is the
/// path's length in bytes, then the path, a line break, and the contents.
#[derive(PartialEq, Eq)]
pub struct SealedFile {
    /// The file's path within its vault, as the vault names it.
    pub path: String,
    /// The file's bytes: a note's text, an image, a version.
    pub contents: Vec<u8>,
}

impl SealedFile {
    /// The bytes to encrypt for a file at `path` holding `contents`.
    pub(crate) fn plaintext(path: &str, contents: &[u8]) -> Vec<u8> {
        let start = format!("{HEADER}{}\n{path}\n", path.len());
        let mut plaintext = Vec::with_capacity(start.len() + contents.len());
        plaintext.extend_from_slice(start.as_bytes());
        plaintext.extend_from_slice(contents);
        plaintext
    }

    /// Reads back what [`plaintext`](Self::plaintext) laid out.
    ///
    /// # Errors
    ///
    /// [`EncryptionError::Damaged`] when the bytes are laid out any other
    /// way.
    pub(crate) fn read(plaintext: &[u8]) -> Result<Self, EncryptionError> {
        let rest = plaintext
            .strip_prefix(HEADER.as_bytes())
            .ok_or(EncryptionError::Damaged)?;
        let line_end = rest
            .iter()
            .position(|byte| *byte == b'\n')
            .ok_or(EncryptionError::Damaged)?;
        let length: usize = std::str::from_utf8(&rest[..line_end])
            .ok()
            .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|digits| digits.parse().ok())
            .ok_or(EncryptionError::Damaged)?;
        let rest = &rest[line_end + 1..];
        let path = rest
            .get(..length)
            .and_then(|path| std::str::from_utf8(path).ok())
            .ok_or(EncryptionError::Damaged)?;
        let contents = rest
            .get(length..)
            .and_then(|after| after.strip_prefix(b"\n"))
            .ok_or(EncryptionError::Damaged)?;
        Ok(Self {
            path: path.to_owned(),
            contents: contents.to_vec(),
        })
    }
}

impl std::fmt::Debug for SealedFile {
    /// Names the file's size only: its path and contents are a note's.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "SealedFile({} bytes)", self.contents.len())
    }
}

#[cfg(test)]
mod tests;
