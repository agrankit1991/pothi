// SPDX-License-Identifier: MIT OR Apache-2.0

//! Changes to the rows and columns of a table (D71): rows or columns
//! added, deleted or moved, and columns' alignment, each worked out as
//! one [`Replacement`] the document applies as one undo step. A change
//! acts on the rows and columns of a [`CellSpan`]: the caret's cell, or
//! the cells selected whole.
//!
//! A change to rows touches only the lines it adds, removes or swaps. A
//! change to columns gives every row a cell more or less, so it writes
//! the table's rows again, each cell's text kept, one space around it.

use crate::Position;
use crate::list_edits::Replacement;
use crate::markdown::{RowKind, Table};
use crate::table_edits::{CellSpan, NoteTables};
use std::ops::RangeInclusive;

pub use crate::markdown::CellAlignment;

/// A change to the table the caret is in, made to the rows and columns of
/// the caret's cell, or of the cells selected whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TableChange {
    /// A change to the table's rows.
    Row(RowChange),
    /// A change to the table's columns.
    Column(ColumnChange),
}

/// A change to a table's rows, to the caret's row or the rows selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowChange {
    /// A new, empty row above the first of them.
    InsertAbove,
    /// A new, empty row under the last of them.
    InsertBelow,
    /// The rows change places with the one above them.
    MoveUp,
    /// The rows change places with the one under them.
    MoveDown,
    /// The rows are deleted.
    Delete,
}

/// A change to a table's columns, to the caret's column or the columns
/// selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnChange {
    /// A new, empty column left of the first of them.
    InsertLeft,
    /// A new, empty column right of the last of them.
    InsertRight,
    /// The columns change places with the one left of them.
    MoveLeft,
    /// The columns change places with the one right of them.
    MoveRight,
    /// The columns are deleted.
    Delete,
    /// The columns place their text this way.
    Align(CellAlignment),
}

impl TableChange {
    /// Every change, for listing them in menus and keymaps.
    pub const ALL: [Self; 14] = [
        Self::Row(RowChange::InsertAbove),
        Self::Row(RowChange::InsertBelow),
        Self::Row(RowChange::MoveUp),
        Self::Row(RowChange::MoveDown),
        Self::Row(RowChange::Delete),
        Self::Column(ColumnChange::InsertLeft),
        Self::Column(ColumnChange::InsertRight),
        Self::Column(ColumnChange::MoveLeft),
        Self::Column(ColumnChange::MoveRight),
        Self::Column(ColumnChange::Delete),
        Self::Column(ColumnChange::Align(CellAlignment::Default)),
        Self::Column(ColumnChange::Align(CellAlignment::Left)),
        Self::Column(ColumnChange::Align(CellAlignment::Center)),
        Self::Column(ColumnChange::Align(CellAlignment::Right)),
    ];

    /// The id of the editor command that makes the change, as keymaps
    /// name it; ids stay once shipped.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Row(RowChange::InsertAbove) => "editor.table-insert-row-above",
            Self::Row(RowChange::InsertBelow) => "editor.table-insert-row-below",
            Self::Row(RowChange::MoveUp) => "editor.table-move-row-up",
            Self::Row(RowChange::MoveDown) => "editor.table-move-row-down",
            Self::Row(RowChange::Delete) => "editor.table-delete-row",
            Self::Column(ColumnChange::InsertLeft) => "editor.table-insert-column-left",
            Self::Column(ColumnChange::InsertRight) => "editor.table-insert-column-right",
            Self::Column(ColumnChange::MoveLeft) => "editor.table-move-column-left",
            Self::Column(ColumnChange::MoveRight) => "editor.table-move-column-right",
            Self::Column(ColumnChange::Delete) => "editor.table-delete-column",
            Self::Column(ColumnChange::Align(CellAlignment::Default)) => {
                "editor.table-align-default"
            }
            Self::Column(ColumnChange::Align(CellAlignment::Left)) => "editor.table-align-left",
            Self::Column(ColumnChange::Align(CellAlignment::Center)) => "editor.table-align-center",
            Self::Column(ColumnChange::Align(CellAlignment::Right)) => "editor.table-align-right",
        }
    }
}

/// Tells whether `change` can be made to the rows and columns of `cells`:
/// the header stays the first row and is never deleted, rows move only
/// past another row under the header, columns only past another column,
/// a table keeps at least one column, and an alignment every one of the
/// columns has is no change.
pub(crate) fn applies(tables: &NoteTables<'_>, cells: &CellSpan, change: TableChange) -> bool {
    let (first, last) = (*cells.lines.start(), *cells.lines.end());
    let Some((row, table)) = tables.row(first).zip(tables.table_of(first)) else {
        return false;
    };
    let holds_header = row.kind == RowKind::Header;
    let columns = table.columns.len();
    let (left, right) = (*cells.columns.start(), *cells.columns.end());
    match change {
        TableChange::Row(RowChange::InsertBelow)
        | TableChange::Column(ColumnChange::InsertLeft | ColumnChange::InsertRight) => true,
        TableChange::Row(RowChange::InsertAbove | RowChange::Delete) => !holds_header,
        // The header and the `|---|` row are the table's first two lines.
        TableChange::Row(RowChange::MoveUp) => !holds_header && first > table.first_line + 2,
        TableChange::Row(RowChange::MoveDown) => !holds_header && last < table.last_line,
        TableChange::Column(ColumnChange::Delete) => cells.columns.clone().count() < columns,
        TableChange::Column(ColumnChange::MoveLeft) => left > 0,
        TableChange::Column(ColumnChange::MoveRight) => right + 1 < columns,
        TableChange::Column(ColumnChange::Align(alignment)) => table
            .columns
            .get(left..=right)
            .is_some_and(|taken| taken.iter().any(|column| *column != alignment)),
    }
}

/// The replacement that makes `change` to the rows and columns of
/// `cells`, the selection (anchor, then head) being `selection`, each end
/// in one of them; `None` when the change does not apply there.
///
/// Rows and columns that move keep the selection on their cells. Any
/// other change to rows or to the number of columns leaves a caret, in
/// the head's column or row.
pub(crate) fn change(
    tables: &NoteTables<'_>,
    cells: &CellSpan,
    selection: (Position, Position),
    change: TableChange,
) -> Option<Replacement> {
    if !applies(tables, cells, change) {
        return None;
    }
    let (first, last) = (*cells.lines.start(), *cells.lines.end());
    let (left, right) = (*cells.columns.start(), *cells.columns.end());
    let (last_row, table) = tables.row(last).zip(tables.table_of(last))?;
    let columns = table.columns.len();
    let (anchor, head) = (tables.cell_at(selection.0)?, tables.cell_at(selection.1)?);
    let caret_in = |column: usize| [(head.line, column); 2];
    Some(match change {
        TableChange::Row(RowChange::InsertAbove) => row_above(first, columns, head.column),
        TableChange::Row(RowChange::InsertBelow) => {
            // Under the header a row goes under the `|---|` row.
            let line = last + usize::from(last_row.kind == RowKind::Header);
            tables.new_row(line, columns, head.column)
        }
        TableChange::Row(RowChange::Delete) => {
            rows_deleted(tables, first..=last, head.column, table)
        }
        TableChange::Row(RowChange::MoveUp) => {
            rows_moved(tables, first - 1..=last, selection, true)
        }
        TableChange::Row(RowChange::MoveDown) => {
            rows_moved(tables, first..=last + 1, selection, false)
        }
        TableChange::Column(ColumnChange::Align(alignment)) => {
            let mut alignments = table.columns.clone();
            alignments.get_mut(left..=right)?.fill(alignment);
            let rules: Vec<String> = alignments.iter().map(|a| rule_of(*a).to_owned()).collect();
            let line = table.first_line + 1;
            Replacement {
                start: Position::new(line, 0),
                end: Position::new(line, tables.lines[line].len()),
                text: rule_row(&rules),
                selection,
            }
        }
        TableChange::Column(ColumnChange::InsertLeft) => {
            columns_changed(tables, table, caret_in(left), &|row| {
                row.insert(left, String::new());
            })
        }
        TableChange::Column(ColumnChange::InsertRight) => {
            columns_changed(tables, table, caret_in(right + 1), &|row| {
                row.insert(right + 1, String::new());
            })
        }
        TableChange::Column(ColumnChange::MoveLeft) => {
            let ends = [&anchor, &head].map(|end| (end.line, end.column.saturating_sub(1)));
            columns_changed(tables, table, ends, &|row| {
                row[left - 1..=right].rotate_left(1);
            })
        }
        TableChange::Column(ColumnChange::MoveRight) => {
            let ends = [&anchor, &head].map(|end| (end.line, end.column + 1));
            columns_changed(tables, table, ends, &|row| {
                row[left..=right + 1].rotate_right(1);
            })
        }
        TableChange::Column(ColumnChange::Delete) => {
            // From the last columns the caret goes to the one before them.
            let kept = columns - cells.columns.clone().count();
            columns_changed(tables, table, caret_in(left.min(kept - 1)), &|row| {
                row.drain(left..=right);
            })
        }
    })
}

/// An empty row of `columns` cells above line `line`, the caret in its
/// cell of `column`.
fn row_above(line: usize, columns: usize, column: usize) -> Replacement {
    let start = Position::new(line, 0);
    // An empty cell is two spaces, and its text sits between them.
    let caret = Position::new(line, 2 + 3 * column);
    Replacement {
        start,
        end: start,
        text: format!("|{}\n", "  |".repeat(columns)),
        selection: (caret, caret),
    }
}

/// The rows on `lines` taken out with their lines; the caret goes to
/// `column` of the row that follows them, or of the row above when they
/// were the table's last.
fn rows_deleted(
    tables: &NoteTables<'_>,
    lines: RangeInclusive<usize>,
    column: usize,
    table: &Table,
) -> Replacement {
    let (first, last) = (*lines.start(), *lines.end());
    let column_in = |row: usize| {
        let last_cell = tables.cells(row).count().checked_sub(1)?;
        tables.cell(row, column.min(last_cell))
    };
    let below = (last + 1..=table.last_line).find_map(column_in);
    let above = || (table.first_line..first).rev().find_map(column_in);
    let caret = match below {
        // The rows under them move up by as many lines as go.
        Some(below) => Position::new(below.line - (last + 1 - first), below.text.end),
        None => above().map_or(Position::new(table.first_line, 0), |above| above.end()),
    };
    let (start, end) = if last + 1 < tables.lines.len() {
        (Position::new(first, 0), Position::new(last + 1, 0))
    } else {
        // The note's last lines go with the break before them.
        (
            Position::new(first - 1, tables.lines[first - 1].len()),
            Position::new(last, tables.lines[last].len()),
        )
    };
    Replacement {
        start,
        end,
        text: String::new(),
        selection: (caret, caret),
    }
}

/// The rows on `lines` with the first of them moved under the others
/// (`up`, which takes every other row up a line), or the last moved
/// above the others; the selection goes with the rows that were asked to
/// move: up a line, or down.
fn rows_moved(
    tables: &NoteTables<'_>,
    lines: RangeInclusive<usize>,
    (anchor, head): (Position, Position),
    up: bool,
) -> Replacement {
    let (first, last) = (*lines.start(), *lines.end());
    let mut rows: Vec<&str> = tables.lines[first..=last]
        .iter()
        .map(String::as_str)
        .collect();
    if up {
        rows.rotate_left(1);
    } else {
        rows.rotate_right(1);
    }
    let moved = |position: Position| {
        let line = if up {
            position.line - 1
        } else {
            position.line + 1
        };
        Position::new(line, position.byte)
    };
    Replacement {
        start: Position::new(first, 0),
        end: Position::new(last, tables.lines[last].len()),
        text: rows.join("\n"),
        selection: (moved(anchor), moved(head)),
    }
}

/// One row of a table as a change to its columns reads it.
struct ReadRow {
    /// Each column's text, empty where the row holds no cell for it.
    cells: Vec<String>,
    /// What the line holds past the cells of the table's columns, which
    /// no grid shows; it stays in the file as written.
    rest: String,
}

/// The table's rows written again with `reshape` applied to the columns
/// of each; the selection's ends (anchor, then head) go to the ends of
/// the cells `ends` names, each by its line and its column after the
/// change.
fn columns_changed(
    tables: &NoteTables<'_>,
    table: &Table,
    ends: [(usize, usize); 2],
    reshape: &dyn Fn(&mut Vec<String>),
) -> Replacement {
    let mut rules: Vec<String> = table
        .columns
        .iter()
        .map(|alignment| rule_of(*alignment).to_owned())
        .collect();
    reshape(&mut rules);
    for rule in &mut rules {
        // A new column asks for no alignment.
        if rule.is_empty() {
            rule.push_str(rule_of(CellAlignment::Default));
        }
    }
    let mut selection = ends.map(|(line, _)| Position::new(line, 0));
    let rows: Vec<String> = (table.first_line..=table.last_line)
        .map(|line| {
            if line == table.first_line + 1 {
                return rule_row(&rules);
            }
            let mut row = read_row(tables, line, table.columns.len());
            reshape(&mut row.cells);
            let (text, text_ends) = written_row(&row);
            for (position, (end_line, column)) in selection.iter_mut().zip(ends) {
                if end_line == line {
                    let end = text_ends.get(column).or(text_ends.last());
                    position.byte = end.copied().unwrap_or_default();
                }
            }
            text
        })
        .collect();
    Replacement {
        start: Position::new(table.first_line, 0),
        end: Position::new(table.last_line, tables.lines[table.last_line].len()),
        text: rows.join("\n"),
        selection: (selection[0], selection[1]),
    }
}

/// What line `line`, a row of a table of `columns` columns, holds.
fn read_row(tables: &NoteTables<'_>, line: usize, columns: usize) -> ReadRow {
    let text = &tables.lines[line];
    let mut cells: Vec<String> = tables
        .cells(line)
        .map(|cell| text[cell.text.clone()].to_owned())
        .collect();
    // Past the pipe that closes the last column a full row may hold more,
    // which the parser drops.
    let rest = tables
        .cells(line)
        .last()
        .filter(|_| cells.len() == columns)
        .and_then(|last| {
            let after = &text[last.text.end..];
            let pipe = after.find('|')?;
            Some(after[pipe + 1..].trim().to_owned())
        })
        .unwrap_or_default();
    cells.resize(columns, String::new());
    ReadRow { cells, rest }
}

/// `row` as a line of the file, one space around each cell's text, with
/// where each cell's text ends in it.
fn written_row(row: &ReadRow) -> (String, Vec<usize>) {
    let mut text = String::from("|");
    let mut ends = Vec::with_capacity(row.cells.len());
    for cell in &row.cells {
        text.push(' ');
        text.push_str(cell);
        ends.push(text.len());
        text.push_str(" |");
    }
    if !row.rest.is_empty() {
        text.push(' ');
        text.push_str(&row.rest);
    }
    (text, ends)
}

/// The `|---|` row of columns ruled as `rules`.
fn rule_row(rules: &[String]) -> String {
    format!("|{}|", rules.join("|"))
}

/// How the `|---|` row writes a column aligned as `alignment`.
fn rule_of(alignment: CellAlignment) -> &'static str {
    match alignment {
        CellAlignment::Default => "---",
        CellAlignment::Left => ":--",
        CellAlignment::Center => ":-:",
        CellAlignment::Right => "--:",
    }
}

#[cfg(test)]
mod tests;
