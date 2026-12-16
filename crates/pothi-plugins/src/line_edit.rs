// SPDX-License-Identifier: MIT OR Apache-2.0

//! The one change a plugin asks for: text replaced on one line of a note.

use std::ops::Range;

use pothi_vault::VaultPath;

/// A plugin's request to put one text where another stands on one line of
/// a note (D99). It can only ever change that line: neither text holds a
/// line break, and it applies only while the line holds the expected text
/// exactly once, so a request made from a stale view of the note changes
/// nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineEdit {
    /// The note to change.
    note: VaultPath,
    /// The line, from 0.
    line: u32,
    /// The text the line must hold exactly once.
    expected: String,
    /// The text that takes its place.
    replacement: String,
}

impl LineEdit {
    /// A request to replace `expected` with `replacement` on line `line`
    /// (from 0) of `note`. `None` when `expected` is empty or either text
    /// holds a line break.
    #[must_use]
    pub fn new(note: VaultPath, line: u32, expected: &str, replacement: &str) -> Option<Self> {
        let is_one_line = |text: &str| !text.contains(['\n', '\r']);
        (!expected.is_empty() && is_one_line(expected) && is_one_line(replacement)).then(|| Self {
            note,
            line,
            expected: expected.to_owned(),
            replacement: replacement.to_owned(),
        })
    }

    /// The note to change.
    #[must_use]
    pub fn note(&self) -> &VaultPath {
        &self.note
    }

    /// The text that takes the expected text's place.
    #[must_use]
    pub fn replacement(&self) -> &str {
        &self.replacement
    }

    /// The bytes of `text`, a note's whole text, that the replacement
    /// takes the place of. `None` when the note has no such line or the
    /// line does not hold the expected text exactly once.
    #[must_use]
    pub fn place_in(&self, text: &str) -> Option<Range<usize>> {
        let line = usize::try_from(self.line).ok()?;
        let mut line_start = 0;
        let mut lines = text.split_inclusive('\n');
        for _ in 0..line {
            line_start += lines.next()?.len();
        }
        let held = lines.next()?;
        let at = held.find(&self.expected)?;
        // Looked for again from the next character on, so that a second
        // one overlapping the first counts too.
        let after = at + held[at..].chars().next().map_or(1, char::len_utf8);
        held[after..]
            .find(&self.expected)
            .is_none()
            .then(|| line_start + at..line_start + at + self.expected.len())
    }

    /// `text`, a note's whole text, with the edit made. `None` when it
    /// does not apply ([`Self::place_in`]).
    #[must_use]
    pub fn applied_to(&self, text: &str) -> Option<String> {
        let place = self.place_in(text)?;
        let mut edited = String::with_capacity(text.len() + self.replacement.len());
        edited.push_str(&text[..place.start]);
        edited.push_str(&self.replacement);
        edited.push_str(&text[place.end..]);
        Some(edited)
    }
}

#[cfg(test)]
mod tests;
