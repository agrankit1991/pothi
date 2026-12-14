// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `tables.rs`. As its child module they reach its private
//! items.

use super::*;
use crate::markdown::{Styling, style_lines};
use pothi_highlight::CodeHighlights;

fn styled(note: &str) -> (Vec<String>, Styling) {
    let lines: Vec<String> = note.split('\n').map(str::to_owned).collect();
    let styling = style_lines(&lines, &mut CodeHighlights::default());
    (lines, styling)
}

/// Each row's cells as text, `None` for a line that is no row.
fn cells(note: &str) -> Vec<Option<Vec<String>>> {
    let (lines, styling) = styled(note);
    lines
        .iter()
        .zip(&styling.rows)
        .map(|(line, row)| {
            row.as_ref().map(|row| {
                row.cells
                    .iter()
                    .map(|cell| line[cell.clone()].to_owned())
                    .collect()
            })
        })
        .collect()
}

/// Per line, `-` for a dimmed byte, `H` for a header cell's and `.` for any
/// other.
fn dimmed(note: &str) -> Vec<String> {
    styled(note)
        .1
        .bytes
        .iter()
        .map(|line| {
            line.iter()
                .map(|style| match style.table {
                    TablePart::Rule => '-',
                    TablePart::Header => 'H',
                    TablePart::None => '.',
                })
                .collect()
        })
        .collect()
}

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|cell| (*cell).to_owned()).collect()
}

#[test]
fn a_table_gives_each_line_its_row_and_each_cell_its_text() {
    let note = "intro\n\n| Name | Age |\n|:--|--:|\n| **Asha** |  31|\n\nafter";
    assert_eq!(
        cells(note),
        [
            None,
            None,
            Some(row(&["Name", "Age"])),
            Some(row(&[])),
            Some(row(&["**Asha**", "31"])),
            None,
            None
        ]
    );
    let (_, styling) = styled(note);
    assert_eq!(
        styling.tables,
        [Table {
            first_line: 2,
            last_line: 4,
            columns: vec![CellAlignment::Left, CellAlignment::Right],
        }]
    );
    let kinds: Vec<RowKind> = styling.rows.iter().flatten().map(|row| row.kind).collect();
    assert_eq!(kinds, [RowKind::Header, RowKind::Rule, RowKind::Body]);
    assert!(styling.rows.iter().flatten().all(|row| row.table == 0));
    // Styles inside cells are those of any text.
    assert!(styling.bytes[4][4..8].iter().all(|style| style.strong));
}

#[test]
fn pipes_the_rule_row_and_text_past_the_last_cell_are_dimmed() {
    let note = "| a | b |\n|---|:-:|\n| 1 | 2 | extra |\nno pipes";
    assert_eq!(
        dimmed(note),
        ["--H---H--", "---------", "--.---.----------", "........"]
    );
    assert_eq!(cells(note)[3], Some(row(&["no pipes", ""])));
}

#[test]
fn a_row_lacking_cells_gets_empty_ones_where_text_would_go() {
    let note = "| a | b | c |\n|---|---|---|\n| 1 |  |\n| x\n|\n| y |";
    let (lines, styling) = styled(note);
    let ranges: Vec<Vec<Range<usize>>> = styling
        .rows
        .iter()
        .flatten()
        .map(|row| row.cells.clone())
        .collect();
    // An empty cell sits one space in; a missing one at the line's end.
    assert_eq!(ranges[2], [2..3, 6..6, lines[2].len()..lines[2].len()]);
    assert_eq!(ranges[3], [2..3, 3..3, 3..3]);
    // The rows tell how many of their cells are written.
    let written: Vec<usize> = styling
        .rows
        .iter()
        .flatten()
        .map(|row| row.written)
        .collect();
    assert_eq!(written, [3, 0, 2, 1]);
    assert_eq!(
        styling.rows[3]
            .as_ref()
            .map(|row| row.written_cells().first().cloned()),
        Some(Some(2..3))
    );
    // A lone pipe ends the table, and what follows is text.
    assert_eq!(ranges.len(), 4);
    assert_eq!(styling.tables[0].last_line, 3);
    assert!(styling.rows[4].is_none() && styling.rows[5].is_none());
}

#[test]
fn tables_are_counted_apart_and_centre_and_plain_columns_are_told() {
    let note = "a | b\n--|:-:\n1 | 2\n\n| c |\n|---|\n";
    let (_, styling) = styled(note);
    assert_eq!(styling.tables.len(), 2);
    assert_eq!(
        styling.tables[0].columns,
        [CellAlignment::Default, CellAlignment::Center]
    );
    // A table with no row under its rule ends on the rule.
    assert_eq!(
        (styling.tables[1].first_line, styling.tables[1].last_line),
        (4, 5)
    );
    assert_eq!(styling.rows[5].as_ref().map(|row| row.table), Some(1));
    assert_eq!(cells(note)[0], Some(row(&["a", "b"])));
}

#[test]
fn tables_in_quotes_and_lists_and_very_wide_ones_stay_text() {
    for note in [
        "> | a | b |\n> |---|---|\n> | 1 | 2 |".to_owned(),
        "- item\n  | a | b |\n  |---|---|\n  | 1 | 2 |".to_owned(),
        "|a".repeat(MAX_COLUMNS + 1) + "|\n" + &"|-".repeat(MAX_COLUMNS + 1) + "|\n",
    ] {
        let (_, styling) = styled(&note);
        assert!(styling.tables.is_empty(), "{note:?}");
        assert!(styling.rows.iter().all(Option::is_none), "{note:?}");
        assert!(dimmed(&note).iter().all(|line| !line.contains(['-', 'H'])));
    }
    let widest = "|a".repeat(MAX_COLUMNS) + "|\n" + &"|-".repeat(MAX_COLUMNS) + "|";
    assert_eq!(styled(&widest).1.tables[0].columns.len(), MAX_COLUMNS);
}

#[test]
fn a_cell_keeps_escaped_pipes_and_text_in_any_script() {
    let note = "| नाम | b |\n|---|---|\n| a \\| b | `c` |";
    assert_eq!(cells(note)[0], Some(row(&["नाम", "b"])));
    assert_eq!(cells(note)[2], Some(row(&["a \\| b", "`c`"])));
}
