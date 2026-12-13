// SPDX-License-Identifier: MIT OR Apache-2.0

//! The parser options that make Pothi's dialect, and the one place it reads
//! a note differently from the parser.

use pulldown_cmark::{Event, HeadingLevel, OffsetIter, Options, Parser, Tag, TagEnd};
use std::ops::Range;

/// Parses `text` in Pothi's dialect, for code that walks a note's markdown
/// events, such as styling and indexing.
#[must_use]
pub fn parse(text: &str) -> Events<'_> {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_WIKILINKS);
    // `- [ ] ` and `- [x] ` items are tasks (D51).
    options.insert(Options::ENABLE_TASKLISTS);
    Events {
        text,
        parsed: Parser::new_ext(text, options).into_offset_iter(),
        open_items: 0,
        is_heading_read_as_text: false,
    }
}

/// A note's markdown events in Pothi's dialect, each with its byte range in
/// the note.
///
/// Inside a list item, a lone `-` under the item's text starts a nested
/// item that is still empty (D51). Markdown reads it as the underline of a
/// heading, which would turn the line above into a heading whenever an
/// empty nested item is made; here that heading is read as a paragraph.
#[derive(Debug)]
pub struct Events<'a> {
    text: &'a str,
    parsed: OffsetIter<'a>,
    /// How many list items are open around the next event.
    open_items: usize,
    /// Whether the heading being read is read as a paragraph.
    is_heading_read_as_text: bool,
}

impl<'a> Iterator for Events<'a> {
    type Item = (Event<'a>, Range<usize>);

    fn next(&mut self) -> Option<Self::Item> {
        let (event, range) = self.parsed.next()?;
        let event = match event {
            Event::Start(Tag::Item) => {
                self.open_items += 1;
                event
            }
            Event::End(TagEnd::Item) => {
                self.open_items = self.open_items.saturating_sub(1);
                event
            }
            Event::Start(Tag::Heading {
                level: HeadingLevel::H2,
                ..
            }) if self.open_items > 0
                && is_underlined_by_a_lone_dash(&self.text[range.clone()]) =>
            {
                self.is_heading_read_as_text = true;
                Event::Start(Tag::Paragraph)
            }
            Event::End(TagEnd::Heading(_)) if self.is_heading_read_as_text => {
                self.is_heading_read_as_text = false;
                Event::End(TagEnd::Paragraph)
            }
            event => event,
        };
        Some((event, range))
    }
}

/// Whether `heading`, a heading's source, ends in a line holding only one
/// `-` after its indentation and quote markers.
fn is_underlined_by_a_lone_dash(heading: &str) -> bool {
    let heading = heading.trim_end_matches(['\n', '\r']);
    let last_line = heading.rsplit('\n').next().unwrap_or(heading);
    last_line
        .trim_start_matches([' ', '\t', '>'])
        .trim_end_matches([' ', '\t', '\r'])
        == "-"
}

#[cfg(test)]
mod tests;
