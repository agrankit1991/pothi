// SPDX-License-Identifier: MIT OR Apache-2.0

//! The layout of a plain vault: a folder of notes any program can read.

use super::{Layout, Listed};
use crate::operating_system::rename_without_replacing;
use pothi_encryption::{EncryptionError, VaultKey};
use std::borrow::Cow;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Every entry sits under its own name and every file holds its own bytes.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Plain;

impl Layout for Plain {
    /// Entries whose names are not UTF-8, or that can't be looked at, are
    /// left out. Only a file is asked for its time, which costs one more
    /// look at it.
    fn entries(&self, folder: &Path) -> io::Result<Vec<Listed>> {
        Ok(fs::read_dir(folder)?
            .flatten()
            .filter_map(|item| {
                let kind = item.file_type().ok()?;
                let metadata = kind.is_file().then(|| item.metadata().ok()).flatten();
                Some(Listed {
                    name: item.file_name().to_str()?.to_owned(),
                    path: item.path(),
                    kind,
                    modified: metadata.and_then(|metadata| metadata.modified().ok()),
                })
            })
            .collect())
    }

    fn place(&self, folder: &Path, name: &str) -> io::Result<PathBuf> {
        Ok(folder.join(name))
    }

    fn key(&self) -> Option<&VaultKey> {
        None
    }

    fn stored<'a>(
        &self,
        _name: &str,
        contents: &'a [u8],
    ) -> Result<Cow<'a, [u8]>, EncryptionError> {
        Ok(Cow::Borrowed(contents))
    }

    fn contents(&self, stored: Vec<u8>) -> Result<Vec<u8>, EncryptionError> {
        Ok(stored)
    }

    fn name_folder(&self, _folder: &Path, _name: &str) -> io::Result<()> {
        Ok(())
    }

    fn rename(&self, source: &Path, folder: &Path, name: &str) -> io::Result<()> {
        rename_without_replacing(source, &folder.join(name))
    }

    fn remove_empty_folder(&self, folder: &Path) -> io::Result<()> {
        fs::remove_dir(folder)
    }
}

#[cfg(test)]
mod tests;
