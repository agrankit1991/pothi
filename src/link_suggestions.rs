// SPDX-License-Identifier: MIT OR Apache-2.0

//! Suggestions for the link being typed after `[[`: the notes its name
//! may mean (D38) and, once a `#` follows the name, the headings of the
//! note it names (D85), with the edit that puts a pick in the link. As in
//! Obsidian, typing brings the list up and narrows it; moving the caret
//! into a link does not.

use crate::destination::without_md;
use crate::fuzzy_match::score;
use crate::note_lookup::{Scope, lookup};
use pothi_editor::{Action, Document, DocumentId, Position, Suggestion};
use pothi_index::Index;
use pothi_markdown::outline;
use pothi_vault::VaultPath;
use std::cmp::Reverse;

/// How many notes or headings the list offers: enough to pick from, few
/// enough to fit under the caret.
pub(crate) const SHOWN: usize = 8;

/// The characters that end a note's name in a wikilink: brackets open or
/// close a link, `|` starts its label and `#` a heading or block.
const NAME_ENDS: [char; 4] = ['[', ']', '|', '#'];

/// A link being typed: an unclosed `[[` before the caret on its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TypedLink<'a> {
    /// Where its `[[` starts.
    pub(crate) start: Position,
    /// The name typed, between `[[` and the caret or the `#` after it.
    pub(crate) name: &'a str,
    /// The heading typed so far, between the `#` after the name and the
    /// caret; `None` while the name is being typed.
    pub(crate) heading: Option<&'a str>,
}

/// The link being typed at the caret: the last `[[` before the caret on its
/// line, when only a name, or a name, one `#` and a heading's text, lie
/// between it and the caret. `None` while text is selected, and once the
/// link is closed or reaches its label or a second `#`.
pub(crate) fn typed_link(document: &Document) -> Option<TypedLink<'_>> {
    if document.selection().is_some() {
        return None;
    }
    let head = document.head();
    let before = document.line(head.line).get(..head.byte)?;
    let open = before.rfind("[[")?;
    let typed = &before[open + 2..];
    let (name, heading) = match typed.split_once('#') {
        Some((name, heading)) => (name, Some(heading)),
        None => (typed, None),
    };
    let is_being_typed =
        !name.contains(NAME_ENDS) && heading.is_none_or(|heading| !heading.contains(NAME_ENDS));
    is_being_typed.then_some(TypedLink {
        start: Position::new(head.line, open),
        name,
        heading,
    })
}

/// The edit that makes the link being typed name `target`, as actions for
/// [`Document::perform`] in order: select from its `[[` through the caret,
/// and replace that with `[[target]]`, or with `[[target|label]]` when the
/// note was found by an alias, which then shows as the link's `label`
/// (D88). When the rest of a name and a closing `]]` follow the caret (an
/// existing link being edited), they are replaced too; when a label or
/// heading follows instead (`|`, `#`), it stays and only `[[target` goes
/// in before it. `None` when no link's name is being typed.
pub(crate) fn completion(
    document: &Document,
    target: &str,
    label: Option<&str>,
) -> Option<[Action; 3]> {
    let link = typed_link(document).filter(|link| link.heading.is_none())?;
    let head = document.head();
    let after = &document.line(head.line)[head.byte..];
    let ends = after
        .find(NAME_ENDS)
        .map(|at| (at, &after[at..]))
        .filter(|(_, tail)| tail.starts_with("]]") || tail.starts_with(['|', '#']));
    let whole = label.map_or_else(
        || format!("[[{target}]]"),
        |label| format!("[[{target}|{label}]]"),
    );
    let (end, text) = match ends {
        Some((at, tail)) if tail.starts_with("]]") => (head.byte + at + 2, whole),
        Some((at, _)) => (head.byte + at, format!("[[{target}")),
        None => (head.byte, whole),
    };
    Some(replacement(link.start, Position::new(head.line, end), text))
}

/// The edit that makes the link being typed name `heading` after its `#`,
/// as actions for [`Document::perform`] in order: what is typed of the
/// heading is replaced with `heading]]`. When the rest of a heading and a
/// closing `]]` follow the caret, they are replaced too; when a label
/// follows instead (`|`), it stays and only the heading goes in before
/// it. `None` when no link's heading is being typed.
pub(crate) fn heading_completion(document: &Document, heading: &str) -> Option<[Action; 3]> {
    let link = typed_link(document)?;
    let typed = link.heading?;
    let head = document.head();
    let after = &document.line(head.line)[head.byte..];
    let ends = after.find(NAME_ENDS).map(|at| (at, &after[at..]));
    let (end, text) = match ends {
        Some((at, tail)) if tail.starts_with("]]") => (head.byte + at + 2, format!("{heading}]]")),
        Some((at, tail)) if tail.starts_with('|') => (head.byte + at, heading.to_owned()),
        _ => (head.byte, format!("{heading}]]")),
    };
    Some(replacement(
        Position::new(head.line, head.byte - typed.len()),
        Position::new(head.line, end),
        text,
    ))
}

/// The actions that put `text` in the place of what lies from `start` to
/// `end`, as one step to undo.
fn replacement(start: Position, end: Position, text: String) -> [Action; 3] {
    [
        Action::MoveTo {
            position: start,
            select: false,
        },
        Action::MoveTo {
            position: end,
            select: true,
        },
        Action::Insert(text),
    ]
}

/// What a suggestion puts in the link: a note as its name, or a heading
/// of the note already named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Offered {
    /// A note of the vault.
    Note(VaultPath),
    /// A note of the vault found by this alias of it (D88), which the
    /// link shows as its label.
    Alias(VaultPath, String),
    /// A heading's text.
    Heading(String),
}

/// The headings of the note `name` means, as a link written in `document`
/// reads it, for the heading typed after `#`: with no name, or the open
/// note's (`from`), the headings of the text in the editor, saved or not;
/// of any other note, those the index holds. Each as its level and text,
/// in the note's order, a text given once. A heading a wikilink cannot
/// name (one holding a bracket, `|` or `#`) is left out. None when the
/// name means no note.
fn headings_of(
    name: &str,
    document: &Document,
    index: &Index,
    from: Option<&VaultPath>,
) -> Vec<(u8, String)> {
    let named = from.and_then(|from| index.resolve(name, from));
    let in_editor;
    let headings = if name.trim().is_empty() || (named.is_some() && named == from) {
        in_editor = outline(&document.text()).headings;
        in_editor.as_slice()
    } else {
        named.map_or(&[][..], |note| index.headings(note))
    };
    let mut found: Vec<(u8, String)> = Vec::new();
    for heading in headings {
        let text = heading.text.trim();
        if !(text.is_empty()
            || text.contains(NAME_ENDS)
            || found.iter().any(|(_, known)| known == text))
        {
            found.push((heading.level, text.to_owned()));
        }
    }
    found
}

/// The headings among `headings` that `typed` finds, best first, at most
/// [`SHOWN`]: all in the note's order when nothing is typed, else those
/// its letters match ([`score`]), the best first, then in the note's
/// order.
fn matching_headings(typed: &str, headings: Vec<(u8, String)>) -> Vec<(u8, String)> {
    let typed = typed.trim();
    if typed.is_empty() {
        return headings.into_iter().take(SHOWN).collect();
    }
    let mut matched: Vec<(i32, usize, (u8, String))> = headings
        .into_iter()
        .enumerate()
        .filter_map(|(place, heading)| Some((score(typed, &heading.1)?, place, heading)))
        .collect();
    matched.sort_unstable_by_key(|(score, place, _)| (Reverse(*score), *place));
    matched
        .into_iter()
        .take(SHOWN)
        .map(|(_, _, heading)| heading)
        .collect()
}

/// The notes or headings offered for the link being typed, kept up to date
/// as the note changes. They belong to one document and caret: once either
/// moves on without an update, none show.
#[derive(Debug, Default)]
pub(crate) struct LinkSuggestions {
    /// What is offered, best first.
    offered: Vec<Offered>,
    /// How each shows in the list, in the same order.
    items: Vec<Suggestion>,
    /// The document, text revision and caret they were found for.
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

    /// What is offered at `index`.
    pub(crate) fn offered(&self, index: usize) -> Option<&Offered> {
        self.offered.get(index)
    }

    /// The edit that puts the suggestion at `index` in the link being
    /// typed in `document`, as actions for [`Document::perform`] in
    /// order: a note as the shortest link that names only it from the
    /// open note `from` (`Index::link_target`, D38), with the alias it
    /// was found by as the link's label, a heading after the link's `#`. `None` for a note while no note is open, and when the
    /// link is no longer being typed.
    pub(crate) fn pick(
        &self,
        index: usize,
        document: &Document,
        notes: &Index,
        from: Option<&VaultPath>,
    ) -> Option<[Action; 3]> {
        match self.offered(index)? {
            Offered::Note(note) => completion(document, &notes.link_target(note, from?), None),
            Offered::Alias(note, alias) => {
                completion(document, &notes.link_target(note, from?), Some(alias))
            }
            Offered::Heading(heading) => heading_completion(document, heading),
        }
    }

    /// Brings the suggestions up to date after an edit to `document`, from
    /// the notes in `scope` and the headings `index` holds for them.
    /// `typed` says whether the edit changed the text: typing in a link
    /// offers notes for its name, or headings once a `#` follows it; a
    /// caret move keeps them up to date while they show, and otherwise
    /// shows none, so a click into an existing link brings up no list.
    pub(crate) fn update(
        &mut self,
        document: &Document,
        typed: bool,
        scope: Scope<'_>,
        index: &Index,
    ) {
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
        (self.offered, self.items) = match link.heading {
            None => lookup(link.name, scope, index, SHOWN)
                .into_iter()
                .map(|found| {
                    let note = found.note;
                    match found.alias {
                        Some(alias) => (
                            Offered::Alias(note.clone(), alias.to_owned()),
                            Suggestion {
                                label: alias.to_owned(),
                                detail: Some(without_md(note.as_str()).to_owned()),
                            },
                        ),
                        None => (
                            Offered::Note(note.clone()),
                            Suggestion {
                                label: note.stem().to_owned(),
                                detail: note.parent().map(|folder| folder.as_str().to_owned()),
                            },
                        ),
                    }
                })
                .unzip(),
            Some(typed_heading) => {
                let headings = headings_of(link.name, document, index, scope.open);
                matching_headings(typed_heading, headings)
                    .into_iter()
                    .map(|(level, text)| {
                        let item = Suggestion {
                            label: text.clone(),
                            detail: Some("#".repeat(usize::from(level))),
                        };
                        (Offered::Heading(text), item)
                    })
                    .unzip()
            }
        };
        self.made_for = Some((document.id(), document.revision(), document.head()));
    }

    /// Hides the suggestions for the link being typed in `document` until
    /// the caret leaves it.
    pub(crate) fn dismiss(&mut self, document: &Document) {
        self.dismissed = typed_link(document).map(|link| (document.id(), link.start));
        self.hide();
    }

    fn hide(&mut self) {
        self.offered.clear();
        self.items.clear();
        self.made_for = None;
    }
}

#[cfg(test)]
mod tests;
