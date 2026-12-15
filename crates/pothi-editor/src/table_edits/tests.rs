// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `table_edits.rs`. As its child module they reach its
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

    /// The column of the cell a caret at `line`, `byte` is in.
    fn column_at(&self, line: usize, byte: usize) -> Option<usize> {
        self.tables()
            .cell_at(Position::new(line, byte))
            .map(|cell| cell.column)
    }

    /// The cell of `column` on `line`.
    fn cell(&self, line: usize, column: usize) -> Cell {
        self.tables().cell(line, column).unwrap()
    }
}

fn at(line: usize, byte: usize) -> Position {
    Position::new(line, byte)
}

/// Three columns: a header, a full row, a row with one cell and a row
/// with no closing pipe. The empty line ends the table: text right under
/// it would be one more row.
const TABLE: &str = "above\n| ab | c | d |\n|---|---|---|\n| x  | y |  |\n| p |\n| q | r\n\nbelow";

#[test]
fn a_caret_is_in_a_cell_within_its_text_and_the_spaces_typed_after_it() {
    let note = Note::new(TABLE);
    // `| ab | c | d |`: the text and both of its ends, never the padding.
    assert_eq!(note.column_at(1, 1), None);
    assert_eq!([2, 3, 4].map(|byte| note.column_at(1, byte)), [Some(0); 3]);
    assert_eq!(note.column_at(1, 5), None);
    assert_eq!(note.column_at(1, 7), Some(1));
    assert_eq!(note.column_at(1, 14), None);
    // `| x  | y |  |`: a second space after the text is one typed there.
    assert_eq!(note.cell(3, 0).text, 2..3);
    assert_eq!(note.cell(3, 0).reach, 4);
    assert_eq!(note.column_at(3, 4), Some(0));
    assert_eq!(note.column_at(3, 5), None);
    // An empty cell holds the caret between its two spaces.
    assert_eq!(note.cell(3, 2).text, 11..11);
    assert_eq!(note.column_at(3, 11), Some(2));
    // A cell no pipe closes reaches the line's end.
    assert_eq!(note.cell(5, 1).text, 6..7);
    assert_eq!(note.column_at(5, 7), Some(1));
    // The `|---|` row and lines outside the table hold no cell.
    assert_eq!(note.column_at(2, 2), None);
    assert_eq!(note.column_at(0, 2), None);
    assert_eq!(note.column_at(40, 0), None);
    // A row holds only the cells written on its line.
    assert_eq!(note.tables().cells(4).count(), 1);
}

#[test]
fn a_selection_is_in_a_cell_when_both_ends_are() {
    let note = Note::new(TABLE);
    let tables = note.tables();
    assert_eq!(
        tables.cell_of((at(1, 2), at(1, 4))).map(|cell| cell.column),
        Some(0)
    );
    assert_eq!(tables.cell_of((at(1, 4), at(1, 7))), None);
    assert_eq!(tables.cell_of((at(1, 2), at(3, 2))), None);
    assert_eq!(tables.cell_of((at(0, 0), at(1, 2))), None);
}

#[test]
fn a_caret_outside_a_cell_settles_in_the_nearest() {
    let note = Note::new(TABLE);
    let tables = note.tables();
    // In a cell, and outside every table: where it is.
    assert_eq!(tables.settled(at(1, 3)), at(1, 3));
    assert_eq!(tables.settled(at(0, 4)), at(0, 4));
    // Before a cell's text: its start.
    assert_eq!(tables.settled(at(1, 0)), at(1, 2));
    assert_eq!(tables.settled(at(1, 5)), at(1, 7));
    // Past the last cell: its end.
    assert_eq!(tables.settled(at(1, 14)), at(1, 12));
    assert_eq!(tables.settled(at(4, 5)), at(4, 3));
    // On the `|---|` row: the end of the header.
    assert_eq!(tables.settled(at(2, 4)), at(1, 12));
}

#[test]
fn stepping_out_of_a_cell_leads_to_its_neighbours_and_out_of_the_table() {
    let note = Note::new(TABLE);
    let tables = note.tables();
    // Within a row.
    assert_eq!(tables.stop_after(&note.cell(1, 0)), at(1, 7));
    assert_eq!(tables.stop_before(&note.cell(1, 1)), at(1, 4));
    // Across rows, passing the `|---|` row.
    assert_eq!(tables.stop_after(&note.cell(1, 2)), at(3, 2));
    assert_eq!(tables.stop_before(&note.cell(3, 0)), at(1, 12));
    // A short row ends at its last written cell.
    assert_eq!(tables.stop_after(&note.cell(4, 0)), at(5, 2));
    assert_eq!(tables.stop_before(&note.cell(5, 0)), at(4, 3));
    // Out of the table, to the lines around it.
    assert_eq!(tables.stop_before(&note.cell(1, 0)), at(0, 5));
    assert_eq!(tables.stop_after(&note.cell(5, 1)), at(6, 0));
    // A table that is the whole note keeps the caret.
    let alone = Note::new("| a |\n|---|");
    let only = alone.cell(0, 0);
    assert_eq!(alone.tables().stop_before(&only), at(0, 2));
    assert_eq!(alone.tables().stop_after(&only), at(0, 3));
}

#[test]
fn tab_selects_the_next_cell_or_adds_what_is_missing() {
    let note = Note::new(TABLE);
    let tables = note.tables();
    // The next cell of the row, then the first of the row below.
    assert_eq!(
        tables.next_cell(&note.cell(1, 0)),
        CellMove::Select((at(1, 7), at(1, 8)))
    );
    assert_eq!(
        tables.next_cell(&note.cell(1, 2)),
        CellMove::Select((at(3, 2), at(3, 3)))
    );
    // A short row gains its cells, closed with a pipe where it had none.
    assert_eq!(
        tables.next_cell(&note.cell(4, 0)),
        CellMove::Edit(Replacement {
            start: at(4, 5),
            end: at(4, 5),
            text: "  |  |".into(),
            selection: (at(4, 6), at(4, 6)),
        })
    );
    assert_eq!(
        tables.next_cell(&note.cell(5, 1)),
        CellMove::Edit(Replacement {
            start: at(5, 7),
            end: at(5, 7),
            text: " |  |".into(),
            selection: (at(5, 10), at(5, 10)),
        })
    );
    // After the table's last cell comes a new row.
    let full = Note::new("| a | b |\n|---|---|\n| 1 | 2 |  ");
    assert_eq!(
        full.tables().next_cell(&full.cell(2, 1)),
        CellMove::Edit(Replacement {
            start: at(2, 11),
            end: at(2, 11),
            text: "\n|  |  |".into(),
            selection: (at(3, 2), at(3, 2)),
        })
    );
    // A header alone gets its first row.
    let header = Note::new("| a | b |\n|---|---|");
    assert_eq!(
        header.tables().next_cell(&header.cell(0, 1)),
        CellMove::Edit(Replacement {
            start: at(1, 9),
            end: at(1, 9),
            text: "\n|  |  |".into(),
            selection: (at(2, 2), at(2, 2)),
        })
    );
}

#[test]
fn a_short_row_ending_in_an_escaped_pipe_is_closed_before_it_gains_cells() {
    let note = Note::new("| a | b |\n|---|---|\n| x \\|");
    assert_eq!(
        note.tables().next_cell(&note.cell(2, 0)),
        CellMove::Edit(Replacement {
            start: at(2, 6),
            end: at(2, 6),
            text: " |  |".into(),
            selection: (at(2, 9), at(2, 9)),
        })
    );
}

#[test]
fn shift_tab_selects_the_cell_before() {
    let note = Note::new(TABLE);
    let tables = note.tables();
    assert_eq!(tables.previous_cell(&note.cell(1, 1)), (at(1, 2), at(1, 4)));
    assert_eq!(
        tables.previous_cell(&note.cell(3, 0)),
        (at(1, 11), at(1, 12))
    );
    assert_eq!(tables.previous_cell(&note.cell(5, 0)), (at(4, 2), at(4, 3)));
    // The table's first cell stays selected.
    assert_eq!(tables.previous_cell(&note.cell(1, 0)), (at(1, 2), at(1, 4)));
}

#[test]
fn enter_selects_the_cell_below_or_adds_a_row() {
    let note = Note::new(TABLE);
    let tables = note.tables();
    assert_eq!(
        tables.cell_below(&note.cell(1, 1)),
        CellMove::Select((at(3, 7), at(3, 8)))
    );
    // Under a longer row, the short row's last cell.
    assert_eq!(
        tables.cell_below(&note.cell(3, 2)),
        CellMove::Select((at(4, 2), at(4, 3)))
    );
    // Under the last row, a new one, the caret in the same column.
    assert_eq!(
        tables.cell_below(&note.cell(5, 1)),
        CellMove::Edit(Replacement {
            start: at(5, 7),
            end: at(5, 7),
            text: "\n|  |  |  |".into(),
            selection: (at(6, 5), at(6, 5)),
        })
    );
}

#[test]
fn enter_on_the_rule_row_gives_the_table_its_first_row() {
    let note = Note::new("| a | b |\n|---|---|\n| 1 | 2 |");
    let tables = note.tables();
    assert_eq!(
        tables.row_under_rule(at(1, 4)),
        Some(Replacement {
            start: at(1, 9),
            end: at(1, 9),
            text: "\n|  |  |".into(),
            selection: (at(2, 2), at(2, 2)),
        })
    );
    assert_eq!(tables.row_under_rule(at(0, 2)), None);
    assert_eq!(tables.row_under_rule(at(2, 2)), None);
    assert_eq!(Note::new("text").tables().row_under_rule(at(0, 0)), None);
}

#[test]
fn a_new_row_and_a_completed_row_read_as_the_cells_they_promise() {
    // What the edits write must parse as the cells their carets go to.
    let grown = Note::new("| a | b | c |\n|---|---|---|\n|  |  |  |\n| p |  |  |\n| q | r |  |");
    assert_eq!(
        [0, 1, 2].map(|column| grown.cell(2, column).text),
        [2..2, 5..5, 8..8]
    );
    assert_eq!(grown.cell(3, 1).text, 6..6);
    assert_eq!(grown.cell(4, 2).text, 10..10);
}

#[test]
fn text_for_a_cell_keeps_pipes_as_text_and_stays_on_one_line() {
    assert_eq!(cell_text("a|b"), "a\\|b");
    assert_eq!(cell_text("|"), "\\|");
    // A pipe already escaped stays as written.
    assert_eq!(cell_text("a\\|b"), "a\\|b");
    assert_eq!(cell_text("one\ntwo\r\nthree\rfour"), "one two three four");
    assert_eq!(cell_text("a \nb"), "a b");
    assert_eq!(cell_text("नमस्ते"), "नमस्ते");
    assert_eq!(cell_text(""), "");
}

/// The lines and columns of the cells a selection from `from` to `to`
/// (each a line and a byte) takes whole in `note`.
fn between(
    note: &Note,
    from: (usize, usize),
    to: (usize, usize),
) -> Option<(RangeInclusive<usize>, RangeInclusive<usize>)> {
    note.tables()
        .cells_between((at(from.0, from.1), at(to.0, to.1)))
        .map(|cells| (cells.lines, cells.columns))
}

#[test]
fn a_selection_takes_the_cells_between_its_ends() {
    let note = Note::new("| ab | c | d |\n|---|---|---|\n| x | y | z |\n\n| q |\n|---|\n| r |");
    // Within one cell it is a selection of text.
    assert_eq!(between(&note, (0, 2), (0, 4)), None);
    assert_eq!(between(&note, (0, 3), (0, 7)), Some((0..=0, 0..=1)));
    // Whichever way it was drawn.
    assert_eq!(between(&note, (2, 10), (0, 7)), Some((0..=2, 1..=2)));
    assert_eq!(between(&note, (0, 11), (2, 2)), Some((0..=2, 0..=2)));
    // An end on a pipe, outside the table or in another table takes none.
    assert_eq!(between(&note, (0, 0), (0, 7)), None);
    assert_eq!(between(&note, (0, 2), (3, 0)), None);
    assert_eq!(between(&note, (0, 2), (6, 2)), None);
}

#[test]
fn selected_cells_give_their_text_row_by_row() {
    let note = Note::new("| ab | c | d |\n|---|---|---|\n| x | y\n| **b** |  | z |");
    let cells = SelectedCells {
        lines: 0..=3,
        columns: 1..=2,
    };
    // The `|---|` row gives no line, and a cell its row lacks no text.
    assert_eq!(note.tables().text_of(&cells), "c\td\ny\t\n\tz");
    assert!(cells.holds(3, 2));
    assert!(!cells.holds(3, 0));
    assert!(!cells.holds(4, 1));
    let first = SelectedCells {
        lines: 3..=3,
        columns: 0..=0,
    };
    assert_eq!(note.tables().text_of(&first), "**b**");
}

#[test]
fn emptied_cells_keep_their_blanks_and_the_selection_its_cells() {
    for table in [
        "| ab | c |\n|---|---|\n| x | y |",
        "|ab|c|\n|---|---|\n|x|y|",
        "|   ab|  c  |\n|---|---|\n|x   |\ty\t|",
    ] {
        let note = Note::new(table);
        let tables = note.tables();
        let selection = (note.cell(0, 0).end(), note.cell(2, 1).start());
        let cells = tables.cells_between(selection).unwrap();
        let emptied = tables.emptied(&cells, selection).unwrap();
        assert_eq!(emptied.start, at(0, 0), "{table:?}");
        assert_eq!(emptied.end, at(2, note.lines[2].len()), "{table:?}");
        // Only the cells' text is gone.
        assert_eq!(emptied.text.len(), table.len() - "abcxy".len(), "{table:?}");
        let after = Note::new(&emptied.text);
        assert_eq!(after.lines[1], note.lines[1]);
        for (line, column) in [(0, 0), (0, 1), (2, 0), (2, 1)] {
            assert!(after.cell(line, column).text.is_empty(), "{table:?}");
        }
        // The selection is on the same cells, which have no more to give.
        let kept = after.tables().cells_between(emptied.selection);
        assert_eq!(kept, Some(cells.clone()), "{table:?}");
        assert_eq!(after.tables().emptied(&cells, emptied.selection), None);
    }
}

#[test]
fn a_row_without_its_closing_pipe_loses_the_last_cell_it_is_emptied_of() {
    // Markdown reads `|  | ` as one cell, so the emptied cell is one the
    // row lacks from then on, as it is when its text is deleted by hand.
    let note = Note::new("| ab | c\n|---|---\n| x | y");
    let selection = (at(2, 2), at(2, 6));
    let cells = note.tables().cells_between(selection).unwrap();
    let emptied = note.tables().emptied(&cells, selection).unwrap();
    assert_eq!(emptied.text, "|  | ");
    assert_eq!(emptied.selection, (at(2, 2), at(2, 5)));
    let after = Note::new("| ab | c\n|---|---\n|  | ");
    assert_eq!(after.tables().cells(2).count(), 1);
}

#[test]
fn emptying_takes_only_the_columns_selected() {
    let note = Note::new("| ab | c | d |\n|---|---|---|\n| x | y | z |");
    let selection = (at(0, 7), at(2, 6));
    let cells = note.tables().cells_between(selection).unwrap();
    let emptied = note.tables().emptied(&cells, selection).unwrap();
    assert_eq!(emptied.text, "| ab |  | d |\n|---|---|---|\n| x |  | z |");
    assert_eq!(emptied.selection, (at(0, 7), at(2, 6)));
}

#[test]
fn a_selection_reaches_the_cell_beside_its_head_within_the_row() {
    let note = Note::new("| ab | c | d |\n|---|---|---|\n| x | y");
    let column = |line: usize, column: usize, motion: Motion| {
        let reached = note.tables().reached(&note.cell(line, column), motion);
        reached.map(|cell| (cell.line, cell.column))
    };
    assert_eq!(column(0, 1, Motion::Left), Some((0, 0)));
    assert_eq!(column(0, 1, Motion::WordLeft), Some((0, 0)));
    assert_eq!(column(0, 1, Motion::Right), Some((0, 2)));
    assert_eq!(column(0, 1, Motion::WordRight), Some((0, 2)));
    assert_eq!(column(0, 1, Motion::LineStart), Some((0, 0)));
    assert_eq!(column(0, 1, Motion::LineEnd), Some((0, 2)));
    // At the row's ends, and where a short row lacks the cell, it stays.
    assert_eq!(column(0, 0, Motion::Left), Some((0, 0)));
    assert_eq!(column(0, 2, Motion::Right), Some((0, 2)));
    assert_eq!(column(2, 1, Motion::Right), Some((2, 1)));
    assert_eq!(column(2, 0, Motion::LineEnd), Some((2, 1)));
    // Other motions leave the row.
    assert_eq!(column(0, 1, Motion::DocumentStart), None);
    assert_eq!(column(0, 1, Motion::DocumentEnd), None);
}
