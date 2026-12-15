// SPDX-License-Identifier: MIT OR Apache-2.0

//! Text the app marks in the note, such as what a search found: the
//! editor shades it and knows nothing of why.

use std::ops::Range;

/// A run of text on one line that the editor shades behind the text for
/// the app, as [`LivePreview::marks`](crate::LivePreview::marks) takes
/// them: one place a search found, say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    /// The line the run is on.
    pub line: usize,
    /// The run's bytes within the line's text.
    pub bytes: Range<usize>,
}

/// Those of `marks` on `line`, so drawing a line costs a lookup however
/// many marks the note holds. `marks` come in the order of their lines.
pub(crate) fn on_line(marks: &[Mark], line: usize) -> &[Mark] {
    let start = marks.partition_point(|mark| mark.line < line);
    let end = marks.partition_point(|mark| mark.line <= line);
    &marks[start..end]
}

#[cfg(test)]
mod tests;
