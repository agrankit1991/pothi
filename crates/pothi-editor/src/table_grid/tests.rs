// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `table_grid.rs`. As its child module they reach its
//! private items.

use super::*;

const SPACING: Spacing = Spacing {
    pad: 4.0,
    rule: 1.0,
    least: 10.0,
};

fn widths(grid: &Grid) -> Vec<f32> {
    grid.columns().iter().map(|column| column.width).collect()
}

#[test]
fn columns_that_fit_keep_their_natural_widths_and_sit_between_rules() {
    let grid = Grid::new(&[30.0, 50.0], 400.0, SPACING);
    assert_eq!(widths(&grid), [30.0, 50.0]);
    // rule 1, pad 4, text 30, pad 4, rule 1, pad 4, text 50, pad 4, rule 1.
    assert_eq!(grid.columns()[0].left, 5.0);
    assert_eq!(grid.columns()[1].left, 44.0);
    assert_eq!(grid.width(), 99.0);
    assert_eq!(grid.rules().collect::<Vec<_>>(), [0.0, 39.0, 98.0]);
}

#[test]
fn wide_columns_share_what_narrow_ones_leave() {
    // Room for text: 119 - 1 - 3 * 9 = 91.
    let grid = Grid::new(&[200.0, 11.0, 300.0], 119.0, SPACING);
    assert_eq!(widths(&grid), [40.0, 11.0, 40.0]);
    assert_eq!(grid.width(), 119.0);

    // One wide column takes all that the others leave.
    let grid = Grid::new(&[20.0, 500.0], 119.0, SPACING);
    assert_eq!(widths(&grid), [20.0, 80.0]);
}

#[test]
fn no_column_is_narrower_than_the_least_width() {
    let grid = Grid::new(&[0.0, 3.0, 80.0], 400.0, SPACING);
    assert_eq!(widths(&grid), [10.0, 10.0, 80.0]);

    // Too many columns for the room: each keeps the least width, and the
    // grid is wider than the room.
    let grid = Grid::new(&[50.0; 8], 60.0, SPACING);
    assert_eq!(widths(&grid), [10.0; 8]);
    assert!(grid.width() > 60.0);
    // No room at all changes nothing.
    assert_eq!(widths(&Grid::new(&[50.0; 2], -5.0, SPACING)), [10.0; 2]);
}

#[test]
fn a_point_belongs_to_the_column_whose_cell_it_is_in() {
    let grid = Grid::new(&[30.0, 50.0], 400.0, SPACING);
    assert_eq!(grid.column_at(-20.0), Some(0));
    assert_eq!(grid.column_at(5.0), Some(0));
    assert_eq!(grid.column_at(38.9), Some(0));
    assert_eq!(grid.column_at(39.0), Some(1));
    assert_eq!(grid.column_at(1_000.0), Some(1));
}

#[test]
fn a_grid_without_columns_is_one_rule_wide() {
    let grid = Grid::new(&[], 400.0, SPACING);
    assert_eq!(grid.columns(), []);
    assert_eq!(grid.width(), 1.0);
    assert_eq!(grid.column_at(3.0), None);
    assert_eq!(grid.rules().collect::<Vec<_>>(), [0.0]);
}

#[test]
fn a_cell_spans_from_one_rule_to_the_next() {
    let grid = Grid::new(&[30.0, 50.0], 400.0, SPACING);
    let [first, second] = [grid.columns()[0], grid.columns()[1]];
    // Rules at 0, 39 and 98, each 1 wide.
    assert_eq!(grid.cell_span(first), (1.0, 38.0));
    assert_eq!(grid.cell_span(second), (40.0, 58.0));
}
