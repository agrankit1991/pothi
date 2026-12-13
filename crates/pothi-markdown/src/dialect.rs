// SPDX-License-Identifier: MIT OR Apache-2.0

//! The parser options that make Pothi's dialect.

use pulldown_cmark::{Options, Parser};

/// Parses `text` in Pothi's dialect, for code that walks a note's markdown
/// events, such as styling and indexing. `into_offset_iter` gives each
/// event's byte range in `text`.
#[must_use]
pub fn parse(text: &str) -> Parser<'_> {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_WIKILINKS);
    Parser::new_ext(text, options)
}

#[cfg(test)]
mod tests;
