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

use super::{Vault, sync_folder, unreadable};
use crate::layout::Layout;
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
        let mut versions = self.listed(&folder, &shown(Some(note)))?;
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
        let folder = self
            .versions_folder(Some(note))?
            .ok_or_else(|| VaultError::io(&shown, io::ErrorKind::NotFound.into()))?;
        let file = self
            .layout
            .place(&folder, &version.file_name)
            .map_err(|error| VaultError::io(&shown, error))?;
        let metadata =
            fs::symlink_metadata(&file).map_err(|error| VaultError::io(&shown, error))?;
        if metadata.file_type().is_symlink() {
            return Err(VaultError::Symlink(shown));
        }
        if !metadata.is_file() {
            return Err(VaultError::NotAFile(shown));
        }
        let stored = fs::read(&file).map_err(|error| VaultError::io(&shown, error))?;
        let bytes = self.layout.contents(stored).map_err(unreadable(note))?;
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
        let replaced = self.contents_of(file, note)?;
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
        let into = self.made_versions_folder(to.parent().as_ref())?;
        merge(&*self.layout, &source, &into, to.name())
            .map_err(|error| VaultError::io(shown(Some(to)), error))?;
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
        if newest.is_some_and(|newest| self.holds(&folder, &newest.file_name, bytes)) {
            return Ok(());
        }
        let mut attempt = 0;
        loop {
            // The name is part of what a sealing layout stores, so each
            // name tried is written as its own temporary file.
            let name = file_name(now + Duration::from_millis(attempt));
            let target = self.layout.place(&folder, &name).map_err(io_error)?;
            let stored = self.layout.stored(&name, bytes).map_err(unreadable(note))?;
            let mut temporary = tempfile::Builder::new()
                .prefix(".")
                .suffix(".pothi-tmp")
                .tempfile_in(&folder)
                .map_err(io_error)?;
            temporary.write_all(&stored).map_err(io_error)?;
            temporary.as_file().sync_all().map_err(io_error)?;
            match temporary.persist_noclobber(target) {
                Ok(_) => break,
                Err(error)
                    if error.error.kind() == io::ErrorKind::AlreadyExists
                        && attempt + 1 < NAME_ATTEMPTS =>
                {
                    attempt += 1;
                }
                Err(error) => return Err(io_error(error.error)),
            }
        }
        sync_folder(&folder);
        self.thin(&folder, &shown, now)
    }

    /// The folder holding the versions of `path` (a note or a folder of
    /// notes; the versions folder itself for `None`), or `None` while it
    /// doesn't exist. Every folder on the way is checked to be a real
    /// folder, never a link.
    fn versions_folder(&self, path: Option<&VaultPath>) -> Result<Option<PathBuf>, VaultError> {
        let shown = shown(path);
        let mut folder = self.root_as_opened(&shown)?;
        for part in parts(path) {
            folder = self
                .layout
                .place(&folder, part)
                .map_err(|error| VaultError::io(&shown, error))?;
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
            folder = self
                .layout
                .place(&folder, part)
                .map_err(|error| VaultError::io(&shown, error))?;
            if !is_folder(&folder, &shown)? {
                make_folder(&folder, &shown)?;
                self.layout
                    .name_folder(&folder, part)
                    .map_err(|error| VaultError::io(&shown, error))?;
            }
        }
        Ok(folder)
    }

    /// The versions in `folder`: regular files named as versions. Anything
    /// else there (a link, a temporary file, a file the user put there) is
    /// left alone.
    fn listed(&self, folder: &Path, shown: &str) -> Result<Vec<NoteVersion>, VaultError> {
        let entries = self
            .layout
            .entries(folder)
            .map_err(|error| VaultError::io(shown, error))?;
        Ok(entries
            .into_iter()
            .filter(|item| item.kind.is_file())
            .filter_map(|item| {
                Some(NoteVersion {
                    saved_at: time_of(&item.name)?,
                    file_name: item.name,
                })
            })
            .collect())
    }

    /// Removes the versions in `folder` the schedule no longer keeps at
    /// `now`. A version that can't be removed stays, which loses nothing.
    fn thin(&self, folder: &Path, shown: &str, now: SystemTime) -> Result<(), VaultError> {
        let versions = self.listed(folder, shown)?;
        let saved: Vec<SystemTime> = versions.iter().map(NoteVersion::saved_at).collect();
        for index in to_thin(&saved, now) {
            self.layout
                .place(folder, &versions[index].file_name)
                .and_then(fs::remove_file)
                .ok();
        }
        Ok(())
    }

    /// Whether the version called `name` in `folder` holds exactly `bytes`.
    fn holds(&self, folder: &Path, name: &str, bytes: &[u8]) -> bool {
        self.layout
            .place(folder, name)
            .and_then(fs::read)
            .ok()
            .and_then(|stored| self.layout.contents(stored).ok())
            .is_some_and(|kept| kept == bytes)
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

/// Moves the entry at `source` into the folder `into` under `name`; when
/// that folder has an entry of the name already, moves each entry of
/// `source` into it the same way, so two histories join. Entries that would
/// replace another, and links, stay in `source`. Works through folders with
/// a list, never by recursion, however deep they go.
fn merge(layout: &dyn Layout, source: &Path, into: &Path, name: &str) -> io::Result<()> {
    let mut pending = vec![(source.to_path_buf(), into.to_path_buf(), name.to_owned())];
    let mut emptied = Vec::new();
    while let Some((source, into, name)) = pending.pop() {
        match layout.rename(&source, &into, &name) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            result => {
                result?;
                continue;
            }
        }
        let target = layout.place(&into, &name)?;
        if !fs::symlink_metadata(&target)?.is_dir() || !fs::symlink_metadata(&source)?.is_dir() {
            continue;
        }
        for item in layout.entries(&source)? {
            if item.kind.is_dir() {
                pending.push((item.path, target.clone(), item.name));
            } else if item.kind.is_file()
                && let Err(error) = layout.rename(&item.path, &target, &item.name)
                && error.kind() != io::ErrorKind::AlreadyExists
            {
                return Err(error);
            }
        }
        emptied.push(source);
    }
    // Deepest first; a folder where something stayed behind is left.
    for folder in emptied.iter().rev() {
        layout.remove_empty_folder(folder).ok();
    }
    Ok(())
}

#[cfg(test)]
mod tests;
