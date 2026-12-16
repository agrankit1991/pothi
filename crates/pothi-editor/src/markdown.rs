// SPDX-License-Identifier: MIT OR Apache-2.0

//! Markdown styling: how each byte of each line is styled, and which bytes are
//! markdown syntax.
//!
//! The whole document is parsed at once because markdown context spans lines
//! (a code fence or a setext underline changes how other lines read). The result is split back into
//! one style per byte per line, which is what the display layer works in.

mod footnotes;
mod list_items;
mod quotes;
mod tables;

pub(crate) use list_items::{ListItem, indentation};
pub(crate) use quotes::Callout;
pub use tables::CellAlignment;
pub(crate) use tables::{RowKind, Table, TablePart, TableRow};

use list_items::FoundItem;
use pothi_highlight::{CodeBlock, CodeHighlights, TokenKind};
use pothi_markdown::pulldown_cmark::{CodeBlockKind, Event, LinkType, Tag};
use pothi_markdown::{Embed, embed, footnote_definition_mark};
use std::ops::Range;
use tables::TableFinder;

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
    /// What a highlighted piece of a fenced code block is (D50); `Plain`
    /// everywhere else.
    pub token: TokenKind,
    /// The info string of a code fence (`rust` in ```` ```rust ````): it
    /// names the block's language and stays shown, dimmed, while the
    /// fence's backticks hide.
    pub fence_info: bool,
    /// Text of a link or wikilink.
    pub link: bool,
    /// A list item's marker: dimmed, and a bullet shows as • away from the
    /// caret (D51).
    pub list_marker: ListMarker,
    /// The `[` that opens a task's checkbox, and whether the task is
    /// ticked: away from the caret the widget draws a checkbox in its
    /// place, and the rest of `[ ]` hides.
    pub task: TaskBox,
    /// Text of a ticked task: dimmed and struck through.
    pub task_done: bool,
    /// Markdown syntax (`**`, `# `, `[[`, a link's target...): hidden in
    /// preview, dimmed when the line shows its source.
    pub markup: bool,
    /// What the byte is in a table's line (D71).
    pub table: TablePart,
    /// The `>` that marks a line of a quote (D90): dimmed, and away from
    /// the caret it shows as a bar.
    pub quote_marker: bool,
    /// The callout a quote's marker or kind word belongs to (D90), which
    /// gives it the callout's colour.
    pub callout: Callout,
}

/// What kind of list marker a byte belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub(crate) enum ListMarker {
    /// Not a list marker.
    #[default]
    None,
    /// `-`, `*` or `+`.
    Bullet,
    /// A number with its `.` or `)`.
    Number,
}

/// Whether a byte opens a task's checkbox, ticked or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub(crate) enum TaskBox {
    /// Not a checkbox.
    #[default]
    None,
    /// `[ ]`: a task still to do.
    Open,
    /// `[x]` or `[X]`: a task done.
    Done,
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
    /// What the element is, where styling treats it specially.
    role: Role,
}

/// What an open element is, for the elements styling treats specially.
enum Role {
    /// A code block of the given kind.
    CodeBlock(CodeKind),
    /// A list item, by its index among the items found so far.
    Item(usize),
    /// An image or embed (D55): how it names its file, and its label as
    /// read so far (a wikilink's text after `|`, or a markdown alt text).
    Image {
        link_type: LinkType,
        destination: String,
        label: String,
    },
    /// Any other element.
    Other,
}

/// The language a note's frontmatter is highlighted as.
const FRONTMATTER_LANGUAGE: &str = "yaml";

/// The kinds of block shown as code: markdown's two code blocks, and a
/// note's frontmatter (D83).
enum CodeKind {
    /// Indented by four spaces; no fences, no language.
    Indented,
    /// The properties at the note's top, between two `---` lines.
    Frontmatter,
    /// Between fences, with the opening fence's info string.
    Fenced(String),
}

/// A code block found while parsing, kept until the whole note is read.
struct FoundBlock {
    /// Source range of the whole block, fences included.
    range: Range<usize>,
    code: CodeKind,
    /// Ranges of the block's text, its code without fences or the prefixes
    /// of enclosing quotes and lists.
    content: Vec<Range<usize>>,
}

/// Where a line sits in a code block, for drawing the block's background
/// as one shaded box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CodeLine {
    /// The block's first line (its opening fence, for a fenced block).
    pub(crate) is_first: bool,
    /// The block's last line (its closing fence, when it has one).
    pub(crate) is_last: bool,
}

/// A note's styling: how each byte of each line is styled, and which lines
/// belong to code blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Styling {
    /// One vector per line, holding one [`TextStyle`] per byte of that line
    /// (line breaks sit between lines and carry no style).
    pub(crate) bytes: Vec<Vec<TextStyle>>,
    /// One entry per line: where it sits in a code block, if it is in one.
    pub(crate) code_lines: Vec<Option<CodeLine>>,
    /// One entry per line: the list item whose marker it holds, if any.
    pub(crate) items: Vec<Option<ListItem>>,
    /// One entry per line: the images and embeds that start on it (D55),
    /// in the order written. Their syntax is markup, hidden away from the
    /// caret, and the widget shows each under its line.
    pub(crate) embeds: Vec<Vec<Embed>>,
    /// One entry per line: the heading that starts on it at the note's own
    /// level, outside quotes and lists. These are the headings a section
    /// folds under (D58).
    pub(crate) headings: Vec<Option<Heading>>,
    /// The tables at the note's own level, in order (D71).
    pub(crate) tables: Vec<Table>,
    /// One entry per line: the table row it holds, if any.
    pub(crate) rows: Vec<Option<TableRow>>,
}

/// A heading as folding sees it: how high it ranks and where it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Heading {
    /// 1 for `#` down to 6 for `######`.
    pub(crate) level: u8,
    /// The heading's last line: its own, or the `===` or `---` line under
    /// a heading written that way.
    pub(crate) last_line: usize,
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

/// Styles every byte of `lines`, parsed together as one markdown document,
/// and highlights its fenced code blocks through `highlights`, which keeps
/// what it read for the next call (D50).
pub(crate) fn style_lines(lines: &[String], highlights: &mut CodeHighlights) -> Styling {
    let text = lines.join("\n");
    let mut styles = vec![TextStyle::default(); text.len()];
    let mut open: Vec<OpenElement> = Vec::new();
    let mut spans: Vec<(Range<usize>, Span)> = Vec::new();
    let mut blocks: Vec<FoundBlock> = Vec::new();
    let mut found_items: Vec<FoundItem> = Vec::new();
    let starts = line_starts(lines);
    let mut embeds: Vec<Vec<Embed>> = vec![Vec::new(); lines.len()];
    let mut headings: Vec<Option<Heading>> = vec![None; lines.len()];
    // Where the open images sit in `open`, innermost last, so a text event
    // finds its image in one step however deeply other elements nest.
    let mut open_images: Vec<usize> = Vec::new();
    let mut found_tables = TableFinder::default();
    let mut found_quotes: Vec<Range<usize>> = Vec::new();

    for (event, range) in pothi_markdown::parse(&text) {
        let finished = match event {
            Event::Start(tag) => {
                found_tables.start(&tag, &range, open.is_empty());
                found_quotes.extend(matches!(tag, Tag::BlockQuote(_)).then(|| range.clone()));
                if let (Tag::Heading { level, .. }, true) = (&tag, open.is_empty()) {
                    headings[line_of(&starts, range.start)] =
                        Some(heading(*level as u8, &range, &starts));
                }
                let hides_syntax = apply_tag(&tag, &text, &range, &mut styles, &mut spans);
                let role = role_of(&tag, &range, &open, &mut found_items);
                if matches!(role, Role::Image { .. }) {
                    open_images.push(open.len());
                }
                open.push(OpenElement {
                    range,
                    hides_syntax,
                    children: Vec::new(),
                    role,
                });
                continue;
            }
            Event::TaskListMarker(is_done) => {
                // A checkbox opens its item, so the nearest open item is its own.
                if let Some(item) = open.iter().rev().find_map(|element| match element.role {
                    Role::Item(index) => Some(index),
                    _ => None,
                }) {
                    found_items[item].task = Some((range.clone(), is_done));
                }
                range
            }
            Event::Text(words) => {
                label_open_image(&mut open, &open_images, &words);
                range
            }
            Event::End(_) => {
                let Some(element) = open.pop() else { continue };
                found_tables.end(open.is_empty());
                if open_images.last() == Some(&open.len()) {
                    open_images.pop();
                }
                if element.hides_syntax {
                    mark_syntax(&text, &mut styles, &element.range, &element.children);
                }
                if let Role::Image {
                    link_type,
                    destination,
                    label,
                } = &element.role
                    && let Some(found) = embed(*link_type, destination, label)
                {
                    // The image shows in place of all of its syntax.
                    mark_syntax(&text, &mut styles, &element.range, &[]);
                    embeds[line_of(&starts, element.range.start)].push(found);
                }
                if let Role::CodeBlock(code) = element.role {
                    blocks.push(FoundBlock {
                        range: element.range.clone(),
                        code,
                        content: element.children,
                    });
                }
                element.range
            }
            leaf => {
                style_leaf(&leaf, &text, &mut styles, &range);
                range
            }
        };
        // A finished element or leaf is a child of the element still open
        // around it; top-level blocks have none.
        if let Some(parent) = open.last_mut() {
            parent.children.push(finished);
        }
    }

    apply_spans(&mut styles, &spans);
    quotes::mark(&text, &starts, &found_quotes, &mut styles);
    let items = list_items::mark(&text, &starts, &found_items, &mut styles);
    let code_lines = mark_code_blocks(&text, &starts, &blocks, &mut styles);
    highlight_code(&text, &starts, &blocks, highlights, &mut styles);
    let (tables, rows) = found_tables.mark(&text, &starts, &mut styles);
    Styling {
        bytes: split_into_lines(lines, &styles),
        code_lines,
        items,
        embeds,
        headings,
        tables,
        rows,
    }
}

/// Adds `words` to the label of the innermost open image, the last of
/// `open_images` (each a place in `open`). An image's text is its label: a
/// width, a caption or alt text, never shown in place of the image.
fn label_open_image(open: &mut [OpenElement], open_images: &[usize], words: &str) {
    if let Some(&image) = open_images.last()
        && let Some(OpenElement {
            role: Role::Image { label, .. },
            ..
        }) = open.get_mut(image)
    {
        label.push_str(words);
    }
}

/// The heading of `level` that covers `range` of the joined text, whose
/// lines start at `starts`.
fn heading(level: u8, range: &Range<usize>, starts: &[usize]) -> Heading {
    // The range may end with the heading's line break.
    let last = range.end.saturating_sub(1).max(range.start);
    Heading {
        level,
        last_line: line_of(starts, last),
    }
}

/// Styles the code span at `range`: its text as code, its backticks as
/// syntax.
fn style_code_span(text: &str, styles: &mut [TextStyle], range: &Range<usize>) {
    for style in &mut styles[range.clone()] {
        style.code = true;
    }
    // The delimiters are equal runs of backticks at both ends.
    let ticks = text[range.clone()]
        .bytes()
        .take_while(|b| *b == b'`')
        .count();
    let content = range.start + ticks..range.end.saturating_sub(ticks);
    mark_syntax(text, styles, range, std::slice::from_ref(&content));
}

/// What an element opened by `tag` at `range` is, for the elements styling
/// treats specially; a list item is recorded in `found_items`, inside the
/// elements still `open` around it.
fn role_of(
    tag: &Tag<'_>,
    range: &Range<usize>,
    open: &[OpenElement],
    found_items: &mut Vec<FoundItem>,
) -> Role {
    match tag {
        Tag::CodeBlock(CodeBlockKind::Fenced(info)) => {
            Role::CodeBlock(CodeKind::Fenced(info.to_string()))
        }
        Tag::CodeBlock(CodeBlockKind::Indented) => Role::CodeBlock(CodeKind::Indented),
        Tag::MetadataBlock(_) => Role::CodeBlock(CodeKind::Frontmatter),
        Tag::Item => {
            // The list around the item holds every item that ended before
            // this one.
            let is_first = open.last().is_none_or(|list| list.children.is_empty());
            found_items.push(FoundItem {
                range: range.clone(),
                is_first,
                task: None,
            });
            Role::Item(found_items.len() - 1)
        }
        Tag::Image {
            link_type,
            dest_url,
            ..
        } => Role::Image {
            link_type: *link_type,
            destination: dest_url.to_string(),
            label: String::new(),
        },
        _ => Role::Other,
    }
}

/// Where each line starts in the joined text.
fn line_starts(lines: &[String]) -> Vec<usize> {
    let mut start = 0;
    lines
        .iter()
        .map(|line| {
            let at = start;
            start += line.len() + 1;
            at
        })
        .collect()
}

/// The line holding byte `at` of the joined text.
fn line_of(starts: &[usize], at: usize) -> usize {
    starts
        .partition_point(|start| *start <= at)
        .saturating_sub(1)
}

/// The end of the line starting at `start`: its line break, or the end of
/// the text.
fn line_end(text: &str, start: usize) -> usize {
    text[start..].find('\n').map_or(text.len(), |at| start + at)
}

/// Marks where each code block lies, line by line, and styles its fences:
/// the backticks or tildes are syntax, hidden in preview, and the opening
/// fence's info string stays shown as the block's label.
fn mark_code_blocks(
    text: &str,
    starts: &[usize],
    blocks: &[FoundBlock],
    styles: &mut [TextStyle],
) -> Vec<Option<CodeLine>> {
    let mut code_lines = vec![None; starts.len()];
    for block in blocks {
        let first = line_of(starts, block.range.start);
        let last = line_of(
            starts,
            block.range.end.saturating_sub(1).max(block.range.start),
        );
        for (index, code_line) in code_lines.iter_mut().enumerate().take(last + 1).skip(first) {
            *code_line = Some(CodeLine {
                is_first: index == first,
                is_last: index == last,
            });
        }
        if matches!(block.code, CodeKind::Frontmatter) {
            // The two `---` lines stay shown, dimmed as a fence's
            // language is.
            for line in [first, last] {
                for style in &mut styles[starts[line]..line_end(text, starts[line])] {
                    style.fence_info = true;
                }
            }
        }
        if !matches!(block.code, CodeKind::Fenced(_)) {
            continue;
        }
        let opening = block.range.start..line_end(text, block.range.start);
        let fence = mark_fence(text, opening.clone(), styles);
        let info = text[fence..opening.end].trim();
        if !info.is_empty() {
            let info_start = fence + text[fence..].find(info).unwrap_or(0);
            for style in &mut styles[info_start..info_start + info.len()] {
                style.fence_info = true;
            }
        }
        let content_end = block
            .content
            .last()
            .map_or(opening.end, |content| content.end);
        let closing = starts[last].max(content_end).max(opening.end);
        if last > first && closing < block.range.end {
            mark_fence(
                text,
                closing..line_end(text, closing).min(block.range.end),
                styles,
            );
        }
    }
    code_lines
}

/// Marks the first run of backticks or tildes in `range` as syntax, and
/// returns where the run ends (`range.start` when there is none).
fn mark_fence(text: &str, range: Range<usize>, styles: &mut [TextStyle]) -> usize {
    let line = &text[range.clone()];
    let Some(start) = line.find(['`', '~']) else {
        return range.start;
    };
    let fence_char = line.as_bytes()[start];
    let length = line[start..]
        .bytes()
        .take_while(|byte| *byte == fence_char)
        .count();
    let fence = range.start + start..range.start + start + length;
    for style in &mut styles[fence.clone()] {
        style.markup = true;
    }
    fence.end
}

/// Highlights the code of every fenced block, and the note's frontmatter
/// as YAML, through `highlights` and marks each highlighted piece's kind
/// on its bytes.
fn highlight_code(
    text: &str,
    starts: &[usize],
    blocks: &[FoundBlock],
    highlights: &mut CodeHighlights,
    styles: &mut [TextStyle],
) {
    let fenced: Vec<(&str, Vec<Range<usize>>)> = blocks
        .iter()
        .filter_map(|block| match &block.code {
            CodeKind::Fenced(info) => Some((info.as_str(), code_lines_of(text, starts, block))),
            CodeKind::Frontmatter => {
                Some((FRONTMATTER_LANGUAGE, code_lines_of(text, starts, block)))
            }
            CodeKind::Indented => None,
        })
        .collect();
    let line_texts: Vec<Vec<&str>> = fenced
        .iter()
        .map(|(_, ranges)| ranges.iter().map(|range| &text[range.clone()]).collect())
        .collect();
    let code_blocks: Vec<CodeBlock<'_>> = fenced
        .iter()
        .zip(&line_texts)
        .map(|((info, _), lines)| CodeBlock { info, lines })
        .collect();
    highlights.update(&code_blocks);
    for (block, (_, ranges)) in fenced.iter().enumerate() {
        for (line, range) in ranges.iter().enumerate() {
            for token in highlights.tokens(block, line) {
                let piece = range.start + token.range.start..range.start + token.range.end;
                for style in &mut styles[piece] {
                    style.token = token.kind;
                }
            }
        }
    }
}

/// The code on each line of a fenced block: for each line between its
/// fences, the part its text covers, without line breaks or the prefixes of
/// enclosing quotes and lists.
fn code_lines_of(text: &str, starts: &[usize], block: &FoundBlock) -> Vec<Range<usize>> {
    let Some(first) = block.content.first() else {
        return Vec::new();
    };
    let last = block
        .content
        .last()
        .map_or(first.end, |content| content.end);
    let from = line_of(starts, first.start);
    let to = line_of(starts, last.saturating_sub(1).max(first.start));
    (from..=to)
        .map(|index| {
            let line = starts[index]..line_end(text, starts[index]);
            let covered = block
                .content
                .iter()
                .filter(|content| {
                    content.start < line.end.max(line.start + 1) && content.end > line.start
                })
                .map(|content| content.start.max(line.start)..content.end.min(line.end));
            covered
                .reduce(|one, other| one.start.min(other.start)..one.end.max(other.end))
                .unwrap_or(line.end..line.end)
        })
        .collect()
}

/// Styles a leaf of `text` at `range` that carries a style of its own:
/// a code span, or a reference to a footnote (D106).
fn style_leaf(event: &Event<'_>, text: &str, styles: &mut [TextStyle], range: &Range<usize>) {
    match event {
        Event::Code(_) => style_code_span(text, styles, range),
        Event::FootnoteReference(_) => footnotes::mark(range, styles),
        _ => {}
    }
}

/// Applies the style a tag gives to its whole `range` of `text`: block
/// styles at once, nestable inline styles by recording them in `spans`
/// for [`apply_spans`].
///
/// Returns whether the tag's own syntax (the bytes outside its children) is
/// hidden in preview.
fn apply_tag(
    tag: &Tag<'_>,
    text: &str,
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
        Tag::CodeBlock(_) | Tag::MetadataBlock(_) => {
            for style in &mut styles[range.clone()] {
                style.code_block = true;
            }
            return false;
        }
        Tag::FootnoteDefinition(_) => {
            footnotes::mark(&footnote_definition_mark(text, range), styles);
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
