// SPDX-License-Identifier: MIT OR Apache-2.0

//! Earlier versions of notes (D53), kept in the vault's hidden
//! `.pothi/versions/` folder so they travel with the notes: one folder per
//! note, named by the note's own path, and one file per version, named by
//! when it was kept ([`crate::version_name`]).
//!
//! A save keeps the text it replaces when a version is due
//! ([`crate::version_schedule`]), and always when it replaces a text Pothi
//! hasn't seen (`overwrite`); versions thin out as they age. Versions follow
//! their note when it is renamed or moved, and stay when it goes to the
//! trash. Folders on the way are real folders made by Pothi (`0700`), never
//! links, and version files are written like notes: a temporary file,
//! synced, renamed into place (`0600`), never replacing another.

use super::{Vault, rename_without_replacing, sync_folder};
use crate::version_name::{file_name, time_of};
use crate::version_schedule::{is_due, to_thin};
use crate::{VaultError, VaultPath};
use std::cmp::Reverse;
use std::fs::{self, DirBuilder};
use std::io::{self, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The folder that holds versions, by its parts under the vault's folder.
const VERSIONS: [&str; 2] = [".pothi", "versions"];
/// How many later milliseconds a version's name may move to when another
/// version already has its name.
const NAME_ATTEMPTS: u64 = 100;

/// One earlier version of a note, to list and read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteVersion {
    saved_at: SystemTime,
    file_name: String,
}

impl NoteVersion {
    /// When the version was kept, to show it by and to order versions.
    #[must_use]
    pub fn saved_at(&self) -> SystemTime {
        self.saved_at
    }
}

impl Vault {
    /// The versions kept of the note at `note`, newest first; none when it
    /// has none. A note in the trash or deleted keeps its versions.
    ///
    /// # Errors
    ///
    /// [`VaultError::Symlink`] or [`VaultError::NotAFolder`] when a folder
    /// on the way to the versions is a link or something else; and
    /// [`VaultError::Io`] when it can't be read.
    pub fn versions(&self, note: &VaultPath) -> Result<Vec<NoteVersion>, VaultError> {
        let Some(folder) = self.versions_folder(Some(note))? else {
            return Ok(Vec::new());
        };
        let mut versions = listed(&folder, &shown(Some(note)))?;
        versions.sort_by_key(|version| Reverse(version.saved_at));
        Ok(versions)
    }

    /// The text of `version`, one of the note's [`versions`](Self::versions).
    ///
    /// # Errors
    ///
    /// The errors of [`versions`](Self::versions); [`VaultError::NotAFile`]
    /// or [`VaultError::Symlink`] when the version is no longer a regular
    /// file; [`VaultError::NotText`] when it isn't UTF-8; and
    /// [`VaultError::Io`] when it is gone or can't be read.
    pub fn read_version(
        &self,
        note: &VaultPath,
        version: &NoteVersion,
    ) -> Result<String, VaultError> {
        let shown = format!("{}/{}", shown(Some(note)), version.file_name);
        let file = self
            .versions_folder(Some(note))?
            .ok_or_else(|| VaultError::io(&shown, io::ErrorKind::NotFound.into()))?
            .join(&version.file_name);
        let metadata =
            fs::symlink_metadata(&file).map_err(|error| VaultError::io(&shown, error))?;
        if metadata.file_type().is_symlink() {
            return Err(VaultError::Symlink(shown));
        }
        if !metadata.is_file() {
            return Err(VaultError::NotAFile(shown));
        }
        let bytes = fs::read(&file).map_err(|error| VaultError::io(&shown, error))?;
        String::from_utf8(bytes).map_err(|_| VaultError::NotText(shown))
    }

    /// Keeps `text` as a version of the note at `note` now, whenever its
    /// newest version was kept, unless it is empty or the same as the newest
    /// version; then thins the note's versions. Pothi calls it before it
    /// replaces a note's text itself (restoring a version, updating links)
    /// and before it takes in a change another program made.
    ///
    /// # Errors
    ///
    /// The errors of [`versions`](Self::versions), and [`VaultError::Io`]
    /// when a folder or the version can't be written.
    pub fn keep_version(&self, note: &VaultPath, text: &str) -> Result<(), VaultError> {
        let newest = self.versions(note)?.into_iter().next();
        self.keep(note, text.as_bytes(), newest.as_ref(), SystemTime::now())
    }

    /// Keeps the text of the note at `file` before a save replaces it with
    /// `text`: always, or when a version is due. Nothing is kept for an
    /// empty note or one already holding `text`.
    pub(super) fn keep_replaced(
        &self,
        note: &VaultPath,
        file: &Path,
        text: &str,
        always: bool,
    ) -> Result<(), VaultError> {
        let now = SystemTime::now();
        let newest = self.versions(note)?.into_iter().next();
        if !always && !is_due(newest.as_ref().map(NoteVersion::saved_at), now) {
            return Ok(());
        }
        let replaced = fs::read(file).map_err(|error| VaultError::io(note.as_str(), error))?;
        if replaced == text.as_bytes() {
            return Ok(());
        }
        self.keep(note, &replaced, newest.as_ref(), now)
    }

    /// Moves the versions of `from` (a note, or every note in a folder) to
    /// `to`, once `from` itself has been renamed to `to`. Versions already
    /// kept for `to` stay, and the moved ones join them.
    pub(super) fn move_versions(&self, from: &VaultPath, to: &VaultPath) -> Result<(), VaultError> {
        let Some(source) = self.versions_folder(Some(from))? else {
            return Ok(());
        };
        let target = self
            .made_versions_folder(to.parent().as_ref())?
            .join(to.name());
        merge(&source, &target).map_err(|error| VaultError::io(shown(Some(to)), error))?;
        Ok(())
    }

    /// Writes `bytes` as a version of `note` kept at `now`, unless they are
    /// empty or the same as the `newest` version, and thins the versions.
    fn keep(
        &self,
        note: &VaultPath,
        bytes: &[u8],
        newest: Option<&NoteVersion>,
        now: SystemTime,
    ) -> Result<(), VaultError> {
        if bytes.is_empty() {
            return Ok(());
        }
        let shown = shown(Some(note));
        let io_error = |error| VaultError::io(&shown, error);
        let folder = self.made_versions_folder(Some(note))?;
        if newest.is_some_and(|newest| {
            fs::read(folder.join(&newest.file_name)).is_ok_and(|kept| kept == bytes)
        }) {
            return Ok(());
        }
        let mut temporary = tempfile::Builder::new()
            .prefix(".")
            .suffix(".pothi-tmp")
            .tempfile_in(&folder)
            .map_err(io_error)?;
        temporary.write_all(bytes).map_err(io_error)?;
        temporary.as_file().sync_all().map_err(io_error)?;
        let mut attempt = 0;
        loop {
            let at = now + Duration::from_millis(attempt);
            match temporary.persist_noclobber(folder.join(file_name(at))) {
                Ok(_) => break,
                Err(error)
                    if error.error.kind() == io::ErrorKind::AlreadyExists
                        && attempt + 1 < NAME_ATTEMPTS =>
                {
                    temporary = error.file;
                    attempt += 1;
                }
                Err(error) => return Err(io_error(error.error)),
            }
        }
        sync_folder(&folder);
        thin(&folder, &shown, now)
    }

    /// The folder holding the versions of `path` (a note or a folder of
    /// notes; the versions folder itself for `None`), or `None` while it
    /// doesn't exist. Every folder on the way is checked to be a real
    /// folder, never a link.
    fn versions_folder(&self, path: Option<&VaultPath>) -> Result<Option<PathBuf>, VaultError> {
        let shown = shown(path);
        let mut folder = self.root_as_opened(&shown)?;
        for part in parts(path) {
            folder.push(part);
            if !is_folder(&folder, &shown)? {
                return Ok(None);
            }
        }
        Ok(Some(folder))
    }

    /// The folder holding the versions of `path`, as
    /// [`versions_folder`](Self::versions_folder) finds it, with every
    /// missing folder on the way made.
    fn made_versions_folder(&self, path: Option<&VaultPath>) -> Result<PathBuf, VaultError> {
        let shown = shown(path);
        let mut folder = self.root_as_opened(&shown)?;
        for part in parts(path) {
            folder.push(part);
            if !is_folder(&folder, &shown)? {
                make_folder(&folder, &shown)?;
            }
        }
        Ok(folder)
    }

    /// The vault folder, provided it still resolves to where it was opened,
    /// so a vault folder replaced by a link to elsewhere is caught.
    fn root_as_opened(&self, shown: &str) -> Result<PathBuf, VaultError> {
        let resolved =
            fs::canonicalize(&self.root).map_err(|error| VaultError::io(shown, error))?;
        if resolved == self.root {
            Ok(resolved)
        } else {
            Err(VaultError::OutsideVault(shown.to_owned()))
        }
    }
}

/// The folders from the vault folder down to the versions of `path`.
fn parts(path: Option<&VaultPath>) -> impl Iterator<Item = &str> {
    VERSIONS.into_iter().chain(
        path.map_or("", VaultPath::as_str)
            .split('/')
            .filter(|part| !part.is_empty()),
    )
}

/// Makes `folder`, readable by its owner only. Another thread or program
/// making it first is fine, provided what it made is a real folder.
fn make_folder(folder: &Path, shown: &str) -> Result<(), VaultError> {
    match DirBuilder::new().mode(0o700).create(folder) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && is_folder(folder, shown)? => {
            Ok(())
        }
        Err(error) => Err(VaultError::io(shown, error)),
    }
}

/// The vault-relative path of the versions of `path`, for messages.
fn shown(path: Option<&VaultPath>) -> String {
    let base = VERSIONS.join("/");
    path.map_or(base.clone(), |path| format!("{base}/{path}"))
}

/// Whether `folder` is a real folder: `false` when nothing is there, and a
/// failure when a link or anything else is.
fn is_folder(folder: &Path, shown: &str) -> Result<bool, VaultError> {
    match fs::symlink_metadata(folder) {
        Ok(metadata) if metadata.is_dir() => Ok(true),
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(VaultError::Symlink(shown.to_owned()))
        }
        Ok(_) => Err(VaultError::NotAFolder(shown.to_owned())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(VaultError::io(shown, error)),
    }
}

/// The versions in `folder`: regular files named as versions. Anything
/// else there (a link, a temporary file, a file the user put there) is
/// left alone.
fn listed(folder: &Path, shown: &str) -> Result<Vec<NoteVersion>, VaultError> {
    let mut versions = Vec::new();
    for item in fs::read_dir(folder).map_err(|error| VaultError::io(shown, error))? {
        let item = item.map_err(|error| VaultError::io(shown, error))?;
        let Some(name) = item.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if let Some(saved_at) = time_of(&name)
            && item.file_type().is_ok_and(|kind| kind.is_file())
        {
            versions.push(NoteVersion {
                saved_at,
                file_name: name,
            });
        }
    }
    Ok(versions)
}

/// Removes the versions in `folder` the schedule no longer keeps at `now`.
/// A version that can't be removed stays, which loses nothing.
fn thin(folder: &Path, shown: &str, now: SystemTime) -> Result<(), VaultError> {
    let versions = listed(folder, shown)?;
    let saved: Vec<SystemTime> = versions.iter().map(NoteVersion::saved_at).collect();
    for index in to_thin(&saved, now) {
        fs::remove_file(folder.join(&versions[index].file_name)).ok();
    }
    Ok(())
}

/// Moves `source` to `target`; when something is at `target` already, moves
/// each entry of `source` into it the same way, so two histories join.
/// Entries that would replace another, and links, stay in `source`. Works
/// through folders with a list, never by recursion, however deep they go.
fn merge(source: &Path, target: &Path) -> io::Result<()> {
    let mut pending = vec![(source.to_path_buf(), target.to_path_buf())];
    let mut emptied = Vec::new();
    while let Some((source, target)) = pending.pop() {
        match rename_without_replacing(&source, &target) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            result => {
                result?;
                continue;
            }
        }
        if !fs::symlink_metadata(&target)?.is_dir() || !fs::symlink_metadata(&source)?.is_dir() {
            continue;
        }
        for item in fs::read_dir(&source)? {
            let item = item?;
            let kind = item.file_type()?;
            let into = target.join(item.file_name());
            if kind.is_dir() {
                pending.push((item.path(), into));
            } else if kind.is_file()
                && let Err(error) = rename_without_replacing(&item.path(), &into)
                && error.kind() != io::ErrorKind::AlreadyExists
            {
                return Err(error);
            }
        }
        emptied.push(source);
    }
    // Deepest first; a folder where something stayed behind is left.
    for folder in emptied.iter().rev() {
        fs::remove_dir(folder).ok();
    }
    Ok(())
}

#[cfg(test)]
mod tests;
