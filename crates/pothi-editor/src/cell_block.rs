// SPDX-License-Identifier: MIT OR Apache-2.0

//! A block of cells pasted into a table's grid (D71): text as a grid or a
//! spreadsheet copies its cells, a line per row with a tab between two
//! cells, written over the table's cells from the one it is pasted at as
//! one [`Replacement`].

use crate::Position;
use crate::list_edits::Replacement;
use crate::markdown::RowKind;
use crate::table_edits::{NoteTables, cell_text};
use std::ops::Range;

/// Rows of cells read from pasted text, each cell's text as a cell can
/// hold it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CellBlock {
    rows: Vec<Vec<String>>,
}

impl CellBlock {
    /// Reads `text` as the clipboard holds cells: every line a row, every
    /// tab the end of a cell, and the line break spreadsheets end the
    /// last row with left out. The spaces around a cell's text go.
    pub(crate) fn read(text: &str) -> Self {
        let text = text.strip_suffix('\n').unwrap_or(text);
        let rows = text.split('\n').map(|row| {
            let row = row.strip_suffix('\r').unwrap_or(row);
            row.split('\t').map(|cell| cell_text(cell.trim())).collect()
        });
        Self {
            rows: rows.collect(),
        }
    }

    /// How many cells the longest row holds.
    pub(crate) fn width(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or_default()
    }

    /// How many rows there are.
    pub(crate) fn height(&self) -> usize {
        self.rows.len()
    }
}

/// The replacement that writes `block` over the table's cells, its first
/// cell into the cell of `column` on line `line` and the rest to the
/// right of it and in the rows under it; `None` when `line` holds no row
/// with that column.
///
/// The header's row is followed by the first row under the `|---|` row.
/// Rows the table lacks are added at its end; cells past its last column
/// are left out, since a column needs a header. A row shorter than the
/// block gets empty cells. The cells written end up selected, a single
/// one with the caret after its text; `None` too when the first row is
/// left without a cell to put it in.
pub(crate) fn written(
    tables: &NoteTables<'_>,
    block: &CellBlock,
    line: usize,
    column: usize,
) -> Option<Replacement> {
    let table = tables.table_of(line)?;
    let columns = table.columns.len();
    let width = block.width().min(columns.checked_sub(column)?);
    let last_column = column + width.checked_sub(1)?;
    let mut targets = (line..=table.last_line).filter(|target| {
        tables
            .row(*target)
            .is_some_and(|row| row.kind != RowKind::Rule)
    });
    // The lines from `line` on as the block leaves them, and the first of
    // the table's own lines not yet among them.
    let mut lines: Vec<String> = Vec::new();
    let mut next = line;
    let mut corners: Option<(Position, Position)> = None;
    for row in &block.rows {
        let text_of = |at: usize| {
            let cell = (column..=last_column)
                .contains(&at)
                .then(|| row.get(at - column));
            cell.map(|text| text.map_or("", String::as_str))
        };
        let target = targets.next();
        // Whatever lies before the row's line stays: the `|---|` row
        // under the header, and before a new row what is left of the
        // table.
        let kept = next..target.unwrap_or(table.last_line + 1);
        next = target.map_or(table.last_line + 1, |target| target + 1);
        lines.extend(tables.lines[kept].iter().cloned());
        let (text, places) = match target {
            Some(target) => tables.row_with(target, &text_of),
            None => new_row(columns, &text_of),
        };
        // The selection ends in the last of the block's cells the row
        // holds: a short row given only empty text holds fewer, and an
        // empty last cell that no pipe closes is no cell.
        let at = line + lines.len();
        let is_cell = |place: &Range<usize>| !place.is_empty() || text[place.end..].contains('|');
        let given = &places[..places.len().min(last_column + 1)];
        let held = given.len() - usize::from(given.last().is_some_and(|last| !is_cell(last)));
        let last = held
            .checked_sub(1)
            .map(|last| Position::new(at, places[last].end));
        let holds_any = column < held;
        corners = match corners {
            Some((start, earlier)) => Some((start, last.filter(|_| holds_any).unwrap_or(earlier))),
            None if holds_any => Some(Position::new(at, places[column].start)).zip(last),
            None => last.zip(last),
        };
        lines.push(text);
    }
    let (start, end) = corners?;
    let is_one_cell = block.height() == 1 && width == 1;
    Some(Replacement {
        start: Position::new(line, 0),
        end: Position::new(next - 1, tables.lines[next - 1].len()),
        text: lines.join("\n"),
        selection: (if is_one_cell { end } else { start }, end),
    })
}

/// A row of `columns` cells for the table's end, each holding what
/// `text_of` gives for its column, with where each cell's text sits.
fn new_row<'t>(
    columns: usize,
    text_of: &dyn Fn(usize) -> Option<&'t str>,
) -> (String, Vec<Range<usize>>) {
    let mut row = String::from("|");
    let mut places = Vec::with_capacity(columns);
    for column in 0..columns {
        let text = text_of(column).unwrap_or_default();
        // An empty cell is two spaces, and its text sits between them.
        row.push(' ');
        places.push(row.len()..row.len() + text.len());
        row.push_str(text);
        row.push_str(" |");
    }
    (row, places)
}

#[cfg(test)]
mod tests;
