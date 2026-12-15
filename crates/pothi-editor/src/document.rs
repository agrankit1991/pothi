// SPDX-License-Identifier: MIT OR Apache-2.0

//! The editing model: the markdown text, its caret and its selection, kept
//! together so every edit sees one consistent state.

use crate::cell_block::{self, CellBlock};
use crate::folds::{self, Folds};
use crate::history::{Edit, EditKind, History, end_of};
use crate::list_edits::{self, ListEdit, Replacement};
use crate::markdown::{self, CodeLine, Styling, Table, TableRow, TextStyle};
use crate::markup_edits::{self, Formatting};
use crate::table_changes::{self, TableChange};
use crate::table_edits::{self, Cell, CellKey, CellMove, CellSpan, NoteTables};
use pothi_highlight::CodeHighlights;
use pothi_markdown::Embed;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use unicode_segmentation::UnicodeSegmentation;

/// Addresses a spot in a [`Document`] in the units the text is stored in, so
/// positions slice lines directly.
///
/// `byte` lies on a character boundary of the line, and on a grapheme cluster
/// boundary whenever it comes from the editor's own motions. Positions order
/// by line, then byte, which is document order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub struct Position {
    /// Zero-based line index.
    pub line: usize,
    /// Byte offset into the line's text; the line break sits after the last
    /// byte.
    pub byte: usize,
}

impl Position {
    /// Builds a position, typically for [`Action::MoveTo`]; out-of-range
    /// values are clamped when the action is applied.
    #[must_use]
    pub const fn new(line: usize, byte: usize) -> Self {
        Self { line, byte }
    }
}

/// The caret motions that the text alone determines, so the model resolves
/// them without knowing how lines are laid out.
///
/// Motions that depend on layout (up, down, page up, page down) belong to the
/// widget, which resolves them and sends the result as [`Action::MoveTo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// One grapheme cluster back, or to the end of the previous line.
    Left,
    /// One grapheme cluster forward, or to the start of the next line.
    Right,
    /// To the start of the previous word.
    WordLeft,
    /// To the end of the next word.
    WordRight,
    /// To the start of the line.
    LineStart,
    /// To the end of the line.
    LineEnd,
    /// To the start of the document.
    DocumentStart,
    /// To the end of the document.
    DocumentEnd,
}

/// One requested change to a [`Document`], as a value (Command pattern).
///
/// Input handling produces actions and [`Document::perform`] applies them, so
/// each side is testable alone and actions are the natural unit for undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Replaces the selection, if any, with the text. `\n` and `\r\n` start
    /// new lines. In a table's grid (D71), text that holds a tab is a
    /// block of cells, a line per row, and goes over the cells from the
    /// caret's on; so does text of several lines while whole cells are
    /// selected.
    Insert(String),
    /// Breaks the line at the caret, replacing the selection. In a list
    /// item's text it starts the next item; on an empty item it ends the
    /// list there, a nested item moving out a level instead (D51).
    Enter,
    /// Deletes the selection, or the grapheme cluster before the caret; in
    /// the indentation before a list item's marker, one level (D51).
    Backspace,
    /// Deletes the selection, or the grapheme cluster after the caret.
    Delete,
    /// Deletes the selection, or from the caret back to where
    /// [`Motion::WordLeft`] would take it: the rest of the word before the
    /// caret, as Ctrl+Backspace does in most editors. One undo step each.
    DeleteWordBackward,
    /// Deletes the selection, or from the caret to where
    /// [`Motion::WordRight`] would take it: the rest of the word after the
    /// caret. One undo step each.
    DeleteWordForward,
    /// Nests the list items the selection touches one level deeper, their
    /// nested lines with them; an item that opens its list stays, having
    /// nothing to nest under. Outside lists, puts four spaces in place of
    /// the selection, or indents every line of a selection across lines.
    /// One undo step (D51).
    Indent,
    /// Moves the list items the selection touches one level out, their
    /// nested lines with them; outside lists, takes one level of
    /// indentation off each selected line. One undo step (D51).
    Outdent,
    /// Ticks or unticks the task on `line`; on a list item without a
    /// checkbox, adds one, and on any other line outside code, makes it a
    /// task. The selection keeps its place. One undo step (D51).
    ToggleTask {
        /// The line whose task to tick.
        line: usize,
    },
    /// Adds, deletes or moves rows or columns of the table the caret is
    /// in, or aligns its columns (D71): those of the caret's cell, or of
    /// the cells selected whole. Does nothing outside a table's grid and
    /// where the change does not apply (see
    /// [`Document::can_change_table`]). One undo step.
    ChangeTable(TableChange),
    /// Shows the table the caret is in as its markdown, pipes and all,
    /// until the caret leaves the table (D71). The text stays as it is.
    ShowTableSource,
    /// Formats the text at the selection (D78): an inline style put
    /// around the selected text or taken off it, the selection made a
    /// link, or the caret's line made a heading. Does nothing where it
    /// does not apply: on a selection over several lines or of whole
    /// cells, and, for a heading, on a table's row, a list item and a
    /// line of code. One undo step.
    Format(Formatting),
    /// Moves the caret. With `select` the selection grows to the new caret;
    /// otherwise it collapses there.
    Move {
        /// Where to move.
        motion: Motion,
        /// Whether to extend the selection.
        select: bool,
    },
    /// Puts the caret at a position, clamped into the text. With `select` the
    /// selection grows to the new caret; otherwise it collapses there.
    MoveTo {
        /// The target; out-of-range values are clamped.
        position: Position,
        /// Whether to extend the selection.
        select: bool,
    },
    /// Selects the word (or the run of spaces or punctuation) at the caret.
    SelectWord,
    /// Selects the caret's line, including its line break when there is one.
    SelectLine,
    /// Selects the whole document.
    SelectAll,
    /// Replaces the whole text with this one and puts the caret at the
    /// start: a restored version of the note (D53). `\n` and `\r\n` start
    /// new lines. One undo step, which puts the caret back where it was.
    ReplaceAll(String),
    /// Takes in the note as another program left it on disk, read as
    /// [`Document::new`] reads a note, by replacing the one span where it
    /// differs from the text. The caret, the selection and the folds keep
    /// their place in the text around that span, and a caret inside it
    /// moves to its end. One undo step, none when the lines are the same;
    /// the line break [`Document::file_text`] writes becomes this text's.
    Reread(String),
    /// Replaces byte ranges of [`Document::text`] with new text, as one undo
    /// step: the note's links pointed at a moved note's new path (D54).
    /// The ranges come in order and apart; the caret and the selection keep
    /// their place in the text around them, and one inside a replaced range
    /// moves to its end. Ranges out of order, overlapping, past the end or
    /// inside a character change nothing.
    ReplaceRanges(Vec<(Range<usize>, String)>),
    /// Folds the section under the heading that starts on `line`, hiding
    /// every line up to the next heading of its level or higher, or shows
    /// it again when folded (D58). A caret inside the section moves to the
    /// end of the heading. The text stays as it is, and a line that starts
    /// no heading with lines under it changes nothing.
    ToggleFold {
        /// The line the heading starts on.
        line: usize,
    },
    /// Folds exactly the sections under the headings that start on these
    /// lines and shows every other one: the folds a note had when it was
    /// last open (D58). Lines that start no heading with lines under it
    /// are skipped.
    Fold {
        /// The lines the headings start on, in any order.
        headings: Vec<usize>,
    },
    /// Takes back the last change: a word typed, a run of deletions, a
    /// paste. Does nothing when there is nothing to undo.
    Undo,
    /// Does the last undone change again. Does nothing after a new change.
    Redo,
}

/// Whether the section under a heading shows; see [`Document::fold_at`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fold {
    /// The section's lines show.
    Open,
    /// The section's lines are hidden.
    Folded,
}

/// Tells documents apart, so state made for one document (a view's scroll
/// position, the suggestions offered while a link is typed) is never used
/// for another. Every [`Document::new`] gets an id no other document in this
/// run has; a clone keeps its original's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocumentId(u64);

/// The last [`DocumentId`] given out.
static LAST_DOCUMENT_ID: AtomicU64 = AtomicU64::new(0);

/// Names one state of a [`Document`]'s text; see [`Document::text_id`].
/// Ids compare meaningfully only within one document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextId(u64);

/// The single owner of a note's text while it is edited, so that the text, the
/// selection and the markdown styling always agree.
///
/// The text is stored as lines, with a `\n` implied between neighbours; there
/// is always at least one line. The selection runs from the *anchor*, which
/// stays put, to the *head*, which is the caret; they coincide when the
/// selection is empty. Every text change re-derives the styling, which keeps
/// the document the one source of truth for both text and style.
#[derive(Debug, Clone)]
pub struct Document {
    id: DocumentId,
    lines: Vec<String>,
    anchor: Position,
    head: Position,
    styling: Styling,
    /// What was read of the note's code blocks, kept so an edit re-reads
    /// only the lines it changed (D50).
    highlights: CodeHighlights,
    /// The sections folded away under their headings (D58). The caret and
    /// the selection's other end always lie on shown lines.
    folds: Folds,
    /// The table shown as its markdown at the user's request, by its
    /// place among the note's tables, while the caret stays in it (D71).
    source_table: Option<usize>,
    revision: u64,
    history: History,
    /// The line break of the note as last read from disk, `\n` or `\r\n`,
    /// which [`Document::file_text`] writes back.
    line_ending: &'static str,
}

impl Document {
    /// Opens markdown text for editing, caret at the start.
    ///
    /// `\r\n` line breaks are read as `\n`, so notes written on Windows edit
    /// cleanly.
    #[must_use]
    pub fn new(text: &str) -> Self {
        let lines = lines_of_note(text);
        let mut highlights = CodeHighlights::default();
        let styling = markdown::style_lines(&lines, &mut highlights);
        Self {
            id: DocumentId(LAST_DOCUMENT_ID.fetch_add(1, Ordering::Relaxed) + 1),
            lines,
            anchor: Position::default(),
            head: Position::default(),
            styling,
            highlights,
            folds: Folds::default(),
            source_table: None,
            revision: 0,
            history: History::default(),
            line_ending: line_ending_of(text),
        }
    }

    /// The whole note as one string, for saving, copying or searching; lines
    /// are joined with `\n`.
    #[must_use]
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// The note as it goes back to disk: [`Document::text`] with the line
    /// break the note had when last read, so saving a note written on
    /// Windows keeps its `\r\n` endings and leaves its other lines alone.
    #[must_use]
    pub fn file_text(&self) -> String {
        self.lines.join(self.line_ending)
    }

    /// Bounds line indices for per-line work; always at least one.
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// One line's text, for per-line work such as layout and hit-testing.
    ///
    /// # Panics
    ///
    /// If `index >= line_count()`.
    #[must_use]
    pub fn line(&self, index: usize) -> &str {
        &self.lines[index]
    }

    /// The style of each byte of one line, so the display layer can hide
    /// syntax and style text without parsing markdown itself.
    ///
    /// # Panics
    ///
    /// If `index >= line_count()`.
    pub(crate) fn line_styles(&self, index: usize) -> &[TextStyle] {
        &self.styling.bytes[index]
    }

    /// The images and embeds that start on line `index` (D55), for the
    /// widget to show under it.
    ///
    /// # Panics
    ///
    /// If `index >= line_count()`.
    pub(crate) fn line_embeds(&self, index: usize) -> &[Embed] {
        &self.styling.embeds[index]
    }

    /// Every image and embed in the note (D55), in the order written: what
    /// the app loads for the widget to show.
    pub fn embeds(&self) -> impl Iterator<Item = &Embed> {
        self.styling.embeds.iter().flatten()
    }

    /// Where line `index` sits in a code block, if it is in one, so the
    /// display can shade the block as one box.
    ///
    /// # Panics
    ///
    /// If `index >= line_count()`.
    pub(crate) fn code_line(&self, index: usize) -> Option<CodeLine> {
        self.styling.code_lines[index]
    }

    /// The table row line `index` holds and the table it belongs to, when
    /// the line is part of a table at the note's own level (D71), so the
    /// widget draws it as a row of the table's grid.
    ///
    /// # Panics
    ///
    /// If `index >= line_count()`.
    pub(crate) fn table_row(&self, index: usize) -> Option<(&TableRow, &Table)> {
        let row = self.styling.rows[index].as_ref()?;
        Some((row, self.styling.tables.get(row.table)?))
    }

    /// The caret, which is the moving end of the selection; edits and
    /// motions start here.
    #[must_use]
    pub fn head(&self) -> Position {
        self.head
    }

    /// The fixed end of the selection, where a Shift-extended selection
    /// started; it equals [`head`](Self::head) when the selection is empty.
    #[must_use]
    pub fn anchor(&self) -> Position {
        self.anchor
    }

    /// The selected range as `(start, end)` in document order, ready for
    /// slicing and highlighting; `None` when the selection is empty.
    #[must_use]
    pub fn selection(&self) -> Option<(Position, Position)> {
        (self.anchor != self.head).then(|| (self.anchor.min(self.head), self.anchor.max(self.head)))
    }

    /// Tells whether `position` is within the selection, its ends
    /// included, for a press that acts on the selection when it lands on
    /// it and moves the caret otherwise. False while nothing is selected.
    #[must_use]
    pub fn selection_holds(&self, position: Position) -> bool {
        if let Some(cells) = self.selected_cells() {
            let pressed = self.tables().cell_at(position);
            return pressed.is_some_and(|cell| cells.holds(cell.line, cell.column));
        }
        self.selection()
            .is_some_and(|(start, end)| (start..=end).contains(&position))
    }

    /// The selected text for the clipboard, lines joined with `\n`; `None`
    /// when the selection is empty. Whole cells of a table (D71) give
    /// their text as spreadsheets write it: a line per row, a tab between
    /// two cells.
    #[must_use]
    pub fn selected_text(&self) -> Option<String> {
        if let Some(cells) = self.selected_cells() {
            return Some(self.tables().text_of(&cells));
        }
        let (start, end) = self.selection()?;
        Some(self.text_between(start, end))
    }

    /// Whether `line` is folded away under a heading (D58): it takes no
    /// room in a view, and the caret never rests on it.
    #[must_use]
    pub fn is_hidden(&self, line: usize) -> bool {
        self.folds.hidden_run(line).is_some()
    }

    /// Whether `line` starts a heading whose section can fold, and how the
    /// section stands, for drawing the heading's fold arrow. `None` for
    /// every other line, a heading with nothing under it included.
    #[must_use]
    pub fn fold_at(&self, line: usize) -> Option<Fold> {
        folds::section(&self.styling.headings, line)?;
        Some(if self.folds.is_folded(line) {
            Fold::Folded
        } else {
            Fold::Open
        })
    }

    /// The lines the folded headings start on, in order, for keeping a
    /// note's folds while another note shows; [`Action::Fold`] puts them
    /// back.
    #[must_use]
    pub fn folded_headings(&self) -> &[usize] {
        self.folds.folded()
    }

    /// The line where the heading starts whose section holds `line`, or
    /// that `line` is part of: the heading a fold command at `line` acts
    /// on. `None` above the first heading, and when that heading has no
    /// lines under it.
    #[must_use]
    pub fn section_heading(&self, line: usize) -> Option<usize> {
        let line = line.min(self.lines.len() - 1);
        let heading = (0..=line)
            .rev()
            .find(|above| self.styling.headings[*above].is_some())?;
        folds::section(&self.styling.headings, heading).map(|_| heading)
    }

    /// The first shown line after `line`, for stepping down through a
    /// note past its folded sections; `None` when no shown line follows.
    #[must_use]
    pub fn next_shown_line(&self, line: usize) -> Option<usize> {
        let next = line + 1;
        let next = self.folds.hidden_run(next).map_or(next, |run| run.end);
        (next < self.lines.len()).then_some(next)
    }

    /// The last shown line before `line`, for stepping up through a note
    /// past its folded sections; `None` on the first line.
    #[must_use]
    pub fn previous_shown_line(&self, line: usize) -> Option<usize> {
        let previous = line.checked_sub(1)?;
        // The line before a hidden run ends the heading it folds under.
        Some(
            self.folds
                .hidden_run(previous)
                .map_or(previous, |run| run.start - 1),
        )
    }

    /// The last line that shows: the note's last, or the end of the
    /// heading its last section is folded under.
    #[must_use]
    pub fn last_shown_line(&self) -> usize {
        let last = self.lines.len() - 1;
        self.folds
            .hidden_run(last)
            .map_or(last, |run| run.start - 1)
    }

    /// Which document this is; see [`DocumentId`].
    #[must_use]
    pub fn id(&self) -> DocumentId {
        self.id
    }

    /// A cheap change marker for caches: it advances with every text change,
    /// undo and redo included, and holds still while only the caret or
    /// selection moves.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Names the text as it stands, for telling whether it is still what
    /// was saved: two ids from one document are equal exactly when the text
    /// is, including when undo or redo returns to a saved state. A new
    /// document's id names the text it was opened with.
    #[must_use]
    pub fn text_id(&self) -> TextId {
        TextId(self.history.text_id())
    }

    /// The one entry point for changing the document, so every edit keeps
    /// text, selection and styling consistent. Out-of-range positions in the
    /// action are clamped into the text.
    pub fn perform(&mut self, action: Action) {
        let revision = self.revision;
        self.carry_out(action);
        self.show_the_selection();
        if !self.is_in_source_table() {
            self.source_table = None;
        }
        if self.revision == revision {
            self.settle_in_a_cell();
        }
    }

    /// Keeps a caret that an action moved into a table inside a cell
    /// (D71), since a grid shows nothing else of a row's line. A caret an
    /// edit left elsewhere in a table stays, and the table shows its
    /// source until the caret moves; in a table shown as its markdown the
    /// caret goes anywhere.
    fn settle_in_a_cell(&mut self) {
        if self.source_table.is_some() {
            return;
        }
        let tables = self.tables();
        let is_caret = self.anchor == self.head;
        // A selection drawn out of a cell takes whole cells while its
        // head stays in the cell's table, so the head rests in a cell too.
        let table_of = |position: Position| tables.row(position.line).map(|row| row.table);
        let extends_from_a_cell =
            tables.cell_at(self.anchor).is_some() && table_of(self.anchor) == table_of(self.head);
        if !is_caret && !extends_from_a_cell {
            return;
        }
        let settled = tables.settled(self.head);
        if settled != self.head {
            self.history.close_group();
            self.head = settled;
            if is_caret {
                self.anchor = settled;
            }
        }
    }

    /// The note's lines with the table rows on them.
    fn tables(&self) -> NoteTables<'_> {
        NoteTables {
            lines: &self.lines,
            rows: &self.styling.rows,
            tables: &self.styling.tables,
        }
    }

    /// The table cell the caret or the whole selection is in (D71), which
    /// is when its table draws as a grid with the caret in it and editing
    /// stays inside the cell. None in a table shown as its markdown.
    pub(crate) fn cell_in_use(&self) -> Option<Cell> {
        if self.is_in_source_table() {
            return None;
        }
        self.tables().cell_of((self.anchor, self.head))
    }

    /// The cells the selection takes whole (D71): those between its ends
    /// when the two are in different cells of one table, which its grid
    /// shows shaded. None in a table shown as its markdown.
    pub(crate) fn selected_cells(&self) -> Option<CellSpan> {
        if self.is_in_source_table() {
            return None;
        }
        self.tables().cells_between((self.anchor, self.head))
    }

    /// Tells whether the selection is one a table's grid shows (D71):
    /// within one cell, or of whole cells. It is where
    /// [`Action::ChangeTable`] and [`Action::ShowTableSource`] have a
    /// table to act on, so a menu for tables has something to offer.
    #[must_use]
    pub fn is_in_grid(&self) -> bool {
        self.cells_in_grid().is_some()
    }

    /// The cells the selection is on in a table's grid (D71): the cell in
    /// use alone, or the cells selected whole. They are what a change to
    /// the table's rows and columns acts on.
    fn cells_in_grid(&self) -> Option<CellSpan> {
        let in_use = self.cell_in_use().map(|cell| CellSpan::of(&cell));
        in_use.or_else(|| self.selected_cells())
    }

    /// Tells whether the caret is in the table shown as its markdown.
    fn is_in_source_table(&self) -> bool {
        let table = self.tables().row(self.head.line).map(|row| row.table);
        table.is_some() && table == self.source_table
    }

    /// Whether a change waits to be undone, for a menu that greys Undo
    /// out.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Whether an undone change waits to be redone, for a menu that greys
    /// Redo out.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Tells whether the caret, or the whole selection, is in one cell of
    /// a table drawn as a grid (D71), where typing and deleting stay
    /// inside the cell.
    #[must_use]
    pub fn is_in_cell(&self) -> bool {
        self.cell_in_use().is_some()
    }

    /// Tells whether the selection takes whole cells of a table (D71), in
    /// which case [`selected_text`](Self::selected_text) holds less than
    /// the text between its ends.
    #[must_use]
    pub fn selects_whole_cells(&self) -> bool {
        self.selected_cells().is_some()
    }

    /// Tells whether [`Action::ChangeTable`] with `change` would change
    /// the table the caret is in, for offering only what applies: the
    /// header stays the first row, rows and columns move only past
    /// another, a table keeps one column, and the alignment every column
    /// of the selection has is no change. False outside a table's grid.
    #[must_use]
    pub fn can_change_table(&self, change: TableChange) -> bool {
        self.cells_in_grid()
            .is_some_and(|cells| table_changes::applies(&self.tables(), &cells, change))
    }

    /// Makes `change` to the table the caret is in, where it applies.
    fn change_table(&mut self, change: TableChange) {
        let Some(cells) = self.cells_in_grid() else {
            return;
        };
        let selection = (self.anchor, self.head);
        let replacement = table_changes::change(&self.tables(), &cells, selection, change);
        if let Some(replacement) = replacement {
            self.apply(replacement);
        }
    }

    /// Carries out [`Action::Format`] where it applies.
    fn format(&mut self, formatting: Formatting) {
        if self.selected_cells().is_some() {
            return;
        }
        // A heading is a line of its own kind: a table's row, a list item
        // and a line of code stay what they are.
        let line = self.head.line;
        let styling = &self.styling;
        let is_taken = styling.rows.get(line).is_some_and(Option::is_some)
            || styling.items.get(line).is_some_and(Option::is_some)
            || styling.code_lines.get(line).is_some_and(Option::is_some);
        if matches!(formatting, Formatting::Heading(_)) && is_taken {
            return;
        }
        let selection = (self.anchor, self.head);
        if let Some(replacement) = markup_edits::formatted(&self.lines, selection, formatting) {
            self.apply(replacement);
        }
    }

    /// Shows the table the caret is in as its markdown.
    fn show_table_source(&mut self) {
        if self.is_in_grid() {
            self.history.close_group();
            self.source_table = self.tables().row(self.head.line).map(|row| row.table);
        }
    }

    /// Empties the cells the selection takes whole, their rows and
    /// columns staying, and tells whether it takes any.
    fn empty_selected_cells(&mut self) -> bool {
        let Some(cells) = self.selected_cells() else {
            return false;
        };
        let emptied = self.tables().emptied(&cells, (self.anchor, self.head));
        if let Some(emptied) = emptied {
            self.apply(emptied);
        }
        true
    }

    /// `target` kept inside the cell in use, so a deletion from the caret
    /// takes nothing outside it.
    fn within_cell(&self, target: Position) -> Position {
        self.cell_in_use()
            .map_or(target, |cell| target.clamp(cell.start(), cell.limit()))
    }

    /// Carries out Tab, Shift+Tab or Enter in a table's cell, and tells
    /// whether the selection was in one.
    fn move_by_cell(&mut self, key: CellKey) -> bool {
        let tables = self.tables();
        let selection = (self.anchor, self.head);
        // From whole cells the key moves on from the cell the selection
        // ends in.
        let cell = tables.cell_of(selection).or_else(|| {
            let cells = tables.cells_between(selection);
            cells.and_then(|_| tables.cell_at(self.head))
        });
        let Some(cell) = cell else {
            return false;
        };
        match tables.moved(&cell, key) {
            CellMove::Select(selection) => {
                self.history.close_group();
                (self.anchor, self.head) = selection;
            }
            CellMove::Edit(replacement) => self.apply(replacement),
        }
        true
    }

    /// Gives a table its first row when Enter is pressed with the caret
    /// on its `|---|` row, and tells whether it was there.
    fn add_row_under_rule(&mut self) -> bool {
        let row = (self.anchor == self.head)
            .then(|| self.tables().row_under_rule(self.head))
            .flatten();
        row.map(|row| self.apply(row)).is_some()
    }

    /// Unfolds the headings hiding the caret or the selection's other end,
    /// so what an action selected or changed is never out of sight.
    fn show_the_selection(&mut self) {
        if self.folds.is_empty() {
            return;
        }
        for line in [self.head.line, self.anchor.line] {
            self.folds.reveal(line, &self.styling.headings);
        }
    }

    /// The nearest place on a shown line for a caret that a motion put at
    /// `target`: past the folded section when the caret came `forward`,
    /// otherwise at the end of the heading it is folded under, which is
    /// also where a section folded to the note's end sends it.
    fn past_folds(&self, target: Position, forward: bool) -> Position {
        let Some(run) = self.folds.hidden_run(target.line) else {
            return target;
        };
        if forward && run.end < self.lines.len() {
            Position::new(run.end, 0)
        } else {
            Position::new(run.start - 1, self.lines[run.start - 1].len())
        }
    }

    /// Finishes [`Action::ToggleFold`] and [`Action::Fold`] once the folds
    /// changed: a caret or selection end left on a hidden line moves to
    /// the end of the heading above it.
    fn leave_hidden_lines(&mut self) {
        let head = self.past_folds(self.head, false);
        let anchor = self.past_folds(self.anchor, false);
        if (anchor, head) != (self.anchor, self.head) {
            self.history.close_group();
            self.anchor = head;
            self.head = head;
        }
    }

    /// Applies `action`, leaving the caret wherever the action puts it.
    fn carry_out(&mut self, action: Action) {
        match action {
            Action::Insert(text) => self.insert(&text),
            Action::Enter => {
                if !self.move_by_cell(CellKey::Below)
                    && !self.add_row_under_rule()
                    && !self.apply_list_edit(list_edits::enter)
                {
                    self.replace_selection("\n", EditKind::Other);
                }
            }
            Action::Backspace => self.backspace(),
            Action::Indent => {
                if !self.move_by_cell(CellKey::Next) {
                    self.apply_list_edit(list_edits::indent);
                }
            }
            Action::Outdent => {
                if !self.move_by_cell(CellKey::Previous) {
                    self.apply_list_edit(list_edits::outdent);
                }
            }
            Action::ToggleTask { line } => self.toggle_task(line),
            Action::ChangeTable(change) => self.change_table(change),
            Action::ShowTableSource => self.show_table_source(),
            Action::Format(formatting) => self.format(formatting),
            Action::Delete => self.delete_to(self.step_right(self.head), EditKind::Delete),
            Action::DeleteWordBackward => {
                self.delete_to(self.motion_target(Motion::WordLeft), EditKind::Other);
            }
            Action::DeleteWordForward => {
                self.delete_to(self.motion_target(Motion::WordRight), EditKind::Other);
            }
            Action::Move { motion, select } => self.move_caret(motion, select),
            Action::MoveTo { position, select } => {
                let position = self.clamp(position);
                self.set_head(position, select);
            }
            Action::SelectWord => self.select_word(),
            Action::SelectLine => self.select_line(),
            Action::SelectAll => {
                self.history.close_group();
                self.anchor = Position::default();
                self.head = self.end();
            }
            Action::ReplaceAll(text) => {
                let start = Position::default();
                self.apply(Replacement {
                    start,
                    end: self.end(),
                    text: text.replace("\r\n", "\n").replace('\r', "\n"),
                    selection: (start, start),
                });
            }
            Action::Reread(text) => self.reread(&text),
            Action::ReplaceRanges(edits) => self.replace_ranges(&edits),
            Action::ToggleFold { line } => {
                self.folds.toggle(line, &self.styling.headings);
                self.leave_hidden_lines();
            }
            Action::Fold { headings } => {
                self.folds.set(&headings, &self.styling.headings);
                self.leave_hidden_lines();
            }
            Action::Undo => {
                if let Some(step) = self.history.undo() {
                    self.swap(step.start, &step.inserted, &step.removed);
                    (self.anchor, self.head) = step.before;
                    self.after_text_change();
                }
            }
            Action::Redo => {
                if let Some(step) = self.history.redo() {
                    self.swap(step.start, &step.removed, &step.inserted);
                    (self.anchor, self.head) = step.after;
                    self.after_text_change();
                }
            }
        }
    }

    /// Writes `text` over the table's cells when the selection is in a
    /// grid and the text is a block of cells (D71), and tells whether it
    /// was: text that holds a tab, which is how a grid and a spreadsheet
    /// copy the cells of a row, and with whole cells selected text of
    /// several lines too, a column of cells. The block starts at the
    /// caret's cell, or at the first row and column of the cells
    /// selected.
    fn paste_cells(&mut self, text: &str) -> bool {
        let Some(cells) = self.cells_in_grid() else {
            return false;
        };
        let block = CellBlock::read(text);
        let fills_a_column = self.selected_cells().is_some() && block.height() > 1;
        if block.width() < 2 && !fills_a_column {
            return false;
        }
        let (line, column) = (*cells.lines.start(), *cells.columns.start());
        if let Some(written) = cell_block::written(&self.tables(), &block, line, column) {
            self.apply(written);
        }
        true
    }

    /// Carries out [`Action::Insert`]: `text` takes the selection's place,
    /// written as a cell can hold it when the selection is in one, and
    /// over several cells when it is a block of them (D71).
    fn insert(&mut self, text: &str) {
        if self.paste_cells(text) {
            return;
        }
        let kind = if is_one_character(text) {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        // Text typed over whole cells goes into the one the selection
        // ends in, in place of its text.
        if self.selected_cells().is_some()
            && let Some(cell) = self.tables().cell_at(self.head)
        {
            (self.anchor, self.head) = (cell.start(), cell.end());
        }
        if self.cell_in_use().is_some() {
            self.replace_selection(&table_edits::cell_text(text), kind);
        } else {
            self.replace_selection(text, kind);
        }
    }

    /// Deletes the selection, or with none the text between the caret
    /// and `target`, as far as the cell in use reaches.
    fn delete_to(&mut self, target: Position, kind: EditKind) {
        if self.empty_selected_cells() {
            return;
        }
        let range = self.selection().unwrap_or_else(|| {
            let target = self.within_cell(target);
            (self.head.min(target), self.head.max(target))
        });
        self.delete(range, kind);
    }

    /// Carries out [`Action::SelectWord`]: the word or run of other
    /// characters at the caret, which in a table's cell ends where the
    /// cell's text does.
    fn select_word(&mut self) {
        self.history.close_group();
        let (start, end) = self.segment_around(self.head);
        (self.anchor, self.head) = match self.cell_in_use() {
            Some(cell) => (
                start.clamp(cell.start(), cell.end()),
                end.clamp(cell.start(), cell.end()),
            ),
            None => (start, end),
        };
    }

    /// Carries out [`Action::SelectLine`]: the caret's line with its line
    /// break, and in a table's cell, which is what a row offers in a
    /// line's place, the cell's text.
    fn select_line(&mut self) {
        self.history.close_group();
        let line = self.head.line;
        (self.anchor, self.head) = if let Some(cell) = self.cell_in_use() {
            (cell.start(), cell.end())
        } else if line + 1 < self.lines.len() {
            (Position::new(line, 0), Position::new(line + 1, 0))
        } else {
            (
                Position::new(line, 0),
                Position::new(line, self.lines[line].len()),
            )
        };
    }

    /// Carries out [`Action::Move`]: the caret goes where `motion` leads,
    /// stepping over folded sections.
    fn move_caret(&mut self, motion: Motion, select: bool) {
        let target = match (motion, self.selection(), select) {
            // Plain Left and Right first collapse a selection to its near
            // end, as text fields do.
            (Motion::Left, Some((start, _)), false) => start,
            (Motion::Right, Some((_, end)), false) => end,
            _ => self
                .target_from_cell(motion, select)
                .unwrap_or_else(|| self.motion_target(motion)),
        };
        let target = self.past_folds(target, target > self.head);
        self.set_head(target, select);
    }

    /// Where `motion` leads from a table's cell (D71), `None` when the
    /// selection is in no cell or the motion is the same there as
    /// anywhere: within its text the caret stays in the cell, and from
    /// the text's edge it steps to the cell before or after. A selection
    /// being extended (`select`) takes whole cells from there: from its
    /// cell's edge, and from cell to cell once it holds more than one, its
    /// head goes to the cell beside it in the row.
    fn target_from_cell(&self, motion: Motion, select: bool) -> Option<Position> {
        let tables = self.tables();
        if select
            && self.selected_cells().is_some()
            && let Some(cell) = tables.cell_at(self.head)
        {
            return tables.reached(&cell, motion).map(|reached| reached.start());
        }
        let cell = tables.cell_of((self.anchor, self.head))?;
        let head = self.head;
        let (backward, is_at_edge) = match motion {
            Motion::Left | Motion::WordLeft | Motion::LineStart => {
                (true, head.byte <= cell.text.start)
            }
            Motion::Right | Motion::WordRight | Motion::LineEnd => {
                (false, head.byte >= cell.text.end)
            }
            Motion::DocumentStart | Motion::DocumentEnd => return None,
        };
        let edge = if backward { cell.start() } else { cell.end() };
        match motion {
            Motion::LineStart | Motion::LineEnd if is_at_edge => Some(head),
            Motion::LineStart | Motion::LineEnd => Some(edge),
            _ if !is_at_edge => Some(self.motion_target(motion).clamp(cell.start(), cell.end())),
            _ if select && self.is_in_source_table() => None,
            _ if select => tables.reached(&cell, motion).map(|reached| {
                // Back in its own cell the head stays at the edge it left.
                if reached == cell {
                    head
                } else {
                    reached.start()
                }
            }),
            _ if backward => Some(tables.stop_before(&cell)),
            _ => Some(tables.stop_after(&cell)),
        }
    }

    /// Deletes the selection, or before the caret: one level of a list
    /// item's indentation when the caret is in it (D51), otherwise one
    /// character, and nothing before a table cell's text (D71).
    fn backspace(&mut self) {
        if self.empty_selected_cells() {
            return;
        }
        let range = if let Some(selection) = self.selection() {
            selection
        } else {
            let level = list_edits::backspace(&self.lines, &self.styling.items, self.head);
            if let Some(level) = level {
                self.apply(level);
                return;
            }
            (self.within_cell(self.step_left(self.head)), self.head)
        };
        self.delete(range, EditKind::Backspace);
    }

    /// Applies `edit` to the selection when it applies there, and tells
    /// whether it did.
    fn apply_list_edit(&mut self, edit: ListEdit) -> bool {
        let replacement = edit(&self.lines, &self.styling.items, (self.anchor, self.head));
        replacement
            .map(|replacement| self.apply(replacement))
            .is_some()
    }

    /// Ticks or unticks the task on `line`, or makes the line a task; a
    /// table's row stays a row.
    fn toggle_task(&mut self, line: usize) {
        if self.styling.rows.get(line).is_some_and(Option::is_some) {
            return;
        }
        let in_code = self
            .styling
            .code_lines
            .get(line)
            .is_some_and(Option::is_some);
        let selection = (self.anchor, self.head);
        if let Some(replacement) =
            list_edits::toggle_task(&self.lines, &self.styling.items, line, in_code, selection)
        {
            self.apply(replacement);
        }
    }

    /// The text from `start` to `end` (`start <= end`), lines joined with
    /// `\n`.
    fn text_between(&self, start: Position, end: Position) -> String {
        if start.line == end.line {
            return self.lines[start.line][start.byte..end.byte].to_owned();
        }
        let mut text = self.lines[start.line][start.byte..].to_owned();
        for line in &self.lines[start.line + 1..end.line] {
            text.push('\n');
            text.push_str(line);
        }
        text.push('\n');
        text.push_str(&self.lines[end.line][..end.byte]);
        text
    }

    /// Returns the position after the last character.
    fn end(&self) -> Position {
        let last = self.lines.len() - 1;
        Position::new(last, self.lines[last].len())
    }

    /// Moves the head, and the anchor too unless extending the selection.
    fn set_head(&mut self, position: Position, select: bool) {
        // A caret move ends the typing or deleting run undo groups together.
        self.history.close_group();
        self.head = position;
        if !select {
            self.anchor = position;
        }
    }

    /// Clamps a position into the text, onto a character boundary.
    fn clamp(&self, position: Position) -> Position {
        let line = position.line.min(self.lines.len() - 1);
        let text = &self.lines[line];
        let mut byte = position.byte.min(text.len());
        while !text.is_char_boundary(byte) {
            byte -= 1;
        }
        Position::new(line, byte)
    }

    /// Computes where a text-only motion takes the caret.
    fn motion_target(&self, motion: Motion) -> Position {
        let head = self.head;
        let line = &self.lines[head.line];
        match motion {
            Motion::Left => self.step_left(head),
            Motion::Right => self.step_right(head),
            Motion::WordLeft => match word_starts(line).filter(|s| *s < head.byte).last() {
                Some(start) => Position::new(head.line, start),
                None if head.byte > 0 => Position::new(head.line, 0),
                None => self.step_left(head),
            },
            Motion::WordRight => match word_ends(line).find(|e| *e > head.byte) {
                Some(end) => Position::new(head.line, end),
                None if head.byte < line.len() => Position::new(head.line, line.len()),
                None => self.step_right(head),
            },
            Motion::LineStart => Position::new(head.line, 0),
            Motion::LineEnd => Position::new(head.line, line.len()),
            Motion::DocumentStart => Position::default(),
            Motion::DocumentEnd => self.end(),
        }
    }

    /// Returns the position one grapheme cluster before `position`, crossing to
    /// the end of the previous line at a line start.
    fn step_left(&self, position: Position) -> Position {
        if position.byte > 0 {
            let before = &self.lines[position.line][..position.byte];
            let start = before
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i);
            Position::new(position.line, start)
        } else if position.line > 0 {
            let line = position.line - 1;
            Position::new(line, self.lines[line].len())
        } else {
            position
        }
    }

    /// Returns the position one grapheme cluster after `position`, crossing to
    /// the start of the next line at a line end.
    fn step_right(&self, position: Position) -> Position {
        let line = &self.lines[position.line];
        if position.byte < line.len() {
            let next = line[position.byte..]
                .graphemes(true)
                .next()
                .map_or(0, str::len);
            Position::new(position.line, position.byte + next)
        } else if position.line + 1 < self.lines.len() {
            Position::new(position.line + 1, 0)
        } else {
            position
        }
    }

    /// Returns the bounds of the word-boundary segment (a word, or a run of
    /// spaces or punctuation) that contains `position`.
    fn segment_around(&self, position: Position) -> (Position, Position) {
        let line = &self.lines[position.line];
        let (start, end) = line
            .split_word_bound_indices()
            .map(|(start, segment)| (start, start + segment.len()))
            .find(|(start, end)| *start <= position.byte && position.byte < *end)
            .or_else(|| {
                // At the line end, take the last segment.
                line.split_word_bound_indices()
                    .next_back()
                    .map(|(start, segment)| (start, start + segment.len()))
            })
            .unwrap_or((position.byte, position.byte));
        (
            Position::new(position.line, start),
            Position::new(position.line, end),
        )
    }

    /// Deletes the text in `(start, end)` (`start <= end`), leaves the caret at
    /// `start`, and restyles once. An empty range is a no-op, so the revision
    /// holds still.
    fn delete(&mut self, (start, end): (Position, Position), kind: EditKind) {
        if start != end {
            let before = (self.anchor, self.head);
            let removed = self.text_between(start, end);
            self.remove(start, end);
            let edit = Edit {
                start,
                removed,
                inserted: String::new(),
                before,
                after: (start, start),
            };
            self.history.record(edit, kind);
            self.after_text_change();
        }
    }

    /// Replaces the selection (if any) with `text`, puts the caret after it,
    /// and restyles once.
    fn replace_selection(&mut self, text: &str, kind: EditKind) {
        // Typed and pasted text gets `\n` breaks here, once, so the lines
        // and the undo record hold exactly the same text.
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let selection = self.selection();
        if selection.is_none() && text.is_empty() {
            return;
        }
        let before = (self.anchor, self.head);
        let mut removed = String::new();
        if let Some((start, end)) = selection {
            removed = self.text_between(start, end);
            self.remove(start, end);
        }
        let start = self.head;
        let end = self.insert_at(start, &text);
        self.anchor = end;
        self.head = end;
        let edit = Edit {
            start,
            removed,
            inserted: text,
            before,
            after: (end, end),
        };
        self.history.record(edit, kind);
        self.after_text_change();
    }

    /// Carries out [`Action::ReplaceRanges`]: one replacement from the first
    /// range's start to the last range's end.
    fn replace_ranges(&mut self, edits: &[(Range<usize>, String)]) {
        let text = self.text();
        let is_valid = edits
            .windows(2)
            .all(|pair| pair[0].0.end <= pair[1].0.start)
            && edits
                .iter()
                .all(|(range, _)| text.get(range.clone()).is_some());
        let (Some((first, _)), Some((last, _)), true) = (edits.first(), edits.last(), is_valid)
        else {
            return;
        };
        let (start, end) = (first.start, last.end);
        let mut replaced = String::new();
        let mut at = start;
        for (range, new) in edits {
            replaced.push_str(&text[at..range.start]);
            replaced.push_str(new);
            at = range.end;
        }
        let rewritten = format!("{}{replaced}{}", &text[..start], &text[end..]);
        let place = |position: Position| {
            position_at(&rewritten, offset_after(edits, offset_of(&text, position)))
        };
        let selection = (place(self.anchor), place(self.head));
        self.apply(Replacement {
            start: position_at(&text, start),
            end: position_at(&text, end),
            text: replaced,
            selection,
        });
    }

    /// Takes in `text`, the note as read from disk again; see
    /// [`Action::Reread`].
    fn reread(&mut self, text: &str) {
        let new = lines_of_note(text).join("\n");
        let (span, inserted) = differing_span(&self.text(), &new);
        self.replace_ranges(&[(span, inserted.to_owned())]);
        self.line_ending = line_ending_of(text);
    }

    /// Makes `replacement` as one undo step and restyles once; a
    /// replacement that changes nothing records nothing.
    fn apply(&mut self, replacement: Replacement) {
        let Replacement {
            start,
            end,
            text,
            selection,
        } = replacement;
        let removed = self.text_between(start, end);
        if removed == text {
            return;
        }
        let before = (self.anchor, self.head);
        self.remove(start, end);
        self.insert_at(start, &text);
        (self.anchor, self.head) = selection;
        let edit = Edit {
            start,
            removed,
            inserted: text,
            before,
            after: selection,
        };
        self.history.record(edit, EditKind::Other);
        self.after_text_change();
    }

    /// Replaces `old`, which lies at `start`, with `new`: one undo or redo
    /// step. The caller sets the selection and restyles.
    fn swap(&mut self, start: Position, old: &str, new: &str) {
        self.remove(start, end_of(start, old));
        self.insert_at(start, new);
    }

    /// Removes the text from `start` to `end` (`start <= end`) and puts the
    /// caret at `start`. Restyling is left to the caller, which does it once
    /// per action.
    fn remove(&mut self, start: Position, end: Position) {
        if start.line == end.line {
            self.lines[start.line].replace_range(start.byte..end.byte, "");
        } else {
            let tail = self.lines[end.line][end.byte..].to_owned();
            let first = &mut self.lines[start.line];
            first.truncate(start.byte);
            first.push_str(&tail);
            self.lines.drain(start.line + 1..=end.line);
        }
        self.folds.removed(start.line, end.line, end.byte);
        self.anchor = start;
        self.head = start;
    }

    /// Inserts `text`, whose line breaks are `\n`, at `position` and returns
    /// the position after it. Any other character, `\r` included, is line
    /// content. The caller owns updating the selection and the styling.
    fn insert_at(&mut self, position: Position, text: &str) -> Position {
        let mut pieces = text.split('\n').map(str::to_owned);
        let first = pieces.next().unwrap_or_default();
        let rest: Vec<String> = pieces.collect();

        let line = &mut self.lines[position.line];
        if rest.is_empty() {
            line.insert_str(position.byte, &first);
            return Position::new(position.line, position.byte + first.len());
        }

        // The text after the insertion point moves to the end of the last
        // inserted line.
        let tail = line.split_off(position.byte);
        line.push_str(&first);
        let mut new_lines = rest;
        let mut last = new_lines.pop().unwrap_or_default();
        let end = Position::new(position.line + new_lines.len() + 1, last.len());
        last.push_str(&tail);
        new_lines.push(last);
        let after = position.line + 1;
        self.lines.splice(after..after, new_lines);
        self.folds
            .inserted(position.line, position.byte == 0, end.line - position.line);
        end
    }

    /// Re-derives the styling and bumps the revision after the text changed.
    fn after_text_change(&mut self) {
        self.styling = markdown::style_lines(&self.lines, &mut self.highlights);
        self.folds.settle(&self.styling.headings);
        self.revision += 1;
    }
}

/// The line break `text` uses, judged by its first one: `\r\n` or `\n`
/// (also for text with no line break at all).
fn line_ending_of(text: &str) -> &'static str {
    match text.find('\n') {
        Some(index) if text[..index].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// Whether `text` is one character as a person sees it (one grapheme
/// cluster) on one line: what a key press types, which undo groups by word.
fn is_one_character(text: &str) -> bool {
    !text.contains(['\n', '\r']) && text.graphemes(true).count() == 1
}

/// The lines of a note's text as a [`Document`] made of it numbers them,
/// for work on a note that is not open (a search across the vault) which
/// must name the lines the editor will show. The text is split at `\n`,
/// with the `\r` of each `\r\n` break dropped; a `\r` anywhere else, the
/// last line's end included, is the note's own content and stays. There
/// is always at least one line.
pub fn note_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut lines = text.split('\n').peekable();
    std::iter::from_fn(move || {
        let line = lines.next()?;
        let is_broken = lines.peek().is_some();
        Some(if is_broken {
            line.strip_suffix('\r').unwrap_or(line)
        } else {
            line
        })
    })
}

/// [`note_lines`] as the lines a document keeps.
fn lines_of_note(text: &str) -> Vec<String> {
    note_lines(text).map(str::to_owned).collect()
}

/// Returns the byte offsets where words (segments with a letter or digit) start.
fn word_starts(line: &str) -> impl Iterator<Item = usize> + '_ {
    words(line).map(|(start, _)| start)
}

/// Returns the byte offsets where words (segments with a letter or digit) end.
fn word_ends(line: &str) -> impl Iterator<Item = usize> + '_ {
    words(line).map(|(start, word)| start + word.len())
}

/// Returns the word-boundary segments that contain a letter or digit.
fn words(line: &str) -> impl Iterator<Item = (usize, &str)> + '_ {
    line.split_word_bound_indices()
        .filter(|(_, segment)| segment.chars().any(char::is_alphanumeric))
}

/// The byte offset of `position` in `text`, whose lines are joined by `\n`.
fn offset_of(text: &str, position: Position) -> usize {
    text.split('\n')
        .take(position.line)
        .map(|line| line.len() + 1)
        .sum::<usize>()
        + position.byte
}

/// The position of the byte offset `offset` in `text`, whose lines are
/// joined by `\n`.
fn position_at(text: &str, offset: usize) -> Position {
    let before = &text[..offset];
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    Position::new(before.matches('\n').count(), offset - line_start)
}

/// The one span of `old` to replace, and the piece of `new` to put there,
/// that turns `old` into `new` while leaving the longest shared start and
/// end alone. Both ends of the span lie on character boundaries; equal
/// texts give an empty span and an empty piece.
fn differing_span<'new>(old: &str, new: &'new str) -> (Range<usize>, &'new str) {
    let shared = |(ours, theirs): &(u8, u8)| ours == theirs;
    let mut start = old.bytes().zip(new.bytes()).take_while(shared).count();
    // Texts that part inside a character share its first bytes: the span
    // starts at that character in both.
    while !old.is_char_boundary(start) {
        start -= 1;
    }
    let most = old.len().min(new.len()) - start;
    let mut kept = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(most)
        .take_while(shared)
        .count();
    while !old.is_char_boundary(old.len() - kept) {
        kept -= 1;
    }
    (start..old.len() - kept, &new[start..new.len() - kept])
}

/// Where the byte at `offset` lands once `edits` (in order and apart) are
/// made: shifted by the edits before it, or at the end of the one it sits
/// inside.
fn offset_after(edits: &[(Range<usize>, String)], offset: usize) -> usize {
    let (mut removed, mut added) = (0, 0);
    for (range, new) in edits {
        if range.end <= offset {
            removed += range.len();
            added += new.len();
        } else if range.start < offset {
            return range.start - removed + added + new.len();
        } else {
            break;
        }
    }
    offset - removed + added
}

#[cfg(test)]
mod tests;
