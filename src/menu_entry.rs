// SPDX-License-Identifier: MIT OR Apache-2.0

//! A menu described as data: what each entry says, the command it runs
//! and whether it can be picked, with the toolkit left out. The app turns
//! entries into the toolkit's menu items; what a menu offers is decided,
//! and tested, where its entries are listed.

/// One entry of a menu whose commands are of type `C`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MenuEntry<C> {
    /// A choice that runs `command`.
    Command {
        /// The entry's text.
        label: String,
        /// What picking the entry runs.
        command: C,
        /// Whether it can be picked, and any tick it shows.
        state: EntryState,
    },
    /// Entries shown in a menu of their own, opened from this one.
    Group {
        /// The group's text.
        label: String,
        /// The entries of the group's menu.
        entries: Vec<MenuEntry<C>>,
    },
    /// A line between entries.
    Divider,
}

/// Whether a menu's choice can be picked, and any tick it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryState {
    /// The choice can be picked.
    Enabled,
    /// The choice shows, greyed out: it does not apply now.
    Disabled,
    /// The choice is one of several settings, ticked when it is the one
    /// in force.
    Ticked(bool),
}

impl<C> MenuEntry<C> {
    /// A choice that can be picked when `applies`.
    pub(crate) fn command(label: String, command: C, applies: bool) -> Self {
        let state = if applies {
            EntryState::Enabled
        } else {
            EntryState::Disabled
        };
        Self::Command {
            label,
            command,
            state,
        }
    }

    /// One of several settings, ticked when it is the one in force.
    pub(crate) fn setting(label: String, command: C, is_in_force: bool) -> Self {
        Self::Command {
            label,
            command,
            state: EntryState::Ticked(is_in_force),
        }
    }

    /// Entries in a menu of their own.
    pub(crate) fn group(label: String, entries: Vec<Self>) -> Self {
        Self::Group { label, entries }
    }

    /// The entry with its commands, and those of the entries under it,
    /// wrapped by `wrap`: how a menu of one kind of command joins a menu
    /// of a wider kind.
    pub(crate) fn map<D>(self, wrap: fn(C) -> D) -> MenuEntry<D> {
        match self {
            Self::Command {
                label,
                command,
                state,
            } => MenuEntry::Command {
                label,
                command: wrap(command),
                state,
            },
            Self::Group { label, entries } => MenuEntry::Group {
                label,
                entries: entries.into_iter().map(|entry| entry.map(wrap)).collect(),
            },
            Self::Divider => MenuEntry::Divider,
        }
    }
}

#[cfg(test)]
mod tests;
