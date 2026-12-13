// SPDX-License-Identifier: MIT OR Apache-2.0

//! Renames that keep links on their notes (D54): once notes move, every
//! other note whose links the move would turn elsewhere is rewritten on
//! disk, each kept as a version first. The open note is left out: the
//! session points its links in the editor, so typing not yet saved is never
//! overwritten.

use pothi_index::{FileMoves, apply};
use pothi_vault::{EntryKind, Vault, VaultPath};
use std::sync::Arc;

/// How the links in a vault were kept on their notes after a move.
#[derive(Debug, Clone)]
pub(crate) struct LinkUpdate {
    /// Where links point before and after the move, for the open note's
    /// links, which the session points in the editor.
    pub(crate) moves: Arc<FileMoves>,
    /// Notes rewritten on disk, at their paths after the move.
    pub(crate) updated: Vec<VaultPath>,
    /// Notes whose links still point elsewhere, at their paths after the
    /// move: changed on disk while being rewritten, not writable, or
    /// holding links that can't be rewritten in place.
    pub(crate) missed: Vec<VaultPath>,
}

/// What a rename did to links, for telling the user: the notes whose links
/// it pointed at their notes' new paths, and the notes it could not fix,
/// each at its path after the move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkReport {
    /// Notes whose links were rewritten.
    pub(crate) updated: Vec<VaultPath>,
    /// Notes with links that still point elsewhere.
    pub(crate) missed: Vec<VaultPath>,
}

impl LinkReport {
    /// The first `shown` missed notes' paths, joined for one line of text,
    /// and how many more were missed.
    pub(crate) fn missed_names(&self, shown: usize) -> (String, usize) {
        let names: Vec<&str> = self
            .missed
            .iter()
            .take(shown)
            .map(VaultPath::as_str)
            .collect();
        (names.join(", "), self.missed.len().saturating_sub(shown))
    }
}

/// Every file a link can name in `vault` (notes and images, D55), for the
/// paths before a move; `None` when the vault can't be listed, and then no
/// link is updated.
pub(crate) fn files_in(vault: &Vault) -> Option<Vec<VaultPath>> {
    match vault.scan() {
        Ok(tree) => Some(
            tree.entries()
                .iter()
                .filter(|entry| entry.kind != EntryKind::Folder)
                .map(|entry| entry.path.clone())
                .collect(),
        ),
        Err(error) => {
            let error = vault.log_text(&error);
            tracing::warn!(target: "pothi::link_update", %error, "links not updated: the vault could not be listed");
            None
        }
    }
}

/// Rewrites the links of every note among `files` (their paths before the
/// move; images hold no links and are passed over) that `moves` would turn
/// elsewhere, except `open_note` (its path before the move). It reads and may write the whole vault, so run it off
/// the UI thread. Each note is rewritten only if it is still as read, with
/// the text it replaces kept as a version (`Vault::rewrite`). A note that
/// can't be read has no links Pothi can see, and is passed over.
pub(crate) fn update_links(
    vault: &Vault,
    files: &[VaultPath],
    moves: FileMoves,
    open_note: Option<&VaultPath>,
) -> LinkUpdate {
    let (mut updated, mut missed) = (Vec::new(), Vec::new());
    for before in files
        .iter()
        .filter(|file| file.is_note() && Some(*file) != open_note)
    {
        let path = moves.path_after(before);
        let Ok(note) = vault.read(path) else {
            continue;
        };
        let retargeted = moves.retarget(&note.text, before);
        let is_written = retargeted.edits.is_empty()
            || vault
                .rewrite(
                    path,
                    &apply(&note.text, &retargeted.edits),
                    note.fingerprint,
                )
                .inspect_err(|error| {
                    let error = vault.log_text(error);
                    tracing::warn!(target: "pothi::link_update", %error, "links not updated");
                })
                .is_ok();
        if !retargeted.edits.is_empty() && is_written {
            updated.push(path.clone());
        }
        if !is_written || retargeted.left > 0 {
            missed.push(path.clone());
        }
    }
    LinkUpdate {
        moves: Arc::new(moves),
        updated,
        missed,
    }
}

#[cfg(test)]
mod tests;
