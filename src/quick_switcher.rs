// SPDX-License-Identifier: MIT OR Apache-2.0

//! The quick switcher (D36): find a note from a few typed letters and open
//! it, or create it when no note matches, without reaching for the mouse.

use crate::destination::{Destination, new_note, without_md};
use crate::fuzzy_match::score;
use crate::recent_notes::RecentNotes;
use pothi_vault::{EntryKind, Tree, VaultPath};
use std::cmp::Reverse;
use std::collections::HashSet;

/// How many choices the switcher shows: enough to pick from, few enough to
/// fit its dialog without scrolling.
pub(crate) const SHOWN: usize = 8;

/// The switcher while it shows: what the user typed and which choice is
/// selected.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct QuickSwitcher {
    query: String,
    selected: usize,
}

/// Where the switcher's choices come from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sources<'a> {
    /// The vault's listing; only notes it lists are offered.
    pub(crate) tree: &'a Tree,
    /// The notes opened in this session, newest first.
    pub(crate) recent: &'a RecentNotes,
    /// The open note, left out when nothing is typed.
    pub(crate) open: Option<&'a VaultPath>,
    /// The folder a note created from the switcher goes in (D26's working
    /// folder); `None` is the vault's top.
    pub(crate) here: Option<&'a VaultPath>,
}

impl QuickSwitcher {
    /// What the user typed.
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Takes in what the user typed; the best choice becomes selected.
    pub(crate) fn set_query(&mut self, query: String) {
        self.query = query;
        self.selected = 0;
    }

    /// The selected choice's place among `count` choices; `None` when there
    /// are none. The choices can shrink while the switcher shows (the vault
    /// was listed again), so the place stays within them.
    pub(crate) fn selected(&self, count: usize) -> Option<usize> {
        count.checked_sub(1).map(|last| self.selected.min(last))
    }

    /// Selects the choice after the selected one, from the last back to the
    /// first.
    pub(crate) fn select_next(&mut self, count: usize) {
        if let Some(current) = self.selected(count) {
            self.selected = (current + 1) % count;
        }
    }

    /// Selects the choice before the selected one, from the first round to
    /// the last.
    pub(crate) fn select_previous(&mut self, count: usize) {
        if let Some(current) = self.selected(count) {
            self.selected = current.checked_sub(1).unwrap_or(count - 1);
        }
    }

    /// The choices for what is typed, best first, at most [`SHOWN`].
    ///
    /// With nothing typed: the notes opened in this session, newest first,
    /// then every other note by path, the open note left out. With letters
    /// typed: the notes they match ([`score`]), the best first, then the
    /// shorter path, then by path. When nothing matches: the note the typed
    /// name would create, if it names one.
    pub(crate) fn choices(&self, sources: Sources<'_>) -> Vec<Destination> {
        let notes = sources
            .tree
            .entries()
            .iter()
            .filter(|entry| entry.kind == EntryKind::Note)
            .map(|entry| &entry.path);
        let query = self.query.trim();
        if query.is_empty() {
            let mut listed: Vec<&VaultPath> =
                notes.filter(|&note| Some(note) != sources.open).collect();
            let known: HashSet<&VaultPath> = listed.iter().copied().collect();
            let recent: Vec<&VaultPath> = sources
                .recent
                .iter()
                .filter(|note| known.contains(note))
                .take(SHOWN)
                .collect();
            listed.retain(|note| !recent.contains(note));
            listed.sort_unstable();
            return recent
                .into_iter()
                .chain(listed)
                .take(SHOWN)
                .map(|note| Destination::Note(note.clone()))
                .collect();
        }
        let mut matched: Vec<(i32, &VaultPath)> = notes
            .filter_map(|note| Some((score(query, without_md(note.as_str()))?, note)))
            .collect();
        if matched.is_empty() {
            return new_note(query, sources.here.cloned(), sources.tree)
                .into_iter()
                .collect();
        }
        matched.sort_unstable_by_key(|&(score, note)| (Reverse(score), note.as_str().len(), note));
        matched
            .into_iter()
            .take(SHOWN)
            .map(|(_, note)| Destination::Note(note.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests;
