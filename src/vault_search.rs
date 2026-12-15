// SPDX-License-Identifier: MIT OR Apache-2.0

//! The search across the vault's notes (D79): the text looked for with
//! its switches, which notes are read (a folder's, by name), the lines
//! found, the one selected with its note shown around it, and the spot
//! of its note a result opens. The app shows it as a dialog and carries out each
//! [`Reading`] of the vault in the background; a reading overtaken by a
//! newer one is asked to stop and changes nothing.
//!
//! What is found lives in memory only, for as long as the search holds
//! it: nothing is written to disk or to the log.

use crate::background_run::{Run, RunTicket, Runs};
use crate::file_form;
use crate::note_spot::{NoteSpot, SpotInNote};
use crate::text_query::{MatchSwitch, Matching, TextQuery};
use pothi_editor::{Document, Mark, Reveal, note_lines};
use pothi_index::Index;
use pothi_markdown::outline;
use pothi_vault::{EntryKind, Tree, Vault, VaultPath};
use regex::{Regex, RegexBuilder};
use std::borrow::Cow;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many lines a search keeps: enough to see that the text wants
/// narrowing, few enough that a search for one letter in a large vault
/// stays small in memory.
pub(crate) const MAX_LINES: usize = 1000;

/// How many bytes of a long line a result keeps.
const SHOWN_BYTES: usize = 200;

/// How many bytes of a long line a result keeps before the first place
/// found, so the place shows with what leads up to it.
const LEAD_BYTES: usize = 40;

/// How large the pattern made of the names typed may get, in bytes: far
/// more than names need, and small enough to refuse quickly.
const NAMES_SIZE_LIMIT: usize = 1 << 20;

/// How many of the lines found show over the selected one after the
/// keyboard moved the selection.
const ROWS_ABOVE: usize = 3;

/// Which notes a search reads, by their names as the file tree shows
/// them: without the `.md`.
#[derive(Debug, Clone, Default)]
pub(crate) struct NameFilter {
    /// What a name must match; none when every name passes. An error
    /// when the names typed could not be read, and then no name passes.
    names: Option<Result<Regex, ()>>,
}

impl NameFilter {
    /// The filter `masks` asks for: names separated by commas, each
    /// passing the notes whose name holds it, whatever the case of
    /// letters. A name with `*` (any run of characters) or `?` (any one
    /// character) must fit the whole name: `2026-*` passes the notes
    /// that start so. Without a name, every note passes.
    pub(crate) fn new(masks: &str) -> Self {
        let wanted: Vec<String> = masks
            .split(',')
            .map(str::trim)
            .filter(|mask| !mask.is_empty())
            .map(pattern_of)
            .collect();
        if wanted.is_empty() {
            return Self::default();
        }
        let names = RegexBuilder::new(&wanted.join("|"))
            .case_insensitive(true)
            .size_limit(NAMES_SIZE_LIMIT)
            .build()
            .map_err(|_| ());
        Self { names: Some(names) }
    }

    /// Whether a note of this name is read.
    fn passes(&self, name: &str) -> bool {
        match &self.names {
            None => true,
            Some(Ok(names)) => names.is_match(name),
            Some(Err(())) => false,
        }
    }
}

/// Which notes a search reads, by the tags they carry (D84).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TagFilter {
    /// The tags asked for, in lower case, without `#`; none when every
    /// note passes.
    wanted: Vec<String>,
}

impl TagFilter {
    /// The filter `typed` asks for: tags separated by commas or blanks,
    /// with or without `#`, whatever the case of letters. A note passes
    /// when it carries one of them, or a tag nested under one: `work`
    /// passes a note tagged `work/urgent`. Without a tag, every note
    /// passes.
    pub(crate) fn new(typed: &str) -> Self {
        let wanted = typed
            .split(|character: char| character == ',' || character.is_whitespace())
            .map(|tag| tag.trim_start_matches('#').trim_end_matches('/'))
            .filter(|tag| !tag.is_empty())
            .map(str::to_lowercase)
            .collect();
        Self { wanted }
    }

    /// Whether the filter leaves every note in.
    fn is_empty(&self) -> bool {
        self.wanted.is_empty()
    }

    /// Whether a note that carries `tags` is read.
    fn passes(&self, tags: &[String]) -> bool {
        self.is_empty()
            || tags.iter().any(|tag| {
                let tag = tag.to_lowercase();
                self.wanted.iter().any(|wanted| {
                    tag.strip_prefix(wanted.as_str())
                        .is_some_and(|nested| nested.is_empty() || nested.starts_with('/'))
                })
            })
    }
}

/// One name of a [`NameFilter`] as a pattern.
fn pattern_of(mask: &str) -> String {
    if !mask.contains(['*', '?']) {
        return regex::escape(mask);
    }
    let mut pattern = String::from("^(?:");
    for character in mask.chars() {
        match character {
            '*' => pattern.push_str(".*"),
            '?' => pattern.push('.'),
            other => pattern.push_str(&regex::escape(other.encode_utf8(&mut [0; 4]))),
        }
    }
    pattern.push_str(")$");
    pattern
}

/// Where a search looks: the notes of one folder, or of the whole vault,
/// whose names and tags pass their filters.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scope {
    /// The folder whose notes are read, those of the folders in it
    /// included; none for the whole vault.
    pub(crate) folder: Option<VaultPath>,
    /// Which of them are read, by name.
    pub(crate) names: NameFilter,
    /// Which of them are read, by tag.
    pub(crate) tags: TagFilter,
}

impl Scope {
    /// Whether `note` is one the search reads, by its place and name.
    fn holds(&self, note: &VaultPath) -> bool {
        self.folder
            .as_ref()
            .is_none_or(|folder| note.is_within(folder))
            && self.names.passes(note.stem())
    }

    /// Whether `note`, open in the editor with `text` there, is one the
    /// search reads: its tags are those the text names, so a tag typed
    /// and not yet saved counts.
    pub(crate) fn reads_open(&self, note: &VaultPath, text: &str) -> bool {
        self.holds(note) && (self.tags.is_empty() || self.tags.passes(&outline(text).tags))
    }

    /// The notes of `tree` the search reads, in the tree's order. `open`
    /// is the note in the editor with its text there
    /// ([`reads_open`](Self::reads_open)); any other note's tags are
    /// those `index` holds for it, so a note the index has not read yet
    /// carries none.
    pub(crate) fn notes<'a>(
        &self,
        tree: &'a Tree,
        index: &Index,
        open: Option<(&VaultPath, &str)>,
    ) -> Vec<&'a VaultPath> {
        let reads_open = open
            .filter(|_| !self.tags.is_empty())
            .map(|(note, text)| (note, self.reads_open(note, text)));
        tree.entries()
            .iter()
            .filter(|entry| entry.kind == EntryKind::Note)
            .map(|entry| &entry.path)
            .filter(|note| match reads_open {
                Some((open, is_read)) if open == *note => is_read,
                _ => self.holds(note) && self.tags.passes(index.tags(note)),
            })
            .collect()
    }
}

/// A line's text as a result shows it: the whole line less the blanks it
/// starts with, or of a long line the part around the first place found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Excerpt {
    /// The text shown.
    pub(crate) text: String,
    /// Where `text` holds what was looked for, in bytes, in order.
    pub(crate) places: Vec<Range<usize>>,
    /// Whether the line holds more than blanks before `text`.
    pub(crate) starts_cut: bool,
    /// Whether the line goes on after `text`.
    pub(crate) ends_cut: bool,
}

impl Excerpt {
    /// What shows of `line`, which holds what was looked for at `places`
    /// (in order).
    fn of(line: &str, places: &[Range<usize>]) -> Self {
        let first = places.first().map_or(0, |place| place.start);
        let blanks = line.len() - line.trim_start().len();
        let mut start = blanks.min(first);
        if line.len() - start > SHOWN_BYTES {
            start = start.max(line.floor_char_boundary(first.saturating_sub(LEAD_BYTES)));
        }
        let end = line.floor_char_boundary(line.len().min(start + SHOWN_BYTES));
        let places = places
            .iter()
            .filter(|place| place.start < end && place.end > start)
            .map(|place| place.start.max(start) - start..place.end.min(end) - start)
            .collect();
        Self {
            text: line[start..end].to_owned(),
            places,
            starts_cut: start > blanks,
            ends_cut: end < line.len(),
        }
    }
}

impl Excerpt {
    /// The text in the order it reads, cut where a place starts and
    /// ends, each piece with whether it is a place: what the dialog
    /// draws, the places standing out. No piece is empty.
    pub(crate) fn pieces(&self) -> Vec<(&str, bool)> {
        let mut pieces = Vec::with_capacity(2 * self.places.len() + 1);
        let mut end = 0;
        for place in &self.places {
            pieces.push((&self.text[end..place.start], false));
            pieces.push((&self.text[place.clone()], true));
            end = place.end;
        }
        pieces.push((&self.text[end..], false));
        pieces.retain(|(text, _)| !text.is_empty());
        pieces
    }
}

/// A line of a note that holds what the search looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundLine {
    /// The note.
    pub(crate) note: VaultPath,
    /// The line's number in the note, from 0, as the editor numbers it.
    pub(crate) line: usize,
    /// The first place of the line that holds what was looked for, in
    /// the line's bytes: what opening the result selects.
    pub(crate) place: Range<usize>,
    /// The line as the result shows it.
    pub(crate) excerpt: Excerpt,
}

/// What a reading of the vault found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Found {
    /// The lines, note after note in the file tree's order, at most
    /// [`MAX_LINES`].
    pub(crate) lines: Vec<FoundLine>,
    /// How many notes `lines` come from.
    pub(crate) notes: usize,
    /// Whether the reading stopped at [`MAX_LINES`], so the vault may
    /// hold more.
    pub(crate) is_cut: bool,
    /// How many notes could not be read.
    pub(crate) unread: usize,
}

/// One reading of the vault for the app to carry out in the background
/// and hand back to [`VaultSearch::finished`] with its ticket.
#[derive(Debug, Clone)]
pub(crate) struct Reading {
    /// Names the reading, and carries the flag that stops it.
    pub(crate) run: Run,
    /// What is looked for.
    query: TextQuery,
    /// Which notes are read.
    scope: Scope,
}

/// What became of one note in a reading.
enum NoteRead {
    /// It was read and holds these lines.
    Read(Vec<FoundLine>),
    /// It could not be read.
    Unread,
    /// It was left out: the reading was stopped or had its fill.
    Skipped,
}

impl Reading {
    /// Reads the notes of `tree`, the listing of `vault`, on every core
    /// and gives what they hold. `open` is the note in the editor with
    /// its text there, which is read in the place of its file, so a
    /// change not yet saved is found. `None` when the reading was asked
    /// to stop, which it notices between two notes.
    ///
    /// With a tag filter, a note's tags are those `index` holds for it,
    /// and the open note's are read from its text in the editor: a note
    /// the index has not read yet carries none.
    ///
    /// When a reading is cut at [`MAX_LINES`], which notes it got to
    /// depends on how the cores shared the work.
    pub(crate) fn carried_out(
        &self,
        vault: &Vault,
        tree: &Tree,
        index: &Index,
        open: Option<(&VaultPath, &str)>,
    ) -> Option<Found> {
        let notes = self.scope.notes(tree, index, open);
        let taken = AtomicUsize::new(0);
        let read = pothi_parallel_map::mapped(&notes, |note| {
            let room = MAX_LINES.saturating_sub(taken.load(Ordering::Relaxed));
            if room == 0 || self.run.is_stopping() {
                return NoteRead::Skipped;
            }
            let text = match open {
                Some((path, text)) if path == *note => Ok(Cow::Borrowed(text)),
                _ => vault.read(note).map(|note| Cow::Owned(note.text)),
            };
            let Ok(text) = text else {
                return NoteRead::Unread;
            };
            // One line more than there is room for tells a cut reading
            // from one that just fits.
            let lines = lines_found(&self.query, note, &text, room + 1);
            taken.fetch_add(lines.len(), Ordering::Relaxed);
            NoteRead::Read(lines)
        });
        if self.run.is_stopping() {
            return None;
        }
        let mut found = Found::default();
        for note in read {
            match note {
                NoteRead::Read(lines) => found.lines.extend(lines),
                NoteRead::Unread => found.unread += 1,
                NoteRead::Skipped => found.is_cut = true,
            }
        }
        found.is_cut |= found.lines.len() > MAX_LINES;
        found.lines.truncate(MAX_LINES);
        found.notes = found
            .lines
            .chunk_by(|one, next| one.note == next.note)
            .count();
        Some(found)
    }
}

/// The lines of `text`, the text of `note`, that hold what `query` looks
/// for: the first `at_most` of them.
fn lines_found(query: &TextQuery, note: &VaultPath, text: &str, at_most: usize) -> Vec<FoundLine> {
    note_lines(text)
        .enumerate()
        .filter_map(|(line, text)| {
            let places = query.found_in(text);
            let place = places.first()?.clone();
            Some(FoundLine {
                note: note.clone(),
                line,
                place,
                excerpt: Excerpt::of(text, &places),
            })
        })
        .take(at_most)
        .collect()
}

/// The note of the line selected, as the dialog shows it under the
/// lines found.
#[derive(Debug)]
pub(crate) struct Preview {
    note: VaultPath,
    /// The note's text, with the selected line's place selected.
    pub(crate) document: Document,
    /// Every place the note holds what is looked for.
    pub(crate) marks: Vec<Mark>,
    /// The request that brings the selected line's place into view.
    pub(crate) reveal: Reveal,
}

/// What the dialog tells of the search under its fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VaultTally {
    /// Nothing is looked for.
    Idle,
    /// The text typed is taken as a pattern and is none.
    Invalid,
    /// The vault is being read and nothing is found yet.
    Reading,
    /// The notes read hold the text nowhere.
    Nothing,
    /// This many lines hold it, in this many notes; with `is_cut`, the
    /// vault may hold more.
    Lines {
        /// The lines found.
        lines: usize,
        /// The notes they are in.
        notes: usize,
        /// Whether the reading stopped at its limit.
        is_cut: bool,
    },
}

/// The search across the vault, as the dialog shows it.
#[derive(Debug, Default)]
pub(crate) struct VaultSearch {
    query: String,
    matching: Matching,
    /// The names typed for the [`NameFilter`].
    names: String,
    /// The tags typed for the [`TagFilter`].
    tags: String,
    folder: Option<VaultPath>,
    is_shown: bool,
    /// Whether `query` is taken as a pattern and is none.
    is_invalid: bool,
    /// `query` as `matching` reads it; it finds nothing while the text
    /// is no pattern.
    looked_for: TextQuery,
    runs: Runs,
    /// The reading whose result is awaited.
    reading: Option<Run>,
    found: Found,
    /// The number of the line selected among those found.
    selected: usize,
    preview: Option<Preview>,
    /// The note whose text was asked for, for the preview, and has not
    /// come or could not be read.
    preview_asked: Option<VaultPath>,
    /// The note and line selected when the same search was started
    /// again, for the reading under way to select once more.
    kept: Option<(VaultPath, usize)>,
}

impl VaultSearch {
    /// Shows the dialog; gives the reading to carry out, if any, since
    /// the vault may have changed while the dialog was away.
    pub(crate) fn show(&mut self) -> Option<Reading> {
        self.is_shown = true;
        self.read_again()
    }

    /// Hides the dialog and stops the reading under way. What is typed
    /// and what was found stay for the next time it shows.
    pub(crate) fn hide(&mut self) {
        self.is_shown = false;
        if let Some(reading) = self.reading.take() {
            reading.ask_to_stop();
        }
    }

    /// Whether the dialog shows.
    pub(crate) fn is_shown(&self) -> bool {
        self.is_shown
    }

    /// The text looked for.
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Looks for `query`; gives the reading to carry out, if any.
    pub(crate) fn set_query(&mut self, query: String) -> Option<Reading> {
        self.query = query;
        self.read()
    }

    /// Which switches beside the field are on.
    pub(crate) fn matching(&self) -> Matching {
        self.matching
    }

    /// Turns a switch beside the field on, or off when it is on; gives
    /// the reading to carry out, if any.
    pub(crate) fn toggle(&mut self, switch: MatchSwitch) -> Option<Reading> {
        self.matching.toggle(switch);
        self.read()
    }

    /// The names typed that say which notes are read.
    pub(crate) fn names(&self) -> &str {
        &self.names
    }

    /// Reads only the notes `names` pass ([`NameFilter::new`]); gives
    /// the reading to carry out, if any.
    pub(crate) fn set_names(&mut self, names: String) -> Option<Reading> {
        self.names = names;
        self.read()
    }

    /// The tags typed that say which notes are read.
    pub(crate) fn tags(&self) -> &str {
        &self.tags
    }

    /// Reads only the notes `tags` pass ([`TagFilter::new`]); gives the
    /// reading to carry out, if any.
    pub(crate) fn set_tags(&mut self, tags: String) -> Option<Reading> {
        self.tags = tags;
        self.read()
    }

    /// Whether the search reads notes by their tags, so that it is read
    /// again when the vault's index, which holds them, is.
    pub(crate) fn filters_by_tag(&self) -> bool {
        !TagFilter::new(&self.tags).is_empty()
    }

    /// Reads only the notes in `folder`, or with `None` the whole
    /// vault's; gives the reading to carry out, if any.
    pub(crate) fn set_folder(&mut self, folder: Option<VaultPath>) -> Option<Reading> {
        self.folder = folder;
        self.read()
    }

    /// The folders the dialog offers, the whole vault (`None`) first.
    pub(crate) fn folder_choices(tree: &Tree) -> Vec<Option<VaultPath>> {
        file_form::folder_choices(tree, None)
    }

    /// The number of the folder read among the choices `tree` gives;
    /// `None` once the folder is gone from the vault.
    pub(crate) fn folder_index(&self, tree: &Tree) -> Option<usize> {
        Self::folder_choices(tree)
            .iter()
            .position(|folder| folder.as_ref() == self.folder.as_ref())
    }

    /// Reads the folder numbered `index` among the choices `tree`
    /// gives; a number past them changes nothing.
    pub(crate) fn choose_folder(&mut self, tree: &Tree, index: usize) -> Option<Reading> {
        let folder = Self::folder_choices(tree).into_iter().nth(index)?;
        self.set_folder(folder)
    }

    /// Reads the vault again for the same search, as when the vault's
    /// files changed while the dialog shows: the line selected stays
    /// selected when the new reading finds it too.
    pub(crate) fn read_again(&mut self) -> Option<Reading> {
        let kept = self.picked().map(|found| (found.note.clone(), found.line));
        let reading = self.read();
        self.kept = kept;
        reading
    }

    /// Starts over with what is typed: the reading under way is asked
    /// to stop, and a new one is given for the app to carry out, unless
    /// nothing is looked for or the text is no pattern, which finds
    /// nothing.
    fn read(&mut self) -> Option<Reading> {
        self.kept = None;
        if let Some(reading) = self.reading.take() {
            reading.ask_to_stop();
        }
        let query = TextQuery::new(&self.query, self.matching);
        self.is_invalid = query.is_err();
        self.looked_for = query.unwrap_or_default();
        if self.looked_for.is_empty() {
            self.drop_found();
            return None;
        }
        let run = self.runs.begin();
        self.reading = Some(run.clone());
        Some(Reading {
            run,
            query: self.looked_for.clone(),
            scope: self.scope(),
        })
    }

    /// Where the search looks, as its fields say.
    fn scope(&self) -> Scope {
        Scope {
            folder: self.folder.clone(),
            names: NameFilter::new(&self.names),
            tags: TagFilter::new(&self.tags),
        }
    }

    /// What the search looks for and where, for work on the notes it
    /// found (replacing, D86); `None` while it looks for nothing.
    pub(crate) fn looked_for(&self) -> Option<(TextQuery, Scope)> {
        (!self.looked_for.is_empty()).then(|| (self.looked_for.clone(), self.scope()))
    }

    /// What the dialog tells under its fields once no reading is under
    /// way: what the notes hold as last read, with no result of an
    /// earlier search standing in for it.
    pub(crate) fn settled_tally(&self) -> Option<VaultTally> {
        self.reading.is_none().then(|| self.tally())
    }

    /// Takes what the reading `ticket` names found, with the first line
    /// selected; `None` for a reading that was stopped. A reading the
    /// search no longer waits for changes nothing.
    pub(crate) fn finished(&mut self, ticket: RunTicket, found: Option<Found>) {
        if self.reading.as_ref().map(|run| run.ticket) != Some(ticket) {
            return;
        }
        self.reading = None;
        if let Some(found) = found {
            let kept = self.kept.take();
            self.drop_found();
            self.found = found;
            let lines = &self.found.lines;
            self.selected = kept
                .and_then(|(note, line)| {
                    lines
                        .iter()
                        .position(|found| found.note == note && found.line == line)
                })
                .unwrap_or(0);
        }
    }

    /// Drops the lines found and the preview of their notes.
    fn drop_found(&mut self) {
        self.found = Found::default();
        self.selected = 0;
        self.preview = None;
        self.preview_asked = None;
    }

    /// Drops what was found and stops the reading under way, for when
    /// the vault is closed or locked: its lines are not kept past it.
    /// What is typed stays.
    pub(crate) fn forget(&mut self) {
        if let Some(reading) = self.reading.take() {
            reading.ask_to_stop();
        }
        self.drop_found();
    }

    /// The lines found, in the order the dialog lists them.
    pub(crate) fn lines(&self) -> &[FoundLine] {
        &self.found.lines
    }

    /// How many notes the last reading could not read.
    pub(crate) fn unread(&self) -> usize {
        self.found.unread
    }

    /// What the dialog tells under its fields.
    pub(crate) fn tally(&self) -> VaultTally {
        let lines = self.found.lines.len();
        if self.query.is_empty() {
            VaultTally::Idle
        } else if self.is_invalid {
            VaultTally::Invalid
        } else if lines > 0 {
            VaultTally::Lines {
                lines,
                notes: self.found.notes,
                is_cut: self.found.is_cut,
            }
        } else if self.reading.is_some() {
            VaultTally::Reading
        } else {
            VaultTally::Nothing
        }
    }

    /// The number of the line selected; `None` while nothing is found.
    pub(crate) fn selected(&self) -> Option<usize> {
        (self.selected < self.found.lines.len()).then_some(self.selected)
    }

    /// The line selected: the one the dialog previews and Enter opens.
    pub(crate) fn picked(&self) -> Option<&FoundLine> {
        self.found.lines.get(self.selected)
    }

    /// Selects the line numbered `index`, if there is one.
    pub(crate) fn select(&mut self, index: usize) {
        if index < self.found.lines.len() {
            self.selected = index;
            self.show_the_place();
        }
    }

    /// Takes a press on the line numbered `index`: it selects the
    /// line, and a press on the line already selected gives its place
    /// for the app to open.
    pub(crate) fn pressed(&mut self, index: usize) -> Option<SpotInNote> {
        if self.selected() == Some(index) {
            return self.place();
        }
        self.select(index);
        None
    }

    /// The first of the lines found to show in the list after the
    /// keyboard moved the selection: the selected one with a few lines
    /// over it.
    pub(crate) fn first_row_to_show(&self) -> usize {
        self.selected.saturating_sub(ROWS_ABOVE)
    }

    /// Selects the line after the one selected; after the last comes
    /// the first.
    pub(crate) fn select_next(&mut self) {
        let count = self.found.lines.len();
        if count > 0 {
            self.selected = (self.selected + 1) % count;
            self.show_the_place();
        }
    }

    /// Selects the line before the one selected; before the first comes
    /// the last.
    pub(crate) fn select_previous(&mut self) {
        let count = self.found.lines.len();
        if count > 0 {
            self.selected = (self.selected + count - 1) % count;
            self.show_the_place();
        }
    }

    /// The place the selected line opens: its first place found.
    pub(crate) fn place(&self) -> Option<SpotInNote> {
        self.picked().map(|found| SpotInNote {
            note: found.note.clone(),
            spot: NoteSpot::Run {
                line: found.line,
                bytes: found.place.clone(),
            },
        })
    }

    /// The note whose text the preview needs and was not asked for yet:
    /// the selected line's, unless the preview holds it. The app reads
    /// it in the background and tells [`previewed`](Self::previewed);
    /// it asks after every message while the dialog shows.
    pub(crate) fn preview_wanted(&mut self) -> Option<VaultPath> {
        let note = &self.picked()?.note;
        let is_held = self.preview.as_ref().is_some_and(|held| held.note == *note);
        if is_held || self.preview_asked.as_ref() == Some(note) {
            return None;
        }
        let note = note.clone();
        self.preview_asked = Some(note.clone());
        Some(note)
    }

    /// Takes the text of `note` for the preview; `None` when it could
    /// not be read, and then the note is not asked for again while its
    /// line stays selected. Text no longer waited for is dropped.
    pub(crate) fn previewed(&mut self, note: &VaultPath, text: Option<&str>) {
        if self.preview_asked.as_ref() != Some(note) {
            return;
        }
        let Some(text) = text else {
            return;
        };
        self.preview_asked = None;
        let document = Document::new(text);
        let marks = self.looked_for.marks_in(&document);
        let reveal = Reveal::new(&document, 0);
        self.preview = Some(Preview {
            note: note.clone(),
            document,
            marks,
            reveal,
        });
        self.show_the_place();
    }

    /// The selected line's note for the dialog to show, with the places
    /// to shade in it; `None` until its text has come.
    pub(crate) fn preview(&self) -> Option<&Preview> {
        let note = &self.picked()?.note;
        self.preview.as_ref().filter(|held| held.note == *note)
    }

    /// Selects the selected line's place in the preview, when the
    /// preview holds its note, and asks the editor that shows it to
    /// bring the place into view.
    fn show_the_place(&mut self) {
        let Some(place) = self.place() else {
            return;
        };
        if let Some(preview) = &mut self.preview
            && preview.note == place.note
            && let Some(shown) = place.spot.shown_in(&preview.document)
        {
            for action in shown.actions {
                preview.document.perform(action);
            }
            preview.reveal = shown.reveal;
        }
    }
}

#[cfg(test)]
mod tests;
