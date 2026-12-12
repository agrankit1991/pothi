// SPDX-License-Identifier: MIT OR Apache-2.0

//! Paths inside a vault, checked once where they are made, so no other code
//! can build a path that escapes the vault folder.

use crate::PathError;
use std::fmt;
use std::path::{Path, PathBuf};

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
        Path::new(self.name())
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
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

    /// The entry's location on disk inside the vault folder `root`.
    pub(crate) fn under(&self, root: &Path) -> PathBuf {
        self.0
            .split('/')
            .fold(root.to_path_buf(), |path, part| path.join(part))
    }
}

impl fmt::Display for VaultPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> VaultPath {
        VaultPath::new(text).unwrap()
    }

    #[test]
    fn paths_that_could_leave_the_vault_are_refused() {
        assert_eq!(VaultPath::new(""), Err(PathError::Empty));
        for (bad, part) in [
            ("../secret.md", ".."),
            ("notes/../../x.md", ".."),
            ("/etc/passwd", ""),
            ("notes//x.md", ""),
            ("notes/", ""),
            ("./x.md", "."),
            ("a\0b.md", "a\0b.md"),
        ] {
            assert_eq!(
                VaultPath::new(bad),
                Err(PathError::Component(part.into())),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_path_knows_its_name_parent_depth_and_kind() {
        let note = path("projects/2026/Plan.MD");
        assert_eq!(note.as_str(), "projects/2026/Plan.MD");
        assert_eq!(note.to_string(), "projects/2026/Plan.MD");
        assert_eq!(note.name(), "Plan.MD");
        assert_eq!(note.stem(), "Plan");
        assert_eq!(note.parent(), Some(path("projects/2026")));
        assert_eq!(note.depth(), 2);
        assert!(note.is_note());

        let top = path("inbox");
        assert_eq!(top.name(), "inbox");
        assert_eq!(top.stem(), "inbox");
        assert_eq!(top.parent(), None);
        assert_eq!(top.depth(), 0);
        assert!(!top.is_note());
        assert!(!path("notes.md.txt").is_note());
    }

    #[test]
    fn joining_takes_exactly_one_valid_component() {
        let folder = path("projects");
        assert_eq!(folder.join("plan.md"), Ok(path("projects/plan.md")));
        assert_eq!(folder.join("a/b"), Err(PathError::Component("a/b".into())));
        assert_eq!(folder.join(".."), Err(PathError::Component("..".into())));
    }

    #[test]
    fn a_path_lands_inside_the_vault_folder() {
        assert_eq!(
            path("projects/plan.md").under(Path::new("/vault")),
            PathBuf::from("/vault/projects/plan.md")
        );
    }
}
