// SPDX-License-Identifier: MIT OR Apache-2.0

//! Footnotes (D106): where a note refers to one, `[^1]`, and where it
//! defines one, `[^1]: text`, so a press on either end leads to the
//! other.

use crate::dialect::parse;
use pulldown_cmark::{Event, Tag};
use std::ops::Range;

/// One end of a footnote in a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootnoteMark {
    /// The footnote's label, as written between `[^` and `]`.
    pub label: String,
    /// Where its `[^label]` is in the note, in bytes.
    pub range: Range<usize>,
}

/// A note's footnotes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Footnotes {
    /// Every reference, in the note's order. A `[^label]` that no
    /// definition answers is text and not among them.
    pub references: Vec<FootnoteMark>,
    /// The `[^label]` that opens each definition, in the note's order.
    pub definitions: Vec<FootnoteMark>,
}

/// Where the `[^label]` that opens a footnote's definition is, given the
/// `definition`'s range in `text` as the parser tells it.
#[must_use]
pub fn footnote_definition_mark(text: &str, definition: &Range<usize>) -> Range<usize> {
    let written = &text[definition.clone()];
    // A label holds no `]`, so the first one closes it.
    let length = written.find(']').map_or(written.len(), |close| close + 1);
    definition.start..definition.start + length
}

/// The footnotes of `text`, a note in Pothi's dialect.
#[must_use]
pub fn footnotes(text: &str) -> Footnotes {
    let mut found = Footnotes::default();
    for (event, range) in parse(text) {
        match event {
            Event::FootnoteReference(label) => found.references.push(FootnoteMark {
                label: label.into_string(),
                range,
            }),
            Event::Start(Tag::FootnoteDefinition(label)) => {
                found.definitions.push(FootnoteMark {
                    label: label.into_string(),
                    range: footnote_definition_mark(text, &range),
                });
            }
            _ => {}
        }
    }
    found
}

/// Whether two labels name the same footnote: letter case does not tell
/// labels apart.
fn is_same(label: &str, other: &str) -> bool {
    label.to_lowercase() == other.to_lowercase()
}

impl Footnotes {
    /// Where the other end of the footnote at the byte `at` starts: a
    /// reference leads to its definition, and a definition's `[^label]`
    /// to the first reference to it. `None` when `at` is on neither, or
    /// the definition is referred to nowhere.
    #[must_use]
    pub fn other_end(&self, at: usize) -> Option<usize> {
        let holds = |mark: &&FootnoteMark| mark.range.contains(&at);
        let (from, ends) = match self.references.iter().find(holds) {
            Some(reference) => (reference, &self.definitions),
            None => (self.definitions.iter().find(holds)?, &self.references),
        };
        let other = ends.iter().find(|end| is_same(&end.label, &from.label))?;
        Some(other.range.start)
    }
}

#[cfg(test)]
mod tests;
