// SPDX-License-Identifier: MIT OR Apache-2.0

//! Files dropped on the editor (D40): the paths a drag carries, and the
//! links that name the vault's notes among them, so a note dragged in from
//! the file tree or a file manager becomes a link.

use cosmic::iced::clipboard::mime::AllowedMimeTypes;
use pothi_index::Index;
use pothi_vault::{EntryKind, Tree, VaultPath};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// The MIME type of a list of file addresses, which file managers offer
/// for dragged files (RFC 2483).
pub(crate) const URI_LIST: &str = "text/uri-list";

/// The files a drop carries, in the order dragged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DroppedFiles(pub(crate) Vec<PathBuf>);

impl DroppedFiles {
    /// Reads a `text/uri-list`: one address per line, `#` lines being
    /// comments. Only `file:` addresses name files; others are skipped.
    pub(crate) fn from_uri_list(text: &str) -> Self {
        Self(
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .filter_map(|line| url::Url::parse(line).ok()?.to_file_path().ok())
                .collect(),
        )
    }
}

impl TryFrom<(Vec<u8>, String)> for DroppedFiles {
    type Error = std::str::Utf8Error;

    fn try_from((bytes, _mime): (Vec<u8>, String)) -> Result<Self, Self::Error> {
        Ok(Self::from_uri_list(std::str::from_utf8(&bytes)?))
    }
}

impl AllowedMimeTypes for DroppedFiles {
    fn allowed() -> Cow<'static, [String]> {
        Cow::Owned(vec![URI_LIST.to_owned()])
    }
}

/// The links to write for `files` dropped in the note `from`: one
/// shortest-unique link (D38) per file that is a note listed in `tree`
/// under the vault folder `root`, separated by spaces; `None` when no
/// dropped file is such a note. Files outside the vault, folders and other
/// files are left out.
pub(crate) fn links_for(
    files: &DroppedFiles,
    root: &Path,
    tree: &Tree,
    index: &Index,
    from: &VaultPath,
) -> Option<String> {
    let links: Vec<String> = files
        .0
        .iter()
        .filter_map(|file| {
            let inside = file.strip_prefix(root).ok()?;
            let parts: Vec<&str> = inside
                .components()
                .map(|part| part.as_os_str().to_str())
                .collect::<Option<_>>()?;
            let note = VaultPath::new(&parts.join("/")).ok()?;
            (tree.kind_of(&note) == Some(EntryKind::Note))
                .then(|| format!("[[{}]]", index.link_target(&note, from)))
        })
        .collect();
    (!links.is_empty()).then(|| links.join(" "))
}

#[cfg(test)]
mod tests;
