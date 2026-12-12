// SPDX-License-Identifier: MIT OR Apache-2.0

//! One source line as the widget shows it, with byte maps between the shown
//! text and the source.

use crate::markdown::TextStyle;
use std::ops::Range;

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

            if view == LineView::Rendered && style.markup {
                continue;
            }

            let shown_start = text.len();
            text.push(shown_as(character));
            display_to_source.extend(start..end);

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
    /// paragraph separators shown as stand-ins (see [`shown_as`]).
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

/// The character the widget shows for `character`.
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
mod tests {
    use super::*;
    use crate::markdown::style_lines;

    fn display(source: &str, view: LineView) -> DisplayLine {
        let styles = style_lines(&[source.to_owned()]);
        DisplayLine::new(source, &styles[0], view)
    }

    #[test]
    fn rendered_view_drops_syntax_and_source_view_keeps_it() {
        assert_eq!(display("a **b** c", LineView::Rendered).text(), "a b c");
        assert_eq!(display("a **b** c", LineView::Source).text(), "a **b** c");
    }

    #[test]
    fn maps_round_trip_on_visible_text() {
        let line = display("a **b** c", LineView::Rendered);
        // 'b' is shown at 2 and sits at 4 in the source.
        assert_eq!(line.to_source(2), 4);
        assert_eq!(line.to_display(4), 2);
        // Hidden bytes land on the next shown byte: the opening "**" maps to 'b'.
        assert_eq!(line.to_display(2), 2);
        assert_eq!(line.to_display(3), 2);
        // The ends map to the ends.
        assert_eq!(line.to_source(line.text().len()), "a **b** c".len());
        assert_eq!(line.to_display(999), line.text().len());
    }

    #[test]
    fn runs_cover_the_text_and_split_on_style() {
        let line = display("a **b** c", LineView::Rendered);
        let covered: usize = line.runs().iter().map(|r| r.range.len()).sum();
        assert_eq!(covered, line.text().len());
        assert_eq!(line.runs().len(), 3);
        assert!(line.runs()[1].style.strong);
    }

    #[test]
    fn paragraph_separators_show_as_stand_ins_of_the_same_length() {
        for separator in ['\r', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2029}'] {
            let stand_in = shown_as(separator);
            assert_ne!(stand_in, separator);
            assert_eq!(stand_in.len_utf8(), separator.len_utf8(), "{separator:?}");
        }
        let source = "क\u{2029}hi\r";
        for view in [LineView::Rendered, LineView::Source] {
            let line = display(source, view);
            assert_eq!(line.text(), "क\u{21b5}hi ");
            assert_eq!(line.to_source(6), 6);
        }
    }

    #[test]
    fn multibyte_characters_map_by_byte() {
        let source = "*क*";
        let line = display(source, LineView::Rendered);
        assert_eq!(line.text(), "क");
        assert_eq!(line.to_source(0), 1);
        assert_eq!(line.to_source("क".len()), source.len());
    }

    #[test]
    fn style_before_follows_the_caret_side() {
        let line = display("# Title", LineView::Source);
        assert_eq!(line.style_before(0).heading, 1);
        assert_eq!(line.style_before(4).heading, 1);
    }

    /// Lines a hostile or broken note could hold: deep nesting and long runs
    /// of markup characters, which some parsers handle in quadratic time or
    /// with unbounded recursion.
    fn pathological_notes() -> Vec<String> {
        let mut notes = vec![
            "[".repeat(20_000),
            "*".repeat(20_000),
            "_a".repeat(10_000),
            "`".repeat(20_000),
            "> ".repeat(5_000) + "deep",
            "- ".repeat(5_000) + "deep",
            "[[".repeat(10_000),
            "**a ".repeat(5_000),
            "![x](".repeat(5_000),
            "<".repeat(20_000),
        ];
        notes.push((0..5_000).fold(String::new(), |mut note, depth| {
            note.push_str(&"  ".repeat(depth % 200));
            note.push_str(
                "- item
",
            );
            note
        }));
        notes
    }

    fn check_line(source: &str, styles: &[TextStyle]) {
        assert_eq!(styles.len(), source.len(), "one style per byte");
        for view in [LineView::Rendered, LineView::Source] {
            let line = DisplayLine::new(source, styles, view);
            let text = line.text();
            if view == LineView::Source {
                let shown: String = source.chars().map(shown_as).collect();
                assert_eq!(text, shown);
            }
            // The runs tile the shown text exactly.
            let mut covered = 0;
            for run in line.runs() {
                assert_eq!(run.range.start, covered);
                assert!(run.range.end > run.range.start);
                covered = run.range.end;
            }
            assert_eq!(covered, text.len());
            // Every shown character maps back to the same source character,
            // and the maps never run backwards.
            let mut previous = 0;
            for (display, character) in text.char_indices() {
                let source_byte = line.to_source(display);
                assert!(source_byte >= previous);
                assert!(source.is_char_boundary(source_byte));
                assert_eq!(
                    source[source_byte..].chars().next().map(shown_as),
                    Some(character)
                );
                assert_eq!(line.to_display(source_byte), display);
                previous = source_byte;
            }
            for byte in 0..=source.len() {
                assert!(text.is_char_boundary(line.to_display(byte)));
            }
        }
    }

    #[test]
    fn pathological_notes_style_and_display_without_breaking() {
        for note in pathological_notes() {
            let lines: Vec<String> = note.split('\n').map(str::to_owned).collect();
            let styles = crate::markdown::style_lines(&lines);
            assert_eq!(styles.len(), lines.len());
            for (line, styles) in lines.iter().zip(&styles) {
                check_line(line, styles);
            }
        }
    }

    /// Random notes built from markdown's special characters, scripts with
    /// combining marks and emoji, and both kinds of line break: whatever a
    /// note holds, styling and display keep their contracts.
    #[test]
    fn random_notes_keep_every_display_invariant() {
        const TOKENS: [&str; 26] = [
            "*",
            "**",
            "_",
            "~~",
            "`",
            "```",
            "[",
            "]",
            "(",
            ")",
            "[[",
            "]]",
            "!",
            "#",
            "# ",
            "> ",
            "- ",
            "1. ",
            "\\",
            "<",
            " ",
            "\n",
            "\r\n",
            "word",
            "स्ते",
            "e\u{301}👍🏽",
        ];
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % u64::try_from(bound).unwrap()).unwrap()
        };
        for _ in 0..300 {
            let note: String = (0..next(120)).map(|_| TOKENS[next(TOKENS.len())]).collect();
            let lines: Vec<String> = note
                .split('\n')
                .map(|line| line.strip_suffix('\r').unwrap_or(line).to_owned())
                .collect();
            let styles = crate::markdown::style_lines(&lines);
            assert_eq!(styles.len(), lines.len(), "{note:?}");
            for (line, styles) in lines.iter().zip(&styles) {
                check_line(line, styles);
            }
        }
    }
}
