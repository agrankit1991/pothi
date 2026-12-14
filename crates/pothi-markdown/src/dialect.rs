// SPDX-License-Identifier: MIT OR Apache-2.0

//! The parser options that make Pothi's dialect, and the one place it reads
//! a note differently from the parser.

use pulldown_cmark::{
    CowStr, Event, HeadingLevel, LinkType, OffsetIter, Options, Parser, Tag, TagEnd,
};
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
    // A header row over a `|---|` row starts a table, one row per line
    // (D71).
    options.insert(Options::ENABLE_TABLES);
    Events {
        text,
        parsed: Parser::new_ext(text, options).into_offset_iter(),
        open_items: 0,
        open_tables: 0,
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
///
/// Inside a table cell, a wikilink's `|` is written `\|`, or it would end
/// the cell (D71). The parser leaves that backslash on the link's
/// destination; here the destination is the note the link names.
#[derive(Debug)]
pub struct Events<'a> {
    text: &'a str,
    parsed: OffsetIter<'a>,
    /// How many list items are open around the next event.
    open_items: usize,
    /// How many tables are open around the next event.
    open_tables: usize,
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
            Event::Start(Tag::Table(_)) => {
                self.open_tables += 1;
                event
            }
            Event::End(TagEnd::Table) => {
                self.open_tables = self.open_tables.saturating_sub(1);
                event
            }
            Event::Start(tag) if self.open_tables > 0 => Event::Start(named_in_a_cell(tag)),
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

/// `tag` as a table cell holds it: a wikilink or embed written
/// `[[Note\|shown]]` names `Note`, without the backslash that keeps its
/// `|` from ending the cell.
fn named_in_a_cell(tag: Tag<'_>) -> Tag<'_> {
    const WITH_TEXT: LinkType = LinkType::WikiLink { has_pothole: true };
    let unescaped = |destination: CowStr<'_>| -> CowStr<'static> {
        let named = destination.strip_suffix('\\').unwrap_or(&destination);
        CowStr::from(named.to_owned())
    };
    match tag {
        Tag::Link {
            link_type: WITH_TEXT,
            dest_url,
            title,
            id,
        } if dest_url.ends_with('\\') => Tag::Link {
            link_type: WITH_TEXT,
            dest_url: unescaped(dest_url),
            title,
            id,
        },
        Tag::Image {
            link_type: WITH_TEXT,
            dest_url,
            title,
            id,
        } if dest_url.ends_with('\\') => Tag::Image {
            link_type: WITH_TEXT,
            dest_url: unescaped(dest_url),
            title,
            id,
        },
        tag => tag,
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
