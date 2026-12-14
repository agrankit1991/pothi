// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tables: which lines are a table's rows and where each cell's text sits
//! in its line, kept so the widget draws a table as a grid (D71).

use super::{TextStyle, line_end, line_of};
use pothi_markdown::pulldown_cmark::{Alignment, Tag};
use std::ops::Range;

/// The most columns a table can have and still show as a grid. A wider
/// one, which no screen shows whole, stays text, so a hostile note can't
/// ask for thousands of cells per row.
pub(crate) const MAX_COLUMNS: usize = 64;

/// A table found while parsing, kept until the whole note is read.
struct FoundTable {
    /// Where the table starts: the start of its header row.
    start: usize,
    alignments: Vec<Alignment>,
    /// Where each row starts, the header first, then every row under the
    /// `|---|` row, with how many of `cells` came before it.
    rows: Vec<(usize, usize)>,
    /// Every cell's source between its pipes, padding included, row
    /// after row.
    cells: Vec<Range<usize>>,
}

impl FoundTable {
    /// The cells of row `index`.
    fn cells_of_row(&self, index: usize) -> &[Range<usize>] {
        let from = self.rows[index].1;
        let to = self
            .rows
            .get(index + 1)
            .map_or(self.cells.len(), |next| next.1);
        &self.cells[from..to]
    }
}

/// Collects the tables at the note's own level from the parser's events.
/// Tables inside quotes and list items are passed over: their lines start
/// with the quote's or the item's own syntax, and they stay text.
#[derive(Default)]
pub(super) struct TableFinder {
    found: Vec<FoundTable>,
    /// The table whose events are being read.
    open: Option<FoundTable>,
}

impl TableFinder {
    /// Takes in an element that starts at `range`; `is_top_level` tells
    /// whether no other element is open around it.
    pub(super) fn start(&mut self, tag: &Tag<'_>, range: &Range<usize>, is_top_level: bool) {
        match (tag, &mut self.open) {
            (Tag::Table(alignments), _) if is_top_level => {
                self.open = Some(FoundTable {
                    start: range.start,
                    alignments: alignments.clone(),
                    rows: Vec::new(),
                    cells: Vec::new(),
                });
            }
            (Tag::TableHead | Tag::TableRow, Some(table)) => {
                table.rows.push((range.start, table.cells.len()));
            }
            (Tag::TableCell, Some(table)) => table.cells.push(range.clone()),
            _ => {}
        }
    }

    /// Takes in the end of an element; `is_top_level` tells whether no
    /// element is left open, which is where a table at that level ends.
    pub(super) fn end(&mut self, is_top_level: bool) {
        if is_top_level {
            self.found.extend(self.open.take());
        }
    }

    /// Dims what is no cell's text in every found table (its pipes, its
    /// `|---|` row, and whatever a row holds past its last cell), marks
    /// its header's cells, and returns the tables with, for each line,
    /// the row it holds.
    ///
    /// `text` is the note with its lines joined, `starts` where each line
    /// starts in it, `styles` one style per byte of it.
    pub(super) fn mark(
        self,
        text: &str,
        starts: &[usize],
        styles: &mut [TextStyle],
    ) -> (Vec<Table>, Vec<Option<TableRow>>) {
        let mut tables = Vec::new();
        let mut rows: Vec<Option<TableRow>> = vec![None; starts.len()];
        for found in self.found {
            let columns = found.alignments.len();
            let first_line = line_of(starts, found.start);
            // The `|---|` row is the line under the header.
            let rule_line = first_line + 1;
            if columns == 0 || columns > MAX_COLUMNS || rule_line >= starts.len() {
                continue;
            }
            let table = tables.len();
            let mut last_line = rule_line;
            for (index, (start, _)) in found.rows.iter().enumerate() {
                let line = line_of(starts, *start);
                let within = starts[line]..line_end(text, starts[line]);
                let (cells, written) = cells_of(text, &within, found.cells_of_row(index), columns);
                dim_between(styles, &within, &cells);
                let kind = if index == 0 {
                    for cell in &cells {
                        for style in &mut styles[cell.clone()] {
                            style.table = TablePart::Header;
                        }
                    }
                    RowKind::Header
                } else {
                    RowKind::Body
                };
                rows[line] = Some(TableRow {
                    table,
                    kind,
                    cells: cells
                        .into_iter()
                        .map(|cell| cell.start - within.start..cell.end - within.start)
                        .collect(),
                    written,
                });
                last_line = last_line.max(line);
            }
            let rule = starts[rule_line]..line_end(text, starts[rule_line]);
            dim_between(styles, &rule, &[]);
            rows[rule_line] = Some(TableRow {
                table,
                kind: RowKind::Rule,
                cells: Vec::new(),
                written: 0,
            });
            tables.push(Table {
                first_line,
                last_line,
                columns: found
                    .alignments
                    .iter()
                    .map(|alignment| CellAlignment::of(*alignment))
                    .collect(),
            });
        }
        (tables, rows)
    }
}

/// The text of each of a row's `columns` cells, in the joined text, and
/// how many of them the row's line really holds: the parser's cell `found`
/// without the spaces around its text, kept within the row's line
/// `within`. A cell the row lacks is empty at the line's end, and every
/// cell after it is lacking too.
fn cells_of(
    text: &str,
    within: &Range<usize>,
    found: &[Range<usize>],
    columns: usize,
) -> (Vec<Range<usize>>, usize) {
    let mut after = within.start;
    let mut written = 0;
    let cells = (0..columns)
        .map(|column| {
            let held = found
                .get(column)
                .filter(|cell| written == column && cell.start >= after && cell.start < within.end);
            let cell = held.map_or(within.end..within.end, |cell| {
                written += 1;
                trimmed(text, cell.start..cell.end.min(within.end))
            });
            after = cell.end;
            cell
        })
        .collect();
    (cells, written)
}

/// `cell` without the spaces and tabs around its text. A cell of spaces
/// alone is empty one space in, where typed text keeps a space on its left
/// as in `| x |`.
fn trimmed(text: &str, cell: Range<usize>) -> Range<usize> {
    let source = &text[cell.clone()];
    let is_blank = |character: char| matches!(character, ' ' | '\t');
    let inner = source.trim_start_matches(is_blank);
    if inner.is_empty() {
        let at = cell.start + usize::from(!source.is_empty());
        return at..at;
    }
    let start = cell.start + (source.len() - inner.len());
    start..start + inner.trim_end_matches(is_blank).len()
}

/// Dims every byte of the line `within` that none of `cells` covers.
/// `cells` are in order and lie within the line.
fn dim_between(styles: &mut [TextStyle], within: &Range<usize>, cells: &[Range<usize>]) {
    let mut position = within.start;
    for cell in cells {
        for style in &mut styles[position..cell.start] {
            style.table = TablePart::Rule;
        }
        position = cell.end;
    }
    for style in &mut styles[position..within.end] {
        style.table = TablePart::Rule;
    }
}

/// What a byte is in a table's line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub(crate) enum TablePart {
    /// A cell's text under the header, or a byte outside any table.
    #[default]
    None,
    /// No cell's text: a pipe, the `|---|` row, or what a row holds past
    /// its last cell. Dimmed when the line shows its source; the grid
    /// draws none of it.
    Rule,
    /// A header cell's text, shown bold.
    Header,
}

/// A table at the note's own level (D71).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Table {
    /// The line of the header row.
    pub(crate) first_line: usize,
    /// The line of the last row: the `|---|` row's when no row follows it.
    pub(crate) last_line: usize,
    /// How each column's cells are aligned, one entry per column.
    pub(crate) columns: Vec<CellAlignment>,
}

/// Where a column's text sits in its cells, as the `|---|` row says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellAlignment {
    /// `---`: no alignment asked for; text starts at the cell's start.
    Default,
    /// `:--`.
    Left,
    /// `:-:`.
    Center,
    /// `--:`.
    Right,
}

impl CellAlignment {
    fn of(alignment: Alignment) -> Self {
        match alignment {
            Alignment::None => Self::Default,
            Alignment::Left => Self::Left,
            Alignment::Center => Self::Center,
            Alignment::Right => Self::Right,
        }
    }
}

/// What a table's line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowKind {
    /// The first row, which names the columns.
    Header,
    /// The `|---|` row under the header: a rule in the grid, with no cells.
    Rule,
    /// Any row under the rule.
    Body,
}

/// One line of a table: which table it belongs to and where its cells are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TableRow {
    /// The table's index among the note's tables.
    pub(crate) table: usize,
    /// What the line is in its table.
    pub(crate) kind: RowKind,
    /// Each cell's text in the line, without the spaces around it, in
    /// order: one per column of the table, none for the rule. An empty
    /// cell is an empty range where its text would go.
    pub(crate) cells: Vec<Range<usize>>,
    /// How many of `cells`, from the first, the line really holds; a row
    /// shorter than its header lacks the rest, which sit at the line's
    /// end.
    pub(crate) written: usize,
}

impl TableRow {
    /// The cells the line really holds: the places a caret can be.
    pub(crate) fn written_cells(&self) -> &[Range<usize>] {
        &self.cells[..self.written]
    }
}

#[cfg(test)]
mod tests;
