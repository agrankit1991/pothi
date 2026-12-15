// SPDX-License-Identifier: MIT OR Apache-2.0

//! One source line as the widget shows it, with byte maps between the shown
//! text and the source.

use crate::markdown::{ListMarker, TaskBox, TextStyle};
use std::ops::Range;

/// What a bullet list marker (`-`, `*`, `+`) shows as away from the caret.
pub(crate) const BULLET: char = '\u{2022}';

/// What a task's `[` shows as away from the caret: an em-wide blank the
/// widget draws the checkbox over (D51).
pub(crate) const TASK_BOX: char = '\u{2003}';

/// What the `>` of a quote's line shows as away from the caret: a bar
/// down the line's left (D90).
pub(crate) const QUOTE_BAR: char = '\u{258e}';

/// How a line is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LineView {
    /// Markdown syntax hidden: the reading form, used away from the caret.
    Rendered,
    /// Every source byte shown, syntax dimmed: used where the caret or the
    /// selection is, so what is edited is what is seen.
    Source,
}

/// A stretch of shown text with one style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StyledRun {
    /// Byte range in the shown text.
    pub range: Range<usize>,
    /// The style of every byte in `range`.
    pub style: TextStyle,
}

/// One source line as shown, with maps between shown and source byte offsets.
///
/// Both maps work on byte *boundaries*, so they have one entry more than the
/// text they map from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DisplayLine {
    text: String,
    runs: Vec<StyledRun>,
    /// For each boundary `0..=text.len()` of the shown text, the source
    /// boundary of the byte shown there (or the source end).
    display_to_source: Vec<usize>,
    /// For each boundary `0..=source.len()` of the source, the shown boundary
    /// it lands on; hidden bytes land where the next shown byte starts.
    source_to_display: Vec<usize>,
}

impl DisplayLine {
    /// Builds the shown form of `source`.
    ///
    /// `styles` holds one style per byte of `source` (missing entries count as
    /// unstyled).
    pub(crate) fn new(source: &str, styles: &[TextStyle], view: LineView) -> Self {
        let mut text = String::with_capacity(source.len());
        let mut runs: Vec<StyledRun> = Vec::new();
        let mut display_to_source = Vec::with_capacity(source.len() + 1);
        let mut source_to_display = vec![0; source.len() + 1];

        for (start, character) in source.char_indices() {
            let end = start + character.len_utf8();
            let style = styles.get(start).copied().unwrap_or_default();
            source_to_display[start..end].fill(text.len());

            let Some(shown) = shown(character, &style, view) else {
                continue;
            };
            let shown_start = text.len();
            text.push(shown);
            if shown.len_utf8() == character.len_utf8() {
                display_to_source.extend(start..end);
            } else {
                // A stand-in of another length: every byte of it shows the
                // source character's start.
                display_to_source.extend(std::iter::repeat_n(start, shown.len_utf8()));
            }

            match runs.last_mut() {
                Some(run) if run.style == style && run.range.end == shown_start => {
                    run.range.end = text.len();
                }
                _ => runs.push(StyledRun {
                    range: shown_start..text.len(),
                    style,
                }),
            }
        }

        display_to_source.push(source.len());
        source_to_display[source.len()] = text.len();

        Self {
            text,
            runs,
            display_to_source,
            source_to_display,
        }
    }

    /// Returns the shown text: the source with hidden syntax left out and
    /// stand-ins for some characters (see [`shown`]).
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Returns the styled runs, in order, covering the whole shown text.
    pub(crate) fn runs(&self) -> &[StyledRun] {
        &self.runs
    }

    /// Maps a shown byte boundary to the source boundary it shows; values past
    /// the end map to the source end.
    pub(crate) fn to_source(&self, display_byte: usize) -> usize {
        let last = self.display_to_source.len() - 1;
        self.display_to_source[display_byte.min(last)]
    }

    /// Maps a source byte boundary to the shown boundary it lands on; values
    /// past the end map to the shown end.
    pub(crate) fn to_display(&self, source_byte: usize) -> usize {
        let last = self.source_to_display.len() - 1;
        self.source_to_display[source_byte.min(last)]
    }

    /// Returns the style of the shown character just before `display_byte`, or
    /// of the first character when `display_byte` is 0. Used to size the caret.
    pub(crate) fn style_before(&self, display_byte: usize) -> TextStyle {
        self.runs
            .iter()
            .find(|run| run.range.start < display_byte && display_byte <= run.range.end)
            .or_else(|| self.runs.first())
            .map_or_else(TextStyle::default, |run| run.style)
    }
}

/// The character the widget shows for `character`, styled `style`, in
/// `view`; `None` when it hides. Away from the caret a bullet marker shows
/// as [`BULLET`], a task's `[` as [`TASK_BOX`] and a quote's `>` as
/// [`QUOTE_BAR`]; everywhere, paragraph separators show as [`shown_as`]
/// says.
pub(crate) fn shown(character: char, style: &TextStyle, view: LineView) -> Option<char> {
    if view == LineView::Rendered {
        if style.task != TaskBox::None {
            return Some(TASK_BOX);
        }
        if style.markup {
            return None;
        }
        if style.quote_marker {
            return Some(QUOTE_BAR);
        }
        if style.list_marker == ListMarker::Bullet {
            return Some(BULLET);
        }
    }
    Some(shown_as(character))
}

/// The character the widget shows for `character` in any view.
///
/// The text layout starts a new paragraph at every paragraph separator
/// (Unicode bidi class B), and hit-testing reports offsets within a
/// paragraph without saying which, so one source line must stay one
/// paragraph. Inside a line these characters show as visible stand-ins of
/// the same UTF-8 length, which keeps the byte maps one-to-one; the source
/// text is untouched.
fn shown_as(character: char) -> char {
    match character {
        '\r' | '\u{1c}' | '\u{1d}' | '\u{1e}' => ' ',
        // NEL as a pilcrow, two bytes each.
        '\u{85}' => '\u{b6}',
        // PARAGRAPH SEPARATOR as a return arrow, three bytes each.
        '\u{2029}' => '\u{21b5}',
        other => other,
    }
}

#[cfg(test)]
mod tests;
