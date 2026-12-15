// SPDX-License-Identifier: MIT OR Apache-2.0

//! The notes the open note embeds (D95): `![[Note]]` shows the note's
//! text in place, and `![[Note#Heading]]` the section under one of its
//! headings. This keeps which notes to read, the texts read so far, and
//! what each embed shows in the editor.
//!
//! The texts live in memory only, for the note open, and are dropped when
//! another note opens. Reads run off the UI thread a few at a time, and
//! each carries a ticket, so a read that finishes after its note closed
//! is ignored (D20). When the vault's files change, the texts shown stay
//! until they are read again, so the note does not jump.

use crate::fl;
use crate::note_spot::{NoteSpot, compared};
use pothi_editor::{Document, DocumentId, EmbedView};
use pothi_index::Index;
use pothi_markdown::{Embed, EmbedSource, frontmatter, outline};
use pothi_vault::VaultPath;
use std::collections::HashMap;
use std::sync::Arc;

/// How many notes are read at once.
pub(crate) const MAX_READING: usize = 4;

/// How many lines of a note an embed shows; a longer note or section is
/// cut there, with [`CUT_MARK`] under it.
pub(crate) const SHOWN_LINES: usize = 60;

/// How many bytes of a note an embed shows, so one very long line costs
/// no more to lay out than a page of text.
pub(crate) const SHOWN_BYTES: usize = 16 * 1024;

/// What stands under an embedded text that was cut short.
pub(crate) const CUT_MARK: &str = "...";

/// Names one read of an embedded note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EmbedTicket(u64);

/// A note the open note embeds, as far as it is read.
#[derive(Debug, Default)]
struct Embedded {
    /// Its text as last read; `None` before the first read ends and when
    /// the note can't be read.
    text: Option<Arc<str>>,
    /// Whether a read has ended, with a text or without.
    is_read: bool,
    /// The read on its way, if any.
    reading: Option<EmbedTicket>,
    /// Whether the vault's files changed since the text was read.
    is_stale: bool,
}

/// What one embed shows of its note.
#[derive(Debug, Clone)]
enum Section {
    /// This text: the note without its frontmatter, or the section the
    /// embed names, cut to what an embed shows.
    Text(Arc<str>),
    /// The note has no heading of the name the embed gives.
    NoSuchHeading,
}

/// The embedded notes of the document in the editor.
#[derive(Debug, Default)]
pub(crate) struct NoteEmbeds {
    document: Option<DocumentId>,
    notes: HashMap<VaultPath, Embedded>,
    /// What each embed shows, by its note and the heading it names,
    /// worked out once per text read.
    sections: HashMap<(VaultPath, Option<String>), Section>,
    reading: usize,
    next_ticket: u64,
}

impl NoteEmbeds {
    /// Drops every text, as when another note opens or the vault closes:
    /// reads still on their way are ignored when they end.
    pub(crate) fn forget(&mut self) {
        *self = Self {
            next_ticket: self.next_ticket,
            ..Self::default()
        };
    }

    /// Marks every text as possibly out of date, after the vault's files
    /// changed: each is read again by the next
    /// [`start_reading`](Self::start_reading) and shows as it is until
    /// then.
    pub(crate) fn files_changed(&mut self) {
        for note in self.notes.values_mut() {
            note.is_stale = true;
        }
    }

    /// Brings the embeds in line with `document`, open from the note
    /// `from`: works out what each of its embeds shows from the texts
    /// read, and gives the notes to read now, each with the ticket to
    /// hand back to [`read`](Self::read), at most [`MAX_READING`] at
    /// once. Another document than the last starts over.
    pub(crate) fn start_reading(
        &mut self,
        document: &Document,
        from: Option<&VaultPath>,
        index: &Index,
    ) -> Vec<(VaultPath, EmbedTicket)> {
        if self.document != Some(document.id()) {
            self.forget();
            self.document = Some(document.id());
        }
        let mut started = Vec::new();
        for embed in document.embeds() {
            let Some(path) = note_path(embed, from, index) else {
                continue;
            };
            let note = self.notes.entry(path.clone()).or_default();
            if let Some(text) = &note.text {
                self.sections
                    .entry((path.clone(), embed.heading.clone()))
                    .or_insert_with(|| section_of(text, embed.heading.as_deref()));
            }
            let is_wanted = note.reading.is_none() && (!note.is_read || note.is_stale);
            if is_wanted && self.reading < MAX_READING {
                let ticket = EmbedTicket(self.next_ticket);
                self.next_ticket += 1;
                note.reading = Some(ticket);
                self.reading += 1;
                started.push((path.clone(), ticket));
            }
        }
        started
    }

    /// Takes in the read `ticket` names of the note at `path`: its text,
    /// or `None` when it could not be read. A read no longer waited for
    /// changes nothing. What its embeds show is worked out again by the
    /// next [`start_reading`](Self::start_reading).
    pub(crate) fn read(&mut self, path: &VaultPath, ticket: EmbedTicket, text: Option<String>) {
        let Some(note) = self
            .notes
            .get_mut(path)
            .filter(|note| note.reading == Some(ticket))
        else {
            return;
        };
        self.reading -= 1;
        note.reading = None;
        note.is_read = true;
        note.is_stale = false;
        let text = text.map(Arc::<str>::from);
        if note.text != text {
            note.text = text;
            self.sections.retain(|(of, _), _| of != path);
        }
    }

    /// What `embed`, written in the note `from`, shows, when it names a
    /// note of the vault: the text, a notice why there is none, or
    /// nothing yet while the note is read. `None` for any other embed,
    /// which is an image's to show.
    pub(crate) fn view(
        &self,
        embed: &Embed,
        from: Option<&VaultPath>,
        index: &Index,
    ) -> Option<EmbedView> {
        let path = note_path(embed, from, index)?;
        let EmbedSource::Vault(target) = &embed.source else {
            return None;
        };
        let key = (path.clone(), embed.heading.clone());
        Some(match (self.sections.get(&key), self.notes.get(path)) {
            (Some(Section::Text(text)), _) => EmbedView::Note(Arc::clone(text)),
            (Some(Section::NoSuchHeading), _) => {
                let heading = embed.heading.as_deref().unwrap_or_default();
                EmbedView::Notice(fl!(
                    "embed-no-heading",
                    target = target.as_str(),
                    heading = heading
                ))
            }
            (None, Some(note)) if note.is_read && note.text.is_none() => {
                EmbedView::Notice(fl!("embed-note-unreadable", target = target.as_str()))
            }
            (None, _) => EmbedView::Pending,
        })
    }
}

/// The note `embed`, written in the note `from`, names, when it names a
/// note the index holds.
fn note_path<'a>(
    embed: &Embed,
    from: Option<&VaultPath>,
    index: &'a Index,
) -> Option<&'a VaultPath> {
    let EmbedSource::Vault(target) = &embed.source else {
        return None;
    };
    from.and_then(|from| index.resolve(target, from))
        .filter(|path| path.is_note())
}

/// What an embed shows of a note holding `text`: with no `heading`, the
/// note without its frontmatter; with one, the section under the first
/// heading of that name, found as a link finds it (D80), down to the next
/// heading of its level or above. Either is cut to what an embed shows.
fn section_of(text: &str, heading: Option<&str>) -> Section {
    let whole = frontmatter(text).map_or(text, |properties| &text[properties.note_start()..]);
    let Some(heading) = heading else {
        return Section::Text(cut(whole));
    };
    let Some(NoteSpot::Heading(name)) = NoteSpot::of_link(heading) else {
        return Section::NoSuchHeading;
    };
    let wanted = compared(&name);
    let headings = outline(text).headings;
    let Some(at) = headings
        .iter()
        .position(|found| compared(&found.text) == wanted)
    else {
        return Section::NoSuchHeading;
    };
    let start = headings[at].range.start;
    let end = headings[at + 1..]
        .iter()
        .find(|next| next.level <= headings[at].level)
        .map_or(text.len(), |next| next.range.start);
    Section::Text(cut(&text[start..end]))
}

/// `text` without the blank lines around it, cut after [`SHOWN_LINES`]
/// lines and [`SHOWN_BYTES`] bytes, with [`CUT_MARK`] on a line of its
/// own when anything was cut.
fn cut(text: &str) -> Arc<str> {
    let text = text.trim_matches(['\n', '\r']);
    let by_lines = text
        .match_indices('\n')
        .nth(SHOWN_LINES - 1)
        .map_or(text.len(), |(at, _)| at);
    let end = text.floor_char_boundary(by_lines.min(SHOWN_BYTES));
    if end == text.len() {
        Arc::from(text)
    } else {
        Arc::from(format!("{}\n{CUT_MARK}", &text[..end]))
    }
}

#[cfg(test)]
mod tests;
