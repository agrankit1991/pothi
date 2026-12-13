// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app asking the editor to show a line: a heading picked in an
//! outline belongs at the top of the view, where the caret alone would
//! only be brought to the nearest edge.

use crate::document::{Document, DocumentId};
use std::sync::atomic::{AtomicU64, Ordering};

/// The ticket of the request made last, so no two requests share one.
static LAST_TICKET: AtomicU64 = AtomicU64::new(0);

/// A request to bring one line of one document to the top of the editor's
/// view and give the editor the keyboard. The app keeps it and hands it to
/// [`LivePreview::reveal`](crate::LivePreview::reveal) on every build of
/// its view; the editor answers each request once, so the user scrolls
/// away from the line freely afterwards, and a request made for another
/// document is left alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reveal {
    document: DocumentId,
    line: usize,
    ticket: u64,
}

impl Reveal {
    /// Asks for `line` of `document`; a line past the document's end
    /// stands for its last line.
    #[must_use]
    pub fn new(document: &Document, line: usize) -> Self {
        Self {
            document: document.id(),
            line,
            ticket: LAST_TICKET.fetch_add(1, Ordering::Relaxed) + 1,
        }
    }

    /// The line to show in `document`, when the request was made for it.
    pub(crate) fn line_in(&self, document: &Document) -> Option<usize> {
        (self.document == document.id()).then(|| self.line.min(document.line_count() - 1))
    }

    /// What tells this request from every other.
    pub(crate) fn ticket(&self) -> u64 {
        self.ticket
    }
}

#[cfg(test)]
mod tests;
