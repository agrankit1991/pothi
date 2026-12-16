// SPDX-License-Identifier: MIT OR Apache-2.0

//! The folder plugins live in (D99): one per user, outside every vault,
//! so a vault that comes from someone else never brings code with it.

use crate::plugin_name::PluginName;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The most bytes read of a plugin's file. A plugin that lists and sorts
/// is some tens of kilobytes; this leaves room for far more and still
/// bounds what a wrong file costs.
pub(crate) const MAX_BYTES: u64 = 16 << 20;

/// The plugins folder: `pothi/plugins` in the user's data folder
/// (`$XDG_DATA_HOME`, by default `~/.local/share`); `None` when the
/// platform has no data folder.
pub(crate) fn path() -> Option<PathBuf> {
    dirs::data_dir().map(|folder| folder.join("pothi").join("plugins"))
}

/// Why a plugin's file was not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unread {
    /// The folder holds no file of the plugin's name.
    Missing,
    /// What has the name is no plain file: a folder, or a link, which is
    /// not followed.
    NotAFile,
    /// The file is larger than [`MAX_BYTES`].
    TooLarge,
    /// Reading failed.
    Failed(io::ErrorKind),
}

/// The bytes of the file of the plugin `name` in `folder`.
///
/// # Errors
///
/// [`Unread`] when the file is missing, is no plain file, is too large
/// or cannot be read.
pub(crate) fn read(folder: &Path, name: &PluginName) -> Result<Vec<u8>, Unread> {
    let file = folder.join(name.file_name());
    let failed = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => Unread::Missing,
        kind => Unread::Failed(kind),
    };
    let metadata = fs::symlink_metadata(&file).map_err(failed)?;
    if !metadata.is_file() {
        return Err(Unread::NotAFile);
    }
    if metadata.len() > MAX_BYTES {
        return Err(Unread::TooLarge);
    }
    fs::read(&file).map_err(failed)
}

#[cfg(test)]
mod tests;
