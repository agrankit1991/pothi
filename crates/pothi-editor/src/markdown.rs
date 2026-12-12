// SPDX-License-Identifier: MIT OR Apache-2.0

//! Markdown styling: how each byte of each line is styled, and which bytes are
//! markdown syntax.
//!
//! The whole document is parsed at once because markdown context spans lines
//! (a code fence or a setext underline changes how other lines read). The result is split back into
//! one style per byte per line, which is what the display layer works in.

use pulldown_cmark::{Event, Options, Parser, Tag};
use std::ops::Range;

/// How one byte of the source text is styled.
///
/// Flags combine: bold link text inside a heading sets `heading`, `link` and
/// `strong`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent style flags that combine freely; an enum cannot express their combinations"
)]
pub(crate) struct TextStyle {
    /// Heading level 1-6, or 0 outside headings.
    pub heading: u8,
    /// Strong emphasis (`**bold**`).
    pub strong: bool,
    /// Emphasis (`*italic*`).
    pub emphasis: bool,
    /// Strikethrough (`~~struck~~`).
    pub strikethrough: bool,
    /// Inline code span.
    pub code: bool,
    /// Inside a fenced or indented code block.
    pub code_block: bool,
    /// Text of a link or wikilink.
    pub link: bool,
    /// Markdown syntax (`**`, `# `, `[[`, a link's target...): hidden in
    /// preview, dimmed when the line shows its source.
    pub markup: bool,
}

/// An element still open during parsing, collecting its children until its
/// end tag arrives.
struct OpenElement {
    /// Source range of the whole element, syntax included.
    range: Range<usize>,
    /// Whether the element's own bytes, those outside `children`, are syntax
    /// to hide.
    hides_syntax: bool,
    /// Ranges of the element's direct children, in source order.
    children: Vec<Range<usize>>,
}

/// Styles every byte of `lines`, parsed together as one markdown document.
///
/// Returns one vector per line, holding one [`TextStyle`] per byte of that line
/// (line breaks sit between lines and carry no style).
pub(crate) fn style_lines(lines: &[String]) -> Vec<Vec<TextStyle>> {
    let text = lines.join("\n");
    let mut styles = vec![TextStyle::default(); text.len()];
    let mut open: Vec<OpenElement> = Vec::new();

    let mut options = Options::empty();
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_WIKILINKS);

    for (event, range) in Parser::new_ext(&text, options).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                let hides_syntax = apply_tag(&tag, &mut styles[range.clone()]);
                open.push(OpenElement {
                    range,
                    hides_syntax,
                    children: Vec::new(),
                });
            }
            Event::End(_) => {
                let Some(element) = open.pop() else { continue };
                if element.hides_syntax {
                    mark_syntax(&mut styles, &element.range, &element.children);
                }
                if let Some(parent) = open.last_mut() {
                    parent.children.push(element.range);
                }
            }
            Event::Code(_) => {
                for style in &mut styles[range.clone()] {
                    style.code = true;
                }
                // The delimiters are equal runs of backticks at both ends.
                let ticks = text[range.clone()]
                    .bytes()
                    .take_while(|b| *b == b'`')
                    .count();
                let content = range.start + ticks..range.end.saturating_sub(ticks);
                mark_syntax(&mut styles, &range, std::slice::from_ref(&content));
                if let Some(parent) = open.last_mut() {
                    parent.children.push(range);
                }
            }
            _ => {
                if let Some(parent) = open.last_mut() {
                    parent.children.push(range);
                }
            }
        }
    }

    split_into_lines(lines, &styles)
}

/// Applies the style a tag gives to its whole range.
///
/// Returns whether the tag's own syntax (the bytes outside its children) is
/// hidden in preview.
fn apply_tag(tag: &Tag<'_>, styles: &mut [TextStyle]) -> bool {
    let set: fn(&mut TextStyle) = match tag {
        Tag::Heading { level, .. } => {
            let level = *level as u8;
            for style in styles.iter_mut() {
                style.heading = level;
            }
            return true;
        }
        Tag::Strong => |style| style.strong = true,
        Tag::Emphasis => |style| style.emphasis = true,
        Tag::Strikethrough => |style| style.strikethrough = true,
        Tag::Link { .. } => |style| style.link = true,
        Tag::CodeBlock(_) => {
            for style in styles.iter_mut() {
                style.code_block = true;
            }
            return false;
        }
        _ => return false,
    };
    for style in styles.iter_mut() {
        set(style);
    }
    true
}

/// Marks as syntax every byte of `range` that none of `children` covers.
fn mark_syntax(styles: &mut [TextStyle], range: &Range<usize>, children: &[Range<usize>]) {
    let mut position = range.start;
    for child in children {
        for style in &mut styles[position..child.start.max(position)] {
            style.markup = true;
        }
        position = position.max(child.end);
    }
    for style in &mut styles[position..range.end.max(position)] {
        style.markup = true;
    }
}

/// Splits per-byte styles of the joined text back into one vector per line.
fn split_into_lines(lines: &[String], styles: &[TextStyle]) -> Vec<Vec<TextStyle>> {
    let mut start = 0;
    lines
        .iter()
        .map(|line| {
            let line_styles = styles[start..start + line.len()].to_vec();
            start += line.len() + 1;
            line_styles
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Styles a single line and returns, per byte, whether it is syntax,
    /// written as `^` for syntax and `.` for visible text.
    fn syntax_mask(line: &str) -> String {
        let styles = style_lines(&[line.to_owned()]);
        styles[0]
            .iter()
            .map(|s| if s.markup { '^' } else { '.' })
            .collect()
    }

    #[test]
    fn strong_hides_its_delimiters() {
        assert_eq!(syntax_mask("a **bold** b"), "..^^....^^..");
        let styles = &style_lines(&["**bold**".to_owned()])[0];
        assert!(styles[2..6].iter().all(|s| s.strong && !s.markup));
    }

    #[test]
    fn nested_emphasis_hides_all_delimiters() {
        assert_eq!(syntax_mask("***both***"), "^^^....^^^");
    }

    #[test]
    fn heading_hides_its_hashes() {
        assert_eq!(syntax_mask("## Title"), "^^^.....");
        let styles = &style_lines(&["## Title".to_owned()])[0];
        assert!(styles.iter().all(|s| s.heading == 2));
    }

    #[test]
    fn inline_link_shows_only_its_text() {
        assert_eq!(syntax_mask("[text](https://x.y)"), "^....^^^^^^^^^^^^^^");
    }

    #[test]
    fn wikilink_shows_target_or_alias() {
        assert_eq!(syntax_mask("[[Note]]"), "^^....^^");
        assert_eq!(syntax_mask("[[Note|alias]]"), "^^^^^^^.....^^");
    }

    #[test]
    fn code_span_hides_backticks_and_is_code() {
        assert_eq!(syntax_mask("`x`"), "^.^");
        assert_eq!(syntax_mask("``a`b``"), "^^...^^");
        let styles = &style_lines(&["`x`".to_owned()])[0];
        assert!(styles.iter().all(|s| s.code));
    }

    #[test]
    fn strikethrough_hides_tildes() {
        assert_eq!(syntax_mask("~~gone~~"), "^^....^^");
    }

    #[test]
    fn code_block_lines_are_code_and_keep_their_text() {
        let lines: Vec<String> = ["```", "let **x** = 1;", "```"].map(String::from).into();
        let styles = style_lines(&lines);
        assert!(
            styles[1]
                .iter()
                .all(|s| s.code_block && !s.markup && !s.strong)
        );
    }

    #[test]
    fn styles_split_back_per_line() {
        let lines: Vec<String> = ["# One", "", "*two*"].map(String::from).into();
        let styles = style_lines(&lines);
        assert_eq!(styles.iter().map(Vec::len).collect::<Vec<_>>(), [5, 0, 5]);
        assert_eq!(styles[0][2].heading, 1);
        assert!(styles[2][1].emphasis);
    }

    #[test]
    fn devanagari_inside_strong_keeps_its_bytes_visible() {
        let line = "**नमस्ते**";
        let styles = &style_lines(&[line.to_owned()])[0];
        let visible = styles.iter().filter(|s| !s.markup).count();
        assert_eq!(visible, "नमस्ते".len());
    }
}
