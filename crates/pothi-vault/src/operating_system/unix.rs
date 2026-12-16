// SPDX-License-Identifier: MIT OR Apache-2.0

//! Linux, macOS and the other Unix systems.

use super::rename_after_checking;
use rustix::fs::{Mode, OFlags};
use std::fs::{DirBuilder, File, Metadata, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

/// Renames `source` to `target` unless something is at `target`, which
/// fails with [`io::ErrorKind::AlreadyExists`]. The kernel checks and
/// renames in one step (`renameat2` on Linux, `renamex_np` on macOS); a
/// file system that can't refuses the flag (`EINVAL`, `ENOSYS`, `ENOTSUP`)
/// and gets [`rename_after_checking`].
#[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
pub(crate) fn rename_without_replacing(source: &Path, target: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;
    match renameat_with(CWD, source, CWD, target, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(errno) if errno == Errno::INVAL || errno == Errno::NOSYS || errno == Errno::NOTSUP => {
            rename_after_checking(source, target)
        }
        Err(errno) => Err(errno.into()),
    }
}

/// Renames `source` to `target` unless something is at `target`, which
/// fails with [`io::ErrorKind::AlreadyExists`]. This system has no rename
/// that refuses to replace in one step, so it is
/// [`rename_after_checking`].
#[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
pub(crate) fn rename_without_replacing(source: &Path, target: &Path) -> io::Result<()> {
    rename_after_checking(source, target)
}

/// A builder of folders that only their owner can list, read or change
/// (mode 0700).
pub(crate) fn private_folders() -> DirBuilder {
    let mut builder = DirBuilder::new();
    builder.mode(0o700);
    builder
}

/// Makes the file at `place`, open for writing and readable by its owner
/// only (mode 0600).
///
/// # Errors
///
/// When anything is at `place` already, a link included, so nothing is
/// ever replaced or written through; and whatever else fails the making.
pub(crate) fn create_private_file(place: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(place)
}

/// Opens the file at `source` for reading as itself: never through a link
/// put in its place, and without waiting should it have become a pipe.
///
/// # Errors
///
/// When `source` is a link, is missing or can't be opened.
pub(crate) fn open_as_itself(source: &Path) -> io::Result<File> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    rustix::fs::open(source, flags, Mode::empty())
        .map(File::from)
        .map_err(io::Error::from)
}

/// The number the file system knows the file by (its inode): a file put in
/// another's place has another.
pub(crate) fn file_number(metadata: &Metadata) -> u64 {
    metadata.ino()
}
