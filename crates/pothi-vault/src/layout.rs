// SPDX-License-Identifier: MIT OR Apache-2.0

//! How a vault's entries are named and stored on disk (D62).
//!
//! The vault's rules (atomic saves, conflict checks, never replacing,
//! renames, the trash, versions) are written once, over disk paths. A
//! [`Layout`] is the one thing that differs between kinds of vault: under
//! which name an entry sits in its folder, and which bytes its file holds.
//! It is a Strategy: [`Plain`] keeps each entry under its own name with its
//! own bytes, and [`Sealed`], an encrypted vault's layout, keeps both sealed.

use pothi_encryption::{EncryptionError, VaultKey};
use rustix::fs::{CWD, RenameFlags};
use rustix::io::Errno;
use std::borrow::Cow;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

mod plain;
mod sealed;

pub(crate) use plain::Plain;
pub(crate) use sealed::Sealed;

/// An entry of a folder as a layout lists it.
#[derive(Debug, Clone)]
pub(crate) struct Listed {
    /// The name its user gave it.
    pub(crate) name: String,
    /// Where it is on disk.
    pub(crate) path: PathBuf,
    /// What it is; a symbolic link is listed as a link, never followed.
    pub(crate) kind: fs::FileType,
    /// When a file's contents last changed, where that can be told; a
    /// folder has none.
    pub(crate) modified: Option<SystemTime>,
}

/// How entries are named and stored on disk. Every path it takes or gives
/// is a path on disk; the vault checks those paths against its folder.
pub(crate) trait Layout: fmt::Debug + Send + Sync {
    /// The entries of `folder`, each under the name its user gave it, in no
    /// order. Entries whose name can't be told are left out.
    ///
    /// # Errors
    ///
    /// When `folder` can't be listed.
    fn entries(&self, folder: &Path) -> io::Result<Vec<Listed>>;

    /// Where the entry called `name` is in `folder`; when the folder has no
    /// such entry, where a new one of that name goes. So a read of the
    /// place finds nothing when the name is free, and a create that refuses
    /// to replace fails when it is taken.
    ///
    /// # Errors
    ///
    /// When the layout must list `folder` to tell and can't.
    fn place(&self, folder: &Path, name: &str) -> io::Result<PathBuf>;

    /// The key that seals this vault's names and files, when it has one. A
    /// vault with a key keeps its entries' names secret: they belong in no
    /// log record.
    fn key(&self) -> Option<&VaultKey>;

    /// The bytes that go on disk for a file called `name` that holds
    /// `contents`.
    ///
    /// # Errors
    ///
    /// When the contents can't be sealed.
    fn stored<'a>(&self, name: &str, contents: &'a [u8]) -> Result<Cow<'a, [u8]>, EncryptionError>;

    /// What the file whose bytes on disk are `stored` holds.
    ///
    /// # Errors
    ///
    /// When the bytes can't be opened: damaged, or another vault's.
    fn contents(&self, stored: Vec<u8>) -> Result<Vec<u8>, EncryptionError>;

    /// Gives the folder just made at `folder` its `name`.
    ///
    /// # Errors
    ///
    /// When the name can't be written.
    fn name_folder(&self, folder: &Path, name: &str) -> io::Result<()>;

    /// Moves the entry at `source` into `folder` under `name`, in the same
    /// folder or another, replacing nothing.
    ///
    /// # Errors
    ///
    /// [`io::ErrorKind::AlreadyExists`] when `folder` has an entry called
    /// `name`, and whatever fails the move.
    fn rename(&self, source: &Path, folder: &Path, name: &str) -> io::Result<()>;

    /// Removes the folder at `folder` when it holds no entries.
    ///
    /// # Errors
    ///
    /// When it holds entries or can't be removed.
    fn remove_empty_folder(&self, folder: &Path) -> io::Result<()>;
}

/// Renames `source` to `target` unless something is at `target`, which
/// fails with [`io::ErrorKind::AlreadyExists`]. The kernel checks and
/// renames in one step; a file system that can't (`renameat2` refuses the
/// flag with `EINVAL`) gets [`rename_after_checking`].
pub(crate) fn rename_without_replacing(source: &Path, target: &Path) -> io::Result<()> {
    match rustix::fs::renameat_with(CWD, source, CWD, target, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(errno) if errno == Errno::INVAL || errno == Errno::NOSYS => {
            rename_after_checking(source, target)
        }
        Err(errno) => Err(errno.into()),
    }
}

/// An ordinary rename after checking that nothing is at `target`, for file
/// systems that can't refuse to replace. Only a file another program
/// creates at `target` between the check and the rename gets replaced.
fn rename_after_checking(source: &Path, target: &Path) -> io::Result<()> {
    match fs::symlink_metadata(target) {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => fs::rename(source, target),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests;
