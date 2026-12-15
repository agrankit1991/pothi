// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

/// A mark of bytes `bytes` on `line`.
fn mark(line: usize, bytes: Range<usize>) -> Mark {
    Mark { line, bytes }
}

#[test]
fn a_lines_marks_are_the_ones_written_for_it() {
    let marks = [mark(1, 0..2), mark(1, 5..7), mark(4, 3..4)];
    assert_eq!(on_line(&marks, 1), &marks[..2]);
    assert_eq!(on_line(&marks, 4), &marks[2..]);
}

#[test]
fn a_line_without_marks_has_none() {
    let marks = [mark(1, 0..2), mark(4, 3..4)];
    for line in [0, 2, 3, 5] {
        assert_eq!(on_line(&marks, line), &[]);
    }
    assert_eq!(on_line(&[], 0), &[]);
}
