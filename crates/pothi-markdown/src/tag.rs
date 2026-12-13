// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tags (`#idea`, `#project/pothi`): syntax the markdown parser does not
//! know, recognised here so every part of Pothi finds the same tags.

use std::ops::Range;

/// The tags in `source[within]`, as byte ranges of their names (after the
/// `#`), for text the parser marked as plain text.
///
/// A tag follows Obsidian's format: a `#` at the start of the text or after
/// whitespace, then letters, digits, `_`, `-` or `/` (for nested tags), with
/// at least one character that is not a digit, so `#1984` is not a tag.
/// `within` lies on character boundaries of `source`; the character before
/// it decides whether a `#` at its start may open a tag.
pub(crate) fn tag_names(source: &str, within: Range<usize>) -> Vec<Range<usize>> {
    let mut names = Vec::new();
    let mut previous = source[..within.start].chars().next_back();
    let mut chars = source[within.clone()].char_indices().peekable();
    while let Some((offset, character)) = chars.next() {
        let opens = character == '#' && previous.is_none_or(char::is_whitespace);
        previous = Some(character);
        if !opens {
            continue;
        }
        let start = within.start + offset + 1;
        let mut end = start;
        while let Some(&(next_offset, next)) = chars.peek() {
            if !is_tag_character(next) {
                break;
            }
            end = within.start + next_offset + next.len_utf8();
            previous = Some(next);
            chars.next();
        }
        if source[start..end].chars().any(|name| !name.is_numeric()) {
            names.push(start..end);
        }
    }
    names
}

fn is_tag_character(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '-' | '/')
}

#[cfg(test)]
mod tests;
