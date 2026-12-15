// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `table_changes.rs`. As its child module they reach its
//! private items.

use super::*;
use crate::markdown::{Styling, style_lines};
use crate::table_edits::Cell;
use pothi_highlight::CodeHighlights;
use std::collections::HashSet;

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

const ROW: fn(RowChange) -> TableChange = TableChange::Row;
const COLUMN: fn(ColumnChange) -> TableChange = TableChange::Column;

/// `text` after `change` is made from the cell of `column` on `line`, the
/// caret at the end of that cell's text, with where the caret ends up;
/// `None` when the change does not apply there.
fn changed(
    text: &str,
    line: usize,
    column: usize,
    change: TableChange,
) -> Option<(String, Position)> {
    let note = Note::new(text);
    let cell = note.tables().cell(line, column).unwrap();
    let caret = cell.end();
    let replacement = super::change(&note.tables(), &CellSpan::of(&cell), (caret, caret), change)?;
    let mut whole = note.lines.join("\n");
    whole.replace_range(
        note.offset(replacement.start)..note.offset(replacement.end),
        &replacement.text,
    );
    assert_eq!(replacement.selection.0, replacement.selection.1);
    Some((whole, replacement.selection.1))
}

/// Two columns and two rows; the empty line ends the table.
const SMALL: &str = "| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n\nafter";

/// Three aligned columns: a full row, a row with one cell, and a row
/// that holds more than its columns.
const UNEVEN: &str = "| a | b | c |\n|:--|:-:|--:|\n| 1 | 2 | 3 |\n| 4 |\n| 7 | 8 | 9 | x |";

#[test]
fn a_row_is_added_above_or_under_the_carets_with_the_caret_in_its_column() {
    let (text, caret) = changed(SMALL, 2, 1, ROW(RowChange::InsertAbove)).unwrap();
    assert_eq!(
        text,
        "| a | b |\n|---|---|\n|  |  |\n| 1 | 2 |\n| 3 | 4 |\n\nafter"
    );
    assert_eq!(caret, at(2, 5));

    let (text, caret) = changed(SMALL, 3, 0, ROW(RowChange::InsertBelow)).unwrap();
    assert_eq!(
        text,
        "| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n|  |  |\n\nafter"
    );
    assert_eq!(caret, at(4, 2));
}

#[test]
fn the_header_stays_the_first_row() {
    // A row asked for under the header goes under the rule.
    let (text, caret) = changed(SMALL, 0, 1, ROW(RowChange::InsertBelow)).unwrap();
    assert_eq!(
        text,
        "| a | b |\n|---|---|\n|  |  |\n| 1 | 2 |\n| 3 | 4 |\n\nafter"
    );
    assert_eq!(caret, at(2, 5));

    for change in [
        RowChange::InsertAbove,
        RowChange::Delete,
        RowChange::MoveUp,
        RowChange::MoveDown,
    ] {
        assert_eq!(changed(SMALL, 0, 0, ROW(change)), None, "{change:?}");
    }
    // The first row under the header has no row to move above.
    assert_eq!(changed(SMALL, 2, 0, ROW(RowChange::MoveUp)), None);
    assert_eq!(changed(SMALL, 3, 0, ROW(RowChange::MoveDown)), None);
}

#[test]
fn a_deleted_row_leaves_the_caret_in_the_row_that_follows_or_the_one_above() {
    let (text, caret) = changed(SMALL, 2, 1, ROW(RowChange::Delete)).unwrap();
    assert_eq!(text, "| a | b |\n|---|---|\n| 3 | 4 |\n\nafter");
    assert_eq!(caret, at(2, 7));

    let (text, caret) = changed(SMALL, 3, 1, ROW(RowChange::Delete)).unwrap();
    assert_eq!(text, "| a | b |\n|---|---|\n| 1 | 2 |\n\nafter");
    assert_eq!(caret, at(2, 7));
}

#[test]
fn the_last_row_of_a_table_and_of_the_note_can_be_deleted() {
    let (text, caret) = changed("| a |\n|---|\n| 1 |", 2, 0, ROW(RowChange::Delete)).unwrap();
    assert_eq!(text, "| a |\n|---|");
    // Past the rule, which holds no cells, to the header.
    assert_eq!(caret, at(0, 3));
}

#[test]
fn a_row_moves_past_its_neighbour_and_the_selection_goes_with_it() {
    let note = Note::new(SMALL);
    let cell = note.tables().cell(3, 1).unwrap();
    let selection = (cell.start(), cell.end());
    let up = super::change(
        &note.tables(),
        &CellSpan::of(&cell),
        selection,
        ROW(RowChange::MoveUp),
    )
    .unwrap();
    assert_eq!((up.start, up.end), (at(2, 0), at(3, 9)));
    assert_eq!(up.text, "| 3 | 4 |\n| 1 | 2 |");
    assert_eq!(up.selection, (at(2, 6), at(2, 7)));

    let (text, caret) = changed(SMALL, 2, 0, ROW(RowChange::MoveDown)).unwrap();
    assert_eq!(text, "| a | b |\n|---|---|\n| 3 | 4 |\n| 1 | 2 |\n\nafter");
    assert_eq!(caret, at(3, 3));
}

#[test]
fn a_new_column_gives_every_row_a_cell_and_the_rule_a_column() {
    let (text, caret) = changed(UNEVEN, 2, 1, COLUMN(ColumnChange::InsertLeft)).unwrap();
    assert_eq!(
        text,
        "| a |  | b | c |\n|:--|---|:-:|--:|\n| 1 |  | 2 | 3 |\n| 4 |  |  |  |\n| 7 |  | 8 | 9 | x |"
    );
    // In the new cell, between its two spaces.
    assert_eq!(caret, at(2, 6));

    let (text, caret) = changed(UNEVEN, 0, 2, COLUMN(ColumnChange::InsertRight)).unwrap();
    assert_eq!(
        text,
        "| a | b | c |  |\n|:--|:-:|--:|---|\n| 1 | 2 | 3 |  |\n| 4 |  |  |  |\n| 7 | 8 | 9 |  | x |"
    );
    assert_eq!(caret, at(0, 14));
}

#[test]
fn a_column_moves_with_its_alignment_and_the_caret_goes_with_it() {
    let (text, caret) = changed(UNEVEN, 0, 0, COLUMN(ColumnChange::MoveRight)).unwrap();
    assert_eq!(
        text,
        "| b | a | c |\n|:-:|:--|--:|\n| 2 | 1 | 3 |\n|  | 4 |  |\n| 8 | 7 | 9 | x |"
    );
    assert_eq!(caret, at(0, 7));

    let (text, caret) = changed(UNEVEN, 2, 2, COLUMN(ColumnChange::MoveLeft)).unwrap();
    assert_eq!(
        text,
        "| a | c | b |\n|:--|--:|:-:|\n| 1 | 3 | 2 |\n| 4 |  |  |\n| 7 | 9 | 8 | x |"
    );
    assert_eq!(caret, at(2, 7));

    assert_eq!(changed(UNEVEN, 0, 0, COLUMN(ColumnChange::MoveLeft)), None);
    assert_eq!(changed(UNEVEN, 0, 2, COLUMN(ColumnChange::MoveRight)), None);
}

#[test]
fn a_deleted_column_leaves_the_caret_in_the_column_that_takes_its_place() {
    let (text, caret) = changed(UNEVEN, 2, 0, COLUMN(ColumnChange::Delete)).unwrap();
    assert_eq!(
        text,
        "| b | c |\n|:-:|--:|\n| 2 | 3 |\n|  |  |\n| 8 | 9 | x |"
    );
    assert_eq!(caret, at(2, 3));

    // From the last column the caret goes to the one before it.
    let (text, caret) = changed(UNEVEN, 2, 2, COLUMN(ColumnChange::Delete)).unwrap();
    assert_eq!(
        text,
        "| a | b |\n|:--|:-:|\n| 1 | 2 |\n| 4 |  |\n| 7 | 8 | x |"
    );
    assert_eq!(caret, at(2, 7));
}

#[test]
fn a_table_keeps_its_last_column() {
    assert_eq!(
        changed("| a |\n|---|\n| 1 |", 2, 0, COLUMN(ColumnChange::Delete)),
        None
    );
}

#[test]
fn an_alignment_rewrites_only_the_rule_row() {
    let note = Note::new(UNEVEN);
    let cell = note.tables().cell(2, 0).unwrap();
    let selection = (cell.start(), cell.end());
    let change = COLUMN(ColumnChange::Align(CellAlignment::Center));
    let aligned = super::change(&note.tables(), &CellSpan::of(&cell), selection, change).unwrap();
    assert_eq!((aligned.start, aligned.end), (at(1, 0), at(1, 13)));
    assert_eq!(aligned.text, "|:-:|:-:|--:|");
    assert_eq!(aligned.selection, selection);

    let (text, _) = changed(
        UNEVEN,
        0,
        1,
        COLUMN(ColumnChange::Align(CellAlignment::Default)),
    )
    .unwrap();
    assert!(text.starts_with("| a | b | c |\n|:--|---|--:|\n"));
    let (text, _) = changed(
        UNEVEN,
        0,
        1,
        COLUMN(ColumnChange::Align(CellAlignment::Right)),
    )
    .unwrap();
    assert!(text.starts_with("| a | b | c |\n|:--|--:|--:|\n"));

    // The alignment a column has is no change.
    let left = COLUMN(ColumnChange::Align(CellAlignment::Left));
    assert_eq!(changed(UNEVEN, 2, 0, left), None);
}

#[test]
fn a_cell_outside_any_table_takes_no_change() {
    let note = Note::new("plain text");
    let cell = Cell {
        line: 0,
        column: 0,
        text: 0..5,
        reach: 5,
    };
    for change in TableChange::ALL {
        assert!(!applies(&note.tables(), &CellSpan::of(&cell), change));
        let caret = cell.end();
        assert_eq!(
            super::change(&note.tables(), &CellSpan::of(&cell), (caret, caret), change),
            None
        );
    }
}

#[test]
fn every_change_from_every_cell_leaves_a_table_with_the_caret_in_a_cell() {
    for text in [
        SMALL,
        UNEVEN,
        "a | b\n-|-\n1 | 2\n3",
        "| a\\|b | c |\n|--|--|\n| `x` | [[n\\|m]] |",
    ] {
        let note = Note::new(text);
        let columns = note.styling.tables[0].columns.len();
        let last_line = note.styling.tables[0].last_line;
        for line in 0..=last_line {
            for cell in note.tables().cells(line) {
                for change in TableChange::ALL {
                    let applies = applies(&note.tables(), &CellSpan::of(&cell), change);
                    let result = changed(text, line, cell.column, change);
                    assert_eq!(
                        result.is_some(),
                        applies,
                        "{change:?} at {cell:?} of {text:?}"
                    );
                    let Some((after, caret)) = result else {
                        continue;
                    };
                    let after = Note::new(&after);
                    let expected = match change {
                        COLUMN_INSERT_LEFT | COLUMN_INSERT_RIGHT => columns + 1,
                        COLUMN_DELETE => columns - 1,
                        _ => columns,
                    };
                    assert_eq!(after.styling.tables.len(), 1, "{change:?} of {text:?}");
                    assert_eq!(
                        after.styling.tables[0].columns.len(),
                        expected,
                        "{change:?} at {cell:?} of {text:?}"
                    );
                    assert!(
                        after.tables().cell_at(caret).is_some(),
                        "{change:?} at {cell:?} of {text:?} left the caret at {caret:?}"
                    );
                }
            }
        }
    }
}

const COLUMN_INSERT_LEFT: TableChange = TableChange::Column(ColumnChange::InsertLeft);
const COLUMN_INSERT_RIGHT: TableChange = TableChange::Column(ColumnChange::InsertRight);
const COLUMN_DELETE: TableChange = TableChange::Column(ColumnChange::Delete);

#[test]
fn a_cell_keeps_its_text_through_a_change_to_columns() {
    let text = "| a\\|b | c |\n|--|--|\n| `x` | [[n\\|m]] |";
    let (after, _) = changed(text, 2, 0, COLUMN(ColumnChange::MoveRight)).unwrap();
    assert_eq!(after, "| c | a\\|b |\n|---|---|\n| [[n\\|m]] | `x` |");
}

/// Three columns and four rows under the header.
const WIDE: &str =
    "| a | b | c |\n|---|---|---|\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |\n| 7 | 8 | 9 |\n| x | y | z |";

/// `text` after `change` is made to the cells between the cell of
/// `anchor` and the cell of `head`, each a line and a column, with the
/// selection (anchor, then head) it leaves; `None` when the change does
/// not apply to them.
fn changed_between(
    text: &str,
    anchor: (usize, usize),
    head: (usize, usize),
    change: TableChange,
) -> Option<(String, (Position, Position))> {
    let note = Note::new(text);
    let tables = note.tables();
    let anchor = tables.cell(anchor.0, anchor.1).unwrap().end();
    let head = tables.cell(head.0, head.1).unwrap().end();
    let cells = tables.cells_between((anchor, head)).unwrap();
    let replacement = super::change(&tables, &cells, (anchor, head), change)?;
    let mut whole = note.lines.join("\n");
    whole.replace_range(
        note.offset(replacement.start)..note.offset(replacement.end),
        &replacement.text,
    );
    Some((whole, replacement.selection))
}

#[test]
fn rows_selected_together_move_together_and_stay_selected() {
    let (text, selection) =
        changed_between(WIDE, (2, 0), (3, 1), ROW(RowChange::MoveDown)).unwrap();
    assert_eq!(
        text,
        "| a | b | c |\n|---|---|---|\n| 7 | 8 | 9 |\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |\n| x | y | z |"
    );
    assert_eq!(selection, (at(3, 3), at(4, 7)));

    // The head may be above the anchor.
    let (text, selection) = changed_between(WIDE, (4, 2), (3, 0), ROW(RowChange::MoveUp)).unwrap();
    assert_eq!(
        text,
        "| a | b | c |\n|---|---|---|\n| 4 | 5 | 6 |\n| 7 | 8 | 9 |\n| 1 | 2 | 3 |\n| x | y | z |"
    );
    assert_eq!(selection, (at(3, 11), at(2, 3)));

    // Rows that reach the table's first or last have none to move past.
    assert_eq!(
        changed_between(WIDE, (2, 0), (3, 1), ROW(RowChange::MoveUp)),
        None
    );
    assert_eq!(
        changed_between(WIDE, (4, 0), (5, 1), ROW(RowChange::MoveDown)),
        None
    );
}

#[test]
fn rows_selected_together_are_deleted_together() {
    let (text, selection) = changed_between(WIDE, (3, 0), (4, 1), ROW(RowChange::Delete)).unwrap();
    assert_eq!(
        text,
        "| a | b | c |\n|---|---|---|\n| 1 | 2 | 3 |\n| x | y | z |"
    );
    // The caret goes to the head's column of the row that followed them.
    assert_eq!(selection, (at(3, 7), at(3, 7)));

    // The table's last rows leave the caret in the row above them.
    let (text, selection) = changed_between(WIDE, (5, 2), (4, 0), ROW(RowChange::Delete)).unwrap();
    assert_eq!(
        text,
        "| a | b | c |\n|---|---|---|\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |"
    );
    assert_eq!(selection, (at(3, 3), at(3, 3)));

    // Every row under the header may go at once.
    let (text, selection) = changed_between(WIDE, (2, 0), (5, 2), ROW(RowChange::Delete)).unwrap();
    assert_eq!(text, "| a | b | c |\n|---|---|---|");
    assert_eq!(selection, (at(0, 11), at(0, 11)));
}

#[test]
fn rows_that_take_in_the_header_stay_where_they_are() {
    for change in [
        RowChange::InsertAbove,
        RowChange::Delete,
        RowChange::MoveUp,
        RowChange::MoveDown,
    ] {
        assert_eq!(
            changed_between(WIDE, (0, 0), (3, 1), ROW(change)),
            None,
            "{change:?}"
        );
    }
}

#[test]
fn a_row_is_added_above_the_first_or_under_the_last_of_the_rows_selected() {
    let (text, selection) =
        changed_between(WIDE, (3, 0), (4, 1), ROW(RowChange::InsertAbove)).unwrap();
    assert!(text.starts_with("| a | b | c |\n|---|---|---|\n| 1 | 2 | 3 |\n|  |  |  |\n| 4 |"));
    assert_eq!(selection, (at(3, 5), at(3, 5)));

    let (text, selection) =
        changed_between(WIDE, (0, 0), (3, 1), ROW(RowChange::InsertBelow)).unwrap();
    assert!(text.contains("| 4 | 5 | 6 |\n|  |  |  |\n| 7 | 8 | 9 |"));
    assert_eq!(selection, (at(4, 5), at(4, 5)));

    // Under a selection of the header alone, the row goes under the rule.
    let (text, _) = changed_between(WIDE, (0, 0), (0, 2), ROW(RowChange::InsertBelow)).unwrap();
    assert!(text.starts_with("| a | b | c |\n|---|---|---|\n|  |  |  |\n| 1 |"));
}

#[test]
fn columns_selected_together_move_together_and_stay_selected() {
    let (text, selection) =
        changed_between(WIDE, (2, 1), (3, 2), COLUMN(ColumnChange::MoveLeft)).unwrap();
    assert_eq!(
        text,
        "| b | c | a |\n|---|---|---|\n| 2 | 3 | 1 |\n| 5 | 6 | 4 |\n| 8 | 9 | 7 |\n| y | z | x |"
    );
    assert_eq!(selection, (at(2, 3), at(3, 7)));

    let (text, selection) =
        changed_between(WIDE, (3, 1), (2, 0), COLUMN(ColumnChange::MoveRight)).unwrap();
    assert_eq!(
        text,
        "| c | a | b |\n|---|---|---|\n| 3 | 1 | 2 |\n| 6 | 4 | 5 |\n| 9 | 7 | 8 |\n| z | x | y |"
    );
    assert_eq!(selection, (at(3, 11), at(2, 7)));

    assert_eq!(
        changed_between(WIDE, (2, 0), (3, 1), COLUMN(ColumnChange::MoveLeft)),
        None
    );
    assert_eq!(
        changed_between(WIDE, (2, 1), (3, 2), COLUMN(ColumnChange::MoveRight)),
        None
    );
}

#[test]
fn columns_selected_together_are_deleted_together_but_never_all() {
    let (text, selection) =
        changed_between(WIDE, (2, 0), (3, 1), COLUMN(ColumnChange::Delete)).unwrap();
    assert_eq!(text, "| c |\n|---|\n| 3 |\n| 6 |\n| 9 |\n| z |");
    assert_eq!(selection, (at(3, 3), at(3, 3)));

    // From the last columns the caret goes to the one before them.
    let (text, selection) =
        changed_between(WIDE, (2, 1), (4, 2), COLUMN(ColumnChange::Delete)).unwrap();
    assert_eq!(text, "| a |\n|---|\n| 1 |\n| 4 |\n| 7 |\n| x |");
    assert_eq!(selection, (at(4, 3), at(4, 3)));

    assert_eq!(
        changed_between(WIDE, (2, 0), (3, 2), COLUMN(ColumnChange::Delete)),
        None
    );
}

#[test]
fn a_column_is_added_left_of_the_first_or_right_of_the_last_of_the_columns_selected() {
    let (text, selection) =
        changed_between(WIDE, (2, 1), (3, 2), COLUMN(ColumnChange::InsertLeft)).unwrap();
    assert!(text.starts_with("| a |  | b | c |\n|---|---|---|---|\n| 1 |  | 2 | 3 |\n"));
    assert_eq!(selection, (at(3, 6), at(3, 6)));

    let (text, selection) =
        changed_between(WIDE, (2, 0), (3, 1), COLUMN(ColumnChange::InsertRight)).unwrap();
    assert!(text.starts_with("| a | b |  | c |\n|---|---|---|---|\n| 1 | 2 |  | 3 |\n"));
    assert_eq!(selection, (at(3, 10), at(3, 10)));
}

#[test]
fn an_alignment_goes_to_every_column_selected() {
    let centre = COLUMN(ColumnChange::Align(CellAlignment::Center));
    let note = Note::new(WIDE);
    let (text, selection) = changed_between(WIDE, (2, 0), (3, 1), centre).unwrap();
    assert!(text.starts_with("| a | b | c |\n|:-:|:-:|---|\n| 1 | 2 | 3 |"));
    let tables = note.tables();
    let ends = (
        tables.cell(2, 0).unwrap().end(),
        tables.cell(3, 1).unwrap().end(),
    );
    assert_eq!(selection, ends);

    // It applies while any of the columns lacks it.
    let (text, _) = changed_between(&text, (2, 1), (3, 2), centre).unwrap();
    assert!(text.starts_with("| a | b | c |\n|:-:|:-:|:-:|\n"));
    assert_eq!(changed_between(&text, (2, 0), (3, 2), centre), None);
}

#[test]
fn every_change_to_every_span_leaves_a_table_with_the_selection_in_cells() {
    for text in [SMALL, UNEVEN, WIDE, "a | b\n-|-\n1 | 2\n3"] {
        let note = Note::new(text);
        let tables = note.tables();
        let last_line = note.styling.tables[0].last_line;
        let cells: Vec<Cell> = (0..=last_line)
            .flat_map(|line| tables.cells(line))
            .collect();
        for from in &cells {
            for to in &cells {
                if from == to {
                    continue;
                }
                let ends = ((from.line, from.column), (to.line, to.column));
                let span = tables.cells_between((from.end(), to.end())).unwrap();
                for change in TableChange::ALL {
                    let result = changed_between(text, ends.0, ends.1, change);
                    let context = format!("{change:?} between {ends:?} of {text:?}");
                    assert_eq!(
                        result.is_some(),
                        applies(&tables, &span, change),
                        "{context}"
                    );
                    let Some((after, (anchor, head))) = result else {
                        continue;
                    };
                    let after = Note::new(&after);
                    assert_eq!(after.styling.tables.len(), 1, "{context}");
                    assert!(
                        after.tables().cell_at(anchor).is_some(),
                        "{context}: {anchor:?}"
                    );
                    assert!(
                        after.tables().cell_at(head).is_some(),
                        "{context}: {head:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn every_change_has_its_own_command_id() {
    let ids: HashSet<&str> = TableChange::ALL.into_iter().map(TableChange::id).collect();
    assert_eq!(ids.len(), TableChange::ALL.len());
    assert!(ids.iter().all(|id| id.starts_with("editor.table-")));
}
