// SPDX-License-Identifier: MIT OR Apache-2.0

//! The quick switcher (D36): find a note from a few typed letters and open
//! it, or create it when no note matches, without reaching for the mouse.

use crate::destination::{Destination, new_note};
use crate::note_lookup::{Scope, lookup};
use pothi_index::Index;
use pothi_vault::VaultPath;

/// How many choices the switcher shows: enough to pick from, few enough to
/// fit its dialog without scrolling.
pub(crate) const SHOWN: usize = 8;

/// One of the switcher's choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    /// Where picking it leads.
    pub(crate) destination: Destination,
    /// The alias of the note (D88) the typed letters found it by, for
    /// showing the name the user looked for.
    pub(crate) alias: Option<String>,
}

/// The switcher while it shows: what the user typed and which choice is
/// selected.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct QuickSwitcher {
    query: String,
    selected: usize,
    /// Whether the switcher reported the press being handled as its own.
    is_pressed_inside: bool,
}

impl QuickSwitcher {
    /// Notes that a press landed inside the switcher. The switcher reports
    /// each press on it before the app hears of the press itself, so
    /// [`QuickSwitcher::press_landed_outside`] can tell the two apart.
    pub(crate) fn pressed_inside(&mut self) {
        self.is_pressed_inside = true;
    }

    /// Takes in a press anywhere in Pothi's window and says whether it
    /// landed outside the switcher, which then closes, as a popup does when
    /// clicked away from (D48). Each press is judged once: the note of a
    /// press inside is used up here.
    pub(crate) fn press_landed_outside(&mut self) -> bool {
        !std::mem::take(&mut self.is_pressed_inside)
    }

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
    /// notes [`lookup`] finds in `scope` by their paths and by the
    /// aliases `names` holds, or when it finds none for typed letters,
    /// the note the typed name would create in `here` (D26's working
    /// folder; `None` is the vault's top), if it names one.
    pub(crate) fn choices(
        &self,
        scope: Scope<'_>,
        names: &Index,
        here: Option<&VaultPath>,
    ) -> Vec<Choice> {
        let found = lookup(&self.query, scope, names, SHOWN);
        if found.is_empty() && !self.query.trim().is_empty() {
            return new_note(self.query.trim(), here.cloned(), scope.tree)
                .into_iter()
                .map(|destination| Choice {
                    destination,
                    alias: None,
                })
                .collect();
        }
        found
            .into_iter()
            .map(|found| Choice {
                destination: Destination::Note(found.note.clone()),
                alias: found.alias.map(str::to_owned),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
