// SPDX-License-Identifier: MIT OR Apache-2.0

//! The search in the open note: the text looked for, the places the note
//! holds it, the one the user is at, and the edits that put other text
//! there. The app shows it as a bar over the note and hands the places
//! to the editor to shade.

use crate::text_query::{MatchSwitch, Matching, TextQuery};
use pothi_editor::{Action, Document, DocumentId, Mark, Position, TextId};

/// Which way a step through the places found goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// To the place after the one the user is at, or after the caret.
    Next,
    /// To the place before it.
    Previous,
}

/// What the bar tells of the search beside its field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tally {
    /// Nothing is looked for.
    Idle,
    /// The text typed is taken as a pattern and is none.
    Invalid,
    /// The note holds the text nowhere.
    Nothing,
    /// The note holds the text in this many places, and the selection is
    /// on none of them.
    Found(usize),
    /// The selection is on a place, counted from 1, of this many.
    At(usize, usize),
}

/// The place the user is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Current {
    /// Its number among the places found.
    index: usize,
    /// The note's selection, anchor then head, as it was left on the
    /// place: the user is there only while it stays.
    selection: (Position, Position),
}

/// The search in the open note. It outlives its bar, so the keys for the
/// next and the previous place go on with the last text looked for.
#[derive(Debug, Default)]
pub(crate) struct NoteSearch {
    is_shown: bool,
    /// Whether the bar shows its second row, for the text to put in.
    replaces: bool,
    query: String,
    matching: Matching,
    /// `query` as `matching` reads it; it finds nothing while the text
    /// is no pattern.
    looked_for: TextQuery,
    /// Whether `query` is taken as a pattern and is none.
    is_invalid: bool,
    replacement: String,
    /// The places the note holds the text, in the note's order.
    found: Vec<Mark>,
    /// The text `found` was read from; `None` when the text looked for
    /// changed since.
    read: Option<(DocumentId, TextId)>,
    current: Option<Current>,
}

impl NoteSearch {
    /// Shows the bar, with its second row too when `replaces`. Text
    /// selected within one line of `document` becomes the text looked
    /// for.
    pub(crate) fn show(&mut self, document: &Document, replaces: bool) {
        self.is_shown = true;
        self.replaces |= replaces;
        let selected = document
            .selected_text()
            .filter(|text| !text.contains('\n') && !document.selects_whole_cells());
        if let Some(selected) = selected {
            self.set_query(selected);
        }
        self.refresh(document);
    }

    /// Hides the bar and the shading; the text looked for stays.
    pub(crate) fn hide(&mut self) {
        self.is_shown = false;
    }

    /// Whether the bar shows.
    pub(crate) fn is_shown(&self) -> bool {
        self.is_shown
    }

    /// Whether the bar shows its row for the text to put in.
    pub(crate) fn replaces(&self) -> bool {
        self.replaces
    }

    /// Shows the row for the text to put in, or hides it.
    pub(crate) fn toggle_replaces(&mut self) {
        self.replaces = !self.replaces;
    }

    /// The text looked for.
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Looks for `query` from the next [`refresh`](Self::refresh) on.
    pub(crate) fn set_query(&mut self, query: String) {
        if query != self.query {
            self.query = query;
            self.look_for_the_query();
        }
    }

    /// Which switches beside the field are on.
    pub(crate) fn matching(&self) -> Matching {
        self.matching
    }

    /// Turns a switch beside the field on, or off when it is on; the
    /// text is looked for that way from the next
    /// [`refresh`](Self::refresh) on.
    pub(crate) fn toggle(&mut self, switch: MatchSwitch) {
        self.matching.toggle(switch);
        self.look_for_the_query();
    }

    /// Reads the text typed as the switches say, and has the places
    /// read again.
    fn look_for_the_query(&mut self) {
        let looked_for = TextQuery::new(&self.query, self.matching);
        self.is_invalid = looked_for.is_err();
        self.looked_for = looked_for.unwrap_or_default();
        self.read = None;
    }

    /// The text that goes in the place of what is found.
    pub(crate) fn replacement(&self) -> &str {
        &self.replacement
    }

    /// Sets the text that goes in the place of what is found.
    pub(crate) fn set_replacement(&mut self, replacement: String) {
        self.replacement = replacement;
    }

    /// Reads the places again when `document`'s text or the text looked
    /// for changed since they were read; the user is then at the place
    /// the selection covers, if any. Costs a comparison otherwise, so the
    /// app calls it after every message while the bar shows.
    pub(crate) fn refresh(&mut self, document: &Document) {
        let text = (document.id(), document.text_id());
        if self.read == Some(text) {
            return;
        }
        self.read = Some(text);
        let looked_for = &self.looked_for;
        self.found = (0..document.line_count())
            .flat_map(|line| {
                let places = looked_for.found_in(document.line(line));
                places.into_iter().map(move |bytes| Mark { line, bytes })
            })
            .collect();
        self.current = document.selection().and_then(|(start, end)| {
            let index = self.at_or_after(start)?;
            let mark = &self.found[index];
            (start_of(mark) == start && end_of(mark) == end).then(|| Current {
                index,
                selection: (document.anchor(), document.head()),
            })
        });
    }

    /// The places to shade in the note: every one found, while the bar
    /// shows.
    pub(crate) fn marks(&self) -> &[Mark] {
        if self.is_shown { &self.found } else { &[] }
    }

    /// What the bar tells beside its field, for `document` as last
    /// [refreshed](Self::refresh).
    pub(crate) fn tally(&self, document: &Document) -> Tally {
        match (self.place(document), self.found.len()) {
            (_, 0) if self.is_invalid => Tally::Invalid,
            (_, 0) if self.looked_for.is_empty() => Tally::Idle,
            (_, 0) => Tally::Nothing,
            (Some(index), count) => Tally::At(index + 1, count),
            (None, count) => Tally::Found(count),
        }
    }

    /// The actions that select the place a step leads to: from the place
    /// the user is at to its neighbour, or from the selection's start to
    /// the nearest place that way; past the last place comes the first,
    /// and the other way round. None when the note holds the text
    /// nowhere. Once they are performed, tell [`arrived`](Self::arrived).
    pub(crate) fn step(&mut self, document: &Document, step: Step) -> Vec<Action> {
        self.refresh(document);
        let count = self.found.len();
        if count == 0 {
            return Vec::new();
        }
        let from = selection_start(document);
        let index = match (self.place(document), step) {
            (Some(index), Step::Next) => (index + 1) % count,
            (Some(index), Step::Previous) => (index + count - 1) % count,
            (None, Step::Next) => self.at_or_after(from).unwrap_or(0),
            (None, Step::Previous) => self.before(from).unwrap_or(count - 1),
        };
        self.selecting(index)
    }

    /// The actions that select the first place at or after the
    /// selection's start, as [`seek`](Self::seek) gives them: where the
    /// search goes on once the text looked for changed, which keeps the
    /// user at a place that still holds it.
    pub(crate) fn resume(&mut self, document: &Document) -> Vec<Action> {
        self.seek(document, selection_start(document))
    }

    /// The actions that select the first place at or after `from`, or the
    /// note's first place when none follows: where the search goes on
    /// once the text looked for, or the note around it, changed. None
    /// when the note holds the text nowhere. Once they are performed,
    /// tell [`arrived`](Self::arrived).
    pub(crate) fn seek(&mut self, document: &Document, from: Position) -> Vec<Action> {
        self.refresh(document);
        if self.found.is_empty() {
            return Vec::new();
        }
        self.selecting(self.at_or_after(from).unwrap_or(0))
    }

    /// Takes the selection `document` ended with as the place the user
    /// is at, after the actions of a [`step`](Self::step) or a
    /// [`seek`](Self::seek) were performed: the editor may settle a
    /// selection elsewhere than asked, inside a table say.
    pub(crate) fn arrived(&mut self, document: &Document) {
        if let Some(current) = &mut self.current {
            current.selection = (document.anchor(), document.head());
        }
    }

    /// The edit that puts the replacement in the place the user is at,
    /// with the position right after it, where the search goes on.
    /// `None` while the selection is on no place found.
    pub(crate) fn replace_here(&mut self, document: &Document) -> Option<(Action, Position)> {
        self.refresh(document);
        let mark = &self.found[self.place(document)?];
        let start = line_starts(document)[mark.line] + mark.bytes.start;
        let range = start..start + mark.bytes.len();
        let text = self.put_in(document, mark);
        let after = end_of_text(&text, start_of(mark));
        Some((Action::ReplaceRanges(vec![(range, text)]), after))
    }

    /// The text that goes in the place `mark` names: the replacement as
    /// typed, or for a pattern with what its groups matched there
    /// ([`TextQuery::replacement_at`]).
    fn put_in(&self, document: &Document, mark: &Mark) -> String {
        self.looked_for
            .replacement_at(document.line(mark.line), &mark.bytes, &self.replacement)
    }

    /// The edit that puts the replacement in every place found, as one
    /// undo step. `None` when the note holds the text nowhere.
    pub(crate) fn replace_all(&mut self, document: &Document) -> Option<Action> {
        self.refresh(document);
        if self.found.is_empty() {
            return None;
        }
        let starts = line_starts(document);
        let edits = self
            .found
            .iter()
            .map(|mark| {
                let start = starts[mark.line] + mark.bytes.start;
                (start..start + mark.bytes.len(), self.put_in(document, mark))
            })
            .collect();
        Some(Action::ReplaceRanges(edits))
    }

    /// The number of the place the user is at: the one last gone to,
    /// while `document`'s selection is as it was left there.
    fn place(&self, document: &Document) -> Option<usize> {
        self.current
            .filter(|current| current.selection == (document.anchor(), document.head()))
            .map(|current| current.index)
    }

    /// Makes the place numbered `index` the one the user is at, and
    /// gives the actions that select it.
    fn selecting(&mut self, index: usize) -> Vec<Action> {
        let mark = &self.found[index];
        let (start, end) = (start_of(mark), end_of(mark));
        self.current = Some(Current {
            index,
            selection: (start, end),
        });
        vec![
            Action::MoveTo {
                position: start,
                select: false,
            },
            Action::MoveTo {
                position: end,
                select: true,
            },
        ]
    }

    /// The number of the first place that starts at or after `from`.
    fn at_or_after(&self, from: Position) -> Option<usize> {
        let index = self.found.partition_point(|mark| start_of(mark) < from);
        (index < self.found.len()).then_some(index)
    }

    /// The number of the last place that starts before `from`.
    fn before(&self, from: Position) -> Option<usize> {
        self.found
            .partition_point(|mark| start_of(mark) < from)
            .checked_sub(1)
    }
}

/// Where `document`'s selection starts: at the caret when nothing is
/// selected.
fn selection_start(document: &Document) -> Position {
    document
        .selection()
        .map_or_else(|| document.head(), |(start, _)| start)
}

/// Where `mark`'s text starts.
fn start_of(mark: &Mark) -> Position {
    Position::new(mark.line, mark.bytes.start)
}

/// Where `mark`'s text ends.
fn end_of(mark: &Mark) -> Position {
    Position::new(mark.line, mark.bytes.end)
}

/// Where `text` ends once it is written at `start`.
fn end_of_text(text: &str, start: Position) -> Position {
    text.rsplit_once('\n').map_or_else(
        || Position::new(start.line, start.byte + text.len()),
        |(before, last)| Position::new(start.line + before.matches('\n').count() + 1, last.len()),
    )
}

/// The byte each line of `document` starts at in [`Document::text`],
/// which joins the lines with one `\n` each.
fn line_starts(document: &Document) -> Vec<usize> {
    (0..document.line_count())
        .scan(0, |next, line| {
            let start = *next;
            *next += document.line(line).len() + 1;
            Some(start)
        })
        .collect()
}

#[cfg(test)]
mod tests;
