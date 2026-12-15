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

#[test]
fn a_grid_scrolls_sideways_by_what_the_view_has_no_room_for() {
    // Eight columns of 19 pixels and the last rule: 153 pixels.
    let grid = Grid::new(&[50.0; 8], 60.0, SPACING);
    assert_eq!(grid.width(), 153.0);
    assert_eq!(grid.reach(60.0), 93.0);
    assert_eq!(grid.reach(153.0), 0.0);
    assert_eq!(grid.reach(400.0), 0.0);
}

#[test]
fn a_grid_scrolls_as_little_as_shows_the_carets_cell() {
    let grid = Grid::new(&[50.0; 8], 60.0, SPACING);
    let text_of = |column: usize| grid.columns()[column].left;
    // A cell in view leaves the grid where it is.
    assert_eq!(grid.scrolled_to_show(text_of(0), 0.0, 60.0), 0.0);
    assert_eq!(grid.scrolled_to_show(text_of(4), 55.0, 60.0), 55.0);
    // A cell right of the view comes in at its right edge, with the rule
    // after it: column 5 ends at 115.
    assert_eq!(grid.scrolled_to_show(text_of(5), 0.0, 60.0), 55.0);
    // A cell left of the view comes in at its left edge, with the rule
    // before it: column 2 starts at 38.
    assert_eq!(grid.scrolled_to_show(text_of(2), 93.0, 60.0), 38.0);
    // The last cell takes the grid as far as it goes.
    assert_eq!(grid.scrolled_to_show(text_of(7), 0.0, 60.0), 93.0);
    // A grid that fits its view is never scrolled.
    let fits = Grid::new(&[30.0, 50.0], 400.0, SPACING);
    assert_eq!(fits.scrolled_to_show(50.0, 30.0, 400.0), 0.0);
    assert_eq!(
        Grid::new(&[], 100.0, SPACING).scrolled_to_show(5.0, 9.0, 100.0),
        0.0
    );
}

#[test]
fn a_cell_wider_than_the_view_shows_the_part_around_the_caret() {
    // The second column's text is 300 pixels from 24 on.
    let grid = Grid::new(&[10.0, 300.0], 1000.0, SPACING);
    assert_eq!(grid.reach(100.0), 229.0);
    // The caret at 200 comes in with the cell's pad after it.
    assert_eq!(grid.scrolled_to_show(200.0, 0.0, 100.0), 104.0);
    assert_eq!(grid.scrolled_to_show(200.0, 229.0, 100.0), 196.0);
    assert_eq!(grid.scrolled_to_show(200.0, 150.0, 100.0), 150.0);
}

#[test]
fn a_scroll_bars_thumb_shows_the_part_of_the_grid_in_view() {
    // 153 pixels of grid in a view of 60.
    let grid = Grid::new(&[50.0; 8], 60.0, SPACING);
    let share = 60.0 / 153.0;
    assert_eq!(grid.thumb(0.0, 60.0), (0.0, 60.0 * share));
    // Scrolled as far as it goes, the thumb ends with the view.
    let (left, width) = grid.thumb(93.0, 60.0);
    assert!((left + width - 60.0).abs() < 0.001, "{left} + {width}");
    // A grid that fits has a thumb as wide as the view.
    let fits = Grid::new(&[30.0, 50.0], 400.0, SPACING);
    assert_eq!(fits.thumb(0.0, 400.0), (0.0, 400.0));
}

#[test]
fn a_thumb_dragged_along_scrolls_the_grid_within_its_reach() {
    let grid = Grid::new(&[50.0; 8], 60.0, SPACING);
    assert_eq!(grid.scrolled_with_thumb_at(0.0, 60.0), 0.0);
    // Where the thumb is, is where the grid is scrolled to.
    let (left, _) = grid.thumb(40.0, 60.0);
    assert!((grid.scrolled_with_thumb_at(left, 60.0) - 40.0).abs() < 0.001);
    // Dragged past either end, the grid stops at its own.
    assert_eq!(grid.scrolled_with_thumb_at(-30.0, 60.0), 0.0);
    assert_eq!(grid.scrolled_with_thumb_at(500.0, 60.0), 93.0);
    assert_eq!(
        Grid::new(&[30.0], 400.0, SPACING).scrolled_with_thumb_at(90.0, 400.0),
        0.0
    );
}
