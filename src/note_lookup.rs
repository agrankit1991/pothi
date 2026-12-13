// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finding a note by a few letters of its name: the ranking the quick
//! switcher (D36) and link suggestions (D38) share, so a note ranks the same
//! wherever the user looks for it.

use crate::destination::without_md;
use crate::fuzzy_match::score;
use crate::recent_notes::RecentNotes;
use pothi_vault::{EntryKind, Tree, VaultPath};
use std::cmp::Reverse;
use std::collections::HashSet;

/// The notes a lookup chooses from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Scope<'a> {
    /// The vault's listing; only notes it lists are found.
    pub(crate) tree: &'a Tree,
    /// The notes opened in this session, newest first.
    pub(crate) recent: &'a RecentNotes,
    /// The open note, left out when nothing is typed.
    pub(crate) open: Option<&'a VaultPath>,
}

/// The notes `query` finds in `scope`, best first, at most `limit`.
///
/// With nothing typed (or only spaces): the notes opened in this session,
/// newest first, then every other note by path, the open note left out.
/// With letters typed: the notes they match ([`score`] against the path
/// without `.md`), the best first, then the shorter path, then by path;
/// none when nothing matches.
pub(crate) fn lookup<'a>(query: &str, scope: Scope<'a>, limit: usize) -> Vec<&'a VaultPath> {
    let notes = scope
        .tree
        .entries()
        .iter()
        .filter(|entry| entry.kind == EntryKind::Note)
        .map(|entry| &entry.path);
    let query = query.trim();
    if query.is_empty() {
        let mut listed: Vec<&VaultPath> = notes.filter(|&note| Some(note) != scope.open).collect();
        let known: HashSet<&VaultPath> = listed.iter().copied().collect();
        let recent: Vec<&VaultPath> = scope
            .recent
            .iter()
            .filter(|note| known.contains(note))
            .take(limit)
            .collect();
        listed.retain(|note| !recent.contains(note));
        listed.sort_unstable();
        return recent.into_iter().chain(listed).take(limit).collect();
    }
    let mut matched: Vec<(i32, &VaultPath)> = notes
        .filter_map(|note| Some((score(query, without_md(note.as_str()))?, note)))
        .collect();
    matched.sort_unstable_by_key(|&(score, note)| (Reverse(score), note.as_str().len(), note));
    matched
        .into_iter()
        .take(limit)
        .map(|(_, note)| note)
        .collect()
}

#[cfg(test)]
mod tests;
