// SPDX-License-Identifier: MIT OR Apache-2.0

//! The quick switcher (D36): find a note from a few typed letters and open
//! it, or create it when no note matches, without reaching for the mouse.
//! Typed after a `>`, the letters find a command by its name and run it:
//! the command palette (D93).

use crate::app_command::Command;
use crate::destination::{Destination, new_note};
use crate::fuzzy_match::score;
use crate::note_lookup::{Scope, lookup};
use crate::running_plugins::PluginCommand;
use crate::template_settings::TemplateSettings;
use pothi_index::Index;
use pothi_vault::VaultPath;
use std::cmp::Reverse;

/// How many choices the switcher shows: enough to pick from, few enough to
/// fit its dialog without scrolling.
pub(crate) const SHOWN: usize = 8;

/// What a query starts with to look for a command (D93).
pub(crate) const COMMAND_MARK: char = '>';

/// One of the switcher's choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Choice {
    /// A place to go: a note, or the note a typed name would create.
    Place {
        /// Where picking it leads.
        destination: Destination,
        /// The alias of the note (D88) the typed letters found it by,
        /// for showing the name the user looked for.
        alias: Option<String>,
    },
    /// A command to run (D93).
    Command(Command),
    /// A command a running plugin offers (D101).
    PluginCommand(PluginCommand),
    /// A template whose text goes into the open note (D94).
    Template(VaultPath),
}

/// The switcher while it shows: what the user typed and which choice is
/// selected.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct QuickSwitcher {
    query: String,
    selected: usize,
    /// Whether the switcher reported the press being handled as its own.
    is_pressed_inside: bool,
    /// Whether the switcher was opened to pick a template (D94).
    finds_templates: bool,
}

impl QuickSwitcher {
    /// A switcher that opens looking for a command: its query holds the
    /// [`COMMAND_MARK`] alone, for the user to type a name after.
    pub(crate) fn for_commands() -> Self {
        Self {
            query: COMMAND_MARK.to_string(),
            ..Self::default()
        }
    }

    /// A switcher that opens to pick a template to put into the open
    /// note (D94).
    pub(crate) fn for_templates() -> Self {
        Self {
            finds_templates: true,
            ..Self::default()
        }
    }

    /// Whether the switcher was opened to pick a template.
    pub(crate) fn finds_templates(&self) -> bool {
        self.finds_templates
    }

    /// The templates the typed letters match, best first, at most
    /// [`SHOWN`]: the notes of `scope` that `templates` holds, found as
    /// notes are, by path and by the aliases `names` holds. With nothing
    /// typed, the templates opened in this session, then the rest by
    /// path.
    pub(crate) fn template_choices(
        &self,
        scope: Scope<'_>,
        names: &Index,
        templates: &TemplateSettings,
    ) -> Vec<Choice> {
        let among_all = Scope {
            open: None,
            ..scope
        };
        lookup(&self.query, among_all, names, usize::MAX)
            .into_iter()
            .filter(|found| templates.holds(found.note))
            .take(SHOWN)
            .map(|found| Choice::Template(found.note.clone()))
            .collect()
    }

    /// Whether what is typed looks for a command.
    pub(crate) fn finds_commands(&self) -> bool {
        self.typed_command().is_some()
    }

    /// What is typed of a command's name, after the mark and blanks;
    /// `None` while the query looks for a note.
    fn typed_command(&self) -> Option<&str> {
        self.query
            .trim_start()
            .strip_prefix(COMMAND_MARK)
            .map(str::trim)
    }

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
    ///
    /// After a [`COMMAND_MARK`], the choices are those of `commands`
    /// and then of `plugin_commands`, each with its name, whose names
    /// the letters match, best first and then in the order given; with
    /// no letter typed, the first of them as given.
    pub(crate) fn choices(
        &self,
        scope: Scope<'_>,
        names: &Index,
        here: Option<&VaultPath>,
        commands: &[(Command, String)],
        plugin_commands: &[(PluginCommand, String)],
    ) -> Vec<Choice> {
        if let Some(typed) = self.typed_command() {
            let names = commands.iter().map(|(_, name)| name);
            let names = names.chain(plugin_commands.iter().map(|(_, name)| name));
            let mut matched: Vec<(i32, usize)> = names
                .enumerate()
                .filter_map(|(place, name)| {
                    let rank = if typed.is_empty() {
                        0
                    } else {
                        score(typed, name)?
                    };
                    Some((rank, place))
                })
                .collect();
            matched.sort_by_key(|&(rank, place)| (Reverse(rank), place));
            return matched
                .into_iter()
                .take(SHOWN)
                .map(|(_, place)| {
                    if let Some((command, _)) = commands.get(place) {
                        Choice::Command(*command)
                    } else {
                        let command = &plugin_commands[place - commands.len()].0;
                        Choice::PluginCommand(command.clone())
                    }
                })
                .collect();
        }
        let found = lookup(&self.query, scope, names, SHOWN);
        if found.is_empty() && !self.query.trim().is_empty() {
            return new_note(self.query.trim(), here.cloned(), scope.tree)
                .into_iter()
                .map(|destination| Choice::Place {
                    destination,
                    alias: None,
                })
                .collect();
        }
        found
            .into_iter()
            .map(|found| Choice::Place {
                destination: Destination::Note(found.note.clone()),
                alias: found.alias.map(str::to_owned),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
