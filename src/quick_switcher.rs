// SPDX-License-Identifier: MIT OR Apache-2.0

//! The quick switcher (D36): find a note from a few typed letters and open
//! it, or create it when no note matches, without reaching for the mouse.

use crate::destination::{Destination, new_note};
use crate::note_lookup::{Scope, lookup};
use pothi_vault::VaultPath;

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

    /// The choices for what is typed, best first, at most [`SHOWN`]: the
    /// notes [`lookup`] finds in `scope`, or when it finds none for typed
    /// letters, the note the typed name would create in `here` (D26's
    /// working folder; `None` is the vault's top), if it names one.
    pub(crate) fn choices(&self, scope: Scope<'_>, here: Option<&VaultPath>) -> Vec<Destination> {
        let found = lookup(&self.query, scope, SHOWN);
        if found.is_empty() && !self.query.trim().is_empty() {
            return new_note(self.query.trim(), here.cloned(), scope.tree)
                .into_iter()
                .collect();
        }
        found
            .into_iter()
            .map(|note| Destination::Note(note.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests;
