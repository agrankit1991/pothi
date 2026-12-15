// SPDX-License-Identifier: MIT OR Apache-2.0

//! Editing inside a table drawn as a grid (D71): which places in a row's
//! line a caret may hold, where it goes when it steps out of a cell, and
//! what Tab, Shift+Tab and Enter do there.
//!
//! A grid shows only its cells' text, so a caret on a pipe, in a cell's
//! padding or on the `|---|` row would be out of sight. The document keeps
//! a caret that a motion brought into a table inside a cell with these
//! functions, each worked out from the lines and the rows found on them.

use crate::list_edits::Replacement;
use crate::markdown::{RowKind, Table, TableRow};
use crate::{Motion, Position};
use std::ops::{Range, RangeInclusive};

/// A cell a row's line holds, as a place for the caret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cell {
    /// The line the cell's row is on.
    pub(crate) line: usize,
    /// Which of the table's columns the cell is in, from 0.
    pub(crate) column: usize,
    /// The cell's text in the line, without the spaces around it.
    pub(crate) text: Range<usize>,
    /// The last byte of the line a caret in the cell may hold: the end of
    /// its text, or further when spaces follow it beyond the one before
    /// the closing pipe, which is where a space typed at the text's end
    /// leaves the caret.
    pub(crate) reach: usize,
}

impl Cell {
    /// Where the cell's text starts.
    pub(crate) fn start(&self) -> Position {
        Position::new(self.line, self.text.start)
    }

    /// Where the cell's text ends.
    pub(crate) fn end(&self) -> Position {
        Position::new(self.line, self.text.end)
    }

    /// The furthest place a caret in the cell may hold.
    pub(crate) fn limit(&self) -> Position {
        Position::new(self.line, self.reach)
    }

    /// The selection (anchor, then head) that takes in the cell's text.
    fn selected(&self) -> (Position, Position) {
        (self.start(), self.end())
    }

    /// Tells whether a caret at `position` is in the cell.
    fn holds(&self, position: Position) -> bool {
        position.line == self.line && (self.text.start..=self.reach).contains(&position.byte)
    }
}

/// A rectangle of one table's cells (D71): every cell of the rows and
/// columns between two of them. It is what a selection with its ends in
/// two cells takes whole, and what a change to the table's rows and
/// columns acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CellSpan {
    /// The first and the last line whose rows are taken.
    pub(crate) lines: RangeInclusive<usize>,
    /// The first and the last column taken, from 0.
    pub(crate) columns: RangeInclusive<usize>,
}

impl CellSpan {
    /// The span that holds `cell` alone.
    pub(crate) fn of(cell: &Cell) -> Self {
        Self {
            lines: cell.line..=cell.line,
            columns: cell.column..=cell.column,
        }
    }

    /// Tells whether the cell of `column` on line `line` is one of them.
    pub(crate) fn holds(&self, line: usize, column: usize) -> bool {
        self.lines.contains(&line) && self.columns.contains(&column)
    }
}

/// A key that moves between a table's cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellKey {
    /// Tab: to the next cell.
    Next,
    /// Shift+Tab: to the cell before.
    Previous,
    /// Enter: to the cell below.
    Below,
}

/// What a [`CellKey`] pressed in a cell asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CellMove {
    /// The selection (anchor, then head) goes to another cell.
    Select((Position, Position)),
    /// The table gains the cells the move needs, and the caret goes into
    /// the first of them.
    Edit(Replacement),
}

/// A note's lines with the table rows found on them, for working out
/// where a caret in a table may be.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NoteTables<'a> {
    /// The note's lines.
    pub(crate) lines: &'a [String],
    /// The table row each line holds, if any.
    pub(crate) rows: &'a [Option<TableRow>],
    /// The note's tables, as the rows number them.
    pub(crate) tables: &'a [Table],
}

impl NoteTables<'_> {
    /// The cell a caret at `position` is in, when it is in one.
    pub(crate) fn cell_at(&self, position: Position) -> Option<Cell> {
        self.cells(position.line).find(|cell| cell.holds(position))
    }

    /// The cell a selection (anchor, then head) lies in, when both of its
    /// ends are in the same one: the selections a grid shows.
    pub(crate) fn cell_of(&self, (anchor, head): (Position, Position)) -> Option<Cell> {
        self.cell_at(head).filter(|cell| cell.holds(anchor))
    }

    /// The cells a selection (anchor, then head) takes whole: those
    /// between its ends, when the two are in different cells of one
    /// table.
    pub(crate) fn cells_between(&self, (anchor, head): (Position, Position)) -> Option<CellSpan> {
        let (from, to) = (self.cell_at(anchor)?, self.cell_at(head)?);
        let is_one_table = self.row(from.line)?.table == self.row(to.line)?.table;
        (is_one_table && from != to).then(|| CellSpan {
            lines: from.line.min(to.line)..=from.line.max(to.line),
            columns: from.column.min(to.column)..=from.column.max(to.column),
        })
    }

    /// The text of `cells` for the clipboard, as spreadsheets write it:
    /// one line per row, a tab between two cells, and nothing for a cell
    /// its row lacks.
    pub(crate) fn text_of(&self, cells: &CellSpan) -> String {
        let rows = cells
            .lines
            .clone()
            .filter(|line| self.row(*line).is_some_and(|row| row.kind != RowKind::Rule));
        let texts = rows.map(|line| {
            let row = cells.columns.clone().map(|column| {
                self.cell(line, column)
                    .map_or("", |cell| &self.lines[line][cell.text])
            });
            row.collect::<Vec<_>>().join("\t")
        });
        texts.collect::<Vec<_>>().join("\n")
    }

    /// The edit that empties `cells`, each keeping the spaces around its
    /// text, with the selection (anchor, then head) left on the same
    /// cells. `None` when every one of them is empty.
    pub(crate) fn emptied(
        &self,
        cells: &CellSpan,
        selection: (Position, Position),
    ) -> Option<Replacement> {
        let (first, last) = (*cells.lines.start(), *cells.lines.end());
        let is_taken = |cell: &Cell| cells.columns.contains(&cell.column);
        let empties_any = (first..=last)
            .flat_map(|line| self.cells(line))
            .any(|cell| is_taken(&cell) && !cell.text.is_empty());
        if !empties_any {
            return None;
        }
        let mut ends = [selection.0, selection.1];
        let cells_of_ends = ends.map(|end| self.cell_at(end));
        let mut rows = Vec::new();
        for line in first..=last {
            let (row, places) = self.row_with(line, &|column| {
                cells.columns.contains(&column).then_some("")
            });
            for (end, cell) in ends.iter_mut().zip(&cells_of_ends) {
                let place = cell
                    .as_ref()
                    .filter(|cell| cell.line == line && is_taken(cell))
                    .and_then(|cell| places.get(cell.column));
                if let Some(place) = place {
                    *end = Position::new(line, place.start);
                }
            }
            rows.push(row);
        }
        Some(Replacement {
            start: Position::new(first, 0),
            end: Position::new(last, self.lines[last].len()),
            text: rows.join("\n"),
            selection: (ends[0], ends[1]),
        })
    }

    /// Line `line`'s row with other text in some of its cells: `text_of`
    /// gives the text for a column, and `None` for a cell that keeps its
    /// own. Returns the line, and where each of its cells' text sits in
    /// it, by column.
    ///
    /// A cell keeps the spaces around its text; an emptied one's text
    /// sits one space into its blank. A row that lacks a column given
    /// text gains the cells it lacks, as [`CellKey::Next`] adds them. A
    /// line that holds no row comes back as it is.
    pub(crate) fn row_with<'t>(
        &self,
        line: usize,
        text_of: &dyn Fn(usize) -> Option<&'t str>,
    ) -> (String, Vec<Range<usize>>) {
        let source = &self.lines[line];
        let is_blank = |character: char| matches!(character, ' ' | '\t');
        let mut written = String::with_capacity(source.len());
        let mut places = Vec::new();
        let mut copied = 0;
        for cell in self.cells(line) {
            let before = &source[copied..cell.text.start];
            copied = cell.text.end;
            match text_of(cell.column) {
                None => {
                    written.push_str(before);
                    places.push(written.len()..written.len() + cell.text.len());
                    written.push_str(&source[cell.text.clone()]);
                }
                Some("") => {
                    // An empty cell's place for the caret is one space
                    // into the blank between its pipes.
                    let blank = before.len() - before.trim_end_matches(is_blank).len();
                    let has_blank = blank > 0 || source[cell.text.end..].starts_with(is_blank);
                    let place = written.len() + before.len() - blank + usize::from(has_blank);
                    written.push_str(before);
                    places.push(place..place);
                }
                Some(text) => {
                    written.push_str(before);
                    places.push(written.len()..written.len() + text.len());
                    written.push_str(text);
                }
            }
        }
        written.push_str(&source[copied..]);
        let columns = self.table_of(line).map_or(0, |table| table.columns.len());
        let lacks_one_given = (places.len()..columns)
            .any(|column| text_of(column).is_some_and(|text| !text.is_empty()));
        if lacks_one_given {
            // A last cell no pipe closes is no cell once it is empty, so
            // the cells added start with its column.
            let is_open = !source[copied..].contains('|');
            if is_open && places.last().is_some_and(Range::is_empty) {
                places.pop();
            }
            written.truncate(written.trim_end().len());
            if !written.ends_with('|') || written.ends_with("\\|") {
                written.push_str(" |");
            }
            for column in places.len()..columns {
                let text = text_of(column).unwrap_or_default();
                written.push(' ');
                places.push(written.len()..written.len() + text.len());
                written.push_str(text);
                written.push_str(" |");
            }
        }
        (written, places)
    }

    /// The cell beside `cell` in its row that a selection reaches with
    /// `motion`: the one before or after it, or the row's first or last;
    /// `cell` itself where the row has none there. `None` for a motion
    /// that leaves the row.
    pub(crate) fn reached(&self, cell: &Cell, motion: Motion) -> Option<Cell> {
        let beside = match motion {
            Motion::Left | Motion::WordLeft => {
                let before = cell.column.checked_sub(1);
                before.and_then(|column| self.cell(cell.line, column))
            }
            Motion::Right | Motion::WordRight => self.cell(cell.line, cell.column + 1),
            Motion::LineStart => self.cells(cell.line).next(),
            Motion::LineEnd => self.cells(cell.line).last(),
            Motion::DocumentStart | Motion::DocumentEnd => return None,
        };
        Some(beside.unwrap_or_else(|| cell.clone()))
    }

    /// The nearest place in a cell for a caret at `position`: where it is
    /// when that is in a cell or on a line that holds no row; otherwise
    /// the start of the next cell of its row, or the end of the last, and
    /// from the `|---|` row the end of the header.
    pub(crate) fn settled(&self, position: Position) -> Position {
        let Some(row) = self.row(position.line) else {
            return position;
        };
        if let Some(cell) = self
            .cells(position.line)
            .find(|cell| position.byte <= cell.reach)
        {
            return Position::new(position.line, position.byte.max(cell.text.start));
        }
        let line = match row.kind {
            RowKind::Rule => position.line.saturating_sub(1),
            RowKind::Header | RowKind::Body => position.line,
        };
        self.cells(line).last().map_or(position, |last| last.end())
    }

    /// Where a caret that steps back out of `cell` goes: the end of the
    /// cell before it, in its row or the row above; from the table's
    /// first cell the end of the line above the table, and where it is
    /// when the table starts the note.
    pub(crate) fn stop_before(&self, cell: &Cell) -> Position {
        let first_line = self
            .table_of(cell.line)
            .map_or(cell.line, |table| table.first_line);
        let before = self.cells(cell.line).take(cell.column).last().or_else(|| {
            (first_line..cell.line)
                .rev()
                .find_map(|line| self.cells(line).last())
        });
        match (before, first_line.checked_sub(1)) {
            (Some(before), _) => before.end(),
            (None, Some(above)) => Position::new(above, self.lines[above].len()),
            (None, None) => cell.start(),
        }
    }

    /// Where a caret that steps on out of `cell` goes: the start of the
    /// cell after it, in its row or the row below; from the table's last
    /// cell the start of the line under the table, and where it is when
    /// the table ends the note.
    pub(crate) fn stop_after(&self, cell: &Cell) -> Position {
        let last_line = self
            .table_of(cell.line)
            .map_or(cell.line, |table| table.last_line);
        let after = self
            .cell(cell.line, cell.column + 1)
            .or_else(|| (cell.line + 1..=last_line).find_map(|line| self.cell(line, 0)));
        match after {
            Some(after) => after.start(),
            None if last_line + 1 < self.lines.len() => Position::new(last_line + 1, 0),
            None => cell.end(),
        }
    }

    /// What `key` pressed in `cell` does.
    pub(crate) fn moved(&self, cell: &Cell, key: CellKey) -> CellMove {
        match key {
            CellKey::Next => self.next_cell(cell),
            CellKey::Previous => CellMove::Select(self.previous_cell(cell)),
            CellKey::Below => self.cell_below(cell),
        }
    }

    /// What Tab in `cell` does: the next cell's text is selected, in its
    /// row or the row below. A row shorter than its header first gains
    /// the cells it lacks, and after the table's last cell the table
    /// gains a row.
    fn next_cell(&self, cell: &Cell) -> CellMove {
        if let Some(next) = self.cell(cell.line, cell.column + 1) {
            return CellMove::Select(next.selected());
        }
        let Some((row, table)) = self.row(cell.line).zip(self.table_of(cell.line)) else {
            return CellMove::Select(cell.selected());
        };
        if row.written < table.columns.len() {
            return CellMove::Edit(self.completed(cell.line, row.written, table.columns.len()));
        }
        (cell.line + 1..=table.last_line)
            .find_map(|line| self.cell(line, 0))
            .map_or_else(
                || CellMove::Edit(self.new_row(table.last_line, table.columns.len(), 0)),
                |first| CellMove::Select(first.selected()),
            )
    }

    /// What Shift+Tab in `cell` does: the selection (anchor, then head)
    /// of the cell before it, in its row or the row above, and of `cell`
    /// itself when it is the table's first.
    fn previous_cell(&self, cell: &Cell) -> (Position, Position) {
        let first_line = self
            .table_of(cell.line)
            .map_or(cell.line, |table| table.first_line);
        self.cells(cell.line)
            .take(cell.column)
            .last()
            .or_else(|| {
                (first_line..cell.line)
                    .rev()
                    .find_map(|line| self.cells(line).last())
            })
            .unwrap_or_else(|| cell.clone())
            .selected()
    }

    /// What Enter in `cell` does: the text of the cell under it is
    /// selected (the row's last, when the row is shorter), and under the
    /// table's last row the table gains a row.
    fn cell_below(&self, cell: &Cell) -> CellMove {
        let Some(table) = self.table_of(cell.line) else {
            return CellMove::Select(cell.selected());
        };
        (cell.line + 1..=table.last_line)
            .find_map(|line| {
                let last = self.cells(line).count().checked_sub(1)?;
                self.cell(line, cell.column.min(last))
            })
            .map_or_else(
                || CellMove::Edit(self.new_row(table.last_line, table.columns.len(), cell.column)),
                |below| CellMove::Select(below.selected()),
            )
    }

    /// What Enter does with the caret at `position` on a table's `|---|`
    /// row, which is where it is once a table has been typed by hand: the
    /// table gains a first row with the caret in its first cell. `None`
    /// on any other line.
    pub(crate) fn row_under_rule(&self, position: Position) -> Option<Replacement> {
        let (row, table) = self.row(position.line).zip(self.table_of(position.line))?;
        (row.kind == RowKind::Rule).then(|| self.new_row(position.line, table.columns.len(), 0))
    }

    /// A row of `columns` empty cells added under `line`, the caret in
    /// its cell of `column`.
    pub(crate) fn new_row(&self, line: usize, columns: usize, column: usize) -> Replacement {
        let end = Position::new(line, self.lines[line].len());
        // An empty cell is two spaces, and its text sits between them.
        let caret = Position::new(line + 1, 2 + 3 * column);
        Replacement {
            start: end,
            end,
            text: format!("\n|{}", "  |".repeat(columns)),
            selection: (caret, caret),
        }
    }

    /// The row on `line`, which holds `written` cells, given the cells it
    /// lacks of the table's `columns`, the caret in the first of them.
    fn completed(&self, line: usize, written: usize, columns: usize) -> Replacement {
        let text = &self.lines[line];
        let kept = text.trim_end();
        let mut added = String::new();
        if !kept.ends_with('|') || kept.ends_with("\\|") {
            added.push_str(" |");
        }
        let caret = Position::new(line, kept.len() + added.len() + 1);
        added.push_str(&"  |".repeat(columns - written));
        Replacement {
            start: Position::new(line, kept.len()),
            end: Position::new(line, text.len()),
            text: added,
            selection: (caret, caret),
        }
    }

    /// The row line `line` holds, if it holds one.
    pub(crate) fn row(&self, line: usize) -> Option<&TableRow> {
        self.rows.get(line)?.as_ref()
    }

    /// The table line `line` is a row of.
    pub(crate) fn table_of(&self, line: usize) -> Option<&Table> {
        self.tables.get(self.row(line)?.table)
    }

    /// The cells line `line` holds, in order; none for a line without a
    /// row and for the `|---|` row.
    pub(crate) fn cells(&self, line: usize) -> impl Iterator<Item = Cell> + '_ {
        let written = self.row(line).map_or(&[][..], TableRow::written_cells);
        written.iter().enumerate().map(move |(column, text)| Cell {
            line,
            column,
            text: text.clone(),
            reach: reach_of(&self.lines[line], text.end),
        })
    }

    /// The cell of `column` that line `line` holds.
    pub(crate) fn cell(&self, line: usize, column: usize) -> Option<Cell> {
        self.cells(line).nth(column)
    }
}

/// How far a caret may go in a cell whose text ends at `end` of `line`:
/// over the spaces after the text, less the one before the closing pipe,
/// and to the line's end where no pipe closes the cell.
fn reach_of(line: &str, end: usize) -> usize {
    let after = &line[end..];
    let spaces = after.len() - after.trim_start_matches([' ', '\t']).len();
    if end + spaces == line.len() {
        line.len()
    } else {
        end + spaces.saturating_sub(1)
    }
}

/// `text` as a cell can hold it (D71): a pipe written `\|`, so it stays
/// text and ends no cell, and every line break a space, since a row is
/// one line.
pub(crate) fn cell_text(text: &str) -> String {
    let mut held = String::with_capacity(text.len());
    let mut is_escaped = false;
    for character in text.chars() {
        match character {
            '|' if !is_escaped => held.push_str("\\|"),
            '\n' | '\r' => {
                if !held.ends_with(' ') {
                    held.push(' ');
                }
            }
            other => held.push(other),
        }
        is_escaped = character == '\\';
    }
    held
}

#[cfg(test)]
mod tests;
