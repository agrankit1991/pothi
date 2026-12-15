// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finding a note by a few letters of its name, or of another name its
//! frontmatter gives it (an alias, D88): the ranking the quick switcher
//! (D36) and link suggestions (D38) share, so a note ranks the same
//! wherever the user looks for it.

use crate::destination::without_md;
use crate::fuzzy_match::score;
use crate::recent_notes::RecentNotes;
use pothi_index::Index;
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

/// A note a lookup found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Found<'a> {
    /// The note.
    pub(crate) note: &'a VaultPath,
    /// The alias of the note the typed letters match, when they match it
    /// better than the note's path: the name the user is looking for.
    pub(crate) alias: Option<&'a str>,
}

/// The notes `query` finds in `scope`, best first, at most `limit`.
///
/// With nothing typed (or only spaces): the notes opened in this session,
/// newest first, then every other note by path, the open note left out.
/// With letters typed: the notes they match ([`score`] against the path
/// without `.md`, and against each alias `names` holds for the note,
/// whichever matches best), the best first, then the shorter path, then
/// by path; none when nothing matches.
pub(crate) fn lookup<'a>(
    query: &str,
    scope: Scope<'a>,
    names: &'a Index,
    limit: usize,
) -> Vec<Found<'a>> {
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
        return recent
            .into_iter()
            .chain(listed)
            .take(limit)
            .map(|note| Found { note, alias: None })
            .collect();
    }
    let mut matched: Vec<(i32, Found<'a>)> = notes
        .filter_map(|note| {
            let by_path = score(query, without_md(note.as_str()));
            // Of aliases that match alike, the first written.
            let by_alias = names
                .aliases(note)
                .iter()
                .rev()
                .filter_map(|alias| Some((score(query, alias)?, alias.as_str())))
                .max_by_key(|&(rank, _)| rank)
                .filter(|&(rank, _)| by_path.is_none_or(|by_path| rank > by_path));
            match by_alias {
                Some((rank, alias)) => Some((
                    rank,
                    Found {
                        note,
                        alias: Some(alias),
                    },
                )),
                None => by_path.map(|rank| (rank, Found { note, alias: None })),
            }
        })
        .collect();
    matched.sort_unstable_by_key(|&(rank, found)| {
        (Reverse(rank), found.note.as_str().len(), found.note)
    });
    matched
        .into_iter()
        .take(limit)
        .map(|(_, found)| found)
        .collect()
}

#[cfg(test)]
mod tests;
