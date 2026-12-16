// SPDX-License-Identifier: MIT OR Apache-2.0

//! Windows. Written from its documentation and built in CI; not tried on
//! a Windows machine (D109).

use super::rename_after_checking;
use std::fs::{DirBuilder, File, Metadata, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;

/// `FILE_FLAG_OPEN_REPARSE_POINT`: open a link or a junction as itself,
/// not as what it leads to.
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;

/// Renames `source` to `target` unless something is at `target`, which
/// fails with [`io::ErrorKind::AlreadyExists`]. The standard library's
/// rename replaces a file on Windows and offers no other, so this is
/// [`rename_after_checking`].
pub(crate) fn rename_without_replacing(source: &Path, target: &Path) -> io::Result<()> {
    rename_after_checking(source, target)
}

/// A builder of folders. Windows has no modes: a new folder takes the
/// access list of the folder it is made in, which under a user's profile
/// lets in that user, the system and administrators.
pub(crate) fn private_folders() -> DirBuilder {
    DirBuilder::new()
}

/// Makes the file at `place`, open for writing, with the access list of
/// its folder (see [`private_folders`]).
///
/// # Errors
///
/// When anything is at `place` already, so nothing is ever replaced; and
/// whatever else fails the making.
pub(crate) fn create_private_file(place: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(place)
}

/// Opens the file at `source` for reading as itself, never through a link
/// or junction put in its place.
///
/// # Errors
///
/// When `source` is a link, is missing or can't be opened.
pub(crate) fn open_as_itself(source: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(source)?;
    if file.metadata()?.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a link, not a file",
        ));
    }
    Ok(file)
}

/// Always 0: the standard library gives no file number on Windows, so a
/// file is told from a later one at its path by its length and its time
/// of change.
pub(crate) fn file_number(_: &Metadata) -> u64 {
    0
}
