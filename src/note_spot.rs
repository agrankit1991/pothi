// SPDX-License-Identifier: MIT OR Apache-2.0

//! A spot in a note the app takes the editor to: the run of a line a
//! search found (D79), or the heading a link names (D80). A spot in a
//! note that is not open waits until its note shows in the editor.

use crate::note_outline::NoteOutline;
use pothi_editor::{Action, Document, DocumentId, Position, Reveal};
use pothi_vault::VaultPath;
use std::ops::Range;

/// How many lines show over the line of a run brought into view, so the
/// run is read with what leads up to it.
const LINES_ABOVE: usize = 2;

/// Where in a note the editor is taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoteSpot {
    /// A run of one line, which is selected and brought into view.
    Run {
        /// The line of the note, from 0.
        line: usize,
        /// The bytes of the line to select.
        bytes: Range<usize>,
    },
    /// The first heading of this name, which is brought to the top of
    /// the view with the caret on it.
    Heading(String),
}

impl NoteSpot {
    /// The heading named by what a link holds after its first `#`. Of
    /// headings given one under another (`Chapter#Section`) the last
    /// counts. `None` when no heading is named, and for a reference to a
    /// block (`^id`).
    pub(crate) fn of_link(after_hash: &str) -> Option<Self> {
        let name = after_hash.rsplit('#').next().unwrap_or(after_hash).trim();
        (!name.is_empty() && !name.starts_with('^')).then(|| Self::Heading(name.to_owned()))
    }

    /// What takes an editor showing `document`, a text of the spot's
    /// note, to the spot. `None` when the note has no heading of the
    /// name; headings are compared without the case of letters and with
    /// any blanks between words as one.
    pub(crate) fn shown_in(&self, document: &Document) -> Option<Shown> {
        match self {
            Self::Run { line, bytes } => Some(Shown {
                actions: vec![
                    Action::MoveTo {
                        position: Position::new(*line, bytes.start),
                        select: false,
                    },
                    Action::MoveTo {
                        position: Position::new(*line, bytes.end),
                        select: true,
                    },
                ],
                reveal: Reveal::new(document, line.saturating_sub(LINES_ABOVE)),
            }),
            Self::Heading(name) => {
                let line = heading_line(document, name)?;
                Some(Shown {
                    actions: vec![Action::MoveTo {
                        position: Position::new(line, 0),
                        select: false,
                    }],
                    reveal: Reveal::new(document, line),
                })
            }
        }
    }
}

/// The line of the first heading of `document` named `name`.
fn heading_line(document: &Document, name: &str) -> Option<usize> {
    let mut outline = NoteOutline::default();
    outline.refresh(document);
    let wanted = compared(name);
    outline
        .entries(document)
        .iter()
        .find(|entry| compared(&entry.text) == wanted)
        .map(|entry| entry.line)
}

/// A heading's name as links compare it: in lower case, its words one
/// blank apart.
pub(crate) fn compared(name: &str) -> String {
    name.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// What takes an editor to a spot of the document it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shown {
    /// The actions that put the caret or the selection on the spot, for
    /// [`Document::perform`] in this order.
    pub(crate) actions: Vec<Action>,
    /// The request that brings the spot into the editor's view.
    pub(crate) reveal: Reveal,
}

/// A spot in a named note: what a found line or a followed link opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpotInNote {
    /// The note.
    pub(crate) note: VaultPath,
    /// Where in it.
    pub(crate) spot: NoteSpot,
}

/// What became of a spot waiting for its note to show in the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    /// The editor still shows what it showed when the spot was asked
    /// for, and is on its way to other text.
    Going,
    /// The note shows: the editor can be taken to the spot.
    Arrived,
    /// The note will not come, or another one shows: the spot is given
    /// up.
    Lost,
}

/// A spot waiting for its note to show in the editor, which reads the
/// note in the background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AwaitedSpot {
    /// The spot and its note.
    pub(crate) place: SpotInNote,
    /// The document the editor showed when the spot was asked for: the
    /// note will show in another.
    left: DocumentId,
}

impl AwaitedSpot {
    /// `place`, asked for while the editor shows the document `left`.
    pub(crate) fn new(place: SpotInNote, left: DocumentId) -> Self {
        Self { place, left }
    }

    /// How the wait stands while the editor shows `document`, the text
    /// of `note`, and `is_going_elsewhere` tells whether it is still on
    /// its way to other text: a note that could not be read, or a
    /// request the user took back, ends the wait.
    pub(crate) fn wait(
        &self,
        note: Option<&VaultPath>,
        document: DocumentId,
        is_going_elsewhere: bool,
    ) -> Wait {
        if document != self.left && note == Some(&self.place.note) {
            Wait::Arrived
        } else if document == self.left && is_going_elsewhere {
            Wait::Going
        } else {
            Wait::Lost
        }
    }
}

#[cfg(test)]
mod tests;
