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

/// A style that inline elements give their whole range, and that can nest
/// to any depth (`***a***`, `**a *b* c**`).
#[derive(Debug, Clone, Copy)]
enum Span {
    Strong,
    Emphasis,
    Strikethrough,
    Link,
}

impl Span {
    const ALL: [Self; 4] = [
        Self::Strong,
        Self::Emphasis,
        Self::Strikethrough,
        Self::Link,
    ];

    fn set(self, style: &mut TextStyle) {
        match self {
            Self::Strong => style.strong = true,
            Self::Emphasis => style.emphasis = true,
            Self::Strikethrough => style.strikethrough = true,
            Self::Link => style.link = true,
        }
    }
}

/// Styles every byte of `lines`, parsed together as one markdown document.
///
/// Returns one vector per line, holding one [`TextStyle`] per byte of that line
/// (line breaks sit between lines and carry no style).
pub(crate) fn style_lines(lines: &[String]) -> Vec<Vec<TextStyle>> {
    let text = lines.join("\n");
    let mut styles = vec![TextStyle::default(); text.len()];
    let mut open: Vec<OpenElement> = Vec::new();
    let mut spans: Vec<(Range<usize>, Span)> = Vec::new();

    let mut options = Options::empty();
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_WIKILINKS);

    for (event, range) in Parser::new_ext(&text, options).into_offset_iter() {
        let finished = match event {
            Event::Start(tag) => {
                let hides_syntax = apply_tag(&tag, &range, &mut styles, &mut spans);
                open.push(OpenElement {
                    range,
                    hides_syntax,
                    children: Vec::new(),
                });
                continue;
            }
            Event::End(_) => {
                let Some(element) = open.pop() else { continue };
                if element.hides_syntax {
                    mark_syntax(&text, &mut styles, &element.range, &element.children);
                }
                element.range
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
                mark_syntax(&text, &mut styles, &range, std::slice::from_ref(&content));
                range
            }
            _ => range,
        };
        // A finished element or leaf is a child of the element still open
        // around it; top-level blocks have none.
        if let Some(parent) = open.last_mut() {
            parent.children.push(finished);
        }
    }

    apply_spans(&mut styles, &spans);
    split_into_lines(lines, &styles)
}

/// Applies the style a tag gives to its whole `range`: block styles at
/// once, nestable inline styles by recording them in `spans` for
/// [`apply_spans`].
///
/// Returns whether the tag's own syntax (the bytes outside its children) is
/// hidden in preview.
fn apply_tag(
    tag: &Tag<'_>,
    range: &Range<usize>,
    styles: &mut [TextStyle],
    spans: &mut Vec<(Range<usize>, Span)>,
) -> bool {
    let span = match tag {
        Tag::Heading { level, .. } => {
            let level = *level as u8;
            for style in &mut styles[range.clone()] {
                style.heading = level;
            }
            return true;
        }
        Tag::CodeBlock(_) => {
            for style in &mut styles[range.clone()] {
                style.code_block = true;
            }
            return false;
        }
        Tag::Strong => Span::Strong,
        Tag::Emphasis => Span::Emphasis,
        Tag::Strikethrough => Span::Strikethrough,
        Tag::Link { .. } => Span::Link,
        _ => return false,
    };
    spans.push((range.clone(), span));
    true
}

/// Applies every inline span in one sweep over the text, so styling stays
/// linear however deeply emphasis nests: applying each span over its own
/// range costs the text's length once per nesting level.
fn apply_spans(styles: &mut [TextStyle], spans: &[(Range<usize>, Span)]) {
    // Each span opens at its start and closes at its end; between two
    // consecutive boundaries every byte has the same open spans.
    let mut boundaries: Vec<(usize, bool, Span)> = spans
        .iter()
        .flat_map(|(range, span)| [(range.start, true, *span), (range.end, false, *span)])
        .collect();
    boundaries.sort_unstable_by_key(|(at, ..)| *at);
    let mut depth = [0_usize; Span::ALL.len()];
    let mut position = 0;
    for (at, opens, span) in boundaries {
        if at > position {
            for kind in Span::ALL
                .into_iter()
                .filter(|kind| depth[*kind as usize] > 0)
            {
                for style in &mut styles[position..at] {
                    kind.set(style);
                }
            }
            position = at;
        }
        let open = &mut depth[span as usize];
        *open = if opens {
            *open + 1
        } else {
            open.saturating_sub(1)
        };
    }
}

/// Marks as syntax every byte of `range` that none of `children` covers,
/// except the start of each continuation line: a quote's `> ` or a list's
/// indentation there belongs to the enclosing block, so it shows or hides
/// the same on every line of the element.
fn mark_syntax(
    text: &str,
    styles: &mut [TextStyle],
    range: &Range<usize>,
    children: &[Range<usize>],
) {
    let mut position = range.start;
    for child in children {
        let mut gap_start = position;
        if position > range.start && text.as_bytes().get(position - 1) == Some(&b'\n') {
            gap_start += text[position..child.start.max(position)]
                .bytes()
                .take_while(|byte| matches!(byte, b' ' | b'\t' | b'>'))
                .count();
        }
        for style in &mut styles[gap_start..child.start.max(gap_start)] {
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
mod tests;
