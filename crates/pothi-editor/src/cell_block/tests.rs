// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `cell_block.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::markdown::{Styling, style_lines};
use pothi_highlight::CodeHighlights;

/// A note's lines and styling, to borrow [`NoteTables`] from.
struct Note {
    lines: Vec<String>,
    styling: Styling,
}

impl Note {
    fn new(text: &str) -> Self {
        let lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let styling = style_lines(&lines, &mut CodeHighlights::default());
        Self { lines, styling }
    }

    fn tables(&self) -> NoteTables<'_> {
        NoteTables {
            lines: &self.lines,
            rows: &self.styling.rows,
            tables: &self.styling.tables,
        }
    }

    /// Where `position` is in the note's whole text.
    fn offset(&self, position: Position) -> usize {
        let before: usize = self.lines[..position.line]
            .iter()
            .map(|line| line.len() + 1)
            .sum();
        before + position.byte
    }
}

fn at(line: usize, byte: usize) -> Position {
    Position::new(line, byte)
}

/// `text` after `pasted` is written from the cell of `column` on `line`,
/// with the selection (anchor, then head) it leaves.
fn pasted_at(
    text: &str,
    line: usize,
    column: usize,
    pasted: &str,
) -> Option<(String, (Position, Position))> {
    let note = Note::new(text);
    let block = CellBlock::read(pasted);
    let replacement = written(&note.tables(), &block, line, column)?;
    let mut whole = note.lines.join("\n");
    whole.replace_range(
        note.offset(replacement.start)..note.offset(replacement.end),
        &replacement.text,
    );
    Some((whole, replacement.selection))
}

/// Three columns and two rows under the header; the empty line ends the
/// table.
const TABLE: &str = "| a | b | c |\n|---|---|---|\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |\n\nafter";

#[test]
fn text_is_read_as_rows_of_cells() {
    let block = CellBlock::read("a\t b \r\nc\td\te\n");
    assert_eq!(block.rows, [vec!["a", "b"], vec!["c", "d", "e"]]);
    assert_eq!((block.width(), block.height()), (3, 2));
    // A pipe is written as a cell can hold it; one already escaped stays.
    let block = CellBlock::read("x|y\tp\\|q");
    assert_eq!(block.rows, [vec!["x\\|y", "p\\|q"]]);
    // Text without a tab or a line break is one cell.
    let block = CellBlock::read("plain");
    assert_eq!((block.width(), block.height()), (1, 1));
    // Only the last line break is the clipboard's own.
    assert_eq!(CellBlock::read("a\n\n").height(), 2);
    assert_eq!(CellBlock::read("").rows, [vec![""]]);
}

#[test]
fn a_block_goes_over_the_cells_from_the_one_it_is_pasted_at() {
    let (text, selection) = pasted_at(TABLE, 2, 1, "x\ty\nz\tw").unwrap();
    assert_eq!(
        text,
        "| a | b | c |\n|---|---|---|\n| 1 | x | y |\n| 4 | z | w |\n\nafter"
    );
    // The cells written are selected, from the first to the last.
    assert_eq!(selection, (at(2, 6), at(3, 11)));
}

#[test]
fn a_block_pasted_at_the_header_goes_on_under_the_rule() {
    let (text, selection) = pasted_at(TABLE, 0, 0, "h\ti\n7\t8").unwrap();
    assert_eq!(
        text,
        "| h | i | c |\n|---|---|---|\n| 7 | 8 | 3 |\n| 4 | 5 | 6 |\n\nafter"
    );
    assert_eq!(selection, (at(0, 2), at(2, 7)));
}

#[test]
fn rows_the_table_lacks_are_added_at_its_end() {
    let (text, selection) = pasted_at(TABLE, 3, 1, "x\ty\nz\tw\n\tv").unwrap();
    assert_eq!(
        text,
        "| a | b | c |\n|---|---|---|\n| 1 | 2 | 3 |\n| 4 | x | y |\n|  | z | w |\n|  |  | v |\n\nafter"
    );
    assert_eq!(selection, (at(3, 6), at(5, 9)));

    // Under a table that is its header alone, past the rule.
    let (text, _) = pasted_at("| a | b |\n|---|---|", 0, 0, "h\ti\n1\t2").unwrap();
    assert_eq!(text, "| h | i |\n|---|---|\n| 1 | 2 |");
}

#[test]
fn cells_past_the_last_column_are_left_out() {
    let (text, selection) = pasted_at(TABLE, 2, 1, "x\ty\tgone\nz").unwrap();
    assert_eq!(
        text,
        "| a | b | c |\n|---|---|---|\n| 1 | x | y |\n| 4 | z |  |\n\nafter"
    );
    assert_eq!(selection, (at(2, 6), at(3, 10)));

    // In the last column one cell of each row is left: with one row,
    // the caret goes after its text.
    let (text, selection) = pasted_at(TABLE, 3, 2, "x\tgone").unwrap();
    assert_eq!(
        text,
        "| a | b | c |\n|---|---|---|\n| 1 | 2 | 3 |\n| 4 | 5 | x |\n\nafter"
    );
    assert_eq!(selection, (at(3, 11), at(3, 11)));
}

#[test]
fn a_cell_keeps_the_spaces_around_its_text_and_others_their_bytes() {
    let table = "|a|  b  |c\n|---|---|---|\n|1|\t2\t|   |";
    let (text, _) = pasted_at(table, 0, 0, "x\ty\nlong\t").unwrap();
    assert_eq!(text, "|x|  y  |c\n|---|---|---|\n|long|\t\t|   |");
}

#[test]
fn a_short_row_gains_the_cells_a_block_needs() {
    let table = "| a | b | c |\n|---|---|---|\n| 1 |\n| 4 | 5";
    let (text, selection) = pasted_at(table, 2, 0, "x\ty\nz\t\tw").unwrap();
    assert_eq!(
        text,
        "| a | b | c |\n|---|---|---|\n| x | y |  |\n| z |  | w |"
    );
    assert_eq!(selection, (at(2, 2), at(3, 10)));

    // Empty text for cells a row lacks adds none.
    let (_, selection) = pasted_at(table, 0, 1, "h\ti\n\t").unwrap();
    assert_eq!(selection, (at(0, 6), at(0, 11)));
    let (text, _) = pasted_at(table, 2, 0, "x\t\nz\t").unwrap();
    assert_eq!(text, "| a | b | c |\n|---|---|---|\n| x |\n| z | ");
}

#[test]
fn a_line_outside_any_table_takes_no_block() {
    assert_eq!(pasted_at("plain\ntext", 0, 0, "a\tb"), None);
    assert_eq!(pasted_at(TABLE, 5, 0, "a\tb"), None);
    // Nor a column the table lacks.
    assert_eq!(pasted_at(TABLE, 2, 3, "a\tb"), None);
}

#[test]
fn every_block_at_every_cell_leaves_a_table_with_the_selection_in_cells() {
    let blocks = [
        "x\ty",
        "x\ty\nz\tw",
        "\t\n\t",
        "one\n\ttwo\nthree\tfour\tfive\tsix",
        "p|q\t`r`\n",
    ];
    // A row written without its outer pipes is read otherwise once a cell
    // of it is empty, as it is when the text is deleted by hand, so that
    // table is given blocks without empty cells.
    let bare = "a | b\n-|-\n1 | 2\n3";
    for table in [
        TABLE,
        "| a | b | c |\n|---|---|---|\n| 1 |\n| 4 | 5",
        bare,
        "|a|b|\n|-|-|\n|||",
    ] {
        let note = Note::new(table);
        let last_line = note.styling.tables[0].last_line;
        let columns = note.styling.tables[0].columns.len();
        for line in 0..=last_line {
            for cell in note.tables().cells(line) {
                for block in blocks {
                    let read = CellBlock::read(block);
                    let has_gap = read.rows.iter().flatten().any(String::is_empty)
                        || read.rows.iter().any(|row| row.len() < read.width());
                    if table == bare && has_gap {
                        continue;
                    }
                    let context = format!("{block:?} at {cell:?} of {table:?}");
                    let (after, (anchor, head)) =
                        pasted_at(table, line, cell.column, block).expect(&context);
                    let after = Note::new(&after);
                    assert_eq!(after.styling.tables.len(), 1, "{context}");
                    assert_eq!(after.styling.tables[0].columns.len(), columns, "{context}");
                    let tables = after.tables();
                    let (from, to) = (tables.cell_at(anchor), tables.cell_at(head));
                    let (from, to) = (from.expect(&context), to.expect(&context));
                    // What the cells hold is what the block gave them.
                    // An empty cell no pipe closes is gone, and the caret
                    // with it to the cell before.
                    if !read.rows[0][0].is_empty() {
                        assert_eq!((from.line, from.column), (line, cell.column), "{context}");
                    }
                    let width = read.width().min(columns - cell.column);
                    let last_column = cell.column + width - 1;
                    assert!(to.column <= last_column, "{context}");
                    let lines = (line..=to.line).filter(|at| tables.cells(*at).next().is_some());
                    for (row, at) in read.rows.iter().zip(lines) {
                        for offset in 0..width {
                            let expected = row.get(offset).map_or("", String::as_str);
                            let found = tables.cell(at, cell.column + offset);
                            let found = found.map_or("", |found| &after.lines[at][found.text]);
                            assert_eq!(found, expected, "{context}, line {at}");
                        }
                    }
                }
            }
        }
    }
}
