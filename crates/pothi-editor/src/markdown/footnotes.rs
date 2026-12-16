// SPDX-License-Identifier: MIT OR Apache-2.0

//! Footnotes in the styling (D106): a reference, `[^1]`, and the
//! `[^1]` that opens a definition show as a link reading `[1]`. Its `^`
//! is syntax, hidden away from the caret, and the rest is a link's text,
//! which the widget lets the user press.

use super::TextStyle;
use std::ops::Range;

/// Styles the `[^label]` at `mark`: a reference, or what opens a
/// definition.
pub(super) fn mark(mark: &Range<usize>, styles: &mut [TextStyle]) {
    for (offset, style) in styles[mark.clone()].iter_mut().enumerate() {
        style.link = true;
        // The `^` comes second, after the `[`.
        style.markup |= offset == 1;
    }
}
