// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the vault asks of the operating system in words the standard
//! library does not share between systems (D109): a rename that never
//! replaces, folders and files only their owner reads, an open that never
//! follows a link, the number a file system knows a file by, and random
//! numbers.
//!
//! Each system has a module with the same functions, and the build picks
//! the one for its target: a Strategy chosen at build time, so the vault's
//! rules above it are written once.

use std::fs;
use std::io;
use std::path::Path;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as system;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as system;

pub(crate) use system::{
    create_private_file, file_number, open_as_itself, private_folders, rename_without_replacing,
};

/// Fills `bytes` from the operating system's random numbers, for names
/// nobody can guess or meet twice (D62).
///
/// # Errors
///
/// When the system has none to give.
pub(crate) fn random_bytes(bytes: &mut [u8]) -> io::Result<()> {
    getrandom::getrandom(bytes).map_err(io::Error::from)
}

/// An ordinary rename after checking that nothing is at `target`, for
/// systems and file systems that can't refuse to replace in one step.
/// Only a file another program creates at `target` between the check and
/// the rename gets replaced.
fn rename_after_checking(source: &Path, target: &Path) -> io::Result<()> {
    match fs::symlink_metadata(target) {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => fs::rename(source, target),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests;
