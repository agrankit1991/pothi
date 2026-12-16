// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a plugin may be allowed to do, as the user is asked about it.

/// One thing a plugin does with the vault that the user grants or
/// withholds (D99). Each stands for one interface of the contract: a
/// plugin asks for a permission by importing its interface, so what it
/// asks for is read from its code and cannot be misstated, and the sandbox
/// links an interface only when its permission was granted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Permission {
    /// Reading the vault: its open tasks and any note's text.
    ReadNotes,
    /// Asking Pothi to change a line of a note.
    ChangeNotes,
}

impl Permission {
    /// Every permission, in the order they are shown.
    pub const ALL: [Self; 2] = [Self::ReadNotes, Self::ChangeNotes];

    /// The name of the interface a plugin imports to use this, as the
    /// contract spells it.
    pub(crate) const fn interface(self) -> &'static str {
        match self {
            Self::ReadNotes => "pothi:plugin/notes@0.1.0",
            Self::ChangeNotes => "pothi:plugin/note-edits@0.1.0",
        }
    }

    /// The permission the interface named `interface` stands for; `None`
    /// for a name that is no permission's.
    pub(crate) fn of_interface(interface: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|permission| permission.interface() == interface)
    }
}

#[cfg(test)]
mod tests;
