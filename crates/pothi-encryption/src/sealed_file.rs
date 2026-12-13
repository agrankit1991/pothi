// SPDX-License-Identifier: MIT OR Apache-2.0

//! What one encrypted file of a vault holds once opened, and how that is
//! laid out before encryption. An encrypted vault's files and folders have
//! random names on disk (D62), so each carries its own name inside its
//! ciphertext.

use crate::error::EncryptionError;

/// The first bytes of every file's plaintext, naming the layout and its
/// version, so a later layout can be told from this one.
const HEADER: &str = "pothi-file 1 ";

/// One file of an encrypted vault, decrypted: what its user called it and
/// what it holds.
///
/// Before encryption it is laid out as text a person recovering a note
/// with `rage` can read: a line `pothi-file 1 <n>`, where `n` is the
/// name's length in bytes, then the name, a line break, and the contents.
#[derive(PartialEq, Eq)]
pub struct SealedFile {
    /// The name the entry has in its folder, such as `Plan.md`. A folder's
    /// name is sealed the same way, with no contents.
    pub name: String,
    /// The file's bytes: a note's text, an image, a version.
    pub contents: Vec<u8>,
}

impl SealedFile {
    /// The bytes to encrypt for a file called `name` holding `contents`.
    pub(crate) fn plaintext(name: &str, contents: &[u8]) -> Vec<u8> {
        let start = format!("{HEADER}{}\n{name}\n", name.len());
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
        let (name, contents) = named(plaintext)?;
        Ok(Self {
            name: name.to_owned(),
            contents: contents.to_vec(),
        })
    }

    /// The name in `start`, the first bytes of what
    /// [`plaintext`](Self::plaintext) laid out, for telling what a file is
    /// called without its contents.
    ///
    /// # Errors
    ///
    /// [`EncryptionError::Damaged`] when the bytes are laid out any other
    /// way, or stop before the name does.
    pub(crate) fn name_at_start(start: &[u8]) -> Result<String, EncryptionError> {
        named(start).map(|(name, _)| name.to_owned())
    }
}

/// The name and what follows it in `plaintext`, laid out as
/// [`SealedFile::plaintext`] does.
fn named(plaintext: &[u8]) -> Result<(&str, &[u8]), EncryptionError> {
    {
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
        let name = rest
            .get(..length)
            .and_then(|name| std::str::from_utf8(name).ok())
            .ok_or(EncryptionError::Damaged)?;
        let contents = rest
            .get(length..)
            .and_then(|after| after.strip_prefix(b"\n"))
            .ok_or(EncryptionError::Damaged)?;
        Ok((name, contents))
    }
}

impl std::fmt::Debug for SealedFile {
    /// Names the file's size only: its name and contents are a note's.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "SealedFile({} bytes)", self.contents.len())
    }
}

#[cfg(test)]
mod tests;
