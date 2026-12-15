// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's state file (D49): `state.toml` in Pothi's state folder, where
//! Pothi remembers the vault, the note and the tabs (D91) it had open,
//! so the next start reopens them. Pothi alone writes it; the user's settings live in the
//! config file (D44), which Pothi never rewrites.

use pothi_vault::{Vault, VaultPath};
use serde::{Deserialize, Serialize};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The vault and note open when Pothi last ran, reopened at the next start
/// when the command line names no folder or note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LastPlace {
    /// The vault's folder.
    pub(crate) vault: PathBuf,
    /// The note open in it, if any.
    pub(crate) note: Option<VaultPath>,
    /// The notes open in tabs (D91), in the strip's order.
    pub(crate) tabs: Vec<VaultPath>,
}

impl LastPlace {
    /// The place to remember while `vault` is open with `note` in the
    /// editor and `tabs` in the strip. An encrypted vault's notes are
    /// left out: their names are secret (D52), and the vault opens locked
    /// at the next start anyway.
    pub(crate) fn of(vault: &Vault, note: Option<&VaultPath>, tabs: &[VaultPath]) -> Self {
        let names_are_secret = vault.is_encrypted();
        Self {
            vault: vault.folder().to_path_buf(),
            note: note.filter(|_| !names_are_secret).cloned(),
            tabs: if names_are_secret {
                Vec::new()
            } else {
                tabs.to_vec()
            },
        }
    }
}

/// The state file's contents as written: the notes as text, each checked
/// as a [`VaultPath`] when read back. A file written before tabs holds
/// none.
#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    vault: PathBuf,
    note: Option<String>,
    #[serde(default)]
    tabs: Vec<String>,
}

/// Pothi's state folder, shared by the state file and the diagnostic log
/// (D41): `pothi` in the user's state folder (`$XDG_STATE_HOME`, by default
/// `~/.local/state`), or in the local data folder on platforms with no
/// state folder. `None` when the platform has neither.
pub(crate) fn folder() -> Option<PathBuf> {
    dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .map(|base| base.join("pothi"))
}

/// The state file's place in `folder`.
pub(crate) fn path(folder: &Path) -> PathBuf {
    folder.join("state.toml")
}

/// Reads the place remembered in the state file at `path`. A missing file
/// remembers nothing; a file that can't be read or parsed is passed over
/// with a warning in the log, since losing the place costs only a click.
/// A note path that is not a safe vault path is dropped, the open note's
/// and a tab's alike, keeping the rest.
pub(crate) fn load(path: &Path) -> Option<LastPlace> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(error) => {
            tracing::warn!(target: "pothi::state_file", %error, "the state file couldn't be read");
            return None;
        }
    };
    match toml::from_str::<Stored>(&text) {
        Ok(stored) => Some(LastPlace {
            vault: stored.vault,
            note: stored.note.and_then(|note| VaultPath::new(&note).ok()),
            tabs: stored
                .tabs
                .iter()
                .filter_map(|tab| VaultPath::new(tab).ok())
                .collect(),
        }),
        Err(error) => {
            tracing::warn!(target: "pothi::state_file", %error, "the state file couldn't be parsed");
            None
        }
    }
}

/// Remembers `place` in the state file at `path`, replacing the old file
/// in one step (a temporary file renamed over it), so a crash never leaves
/// half a file. On unix the folder and the file are created readable by
/// the user only, since they name the user's vault.
///
/// # Errors
///
/// When the folder or the file can't be written, or the vault's path is
/// not valid UTF-8, which TOML can't hold.
pub(crate) fn save(path: &Path, place: &LastPlace) -> io::Result<()> {
    /// Tells apart the temporary files of saves running at once.
    static LAST_SAVE: AtomicU64 = AtomicU64::new(0);
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder"))?;
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)?;
    let stored = Stored {
        vault: place.vault.clone(),
        note: place.note.as_ref().map(|note| note.as_str().to_owned()),
        tabs: place
            .tabs
            .iter()
            .map(|tab| tab.as_str().to_owned())
            .collect(),
    };
    let text = toml::to_string(&stored)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let save = LAST_SAVE.fetch_add(1, Ordering::Relaxed);
    let temporary = folder.join(format!(".state.toml.{}.{save}", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options
        .open(&temporary)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        // Nothing to report if it is already gone.
        let _ = fs::remove_file(&temporary);
    }
    written
}

#[cfg(test)]
mod tests;
