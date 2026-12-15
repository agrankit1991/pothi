// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which sections of the Context panel are folded away, so a long outline
//! or a long list of backlinks leaves room for the others (D59). The
//! choice lasts while Pothi runs.

/// A section of the Context panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContextSection {
    /// The open note's headings.
    Outline,
    /// The notes that link to the open note.
    Backlinks,
    /// The open note's earlier versions.
    Versions,
    /// The tags the vault's notes carry.
    Tags,
    /// The vault's tasks not yet done (D97).
    Tasks,
}

/// The sections the user folded away; every section starts open.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ContextSections {
    folded: Vec<ContextSection>,
}

impl ContextSections {
    /// Folds `section` away, or opens it again.
    pub(crate) fn toggle(&mut self, section: ContextSection) {
        if self.is_open(section) {
            self.folded.push(section);
        } else {
            self.folded.retain(|folded| *folded != section);
        }
    }

    /// Whether `section` shows its content.
    pub(crate) fn is_open(&self, section: ContextSection) -> bool {
        !self.folded.contains(&section)
    }
}

#[cfg(test)]
mod tests;
