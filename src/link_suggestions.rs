// SPDX-License-Identifier: MIT OR Apache-2.0

//! Suggestions of notes to link while `[[` is typed (D38): the link being
//! typed at the caret, the notes its name may mean, and the edit that puts
//! a picked note in it. As in Obsidian, typing brings the list up and
//! narrows it; moving the caret into a link does not.

use crate::note_lookup::{Scope, lookup};
use pothi_editor::{Action, Document, DocumentId, Position, Suggestion};
use pothi_vault::VaultPath;

/// How many notes the list offers: enough to pick from, few enough to fit
/// under the caret.
pub(crate) const SHOWN: usize = 8;

/// The characters that end a note's name in a wikilink: brackets open or
/// close a link, `|` starts its label and `#` a heading or block.
const NAME_ENDS: [char; 4] = ['[', ']', '|', '#'];

/// A link being typed: an unclosed `[[` before the caret on its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TypedLink<'a> {
    /// Where its `[[` starts.
    pub(crate) start: Position,
    /// The name typed so far, between `[[` and the caret.
    pub(crate) name: &'a str,
}

/// The link being typed at the caret: the last `[[` before the caret on its
/// line, when only name characters lie between it and the caret. `None`
/// while text is selected, and once the link is closed or reaches its label
/// or heading.
pub(crate) fn typed_link(document: &Document) -> Option<TypedLink<'_>> {
    if document.selection().is_some() {
        return None;
    }
    let head = document.head();
    let before = document.line(head.line).get(..head.byte)?;
    let open = before.rfind("[[")?;
    let name = &before[open + 2..];
    (!name.contains(NAME_ENDS)).then_some(TypedLink {
        start: Position::new(head.line, open),
        name,
    })
}

/// The edit that makes the link being typed name `target`, as actions for
/// [`Document::perform`] in order: select from its `[[` through the caret,
/// and replace that with `[[target]]`. When the rest of a name and a closing
/// `]]` follow the caret (an existing link being edited), they are replaced
/// too; when a label or heading follows instead (`|`, `#`), it stays and
/// only `[[target` goes in before it. `None` when no link is being typed.
pub(crate) fn completion(document: &Document, target: &str) -> Option<[Action; 3]> {
    let link = typed_link(document)?;
    let head = document.head();
    let after = &document.line(head.line)[head.byte..];
    let ends = after
        .find(NAME_ENDS)
        .map(|at| (at, &after[at..]))
        .filter(|(_, tail)| tail.starts_with("]]") || tail.starts_with(['|', '#']));
    let (end, text) = match ends {
        Some((at, tail)) if tail.starts_with("]]") => (head.byte + at + 2, format!("[[{target}]]")),
        Some((at, _)) => (head.byte + at, format!("[[{target}")),
        None => (head.byte, format!("[[{target}]]")),
    };
    Some([
        Action::MoveTo {
            position: link.start,
            select: false,
        },
        Action::MoveTo {
            position: Position::new(head.line, end),
            select: true,
        },
        Action::Insert(text),
    ])
}

/// The notes offered for the link being typed, kept up to date as the note
/// changes. They belong to one document and caret: once either moves on
/// without an update, none show.
#[derive(Debug, Default)]
pub(crate) struct LinkSuggestions {
    /// The notes offered, best first.
    notes: Vec<VaultPath>,
    /// How each note shows in the list, in the same order.
    items: Vec<Suggestion>,
    /// The document, text revision and caret the notes were found for.
    made_for: Option<(DocumentId, u64, Position)>,
    /// Where the link starts whose suggestions the user dismissed; they stay
    /// away until the caret leaves that link.
    dismissed: Option<(DocumentId, Position)>,
}

impl LinkSuggestions {
    /// The suggestions to show over `document`: none unless they were found
    /// for this document, its text and its caret.
    pub(crate) fn items(&self, document: &Document) -> &[Suggestion] {
        if self.made_for == Some((document.id(), document.revision(), document.head())) {
            &self.items
        } else {
            &[]
        }
    }

    /// The note offered at `index`.
    pub(crate) fn note(&self, index: usize) -> Option<&VaultPath> {
        self.notes.get(index)
    }

    /// Brings the suggestions up to date after an edit to `document`, from
    /// the notes in `scope`. `typed` says whether the edit changed the text:
    /// typing in a link offers notes for its name; a caret move keeps them
    /// up to date while they show, and otherwise shows none, so a click into
    /// an existing link brings up no list.
    pub(crate) fn update(&mut self, document: &Document, typed: bool, scope: Scope<'_>) {
        let was_showing = !self.items.is_empty()
            && self
                .made_for
                .is_some_and(|(made_in, _, _)| made_in == document.id());
        let Some(link) = typed_link(document) else {
            self.dismissed = None;
            self.hide();
            return;
        };
        let here = (document.id(), link.start);
        if self.dismissed == Some(here) || !(typed || was_showing) {
            self.hide();
            return;
        }
        self.dismissed = None;
        self.notes = lookup(link.name, scope, SHOWN)
            .into_iter()
            .cloned()
            .collect();
        self.items = self
            .notes
            .iter()
            .map(|note| Suggestion {
                label: note.stem().to_owned(),
                detail: note.parent().map(|folder| folder.as_str().to_owned()),
            })
            .collect();
        self.made_for = Some((document.id(), document.revision(), document.head()));
    }

    /// Hides the suggestions for the link being typed in `document` until
    /// the caret leaves it.
    pub(crate) fn dismiss(&mut self, document: &Document) {
        self.dismissed = typed_link(document).map(|link| (document.id(), link.start));
        self.hide();
    }

    fn hide(&mut self) {
        self.notes.clear();
        self.items.clear();
        self.made_for = None;
    }
}

#[cfg(test)]
mod tests;
