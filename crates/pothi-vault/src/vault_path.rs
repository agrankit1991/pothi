// SPDX-License-Identifier: MIT OR Apache-2.0

//! Paths inside a vault, checked once where they are made, so no other code
//! can build a path that escapes the vault folder.

use crate::PathError;
use std::fmt;
use std::path::{Component, Path, PathBuf};

/// The file extensions of the images Pothi lists and shows (D55), compared
/// ignoring letter case: the formats its image decoder reads.
pub const IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "bmp"];

/// A file or folder inside a vault, relative to the vault folder, such as
/// `projects/plan.md`.
///
/// Components are separated by `/`. None is empty, `.` or `..`, and none
/// holds a NUL byte, so joining a `VaultPath` to the vault folder always names
/// something inside it (symbolic links aside; the vault checks those).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VaultPath(String);

impl VaultPath {
    /// Checks a vault-relative path written with `/` separators.
    ///
    /// # Errors
    ///
    /// [`PathError::Empty`] for an empty string, and
    /// [`PathError::Component`] for a component that is empty, `.` or `..`
    /// or holds a NUL byte (this covers absolute paths and a trailing `/`).
    pub fn new(path: &str) -> Result<Self, PathError> {
        if path.is_empty() {
            return Err(PathError::Empty);
        }
        if let Some(bad) = path
            .split('/')
            .find(|part| part.is_empty() || *part == "." || *part == ".." || part.contains('\0'))
        {
            return Err(PathError::Component(bad.to_owned()));
        }
        Ok(Self(path.to_owned()))
    }

    /// The path as written, with `/` separators.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The vault path a relative path on disk names, read part by part, so
    /// it is the same path whichever separator the system writes between
    /// the parts; for a file found while walking a folder outside the
    /// vault. `None` when a part is no plain name in UTF-8 (`..`, a drive,
    /// bytes that are no text) or the whole is no vault path.
    #[must_use]
    pub fn from_disk(relative: &Path) -> Option<Self> {
        let parts: Option<Vec<&str>> = relative
            .components()
            .map(|part| match part {
                Component::Normal(name) => name.to_str(),
                _ => None,
            })
            .collect();
        Self::new(&parts?.join("/")).ok()
    }

    /// Where a plain folder tree under `folder` holds this path, joined
    /// part by part, so the place does not depend on how the system reads
    /// a `/`. Nothing is resolved or checked on disk.
    #[must_use]
    pub fn under(&self, folder: &Path) -> PathBuf {
        self.0
            .split('/')
            .fold(folder.to_path_buf(), |place, part| place.join(part))
    }

    /// The last component: the file or folder name.
    #[must_use]
    pub fn name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }

    /// The name a person reads: a note's name without its `.md` extension,
    /// or a folder's name.
    #[must_use]
    pub fn stem(&self) -> &str {
        let name = self.name();
        if self.is_note() {
            &name[..name.len() - 3]
        } else {
            name
        }
    }

    /// The folder that holds this entry; `None` at the vault's top level.
    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        self.0
            .rsplit_once('/')
            .map(|(parent, _)| Self(parent.to_owned()))
    }

    /// How deep the entry sits: 0 at the vault's top level.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.0.matches('/').count()
    }

    /// Whether the entry is a markdown note, by its `.md` extension (any
    /// letter case).
    #[must_use]
    pub fn is_note(&self) -> bool {
        self.extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
    }

    /// Whether the entry is an image Pothi shows (D55), by its extension
    /// (one of [`IMAGE_EXTENSIONS`], any letter case).
    #[must_use]
    pub fn is_image(&self) -> bool {
        self.extension().is_some_and(|extension| {
            IMAGE_EXTENSIONS
                .iter()
                .any(|image| extension.eq_ignore_ascii_case(image))
        })
    }

    /// The file name's extension, after its last `.`; `None` without one.
    #[must_use]
    pub fn extension(&self) -> Option<&str> {
        Path::new(self.name())
            .extension()
            .and_then(|extension| extension.to_str())
    }

    /// The entry named `name` inside this folder.
    ///
    /// # Errors
    ///
    /// [`PathError`] when `name` is not a single valid component.
    pub fn join(&self, name: &str) -> Result<Self, PathError> {
        if name.contains('/') {
            return Err(PathError::Component(name.to_owned()));
        }
        Self::new(&format!("{}/{name}", self.0))
    }

    /// Whether this entry is `folder` or lies somewhere inside it, for
    /// what a change to a folder takes along: its notes when it is renamed
    /// or trashed.
    #[must_use]
    pub fn is_within(&self, folder: &Self) -> bool {
        self.0
            .strip_prefix(&folder.0)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// Where this entry is once `from` has moved to `to`: `to` itself, or
    /// the same place inside `to` when `from` is a folder above it; `None`
    /// when the move doesn't touch it. A note open while its folder is
    /// renamed follows the folder this way.
    #[must_use]
    pub fn rebased(&self, from: &Self, to: &Self) -> Option<Self> {
        let rest = self.0.strip_prefix(&from.0)?;
        (rest.is_empty() || rest.starts_with('/')).then(|| Self(format!("{}{rest}", to.0)))
    }
}

impl fmt::Display for VaultPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests;
