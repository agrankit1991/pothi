// SPDX-License-Identifier: MIT OR Apache-2.0

//! Changes to the rows and columns of a table (D71): a row or a column
//! added, deleted or moved, and a column's alignment, each worked out as
//! one [`Replacement`] the document applies as one undo step.
//!
//! A change to rows touches only the lines it adds, removes or swaps. A
//! change to columns gives every row a cell more or less, so it writes
//! the table's rows again, each cell's text kept, one space around it.

use crate::Position;
use crate::list_edits::Replacement;
use crate::markdown::{RowKind, Table};
use crate::table_edits::{Cell, NoteTables};

pub use crate::markdown::CellAlignment;

/// A change to the table the caret is in, made from the cell it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TableChange {
    /// A change to the table's rows.
    Row(RowChange),
    /// A change to the table's columns.
    Column(ColumnChange),
}

/// A change to a table's rows, from the caret's row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowChange {
    /// A new, empty row above the caret's.
    InsertAbove,
    /// A new, empty row under the caret's.
    InsertBelow,
    /// The caret's row changes places with the one above it.
    MoveUp,
    /// The caret's row changes places with the one under it.
    MoveDown,
    /// The caret's row is deleted.
    Delete,
}

/// A change to a table's columns, from the caret's column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnChange {
    /// A new, empty column left of the caret's.
    InsertLeft,
    /// A new, empty column right of the caret's.
    InsertRight,
    /// The caret's column changes places with the one left of it.
    MoveLeft,
    /// The caret's column changes places with the one right of it.
    MoveRight,
    /// The caret's column is deleted.
    Delete,
    /// The caret's column places its text this way.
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

/// Tells whether `change` can be made from `cell`: the header stays the
/// first row and is never deleted, a row moves only past another row
/// under the header, a column only past another column, a table keeps
/// at least one column, and an alignment a column has is no change.
pub(crate) fn applies(tables: &NoteTables<'_>, cell: &Cell, change: TableChange) -> bool {
    let Some((row, table)) = tables.row(cell.line).zip(tables.table_of(cell.line)) else {
        return false;
    };
    let in_header = row.kind == RowKind::Header;
    let columns = table.columns.len();
    match change {
        TableChange::Row(RowChange::InsertBelow)
        | TableChange::Column(ColumnChange::InsertLeft | ColumnChange::InsertRight) => true,
        TableChange::Row(RowChange::InsertAbove | RowChange::Delete) => !in_header,
        // The header and the `|---|` row are the table's first two lines.
        TableChange::Row(RowChange::MoveUp) => !in_header && cell.line > table.first_line + 2,
        TableChange::Row(RowChange::MoveDown) => !in_header && cell.line < table.last_line,
        TableChange::Column(ColumnChange::Delete) => columns > 1,
        TableChange::Column(ColumnChange::MoveLeft) => cell.column > 0,
        TableChange::Column(ColumnChange::MoveRight) => cell.column + 1 < columns,
        TableChange::Column(ColumnChange::Align(alignment)) => {
            table.columns.get(cell.column) != Some(&alignment)
        }
    }
}

/// The replacement that makes `change` from `cell`, the selection
/// (anchor, then head) being `selection`; `None` when the change does
/// not apply there.
pub(crate) fn change(
    tables: &NoteTables<'_>,
    cell: &Cell,
    selection: (Position, Position),
    change: TableChange,
) -> Option<Replacement> {
    if !applies(tables, cell, change) {
        return None;
    }
    let (row, table) = tables.row(cell.line).zip(tables.table_of(cell.line))?;
    let columns = table.columns.len();
    Some(match change {
        TableChange::Row(RowChange::InsertAbove) => row_above(cell.line, columns, cell.column),
        TableChange::Row(RowChange::InsertBelow) => {
            // Under the header a row goes under the `|---|` row.
            let line = cell.line + usize::from(row.kind == RowKind::Header);
            tables.new_row(line, columns, cell.column)
        }
        TableChange::Row(RowChange::Delete) => row_deleted(tables, cell, table),
        TableChange::Row(RowChange::MoveUp) => rows_swapped(tables, cell.line - 1, selection, true),
        TableChange::Row(RowChange::MoveDown) => rows_swapped(tables, cell.line, selection, false),
        TableChange::Column(ColumnChange::Align(alignment)) => {
            let mut alignments = table.columns.clone();
            alignments[cell.column] = alignment;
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
            columns_changed(tables, cell, table, cell.column, |cells, at| {
                cells.insert(at, String::new());
            })
        }
        TableChange::Column(ColumnChange::InsertRight) => {
            columns_changed(tables, cell, table, cell.column + 1, |cells, at| {
                cells.insert(at + 1, String::new());
            })
        }
        TableChange::Column(ColumnChange::MoveLeft) => {
            columns_changed(tables, cell, table, cell.column - 1, |cells, at| {
                cells.swap(at - 1, at);
            })
        }
        TableChange::Column(ColumnChange::MoveRight) => {
            columns_changed(tables, cell, table, cell.column + 1, |cells, at| {
                cells.swap(at, at + 1);
            })
        }
        TableChange::Column(ColumnChange::Delete) => {
            // From the last column the caret goes to the one before it.
            let caret_column = cell.column.min(columns.saturating_sub(2));
            columns_changed(tables, cell, table, caret_column, |cells, at| {
                cells.remove(at);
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

/// The row of `cell` taken out with its line; the caret goes to the same
/// column of the row that follows, or of the row above when it was the
/// last.
fn row_deleted(tables: &NoteTables<'_>, cell: &Cell, table: &Table) -> Replacement {
    let line = cell.line;
    let column_in = |row: usize| {
        let last = tables.cells(row).count().checked_sub(1)?;
        tables.cell(row, cell.column.min(last))
    };
    let below = (line + 1..=table.last_line).find_map(column_in);
    let above = || (table.first_line..line).rev().find_map(column_in);
    let caret = match below {
        // The row under it moves up one line.
        Some(below) => Position::new(line, below.text.end),
        None => above().map_or(Position::new(table.first_line, 0), |above| above.end()),
    };
    let (start, end) = if line + 1 < tables.lines.len() {
        (Position::new(line, 0), Position::new(line + 1, 0))
    } else {
        // The note's last line goes with the break before it.
        (
            Position::new(line - 1, tables.lines[line - 1].len()),
            Position::new(line, tables.lines[line].len()),
        )
    };
    Replacement {
        start,
        end,
        text: String::new(),
        selection: (caret, caret),
    }
}

/// Line `upper` and the line under it changing places, the selection
/// going with its row: up a line (`up`), or down.
fn rows_swapped(
    tables: &NoteTables<'_>,
    upper: usize,
    (anchor, head): (Position, Position),
    up: bool,
) -> Replacement {
    let moved = |position: Position| {
        let line = if up {
            position.line - 1
        } else {
            position.line + 1
        };
        Position::new(line, position.byte)
    };
    Replacement {
        start: Position::new(upper, 0),
        end: Position::new(upper + 1, tables.lines[upper + 1].len()),
        text: format!("{}\n{}", tables.lines[upper + 1], tables.lines[upper]),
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
/// of each, at the column of `cell`; the caret goes to the end of the
/// cell of `caret_column` in its row.
fn columns_changed(
    tables: &NoteTables<'_>,
    cell: &Cell,
    table: &Table,
    caret_column: usize,
    reshape: fn(&mut Vec<String>, usize),
) -> Replacement {
    let mut rules: Vec<String> = table
        .columns
        .iter()
        .map(|alignment| rule_of(*alignment).to_owned())
        .collect();
    reshape(&mut rules, cell.column);
    for rule in &mut rules {
        // A new column asks for no alignment.
        if rule.is_empty() {
            rule.push_str(rule_of(CellAlignment::Default));
        }
    }
    let mut caret = Position::new(cell.line, 0);
    let rows: Vec<String> = (table.first_line..=table.last_line)
        .map(|line| {
            if line == table.first_line + 1 {
                return rule_row(&rules);
            }
            let mut row = read_row(tables, line, table.columns.len());
            reshape(&mut row.cells, cell.column);
            let (text, ends) = written_row(&row);
            if line == cell.line {
                caret.byte = ends[caret_column];
            }
            text
        })
        .collect();
    Replacement {
        start: Position::new(table.first_line, 0),
        end: Position::new(table.last_line, tables.lines[table.last_line].len()),
        text: rows.join("\n"),
        selection: (caret, caret),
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
