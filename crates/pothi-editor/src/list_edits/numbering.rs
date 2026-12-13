// SPDX-License-Identifier: MIT OR Apache-2.0

//! Numbered lists counting on after Tab or Shift+Tab moves their items
//! (D51).
//!
//! Markdown reads a numbered list nested right under an item's text only
//! when it starts at 1, so an item nested as `2.` would turn into more of
//! the text above it, and Enter on it would only break the line. So after
//! items move, each numbered list they left or joined is counted again: a
//! nested list from 1, a list at its margin from the number it starts at,
//! each item one up from the item before. Lists the move didn't touch keep
//! their numbers as written.

use super::EditedLines;
use crate::markdown::{ListItem, indentation};
use std::collections::HashSet;
use std::ops::Range;

/// The columns a tab advances to the next multiple of.
const TAB_STOP: usize = 4;

/// The most digits markdown reads as an item's number.
const MAX_DIGITS: usize = 9;

/// A numbered item's marker as written in a line.
struct Numbered {
    /// The columns before the number, quote markers included.
    width: usize,
    /// Where the number's digits lie in the line.
    digits: Range<usize>,
    number: u64,
    /// `.` or `)`; the items of one list share it.
    delimiter: u8,
}

/// Where a line stands to a numbered list being counted.
enum Place {
    /// Blank, or indented deeper: part of an item, and the list goes on
    /// past it.
    Within,
    /// Another item of the list.
    Item,
    /// The list ends before it: a line indented less (`is_nested`: the
    /// list sits inside something, such as an item), or another kind of
    /// line at the list's own indentation.
    Outside { is_nested: bool },
}

/// Counts again the numbered lists that the items starting on `moved`
/// lines (in ascending order) joined and left. `lines` and `items` are the
/// lines and their list items before the move; `edited` holds the move.
/// Each list is counted once, so nesting a whole selection costs one pass
/// per list it touches.
pub(super) fn renumber(
    edited: &mut EditedLines<'_>,
    lines: &[String],
    items: &[Option<ListItem>],
    moved: &[usize],
) {
    let mut counted = HashSet::new();
    for &line in moved {
        let Some(before) = numbered(&lines[line]) else {
            continue;
        };
        if !counted.contains(&line) {
            counted.extend(count(edited, line));
        }
        // The list it left goes on after its nested lines, unless the next
        // item moved too and finds it.
        let last = items[line].as_ref().map_or(line, |item| item.last_line);
        if moved.binary_search(&(last + 1)).is_ok() {
            continue;
        }
        if let Some(next) = next_item(edited, last + 1, &before)
            && !counted.contains(&next)
        {
            counted.extend(count(edited, next));
        }
    }
}

/// The first line from `from` that is an item of a list like `list`, if
/// one comes before the list ends.
fn next_item(edited: &EditedLines<'_>, from: usize, list: &Numbered) -> Option<usize> {
    (from..edited.len())
        .find(|index| !matches!(place(edited.line(*index), list), Place::Within))
        .filter(|index| matches!(place(edited.line(*index), list), Place::Item))
}

/// Numbers the list whose item starts on line `item` again, one up from
/// item to item: from 1 when the list is nested, else from its first
/// item's number. Gives the lines its items start on.
pub(super) fn count(edited: &mut EditedLines<'_>, item: usize) -> Vec<usize> {
    let Some(list) = numbered(edited.line(item)) else {
        return Vec::new();
    };
    let mut members = vec![item];
    let mut is_nested = false;
    for index in (0..item).rev() {
        match place(edited.line(index), &list) {
            Place::Within => {}
            Place::Item => members.push(index),
            Place::Outside { is_nested: nested } => {
                is_nested = nested;
                break;
            }
        }
    }
    members.reverse();
    for index in item + 1..edited.len() {
        match place(edited.line(index), &list) {
            Place::Within => {}
            Place::Item => members.push(index),
            Place::Outside { .. } => break,
        }
    }
    let start = if is_nested {
        1
    } else {
        numbered(edited.line(members[0])).map_or(1, |first| first.number)
    };
    for (&index, number) in members.iter().zip(start..) {
        if let Some(marker) = numbered(edited.line(index))
            && marker.number != number
        {
            edited.replace(index, marker.digits, &number.to_string());
        }
    }
    members
}

/// Where `line` stands to `list`.
fn place(line: &str, list: &Numbered) -> Place {
    let indent = indentation(line);
    if indent.end == line.len() {
        return Place::Within;
    }
    let width = columns(&line[..indent.end]);
    if width > list.width {
        Place::Within
    } else if width < list.width {
        Place::Outside { is_nested: true }
    } else if numbered(line).is_some_and(|item| item.delimiter == list.delimiter) {
        Place::Item
    } else {
        Place::Outside { is_nested: false }
    }
}

/// The numbered marker `line` opens with, if it opens with one: up to
/// nine digits and `.` or `)`, then a space, a tab or the line's end.
fn numbered(line: &str) -> Option<Numbered> {
    let start = indentation(line).end;
    let bytes = line.as_bytes();
    let count = bytes[start..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if !(1..=MAX_DIGITS).contains(&count) {
        return None;
    }
    let end = start + count;
    let delimiter = *bytes.get(end).filter(|byte| matches!(byte, b'.' | b')'))?;
    if !matches!(bytes.get(end + 1), None | Some(b' ' | b'\t')) {
        return None;
    }
    Some(Numbered {
        width: columns(&line[..start]),
        digits: start..end,
        number: line[start..end].parse().ok()?,
        delimiter,
    })
}

/// How many columns `prefix` takes, a tab reaching the next multiple of
/// [`TAB_STOP`].
fn columns(prefix: &str) -> usize {
    prefix.chars().fold(0, |column, character| {
        if character == '\t' {
            (column / TAB_STOP + 1) * TAB_STOP
        } else {
            column + 1
        }
    })
}

#[cfg(test)]
mod tests;
