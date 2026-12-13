// SPDX-License-Identifier: MIT OR Apache-2.0

//! The outline of the note in the editor: its headings in order, for the
//! Context panel's list that jumps to them (D59). It is read from the
//! document, so headings typed a moment ago show before the note is saved.

use pothi_editor::{Document, DocumentId};

/// One heading in the outline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OutlineEntry {
    /// The heading's text without its markdown syntax; empty for a heading
    /// with no text.
    pub(crate) text: String,
    /// The line the heading starts on.
    pub(crate) line: usize,
    /// How far in the heading sits: 0 for the note's shallowest level, 1
    /// for the level under it, and so on.
    pub(crate) depth: u8,
}

/// The headings of the document last read, kept until its text changes:
/// reading them parses the whole note, which a view built on every frame
/// must not do.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct NoteOutline {
    read_from: Option<(DocumentId, u64)>,
    entries: Vec<OutlineEntry>,
}

impl NoteOutline {
    /// Brings the outline in line with `document`; costs nothing while the
    /// document and its text are the ones last read.
    pub(crate) fn refresh(&mut self, document: &Document) {
        let reading = (document.id(), document.revision());
        if self.read_from == Some(reading) {
            return;
        }
        self.read_from = Some(reading);
        let headings = pothi_markdown::outline(&document.text()).headings;
        let shallowest = headings.iter().map(|heading| heading.level).min();
        // Headings come in the order they appear, so one walk down the
        // lines finds each one's line.
        let mut line = 0;
        let mut next_line_start = document.line(0).len() + 1;
        self.entries = headings
            .into_iter()
            .map(|heading| {
                while heading.range.start >= next_line_start && line + 1 < document.line_count() {
                    line += 1;
                    next_line_start += document.line(line).len() + 1;
                }
                OutlineEntry {
                    text: heading.text,
                    line,
                    depth: heading.level - shallowest.unwrap_or(heading.level),
                }
            })
            .collect();
    }

    /// The headings of `document`, in the order they appear in it: none
    /// unless they were read from this document and its text, so a view
    /// never lists headings whose lines have moved.
    pub(crate) fn entries(&self, document: &Document) -> &[OutlineEntry] {
        if self.read_from == Some((document.id(), document.revision())) {
            &self.entries
        } else {
            &[]
        }
    }

    /// Which of `document`'s entries the caret is under, for marking where
    /// the user is: the last heading on or above the caret's line. `None`
    /// above the first heading.
    pub(crate) fn section_of_caret(&self, document: &Document) -> Option<usize> {
        self.entries(document)
            .partition_point(|entry| entry.line <= document.head().line)
            .checked_sub(1)
    }
}

#[cfg(test)]
mod tests;
